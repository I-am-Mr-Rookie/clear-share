//! Everything between the papers and the figures. Nothing else in the server reads a paper or
//! calculates a file, so the way of reading can be changed here alone.

use crate::ai::Ai;
use crate::engine::{FileResult, calculate};
use crate::model::{Desk, Fact, Policy};
use crate::reader::{self, Photos, facts_for};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// The key in `unread` for the starting records typed in the desk itself.
pub const START: &str = "START";

/// Nasrin's change to one fact: any of its fields, or `"removed": true`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Correction {
    pub fact_id: String,
    pub patch: Map<String, Value>,
}

pub struct Outcome {
    /// By file_id. `Err` says why the file has no figures.
    pub files: BTreeMap<String, Result<FileResult, String>>,
    pub facts: Vec<Fact>,
    /// The words on the photo, by doc_id.
    pub transcripts: BTreeMap<String, String>,
    /// Why each paper was not read, by doc_id.
    pub unread: BTreeMap<String, String>,
}

tokio::task_local! {
    static DEAD: String;
}

/// Runs a read in which the one request for `doc_id` goes to a dead address.
pub async fn breaking<F: Future>(doc_id: Option<String>, read: F) -> F::Output {
    match doc_id {
        Some(doc) => DEAD.scope(doc, read).await,
        None => read.await,
    }
}

/// Reads the desk and calculates every file. The same papers give the same answer in any order.
pub async fn read_desk(ai: &Ai, desk: &Desk, photos: &Photos, corrections: &[Correction], policy: &Policy, progress: &(dyn Fn(&str) + Sync)) -> Outcome {
    let mut desk = desk.clone();
    desk.documents.sort_by(|a, b| a.doc_id.cmp(&b.doc_id));
    let desk = &desk;
    let dead = DEAD.try_with(Clone::clone).ok();
    let ai_for = |doc: &str| if dead.as_deref() == Some(doc) { ai.broken() } else { ai.clone() };

    let papers = futures::future::join_all(desk.documents.iter().map(|paper| {
        let ai = ai_for(&paper.doc_id);
        async move {
            let read = if paper.photo.as_ref().is_some_and(|p| !photos.contains_key(p)) {
                Err("The photo of this paper could not be opened".into())
            } else {
                reader::read_paper(&ai, desk, paper, photos).await
            };
            progress(&paper.doc_id);
            (paper.doc_id.clone(), read)
        }
    }));
    let start_ai = ai_for(START);
    let (starts, papers) = futures::join!(reader::read_starts(&start_ai, desk), papers);

    let mut out = Outcome {
        files: BTreeMap::new(),
        facts: vec![],
        transcripts: BTreeMap::new(),
        unread: BTreeMap::new(),
    };
    match starts {
        Ok(facts) => out.facts = facts,
        Err(e) => {
            out.unread.insert(START.into(), e);
        }
    }
    for (doc_id, read) in papers {
        match read {
            Ok(reading) => {
                out.facts.extend(reading.facts);
                out.transcripts.extend(reading.transcript.map(|t| (doc_id, t)));
            }
            Err(e) => {
                out.unread.insert(doc_id, e);
            }
        }
    }
    // Names are matched over the whole set, so it waits until every paper is in. The request covers
    // every paper, so when it fails they are all unread.
    if out.unread.is_empty()
        && !out.facts.is_empty()
        && let Err(e) = reader::link(ai, desk, &mut out.facts).await
    {
        let reason = format!("Names could not be matched across the papers: {e}");
        let every = desk.documents.iter().map(|p| p.doc_id.clone()).chain([START.to_string()]);
        out.unread = every.map(|doc| (doc, reason.clone())).collect();
    }
    let facts = std::mem::take(&mut out.facts);
    out.facts = facts
        .into_iter()
        .filter_map(|f| match corrections.iter().find(|c| c.fact_id == f.id) {
            None => Some(f),
            Some(c) if c.patch.get("removed") == Some(&Value::Bool(true)) => None,
            Some(c) => Some(correct(&f, &c.patch).unwrap_or(f)),
        })
        .collect();
    out.files = desk
        .files
        .iter()
        .map(|file| {
            let result = if out.unread.is_empty() {
                calculate(file, &facts_for(&file.file_id, &out.facts), policy)
            } else {
                Err("Not every paper has been read, and an unread one could change this file.".into())
            };
            (file.file_id.clone(), result)
        })
        .collect();
    out
}

/// The fact as Nasrin says it should read.
pub fn correct(fact: &Fact, patch: &Map<String, Value>) -> Result<Fact, String> {
    let mut value = serde_json::to_value(fact).map_err(|e| e.to_string())?;
    for (key, to) in patch.iter().filter(|(k, _)| *k != "removed") {
        if value.get(key).is_none() || ["id", "doc_id", "corrected_by"].contains(&key.as_str()) {
            return Err(format!("\"{key}\" is not something that can be changed on a fact."));
        }
        value[key.as_str()] = to.clone();
    }
    value["corrected_by"] = json!("Nasrin");
    serde_json::from_value(value).map_err(|e| format!("That value does not fit: {e}."))
}
