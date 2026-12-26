//! The second reading. One request goes straight from the papers to the figures, without facts or a
//! calculator. Where its figures differ, the facts are read again with both answers in view; if the
//! two still differ, the file is shown with the wider range and the lower loan.

use crate::ai::{Ai, Photo};
use crate::engine::calculate;
use crate::model::{Desk, Fact, FactKind, Policy};
use crate::reader::{Photos, Reading, facts_for, paper_text, parse_facts, photo_of};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const DIRECT: &str = include_str!("../prompts/single.md");
const RULES: &str = include_str!("../prompts/rules.md");
const FACTS: &str = include_str!("../prompts/facts.md");
const RECHECK: &str = include_str!("../prompts/recheck.md");

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Figures {
    pub low_decimals: f64,
    pub high_decimals: f64,
    pub low_limit: i64,
    pub high_limit: i64,
    pub safe_amount: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub open_claims: Vec<String>,
}

impl Figures {
    pub fn agrees(&self, low: f64, high: f64) -> bool {
        (self.low_decimals - low).abs() < 0.02 && (self.high_decimals - high).abs() < 0.02
    }
}

/// The whole desk and the rules in one prompt. The accuracy test uses the same request on its own as
/// the simplest alternative to the app.
pub async fn direct(ai: &Ai, desk: &Desk, photos: &Photos) -> Result<BTreeMap<String, Figures>, String> {
    let papers: Vec<String> = desk.documents.iter().map(paper_text).collect();
    let images: Vec<Photo> = desk.documents.iter().flat_map(|p| photo_of(p, photos)).collect();
    let user = format!(
        "{}\n\nPAPERS (photos are attached in the order of the papers that have one)\n\n{}",
        json!({"files": desk.files, "people": desk.people}),
        papers.join("\n\n")
    );
    let accept = |v: &Value| -> Result<BTreeMap<String, Figures>, String> {
        let files = v["files"].as_array().ok_or("\"files\" is missing")?;
        files
            .iter()
            .map(|f| {
                Ok((
                    f["file_id"].as_str().unwrap_or("").to_string(),
                    serde_json::from_value(f.clone()).map_err(|e| e.to_string())?,
                ))
            })
            .collect()
    };
    ai.ask(&format!("{DIRECT}{RULES}"), &user, &images, accept).await
}

/// Reads the facts of the files again where the two readings differ, and keeps the new facts only if
/// the calculator then reaches the same figures as the direct reading.
pub async fn settle(ai: &Ai, desk: &Desk, photos: &Photos, reading: &mut Reading, direct: &BTreeMap<String, Figures>) {
    let agrees = |file_id: &str, facts: &[Fact]| {
        let file = desk.files.iter().find(|f| f.file_id == file_id)?;
        let result = calculate(file, &facts_for(file_id, facts), &Policy::default()).ok()?;
        Some(direct.get(file_id)?.agrees(result.low_decimals, result.high_decimals))
    };
    let differ: Vec<&str> = desk
        .files
        .iter()
        .map(|f| f.file_id.as_str())
        .filter(|id| direct.contains_key(*id) && agrees(id, &reading.facts) != Some(true))
        .collect();
    if differ.is_empty() {
        return;
    }
    let both: Vec<Value> = desk
        .files
        .iter()
        .filter(|f| differ.contains(&f.file_id.as_str()))
        .map(|f| {
            let program = match calculate(f, &facts_for(&f.file_id, &reading.facts), &Policy::default()) {
                Ok(r) => json!({"low_decimals": r.low_decimals, "high_decimals": r.high_decimals,
                    "low_steps": r.low_path.iter().map(|s| &s.text).collect::<Vec<_>>(),
                    "high_steps": r.high_path.iter().map(|s| &s.text).collect::<Vec<_>>()}),
                Err(e) => json!({"no_figures": e}),
            };
            let d = &direct[&f.file_id];
            json!({"file_id": f.file_id, "program": program,
                "colleague": {"low_decimals": d.low_decimals, "high_decimals": d.high_decimals, "open_claims": d.open_claims}})
        })
        .collect();
    let first: Vec<Value> = reading
        .facts
        .iter()
        .filter(|f| differ.contains(&f.file_id.as_str()))
        .map(|f| {
            let mut fact = json!(f);
            if let Some(fields) = fact.as_object_mut() {
                fields.retain(|k, v| k != "id" && !v.is_null() && *v != json!([]));
            }
            fact
        })
        .collect();
    let papers: Vec<String> = desk
        .documents
        .iter()
        .map(|p| match reading.transcripts.get(&p.doc_id) {
            Some(words) => format!("{}\nwords on the photo: {words}", paper_text(p)),
            None => paper_text(p),
        })
        .collect();
    let user = format!(
        "{}\n\nTHE BANK'S RULES\n{RULES}\n\nFILES TO LOOK AT AGAIN\n{}\n\nTHE FIRST LIST OF FACTS\n{}\n\nPhotos are attached in the order of the papers that have one. Quote those papers from the words on the photo as given, and every other paper from its typed text.\n\n{}",
        crate::reader::desk_header(desk),
        json!(both),
        json!(first),
        papers.join("\n\n")
    );
    let images: Vec<Photo> = desk.documents.iter().flat_map(|p| photo_of(p, photos)).collect();
    let accept = |v: &Value| {
        let mut facts = parse_facts(v, desk, &desk.documents, |p| reading.transcripts.get(&p.doc_id).unwrap_or(&p.typed_text))?;
        facts.retain(|f| differ.contains(&f.file_id.as_str()));
        match differ.iter().find(|id| !facts.iter().any(|f| f.kind == FactKind::StartShare && f.file_id == **id)) {
            Some(id) => Err(format!("there is no start_share fact for file {id}")),
            None => Ok(facts),
        }
    };
    let Ok(again) = ai.ask(&format!("{FACTS}{RECHECK}"), &user, &images, accept).await else {
        return;
    };
    for id in &differ {
        let mut facts: Vec<Fact> = reading.facts.iter().filter(|f| f.file_id != *id).cloned().collect();
        facts.extend(again.iter().filter(|f| f.file_id == *id).cloned());
        if agrees(id, &facts) == Some(true) {
            reading.facts = facts;
        }
    }
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for f in &mut reading.facts {
        let n = seen.entry(f.doc_id.clone()).or_default();
        *n += 1;
        f.id = format!("{}.{n}", f.doc_id);
    }
}
