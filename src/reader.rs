//! Turns papers into quoted facts. `read_whole` reads a desk's first papers in one request, so names
//! and events match across them; `read_later` reads one paper that comes afterwards.

use crate::ai::{Ai, Photo};
use crate::model::{Desk, Fact, FactKind, Paper};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

const FACTS: &str = include_str!("../prompts/facts.md");

pub type Photos = HashMap<String, Vec<u8>>;

pub fn load_folder(folder: &Path) -> Result<(Desk, Photos), String> {
    let text = std::fs::read_to_string(folder.join("desk.json")).map_err(|e| format!("desk.json: {e}"))?;
    let desk: Desk = serde_json::from_str(&text).map_err(|e| format!("desk.json: {e}"))?;
    let mut photos = Photos::new();
    for path in desk.documents.iter().filter_map(|d| d.photo.as_ref()) {
        photos.insert(path.clone(), std::fs::read(folder.join(path)).map_err(|e| format!("{path}: {e}"))?);
    }
    Ok((desk, photos))
}

/// The files and the people list, which every request starts with.
pub fn desk_header(desk: &Desk) -> String {
    let files: Vec<Value> = desk
        .files
        .iter()
        .map(|f| json!({"file_id": f.file_id, "borrower": f.borrower, "mouza": f.mouza, "plot": f.plot, "area_decimals": f.area_decimals, "starting_record": f.starting_record}))
        .collect();
    let people: Vec<Value> = desk.people.iter().map(|p| json!({"name": p.name, "file_id": p.file_id, "known_as": p.known_as})).collect();
    format!("LOAN FILES\n{}\n\nPEOPLE WHO CAN BE CALLED\n{}", json!(files), json!(people))
}

pub fn paper_text(p: &Paper) -> String {
    format!(
        "PAPER {}\nput in file: {}\nreceived: {}\ngiven by: {}\nkind: {}\nphoto: {}\ntyped text: {}",
        p.doc_id,
        p.file_id,
        p.received_on,
        p.given_by,
        p.kind,
        if p.photo.is_some() { "attached; it overrides the typed text" } else { "none" },
        p.typed_text
    )
}

pub fn photo_of(p: &Paper, photos: &Photos) -> Vec<Photo> {
    let Some((path, bytes)) = p.photo.as_ref().and_then(|path| Some((path, photos.get(path)?))) else {
        return vec![];
    };
    let mime = match path.rsplit('.').next().map(str::to_lowercase).as_deref() {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        _ => "image/jpeg",
    };
    vec![Photo { mime, bytes: bytes.clone() }]
}

// ---------------------------------------------------------------- the whole desk at once

/// The facts, and the words on each photo by doc_id.
pub struct Reading {
    pub facts: Vec<Fact>,
    pub transcripts: BTreeMap<String, String>,
}

pub async fn read_whole(ai: &Ai, desk: &Desk, photos: &Photos) -> Result<Reading, String> {
    let papers: Vec<String> = desk.documents.iter().map(paper_text).collect();
    let images: Vec<Photo> = desk.documents.iter().flat_map(|p| photo_of(p, photos)).collect();
    let mut user = format!(
        "{}\n\nRead all these papers. Photos are attached in the order of the papers that have one.\n\n{}",
        desk_header(desk),
        papers.join("\n\n")
    );
    let with_photo: Vec<&str> = desk.documents.iter().filter(|p| !photo_of(p, photos).is_empty()).map(|p| p.doc_id.as_str()).collect();
    if !with_photo.is_empty() {
        user += &format!(
            "\n\nBefore \"facts\", also return \"transcripts\": {{doc_id: every word on that photo, line by line}} for {}. Quote those papers from their transcripts, and every other paper from its typed text.",
            with_photo.join(", ")
        );
    }
    let accept = |v: &Value| {
        let mut transcripts: BTreeMap<String, String> = match &v["transcripts"] {
            Value::Null => BTreeMap::new(),
            given => serde_json::from_value(given.clone()).map_err(|e| format!("\"transcripts\": {e}"))?,
        };
        transcripts.retain(|doc, words| with_photo.contains(&doc.as_str()) && !words.trim().is_empty());
        if let Some(doc) = with_photo.iter().find(|doc| !transcripts.contains_key(**doc)) {
            return Err(format!("the transcript of {doc} is missing"));
        }
        let facts = parse_facts(v, desk, &desk.documents, |p| transcripts.get(&p.doc_id).unwrap_or(&p.typed_text))?;
        match desk
            .files
            .iter()
            .find(|file| !facts.iter().any(|f| f.kind == FactKind::StartShare && f.file_id == file.file_id))
        {
            Some(file) => Err(format!("there is no start_share fact for file {}", file.file_id)),
            None => Ok(Reading { facts, transcripts }),
        }
    };
    ai.ask(FACTS, &user, &images, accept).await
}

// ---------------------------------------------------------------- a paper that comes later

