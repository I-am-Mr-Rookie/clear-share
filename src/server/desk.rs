//! A desk as it stands: reading it again after a change, its history, and what the page is shown.

use super::reading::{self, Outcome};
use super::{App, Shared, week};
use crate::engine::Status;
use crate::model::Fact;
use crate::reader::Photos;
use crate::store::{self, Landed, Record};
use futures::FutureExt as _;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub type Live = Arc<Mutex<Record>>;

/// Shown as being read when the desk is read again but no single paper is new.
const WHOLE_DESK: &str = "DESK";

/// How long a request waits for a reading before answering. Unchanged requests to the AI are
/// stored, so a reading with nothing new lands well within this.
const PATIENCE: Duration = Duration::from_secs(1);

/// Starts reading the desk as it is now. A reading overtaken by another change is dropped.
pub fn spawn(app: &Shared, live: &Live) -> tokio::task::JoinHandle<()> {
    let (app, live) = (app.clone(), live.clone());
    tokio::spawn(async move { read(&app, &live).await })
}

/// Reads again and gives a quick reading the chance to land before answering.
pub async fn reread(app: &Shared, live: &Live) {
    let _ = tokio::time::timeout(PATIENCE, spawn(app, live)).await;
}

async fn read(app: &App, live: &Live) {
    let (version, id, desk, later, corrections, circulars, dead) = {
        let mut r = live.lock().unwrap();
        // The failure switch is for the next real request, so it waits for a paper that has not
        // been read: the newest first.
        let dead = r
            .fail_next
            .then(|| r.papers().map(|p| &p.doc_id).filter(|d| !r.landed.read.contains(*d)).last().cloned())
            .flatten();
        if dead.is_some() {
            r.fail_next = false;
            app.keep(&r);
        }
        (r.version, r.id.clone(), r.desk.clone(), r.added.clone(), r.corrections.clone(), r.circulars.clone(), dead)
    };
    let mut photos = Photos::new();
    for path in desk.documents.iter().chain(&later).filter_map(|d| d.photo.as_ref()) {
        // A photo that cannot be opened leaves its paper unread.
        if let Ok(bytes) = tokio::fs::read(app.dir.join(&id).join(path)).await {
            photos.insert(path.clone(), bytes);
        }
    }
    let progress = |doc: &str| {
        let mut r = live.lock().unwrap();
        if r.version == version {
            r.done.insert(doc.to_string());
        }
    };
    let work = reading::breaking(dead, reading::read_desk(&app.ai, &desk, &later, &photos, &corrections, &circulars, &progress));
    let outcome = AssertUnwindSafe(work).catch_unwind().await;
    let mut r = live.lock().unwrap();
    if r.version != version {
        return;
    }
    match outcome {
        Ok(outcome) => {
            let read = desk
                .documents
                .iter()
                .chain(&later)
                .map(|d| d.doc_id.clone())
                .filter(|d| !outcome.unread.contains_key(d))
                .collect();
            r.landed = landed(version, read, outcome);
        }
        // Such as a number too large to work with. The desk must not look as if it is still being read.
        Err(_) => {
            let why = "The figures could not be worked out. Check the last correction or paper, or reset the desk.";
            r.landed.version = version;
            r.landed.files = desk.files.iter().map(|f| (f.file_id.clone(), Err(why.to_string()))).collect();
        }
    }
    r.done.clear();
    settle(&mut r);
    app.keep(&r);
}

fn landed(version: u64, read: BTreeSet<String>, outcome: Outcome) -> Landed {
    let files = outcome
        .files
        .into_iter()
        .map(|(id, x)| (id, x.and_then(|x| serde_json::to_value(x).map_err(|e| e.to_string()))));
    Landed {
        version,
        read,
        files: files.collect(),
        facts: outcome.facts,
        transcripts: outcome.transcripts,
        unread: outcome.unread,
    }
}

/// A file's result, unless it is pending.
fn result<'a>(r: &'a Record, file_id: &str) -> Result<&'a Value, Option<&'a str>> {
    if r.is_reading() {
        return Err(None);
    }
    match r.landed.files.get(file_id) {
        Some(Ok(x)) => Ok(x),
        Some(Err(e)) => Err(Some(e)),
        None => Err(None),
    }
}

