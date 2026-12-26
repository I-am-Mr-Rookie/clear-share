//! Turns papers into quoted facts. Two ways are kept side by side for the benchmark:
//! `read_each` reads every paper alone and then matches names; `read_whole` reads the desk at once.

use crate::ai::{Ai, Photo};
use crate::model::{Desk, Fact, FactKind, Paper};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

const FACTS: &str = include_str!("../prompts/facts.md");
const LINK: &str = include_str!("../prompts/link.md");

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

/// What the reader may know before reading: the files and the people list, never other papers.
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

// ---------------------------------------------------------------- one paper at a time

/// The facts in one paper, and its words when they come from a photo.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Reading {
    pub facts: Vec<Fact>,
    pub transcript: Option<String>,
}

pub async fn read_paper(ai: &Ai, desk: &Desk, paper: &Paper, photos: &Photos) -> Result<Reading, String> {
    let mut user = format!("{}\n\nRead only this paper.\n\n{}", desk_header(desk), paper_text(paper));
    let images = photo_of(paper, photos);
    if !images.is_empty() {
        user += "\n\nAlso return \"transcript\": every word on the photo, line by line. Quote from the transcript.";
    }
    let accept = |v: &Value| {
        let transcript = v["transcript"].as_str().map(String::from);
        if !images.is_empty() && transcript.is_none() {
            return Err("\"transcript\" is missing".into());
        }
        let source = transcript.as_deref().unwrap_or(&paper.typed_text);
        let facts = parse_facts(v, desk, std::slice::from_ref(paper), |_| source)?;
        Ok(Reading { facts, transcript })
    };
    ai.ask(FACTS, &user, &images, accept).await
}

/// The starting records are typed in the desk itself, so they are read as one more paper.
pub async fn read_starts(ai: &Ai, desk: &Desk) -> Result<Vec<Fact>, String> {
    let user = format!(
        "{}\n\nThere is no paper here. Quote from the starting records. Give only the start_share facts from the starting records above. Skip a file whose starting record points to a paper.",
        desk_header(desk)
    );
    ai.ask(FACTS, &user, &[], |v| parse_facts(v, desk, &[], |_| "")).await
}

/// Gives each person one name across papers and finds which papers a retraction takes back.
pub async fn link(ai: &Ai, desk: &Desk, facts: &mut [Fact]) -> Result<(), String> {
    facts.sort_by(|x, y| x.id.cmp(&y.id));
    let list: Vec<Value> = facts
        .iter()
        .map(|f| json!({"id": f.id, "doc_id": f.doc_id, "file_id": f.file_id, "kind": f.kind, "speaker": f.speaker, "a": f.a, "b": f.b, "quote": f.quote}))
        .collect();
    let user = format!("{}\n\nFACTS\n{}", desk_header(desk), json!(list));
    type Links = (BTreeMap<String, String>, BTreeMap<String, Vec<String>>);
    let accept = |v: &Value| -> Result<Links, String> {
        let names = serde_json::from_value(v["names"].clone()).map_err(|e| format!("\"names\": {e}"))?;
        let back = if v["retractions"].is_null() {
            BTreeMap::new()
        } else {
            serde_json::from_value(v["retractions"].clone()).map_err(|e| format!("\"retractions\": {e}"))?
        };
        Ok((names, back))
    };
    let (names, back) = ai.ask(LINK, &user, &[], accept).await?;
    let rename = |s: &mut String| {
        if let Some(to) = names.get(s.as_str()) {
            *s = to.clone();
        }
    };
    for f in facts {
        rename(&mut f.speaker);
        f.a.as_mut().map(rename);
        f.b.as_mut().map(rename);
        if let Some(docs) = back.get(&f.id) {
            f.refers_to = docs.clone();
        }
    }
    Ok(())
}

pub async fn read_each(ai: &Ai, desk: &Desk, photos: &Photos) -> Result<Vec<Fact>, String> {
    let papers = futures::future::join_all(desk.documents.iter().map(|p| read_paper(ai, desk, p, photos)));
    let (starts, papers) = futures::join!(read_starts(ai, desk), papers);
    let mut facts = starts?;
    for (paper, reading) in desk.documents.iter().zip(papers) {
        facts.extend(reading.map_err(|e| format!("{}: {e}", paper.doc_id))?.facts);
    }
    link(ai, desk, &mut facts).await?;
    Ok(facts)
}

// ---------------------------------------------------------------- the whole desk at once

/// Gives the facts, and the words on each photo by doc_id.
pub async fn read_whole(ai: &Ai, desk: &Desk, photos: &Photos) -> Result<(Vec<Fact>, BTreeMap<String, String>), String> {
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
            None => Ok((facts, transcripts)),
        }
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
        if let [only] = papers {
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
