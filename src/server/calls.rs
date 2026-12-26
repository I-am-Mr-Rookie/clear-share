//! Phone calls. The person called has a link of their own that shows the talk and nothing else.

use super::desk::Live;
use super::{Answer, Body, Fail, Shared, body, desk, missing, refuse, week};
use crate::call::{self, Call};
use crate::engine::Claim;
use crate::store::Cause;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::Deserialize;

fn no_answer(e: String) -> Fail {
    Fail(StatusCode::BAD_GATEWAY, format!("The call could not go on: {e}. Please try again."))
}

#[derive(Deserialize)]
pub struct Who {
    person_id: String,
}

pub async fn start(State(app): State<Shared>, Path(id): Path<String>, json: Body<Who>) -> Answer {
    let live = app.desk(&id)?;
    let Who { person_id } = body(json, "whom to call")?;
    let (mut on_desk, claims, person) = {
        let r = live.lock().unwrap();
        let person = r.desk.people.iter().find(|p| p.person_id == person_id).ok_or_else(|| missing("person"))?;
        if let Some(open) = r.calls.iter().find(|c| c.person_id == person_id && !c.ended) {
            return Ok(axum::Json(open.view()));
        }
        may_call(&r)?;
        let result = match r.landed.files.get(&person.file_id) {
            Some(Ok(x)) if !r.is_reading() => x,
            _ => return Err(refuse("Read every paper first, so that the call can ask about what is still open.")),
        };
        let claims: Vec<Claim> = serde_json::from_value(result["claims"].clone()).map_err(|e| no_answer(e.to_string()))?;
        let mut on_desk = r.desk.clone();
        on_desk.questions_per_call = week::questions_per_call(&r);
        on_desk.documents.extend(r.added.iter().cloned());
        (on_desk, claims, person.clone())
    };
    if on_desk.questions_per_call == 0 {
        return Err(refuse("A circular allows no questions, so there is nothing to call about."));
    }
    on_desk.desk_id = id;
    let begun = call::start(&app.ai_once(&live), &on_desk, &claims, &person).await.map_err(no_answer)?;
    app.change(&live, |r| {
        may_call(r)?;
        r.calls.push(begun.clone());
        Ok(())
    })?;
    Ok(axum::Json(begun.view()))
}

fn may_call(r: &crate::store::Record) -> Result<(), Fail> {
    let allowed = week::calls_allowed(r) as usize;
    if r.calls.len() >= allowed {
        return Err(refuse(format!("All {allowed} calls of this week have been used.")));
    }
    Ok(())
}

fn find(app: &Shared, call_id: &str) -> Result<(Live, Call), Fail> {
    let desks: Vec<Live> = app.desks.read().unwrap().values().cloned().collect();
    desks
        .into_iter()
        .find_map(|live| {
            let call = live.lock().unwrap().calls.iter().find(|c| c.call_id == call_id)?.clone();
            Some((live, call))
        })
        .ok_or_else(|| missing("call"))
}

pub async fn show(State(app): State<Shared>, Path(call_id): Path<String>) -> Answer {
    Ok(axum::Json(find(&app, &call_id)?.1.view()))
}

#[derive(Deserialize)]
pub struct Said {
    text: String,
}

pub async fn reply(State(app): State<Shared>, Path(call_id): Path<String>, json: Body<Said>) -> Answer {
    let (live, mut call) = find(&app, &call_id)?;
    let Said { text } = body(json, "what was said")?;
    if call.ended {
        return Err(refuse("This call has already ended."));
    }
    let heard = call.messages.len();
    call::reply(&app.ai_once(&live), &mut call, &text).await.map_err(no_answer)?;
    let view = call.view();
    let ended = call.ended;
    app.change(&live, |r| {
        let kept = r.calls.iter_mut().find(|c| c.call_id == call_id).ok_or_else(|| missing("call"))?;
        if kept.messages.len() != heard {
            return Err(Fail(StatusCode::CONFLICT, "Another answer came in first. Please look again.".into()));
        }
        *kept = call.clone();
        if ended {
            let nth = r.calls.iter().filter(|c| c.ended && c.person_id == call.person_id).count();
            let paper = call.paper(&format!("CALL-{}-{nth}", call.person_id), &desk::timestamp()[..10]);
            r.causes.push(Cause {
                what: format!("Call with {}", call.name),
                doc_id: Some(paper.doc_id.clone()),
                words: None,
            });
            r.added.push(paper);
            r.version += 1;
            r.done.clear();
        }
        Ok(())
    })?;
    if ended {
        desk::spawn(&app, &live);
    }
    Ok(axum::Json(view))
}
