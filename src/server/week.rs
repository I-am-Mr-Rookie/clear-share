//! The week plan for a desk as it stands: which checks to order and whom to call.

use crate::circular::desk_policy;
use crate::engine::FileResult;
use crate::plan::{PlanState, plan_week};
use crate::store::Record;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The assistant's days this week, after any circular.
pub fn days(r: &Record) -> u32 {
    desk_policy(&r.circulars).effective_assistant_days(r.desk.assistant_days)
}

pub fn calls_allowed(r: &Record) -> u32 {
    desk_policy(&r.circulars).effective_calls_allowed(r.desk.calls_allowed)
}

pub fn questions_per_call(r: &Record) -> u32 {
    desk_policy(&r.circulars).effective_questions_per_call(r.desk.questions_per_call)
}

/// The check the assistant is out on, and the day it started.
pub fn running(r: &Record) -> Option<(String, u32)> {
    let (id, _) = r.checks.iter().find(|(_, status)| *status == "started")?;
    Some((id.clone(), r.started.get(id).copied().unwrap_or(r.day)))
}

/// The first day the assistant can start something: a check that is back took until the end of its last day.
pub fn free_from(r: &Record) -> u32 {
    let back = |id: &str| r.checks.get(id).is_some_and(|s| s == "back");
    let done = r.desk.files.iter().flat_map(|f| &f.checks).filter(|c| back(&c.check_id));
    done.filter_map(|c| Some(r.started.get(&c.check_id)? + c.days)).max().unwrap_or(1)
}

/// Marks a check as back. If nobody said when it started, it started as early as it could have.
pub fn came_back(r: &mut Record, check_id: &str) {
    let earliest = free_from(r);
    r.started.entry(check_id.into()).or_insert(earliest);
    r.checks.insert(check_id.into(), "back".into());
}

/// What is still to be done. Files that are still pending count as unknown.
pub fn plan(r: &Record) -> Value {
    let results: BTreeMap<String, FileResult> = if r.is_reading() {
        BTreeMap::new()
    } else {
        let read = r.landed.files.iter().filter_map(|(id, x)| Some((id.clone(), x.as_ref().ok()?)));
        read.filter_map(|(id, x)| Some((id, serde_json::from_value(x.clone()).ok()?))).collect()
    };
    let state = PlanState {
        in_progress: running(r),
        completed_checks: r.checks.iter().filter(|(_, s)| *s == "back").map(|(id, _)| id.clone()).collect(),
        called_people: r.calls.iter().map(|c| c.person_id.clone()).collect(),
        calls_used: r.calls.len() as u32,
        pending_files: r.desk.files.iter().map(|f| f.file_id.clone()).filter(|id| !results.contains_key(id)).collect(),
    };
    json!(plan_week(&r.desk, r.day.max(free_from(r)), &results, &r.landed.facts, &desk_policy(&r.circulars), &state))
}