/// The first check in the plan that belongs to this file.
fn next_check(r: &Record, plan: &Value, file_id: &str) -> Option<String> {
    let file = r.desk.files.iter().find(|f| f.file_id == file_id)?;
    let planned = plan["checks"].as_array()?.iter().filter_map(|c| c["check_id"].as_str());
    planned.into_iter().find(|id| file.checks.iter().any(|c| c.check_id == *id)).map(String::from)
}

/// The decision and the figures; all figures are null while the file is pending.
fn figures(result: Option<&Value>, next_check: Option<&str>) -> Value {
    let decision = match result {
        None => "PENDING",
        Some(_) if next_check.is_some() => "CHECK",
        Some(x) if x["safe_amount"] == 0 => "DECLINE",
        Some(_) => "LEND",
    };
    let of = |key: &str| result.map_or(Value::Null, |x| x[key].clone());
    json!({
        "decision": decision,
        "low_decimals": of("low_decimals"),
        "high_decimals": of("high_decimals"),
        "low_limit": of("low_limit"),
        "high_limit": of("high_limit"),
        "safe_amount": of("safe_amount"),
    })
}

/// Every file's decision and figures now.
pub fn standing(r: &Record, plan: &Value) -> Vec<(String, Value)> {
    let of = |id: &str| figures(result(r, id).ok(), next_check(r, plan, id).as_deref());
    r.desk.files.iter().map(|f| (f.file_id.clone(), of(&f.file_id))).collect()
}

/// Once the desk is read in full, writes what has happened since the last time into the history,
/// with only the files whose figures changed.
pub fn settle(r: &mut Record) {
    if r.is_reading() || !r.landed.unread.is_empty() {
        return;
    }
    let now = standing(r, &week::plan(r));
    if !r.causes.is_empty() {
        let unknown = figures(None, None);
        let changes: Vec<Value> = now
            .iter()
            .filter_map(|(id, to)| {
                let from = r.settled.get(id).unwrap_or(&unknown);
                (from != to).then(|| json!({"file_id": id, "from": from, "to": to, "because": because(r, id)}))
            })
            .collect();
        let what: Vec<&str> = r.causes.iter().map(|c| c.what.as_str()).collect();
        let doc_id = match r.causes.as_slice() {
            [only] => only.doc_id.clone(),
            _ => None,
        };
        let entry = json!({"at": timestamp(), "what": what.join("; "), "doc_id": doc_id, "changes": changes});
        r.history.push(entry);
        r.causes.clear();
    }
    r.settled = now.into_iter().collect();
}

/// The exact words behind a change to one file.
fn because(r: &Record, file_id: &str) -> String {
    let facts = &r.landed.facts;
    let mut words: Vec<&str> = vec![];
    for cause in &r.causes {
        if let Some(given) = &cause.words {
            words.push(given);
            continue;
        }
        let Some(doc) = &cause.doc_id else { continue };
        let quotes = |of_file: bool| {
            let from_doc = facts.iter().filter(|f| f.doc_id == *doc && (!of_file || f.file_id == file_id));
            from_doc.map(|f| f.quote.as_str()).collect::<Vec<_>>()
        };
        let mut found = quotes(true);
        if found.is_empty() {
            found = quotes(false);
        }
        if found.is_empty() {
            found.extend(r.papers().find(|p| p.doc_id == *doc).map(|p| p.typed_text.as_str()));
        }
        words.extend(found);
    }
    let mut seen = std::collections::HashSet::new();
    words.retain(|w| !w.is_empty() && seen.insert(*w));
    words.join(" / ")
}

pub fn timestamp() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let (days, rest) = (secs / 86_400, secs % 86_400);
    let mut year = 1970 + days / 366;
    while crate::dates::day(year + 1, 1, 1) <= days {
        year += 1;
    }
    let month = (1..=12).rev().find(|&m| crate::dates::day(year, m, 1) <= days).unwrap_or(1);
    let date = days - crate::dates::day(year, month, 1) + 1;
    format!("{year}-{month:02}-{date:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest / 60 % 60, rest % 60)
}

// ---------------------------------------------------------------- what the page is shown

/// Nobody knows what an unread paper says, so it may affect every file.
fn unread(r: &Record) -> Vec<Value> {
    if r.is_reading() {
        return vec![];
    }
    let every: Vec<&str> = r.desk.files.iter().map(|f| f.file_id.as_str()).collect();
    r.landed
        .unread
        .iter()
        .map(|(doc, reason)| json!({"doc_id": doc, "reason": reason, "may_affect": every}))
        .collect()
}

