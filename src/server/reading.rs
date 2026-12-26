//! Everything between the papers and the figures. Nothing else in the server reads a paper or
//! calculates a file, so the way of reading can be changed here alone.

use crate::ai::Ai;
use crate::circular::{AcceptedCircular, policy_for_file};
use crate::engine::{FileResult, calculate, calculate_wider};
use crate::model::{Desk, Fact, LoanFile, Paper, Policy};
use crate::reader::{self, Photos, facts_for};
use crate::second::{self, Figures};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// The key in `unread` for the starting records typed in the desk itself.
pub const START: &str = "START";

/// Nasrin's change to one fact: any of its fields, or `"removed": true`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Correction {
    pub fact_id: String,
    /// The fact as it was first read. Its number may change when papers are read again; its words may not.
    pub was: Fact,
    pub patch: Map<String, Value>,
}

impl Correction {
    fn is_about(&self, f: &Fact) -> bool {
        let w = &self.was;
        (&f.doc_id, f.kind, &f.quote, &f.a, &f.b) == (&w.doc_id, w.kind, &w.quote, &w.a, &w.b)
    }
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

/// Runs a read in which the request that covers `doc_id` goes to a dead address.
pub async fn breaking<F: Future>(doc_id: Option<String>, read: F) -> F::Output {
    match doc_id {
        Some(doc) => DEAD.scope(doc, read).await,
        None => read.await,
    }
}

/// Reads the desk's first papers together, then each later paper beside them, and calculates every
/// file. The same papers give the same requests, and so the same answer, in any order.
pub async fn read_desk(
    ai: &Ai,
    desk: &Desk,
    later: &[Paper],
    photos: &Photos,
    corrections: &[Correction],
    circulars: &[AcceptedCircular],
    progress: &(dyn Fn(&str) + Sync),
) -> Outcome {
    let mut out = Outcome {
        files: BTreeMap::new(),
        facts: vec![],
        transcripts: BTreeMap::new(),
        unread: BTreeMap::new(),
    };
    let mut desk = desk.clone();
    let mut later = later.to_vec();
    for papers in [&mut desk.documents, &mut later] {
        papers.sort_by(|a, b| a.doc_id.cmp(&b.doc_id));
        papers.retain(|p| {
            let missing = p.photo.as_ref().is_some_and(|path| !photos.contains_key(path));
            if missing {
                out.unread.insert(p.doc_id.clone(), "The photo of this paper could not be opened".into());
            }
            !missing
        });
    }
    let desk = &desk;
    let dead = DEAD.try_with(Clone::clone).ok();
    let ai_for = |covers: &[Paper]| {
        if covers.iter().any(|p| dead.as_ref() == Some(&p.doc_id)) {
            ai.broken()
        } else {
            ai.clone()
        }
    };

    // The whole desk again, straight to the figures, as a check on the facts.
    let mut everything = desk.clone();
    everything.documents.extend(later.iter().cloned());
    everything.documents.sort_by(|a, b| a.doc_id.cmp(&b.doc_id));
    let mut backing = Err(String::new());

    let reader_ai = ai_for(&desk.documents);
    let (first, direct) = tokio::join!(reader::read_whole(&reader_ai, desk, photos), second::direct(ai, desk, photos));
    match first {
        Err(e) => {
            // One request covers them all, and later papers cannot be understood without them.
            let all = desk.documents.iter().chain(&later).map(|p| p.doc_id.clone());
            out.unread.extend(all.map(|doc| (doc, e.clone())));
            if desk.documents.is_empty() {
                out.unread.insert(START.into(), e);
            }
        }
        Ok(mut first) => {
            if let Ok(figures) = &direct
                && first.unreadable.is_empty()
            {
                second::settle(ai, desk, photos, &mut first, figures).await;
            }
            desk.documents.iter().for_each(|p| progress(&p.doc_id));
            let all_papers = async { if later.is_empty() { direct } else { second::direct(ai, &everything, photos).await } };
            let one_by_one = futures::future::join_all(later.iter().map(|paper| {
                let ai = ai_for(std::slice::from_ref(paper));
                let others: Vec<&Paper> = desk.documents.iter().chain(&later).filter(|p| p.doc_id != paper.doc_id).collect();
                let first = &first;
                async move {
                    let read = reader::read_later(&ai, desk, paper, &others, photos, first).await;
                    progress(&paper.doc_id);
                    read
                }
            }));
            let (readings, checked) = tokio::join!(one_by_one, all_papers);
            backing = checked;
            out.facts = first.facts;
            out.transcripts = first.transcripts;
            let mut unreadable = first.unreadable;
            for (paper, read) in later.iter().zip(readings) {
                match read {
                    Ok(reading) => {
                        out.facts.extend(reading.facts);
                        out.transcripts.extend(reading.transcripts);
                        unreadable.extend(reading.unreadable);
                    }
                    Err(e) => {
                        out.unread.insert(paper.doc_id.clone(), e);
                    }
                }
            }
            out.unread.extend(
                unreadable
                    .into_iter()
                    .map(|(doc, what)| (doc, format!("The photo cannot be read clearly: {what}. Add a clearer photo of this paper"))),
            );
        }
    }

    let as_read = out.facts.clone();
    for c in corrections {
        let removed = c.patch.get("removed") == Some(&Value::Bool(true));
        let mut found = false;
        out.facts.retain_mut(|f| {
            if !c.is_about(f) {
                return true;
            }
            found = true;
            *f = correct(f, &c.patch).unwrap_or(f.clone());
            !removed
        });
        // What she wrote stands even if the paper is read differently the next time.
        if !found
            && !removed
            && !out.unread.contains_key(&c.was.doc_id)
            && let Ok(f) = correct(&c.was, &c.patch)
        {
            out.facts.push(f);
        }
    }
    out.files = desk
        .files
        .iter()
        .map(|file| {
            let result = if out.unread.is_empty() {
                let policy = policy_for_file(file, circulars);
                let facts = facts_for(&file.file_id, &out.facts);
                // Once Nasrin has corrected a file, her reading stands.
                if corrections.iter().any(|c| c.was.file_id == file.file_id) {
                    calculate(file, &facts, &policy)
                } else {
                    let direct = backing.as_ref().ok().and_then(|b| b.get(&file.file_id));
                    beside(file, &facts, &facts_for(&file.file_id, &as_read), &policy, direct)
                }
            } else {
                Err("Not every paper has been read, and an unread one could change this file.".into())
            };
            (file.file_id.clone(), result)
        })
        .collect();
    out
}

/// The figures, widened to cover the direct reading where the two differ. That reading knows only the
/// bank's usual rules, so the difference is measured under those.
fn beside(file: &LoanFile, facts: &[Fact], as_read: &[Fact], policy: &Policy, direct: Option<&Figures>) -> Result<FileResult, String> {
    let Some(direct) = direct else {
        let mut result = calculate(file, facts, policy)?;
        result.doubt = Some("The second reading of these papers did not answer, so these figures were not checked against it.".into());
        return Ok(result);
    };
    let usual = calculate(file, as_read, &Policy::default())?;
    if direct.agrees(usual.low_decimals, usual.high_decimals) {
        return calculate(file, facts, policy);
    }
    let lower = (usual.low_decimals - direct.low_decimals).max(0.0);
    let higher = (direct.high_decimals - usual.high_decimals).max(0.0);
    let mut result = calculate_wider(file, facts, policy, lower, higher)?;
    result.doubt = Some(format!(
        "Two readings of these papers differ. The steps below give {} to {} decimals; the other reading gives {} to {}. The figures cover both, and the safe amount uses the lower one.",
        usual.low_decimals, usual.high_decimals, direct.low_decimals, direct.high_decimals
    ));
    Ok(result)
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
