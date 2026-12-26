//! Head office circulars: shown first with what they would change, applied only when she accepts.

use super::{Answer, Body, Fail, Shared, body, desk, missing, new_id, refuse, state_of, week};
use crate::circular::{AcceptedCircular, TypedChange, accept_proposal, evaluate_circular, policy_for_file};
use crate::engine::calculate;
use crate::reader::facts_for;
use crate::store::{Cause, Record};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
pub struct Sent {
    from: String,
    text: String,
}

/// What the page shows of a desk: each file's decision and figures, and the week.
fn standing(r: &Record) -> (Vec<(String, Value)>, Value) {
    let plan = week::plan(r);
    let ids = |list: &str, id: &str| plan[list].as_array().into_iter().flatten().map(|x| x[id].clone()).collect::<Vec<_>>();
    (desk::standing(r, &plan), json!({"checks": ids("checks", "check_id"), "calls": ids("calls", "person_id")}))
}

/// Before and after for every file and for the week, exactly as accepting these changes would leave them.
fn effect(r: &Record, changes: &[TypedChange]) -> (Value, Value) {
    let mut next = r.clone();
    next.circulars.push(AcceptedCircular {
        circular_id: String::new(),
        from: String::new(),
        text: String::new(),
        understood: String::new(),
        typed_changes: changes.to_vec(),
    });
    for file in &r.desk.files {
        let result = calculate(file, &facts_for(&file.file_id, &r.landed.facts), &policy_for_file(file, &next.circulars));
        next.landed.files.insert(file.file_id.clone(), result.map(|x| json!(x)));
    }
    let ((before, week), (after, next_week)) = (standing(r), standing(&next));
    let files = before.into_iter().zip(after).filter(|(b, a)| b != a);
    let files: Vec<Value> = files.map(|((id, b), (_, a))| json!({"file_id": id, "before": b, "after": a})).collect();
    let week = if week == next_week { Value::Null } else { json!({"before": week, "after": next_week}) };
    (json!(files), week)
}

/// Changes whenever accepting the same circular could have another effect than the one shown.
fn stamp(r: &Record) -> Value {
    json!([r.version, r.day, r.calls.len(), standing(r)])
}

pub async fn preview(State(app): State<Shared>, Path(id): Path<String>, json: Body<Sent>) -> Answer {
    let live = app.desk(&id)?;
    let Sent { from, text } = body(json, "who sent the circular and its words")?;
    if text.trim().is_empty() {
        return Err(refuse("Please paste the words of the circular."));
    }
    let (on_desk, facts, accepted, seen) = {
        let r = live.lock().unwrap();
        if r.is_reading() || !r.landed.unread.is_empty() {
            return Err(refuse(
                "Some papers have not been read yet, so the effect of a circular cannot be shown. Nothing was changed.",
            ));
        }
        (r.desk.clone(), r.landed.facts.clone(), r.circulars.clone(), stamp(&r))
    };
    let ai = app.ai_once(&live);
    let proposal = evaluate_circular(&ai, new_id(), &from, &text, &on_desk, &facts, &accepted)
        .await
        .map_err(|e| Fail(StatusCode::BAD_GATEWAY, format!("The circular could not be read: {e}. Nothing was changed.")))?;
    app.change(&live, |r| {
        if stamp(r) != seen {
            return Err(refuse("The desk changed while the circular was being read. Please show it again. Nothing was changed."));
        }
        let mut shown = json!(proposal);
        (shown["changes"], shown["week"]) = effect(r, &proposal.typed_changes);
        for (i, choice) in proposal.choices.iter().enumerate() {
            let (files, week) = effect(r, &choice.typed_changes);
            shown["choices"][i]["changes"] = files;
            shown["choices"][i]["week"] = week;
        }
        r.proposal = Some(proposal);
        r.previewed_at = seen;
        Ok(axum::Json(shown))
    })
}

#[derive(Deserialize)]
pub struct Choice {
    choice: Option<usize>,
}

pub async fn accept(State(app): State<Shared>, Path((id, circular_id)): Path<(String, String)>, json: Body<Choice>) -> Answer {
    let live = app.desk(&id)?;
    let Choice { choice } = body(json, "which reading was chosen, if there is more than one")?;
    app.change(&live, |r| {
        let proposal = r.proposal.take().filter(|p| p.circular_id == circular_id).ok_or_else(|| missing("circular"))?;
        if stamp(r) != r.previewed_at {
            let why = "The desk has changed since this circular was shown, so its effect may differ. Please show it again. Nothing was changed.";
            return Err(Fail(StatusCode::CONFLICT, why.into()));
        }
        let accepted = accept_proposal(&proposal, choice).map_err(refuse)?;
        r.causes.push(Cause {
            what: format!("Circular accepted from {}", accepted.from),
            doc_id: None,
            words: Some(accepted.text.clone()),
        });
        r.circulars.push(accepted);
        r.version += 1;
        r.done.clear();
        Ok(())
    })?;
    desk::reread(&app, &live).await;
    state_of(&live)
}