fn has_been_read(r: &Record, doc_id: &str) -> bool {
    r.landed.read.contains(doc_id) || (r.is_reading() && r.done.contains(doc_id))
}

pub fn state(r: &Record) -> Value {
    let plan = week::plan(r);
    let files: Vec<Value> = r
        .desk
        .files
        .iter()
        .map(|f| {
            let found = result(r, &f.file_id);
            let next = next_check(r, &plan, &f.file_id);
            json!({
                "file_id": f.file_id, "borrower": f.borrower, "plot": f.plot, "requested": f.requested, "checks": f.checks, "price_per_decimal": f.price_per_decimal,
                "decision": figures(found.ok(), next.as_deref())["decision"], "result": found.ok(), "problem": found.err().flatten(), "next_check": next,
            })
        })
        .collect();
    let papers: Vec<Value> = r
        .papers()
        .map(|p| {
            let own: Vec<&Fact> = r.landed.facts.iter().filter(|f| f.doc_id == p.doc_id).collect();
            let mut file_ids: Vec<&str> = own.iter().map(|f| f.file_id.as_str()).collect();
            if file_ids.is_empty() {
                file_ids.extend(r.desk.files.iter().filter(|f| f.file_id == p.file_id).map(|f| f.file_id.as_str()));
            }
            file_ids.sort();
            file_ids.dedup();
            let photo_url = p.photo.as_ref().map(|_| format!("/api/desks/{}/photos/{}", r.id, encode(&p.doc_id)));
            json!({
                "doc_id": p.doc_id, "file_ids": file_ids, "received_on": p.received_on, "given_by": p.given_by, "kind": p.kind,
                "text": p.typed_text, "transcript": r.landed.transcripts.get(&p.doc_id), "photo_url": photo_url, "facts": own,
            })
        })
        .collect();
    let mut reading: Vec<&str> = vec![];
    if r.is_reading() {
        reading.extend(r.papers().map(|p| p.doc_id.as_str()).filter(|d| !has_been_read(r, d)));
        if reading.is_empty() {
            reading.push(WHOLE_DESK);
        }
    }
    let read = r.papers().filter(|p| has_been_read(r, &p.doc_id)).count();
    json!({
        "id": r.id, "desk_id": r.desk.desk_id, "day": r.day, "assistant_days": week::days(r),
        "calls_allowed": week::calls_allowed(r), "calls_used": r.calls.len(),
        "reading": reading, "read": read, "total": r.papers().count(),
        "unread": unread(r), "files": files, "plan": plan, "papers": papers, "people": r.desk.people,
        "circulars": r.circulars, "check_status": r.checks, "history": r.history,
    })
}

/// The export of section 5 of the brief.
pub fn decisions(r: &Record) -> Value {
    let plan = week::plan(r);
    let ids = |list: &Value, key: &str| list.as_array().into_iter().flatten().map(|x| x[key].clone()).collect::<Vec<_>>();
    let files: Vec<Value> = r
        .desk
        .files
        .iter()
        .map(|f| {
            let found = result(r, &f.file_id).ok();
            let next = next_check(r, &plan, &f.file_id);
            let mut file = figures(found, next.as_deref());
            let claims = found.and_then(|x| x["claims"].as_array()).into_iter().flatten();
            file["file_id"] = json!(f.file_id);
            file["next_check"] = json!(next);
            file["open_claims"] = claims.filter(|c| c["status"] == json!(Status::Open)).map(|c| c["text"].clone()).collect();
            file["documents_used"] = found.map_or(json!([]), |x| x["documents_used"].clone());
            file
        })
        .collect();
    let unread: Vec<&str> = r.papers().map(|p| p.doc_id.as_str()).filter(|d| !r.landed.read.contains(*d)).collect();
    json!({
        "desk_id": r.desk.desk_id, "day": r.day, "week_plan": ids(&plan["checks"], "check_id"), "calls_plan": ids(&plan["calls"], "person_id"),
        "unread_documents": unread, "files": files,
    })
}

/// Percent-encodes one part of an address.
fn encode(part: &str) -> String {
    part.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

impl App {
    /// Saves after background work, where there is nobody to tell about a failure.
    pub fn keep(&self, r: &Record) {
        if let Err(e) = store::save(&self.dir, r) {
            eprintln!("desk {} could not be saved: {e}", r.id);
        }
    }
}