/// Reads one later paper with every other paper beside it, so that it can tell who and what is meant.
/// `first` is the reading of the desk's first papers. Other later papers are shown but not their
/// readings, so the order they came in makes no difference.
pub async fn read_later(ai: &Ai, desk: &Desk, paper: &Paper, others: &[&Paper], photos: &Photos, first: &Reading) -> Result<Reading, String> {
    let others: Vec<String> = others
        .iter()
        .map(|p| match first.transcripts.get(&p.doc_id) {
            Some(words) => format!("{}\nwords on the photo: {words}", paper_text(p)),
            None => paper_text(p),
        })
        .collect();
    let known: Vec<Value> = first
        .facts
        .iter()
        .map(|f| json!({"doc_id": f.doc_id, "file_id": f.file_id, "kind": f.kind, "speaker": f.speaker, "a": f.a, "b": f.b, "date": f.date, "deed_no": f.deed_no, "loan_no": f.loan_no}))
        .collect();
    let mut user = format!(
        "{}\n\nPAPERS ALREADY READ, only to show who and what is meant\n\n{}\n\nFACTS ALREADY TAKEN FROM THEM\n{}\n\nNEW PAPER\nRead only this one. Give facts from this paper alone, and spell each person as in the facts above.\n\n{}",
        desk_header(desk),
        others.join("\n\n"),
        json!(known),
        paper_text(paper)
    );
    let images = photo_of(paper, photos);
    if !images.is_empty() {
        user += "\n\nIts photo is attached. Before \"facts\", also return \"transcript\": every word on the photo, line by line. Quote from the transcript.";
    }
    let accept = |v: &Value| {
        let transcript = v["transcript"].as_str().filter(|t| !images.is_empty() && !t.trim().is_empty());
        if !images.is_empty() && transcript.is_none() {
            return Err("\"transcript\" is missing".into());
        }
        let source = transcript.unwrap_or(&paper.typed_text);
        let mut facts = parse_facts(v, desk, std::slice::from_ref(paper), |_| source)?;
        facts.retain(|f| f.doc_id == paper.doc_id);
        Ok(Reading {
            facts,
            transcripts: transcript.map(|t| (paper.doc_id.clone(), t.to_string())).into_iter().collect(),
        })
    };
    ai.ask(FACTS, &user, &images, accept).await
}

// ---------------------------------------------------------------- checking what came back

/// Accepts the facts only if each one is complete and its quote really is in the paper.
/// `source` gives a paper's words: its transcript if it has a photo, or else its typed text.
fn parse_facts<'a>(v: &Value, desk: &Desk, papers: &'a [Paper], source: impl Fn(&'a Paper) -> &'a str) -> Result<Vec<Fact>, String> {
    let list = v["facts"].as_array().ok_or("\"facts\" is missing")?;
    let mut facts: Vec<Fact> = vec![];
    let mut not_found = vec![];
    for (i, item) in list.iter().enumerate() {
        let mut item = item.clone();
        if let [only] = papers
            && !item["doc_id"].as_str().is_some_and(|d| d.ends_with("-START"))
        {
            item["doc_id"] = json!(only.doc_id);
        }
        let mut f: Fact = serde_json::from_value(item).map_err(|e| format!("fact {}: {e}", i + 1))?;
        if !desk.files.iter().any(|x| x.file_id == f.file_id) {
            continue;
        }
        if let Some(paper) = papers.iter().find(|p| p.doc_id == f.doc_id) {
            if !contains_quote(source(paper), &f.quote) {
                not_found.push(format!("the quote \"{}\" is not in {}", f.quote, f.doc_id));
            }
            // Only what an office sent itself can count as an office's record (rules 10 and 12).
            // It always settles the deed it registered or the search it made, but not a story told inside the deed.
            let from_office = paper.given_by.to_lowercase().contains("sent straight to the branch");
            let own_record = matches!(f.kind, FactKind::Transfer | FactKind::Mortgage | FactKind::Search | FactKind::PlotAlias) && !f.denies;
            f.speaker_is_office = from_office && (f.speaker_is_office || own_record);
        } else if f.kind != FactKind::StartShare {
            continue;
        } else {
            f.doc_id = format!("{}-START", f.file_id);
            let record = desk.files.iter().find(|x| x.file_id == f.file_id).map_or("", |x| &x.starting_record);
            if !contains_quote(record, &f.quote) {
                not_found.push(format!("the quote \"{}\" is not in the starting record of {}", f.quote, f.file_id));
            }
        }
        f.id = format!("{}.{}", f.doc_id, facts.iter().filter(|x| x.doc_id == f.doc_id).count() + 1);
        for name in [&mut f.a, &mut f.b] {
            if name.as_ref().is_some_and(|n| n.trim().is_empty()) {
                *name = None;
            }
        }
        facts.push(f);
    }
    if not_found.is_empty() { Ok(facts) } else { Err(not_found.join("; ")) }
}

/// Compares letters and digits only, and lets a quote skip words with "..." or a new line.
/// Bangla letters such as য় can be typed as one character or two, so both are brought to one form.
pub fn contains_quote(text: &str, quote: &str) -> bool {
    let plain = |s: &str| {
        s.replace('\u{9df}', "\u{9af}")
            .replace('\u{9dc}', "\u{9a1}")
            .replace('\u{9dd}', "\u{9a2}")
            .replace('\u{9cb}', "\u{9c7}\u{9be}")
            .replace('\u{9cc}', "\u{9c7}\u{9d7}")
            .replace('\u{9bc}', "")
            .chars()
            .filter(|c| !c.is_whitespace() && !c.is_ascii_punctuation() && !"।‘’“”–—\u{200c}\u{200d}".contains(*c))
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    if plain(quote).is_empty() {
        return false;
    }
    let mut rest = plain(text);
    for part in quote.replace(['…', '\n'], "...").split("...").map(plain).filter(|p| !p.is_empty()) {
        match rest.find(&part) {
            Some(at) => rest = rest[at + part.len()..].to_string(),
            None => return false,
        }
    }
    true
}

/// The facts that bear on one file. Family ties and debts count wherever they were written down.
pub fn facts_for(file_id: &str, facts: &[Fact]) -> Vec<Fact> {
    facts
        .iter()
        .filter(|f| f.file_id == file_id || matches!(f.kind, FactKind::Kin | FactKind::MoneyInterest | FactKind::Retraction))
        .cloned()
        .collect()
}
