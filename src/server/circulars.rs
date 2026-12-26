//! Head office circulars: shown first with what they would change, applied only when she accepts.

use super::{Answer, Body, Shared, body, desk, missing, new_id, refuse, state_of};
use crate::circular::{accept_proposal, evaluate_circular};
use crate::store::Cause;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
pub struct Sent {
    from: String,
    text: String,
}

pub async fn preview(State(app): State<Shared>, Path(id): Path<String>, json: Body<Sent>) -> Answer {
    let live = app.desk(&id)?;
    let Sent { from, text } = body(json, "who sent the circular and its words")?;
    if text.trim().is_empty() {
        return Err(refuse("Please paste the words of the circular."));
    }
    let (on_desk, facts, accepted) = {
        let r = live.lock().unwrap();
        if r.is_reading() || !r.landed.unread.is_empty() {
            return Err(refuse(
                "Some papers have not been read yet, so the effect of a circular cannot be shown. Nothing was changed.",
            ));
        }
        (r.desk.clone(), r.landed.facts.clone(), r.circulars.clone())
    };
    let ai = app.ai_once(&live);
    let proposal = evaluate_circular(&ai, new_id(), &from, &text, &on_desk, &facts, &accepted)
        .await
        .map_err(|e| super::Fail(StatusCode::BAD_GATEWAY, format!("The circular could not be read: {e}. Nothing was changed.")))?;
    app.change(&live, |r| {
        r.proposal = Some(proposal.clone());
        Ok(())
    })?;
    Ok(axum::Json(json!(proposal)))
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
