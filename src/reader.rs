//! Turns papers into quoted facts. `read_whole` reads a desk's first papers in one request, so names
//! and events match across them; `read_later` reads one paper that comes afterwards.

use crate::ai::{Ai, Photo};
use crate::dates::gregorian_span;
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

/// The facts, the words on each photo by doc_id, and what could not be read on a photo by doc_id.
pub struct Reading {
    pub facts: Vec<Fact>,
    pub transcripts: BTreeMap<String, String>,
    pub unreadable: BTreeMap<String, String>,
}

/// A photo with nothing legible on it counts as unreadable even if the AI does not say so.
fn unreadable(v: &Value, transcripts: &BTreeMap<String, String>) -> Result<BTreeMap<String, String>, String> {
    let mut lost: BTreeMap<String, String> = match &v["unreadable"] {
        Value::Null => BTreeMap::new(),
        given => serde_json::from_value(given.clone()).map_err(|e| format!("\"unreadable\": {e}"))?,
    };
    lost.retain(|doc, _| transcripts.contains_key(doc));
    for (doc, words) in transcripts {
        let bare = words.trim().trim_matches(|c| "[]().".contains(c)).to_lowercase();
        if bare.split_whitespace().count() <= 4 && ["unreadable", "illegible", "blank", "no text"].iter().any(|w| bare.contains(w)) {
            lost.entry(doc.clone()).or_insert_with(|| "the whole photo".into());
        }
    }
    Ok(lost)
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
        // With one photo it may answer in the form for one paper.
        if let ([only], Some(words)) = (with_photo.as_slice(), v["transcript"].as_str()) {
            transcripts.entry(only.to_string()).or_insert_with(|| words.to_string());
        }
        transcripts.retain(|doc, words| with_photo.contains(&doc.as_str()) && !words.trim().is_empty());
        if let Some(doc) = with_photo.iter().find(|doc| !transcripts.contains_key(**doc)) {
            return Err(format!("the transcript of {doc} is missing"));
        }
        let unreadable = unreadable(v, &transcripts)?;
        let mut v = v.clone();
        if let Some(facts) = v["facts"].as_array_mut() {
            facts.retain(|f| !unreadable.contains_key(f["doc_id"].as_str().unwrap_or("")));
        }
        let facts = parse_facts(&v, desk, &desk.documents, |p| transcripts.get(&p.doc_id).unwrap_or(&p.typed_text))?;
        match desk
            .files
            .iter()
            .find(|file| !facts.iter().any(|f| f.kind == FactKind::StartShare && f.file_id == file.file_id))
        {
            Some(file) if unreadable.is_empty() => Err(format!("there is no start_share fact for file {}", file.file_id)),
            _ => Ok(Reading { facts, transcripts, unreadable }),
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
        let transcripts: BTreeMap<String, String> = transcript.map(|t| (paper.doc_id.clone(), t.to_string())).into_iter().collect();
        let unreadable = unreadable(v, &transcripts)?;
        if !unreadable.is_empty() {
            return Ok(Reading {
                facts: vec![],
                transcripts,
                unreadable,
            });
        }
        let source = transcript.unwrap_or(&paper.typed_text);
        let mut facts = parse_facts(v, desk, std::slice::from_ref(paper), |_| source)?;
        facts.retain(|f| f.doc_id == paper.doc_id);
        Ok(Reading { facts, transcripts, unreadable })
    };
    ai.ask(FACTS, &user, &images, accept).await
}

// ---------------------------------------------------------------- checking what came back

/// Accepts the facts only if each one is complete and its quote really is in the paper.
/// `source` gives a paper's words: its transcript if it has a photo, or else its typed text.
pub fn parse_facts<'a>(v: &Value, desk: &Desk, papers: &'a [Paper], source: impl Fn(&'a Paper) -> &'a str) -> Result<Vec<Fact>, String> {
    let list = v["facts"].as_array().ok_or("\"facts\" is missing")?;
    let mut facts: Vec<Fact> = vec![];
    let mut not_found = vec![];
    // Where each fact's words stand in its paper.
    let mut places = vec![];
    for (i, item) in list.iter().enumerate() {
        let mut item = item.clone();
        if let [only] = papers
            && !item["doc_id"].as_str().is_some_and(|d| d.ends_with("-START"))
        {
            item["doc_id"] = json!(only.doc_id);
        }
        let mut place = 0;
        let mut f: Fact = serde_json::from_value(item).map_err(|e| format!("fact {}: {e}", i + 1))?;
        if !desk.files.iter().any(|x| x.file_id == f.file_id) {
            continue;
        }
        if let Some(paper) = papers.iter().find(|p| p.doc_id == f.doc_id) {
            match quote_at(source(paper), &f.quote) {
                Some(at) => place = at,
                None => not_found.push(format!("the quote \"{}\" is not in {}", f.quote, f.doc_id)),
            }
            // Only what an office sent itself can count as an office's record (rules 10 and 12).
            // It always settles the deed it registered or the search it made, but not a story told inside the deed.
            let sender = paper.given_by.to_lowercase();
            let words: Vec<&str> = sender.split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '’').collect();
            let passed_on = words
                .iter()
                .any(|w| ["not", "never", "borrower", "without"].contains(w) || w.ends_with("n't") || w.ends_with("n’t"));
            let from_office = sender.contains("straight to the branch") && !passed_on;
            // Someone may say the same in other words. Then the AI has to agree that an office is meant.
            let in_other_words = !passed_on && ["directly", "সরাসরি"].iter().any(|w| sender.contains(w));
            let own_record = matches!(f.kind, FactKind::Transfer | FactKind::Mortgage | FactKind::Search | FactKind::PlotAlias) && !f.denies;
            // "Not released" in a letter written about now is still true now.
            let written = gregorian_span(&paper.received_on);
            if f.denies
                && matches!(f.kind, FactKind::Release | FactKind::CourtOrderLifted)
                && let (Some(as_of), Some(written)) = (f.span(), written)
                && as_of.to >= written.from - 60
            {
                (f.date, f.date_before, f.bn_year, f.bn_month, f.bn_day) = (None, None, None, None, None);
            }
            f.speaker_is_office = (from_office && own_record) || ((from_office || in_other_words) && f.speaker_is_office);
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
        places.push(place);
    }
    // Rule 13 within one paper or call: of two opposite statements by one person, the last one stands.
    let taken_back = |i: usize| {
        let f = &facts[i];
        let later = |g: &Fact, j: usize| g.doc_id == f.doc_id && g.speaker == f.speaker && places[j] > places[i];
        !f.speaker_is_office
            && facts.iter().enumerate().any(|(j, g)| g.kind == FactKind::Retraction && later(g, j))
            && facts
                .iter()
                .enumerate()
                .any(|(j, g)| (g.kind, &g.a, &g.b, g.denies) == (f.kind, &f.a, &f.b, !f.denies) && later(g, j))
    };
    let gone: Vec<bool> = (0..facts.len()).map(taken_back).collect();
    let mut gone = gone.into_iter();
    facts.retain(|_| !gone.next().unwrap_or(false));
    // Two amounts under one number would count as one, and the other land would look clear.
    for (i, f) in facts
        .iter()
        .enumerate()
        .filter(|(_, f)| matches!(f.kind, FactKind::Mortgage | FactKind::CourtOrder) && !f.denies && (f.deed_no.is_some() || f.loan_no.is_some()))
    {
        let same = |g: &&Fact| (&g.doc_id, &g.file_id, g.kind, &g.deed_no, &g.loan_no) == (&f.doc_id, &f.file_id, f.kind, &f.deed_no, &f.loan_no);
        if facts[..i].iter().filter(same).any(|g| !g.denies && g.decimals != f.decimals) {
            not_found.push(format!(
                "{} gives two amounts for one mortgage or court order; give one fact with the total in \"decimals\" and any overlap in \"inside_decimals\"",
                f.doc_id
            ));
        }
    }
    if not_found.is_empty() { Ok(facts) } else { Err(not_found.join("; ")) }
}

/// Compares letters and digits only, and lets a quote skip words with "..." or a new line.
/// Bangla letters such as য় can be typed as one character or two, so both are brought to one form.
pub fn contains_quote(text: &str, quote: &str) -> bool {
    quote_at(text, quote).is_some()
}

fn quote_at(text: &str, quote: &str) -> Option<usize> {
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
    let text = plain(text);
    let mut rest = text.as_str();
    let mut start = None;
    for part in quote.replace(['…', '\n'], "...").split("...").map(plain).filter(|p| !p.is_empty()) {
        match rest.find(&part) {
            Some(at) => {
                start.get_or_insert(text.len() - rest.len() + at);
                rest = &rest[at + part.len()..];
            }
            None => return None,
        }
    }
    start
}

/// The facts that bear on one file. Family ties and debts count wherever they were written down.
pub fn facts_for(file_id: &str, facts: &[Fact]) -> Vec<Fact> {
    facts
        .iter()
        .filter(|f| f.file_id == file_id || matches!(f.kind, FactKind::Kin | FactKind::MoneyInterest | FactKind::Retraction))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_statement_taken_back_in_the_same_call_does_not_count() {
        let call = "yes I gave it to Shahin. no I take that back. I never gave any land.";
        let desk: Desk = serde_json::from_value(json!({
            "desk_id": "D", "week_starts": "2026-12-26", "assistant_days": 5, "calls_allowed": 3, "questions_per_call": 6,
            "files": [{"file_id": "F", "borrower": "Shahin", "mouza": "M", "plot": "RS 1", "area_decimals": 10, "price_per_decimal": 1,
                "requested": 1, "decide_by_day": 5, "starting_record": "s", "checks": []}],
            "people": [], "documents": []
        }))
        .unwrap();
        let papers: Vec<Paper> = serde_json::from_value(json!([{
            "doc_id": "C", "file_id": "F", "received_on": "2026-12-26", "given_by": "Mukti", "kind": "Call", "typed_text": call, "photo": null
        }]))
        .unwrap();
        let fact = |kind: &str, quote: &str, denies: bool| json!({"doc_id": "C", "file_id": "F", "kind": kind, "quote": quote, "speaker": "Mukti", "firsthand": true, "denies": denies, "a": "Mukti", "b": "Shahin"});
        let answer = json!({"facts": [
            fact("transfer", "I never gave any land", true),
            fact("transfer", "yes I gave it to Shahin", false),
            fact("retraction", "no I take that back", false),
        ]});
        let read = parse_facts(&answer, &desk, &papers, |p| &p.typed_text).unwrap();
        let left: Vec<_> = read.iter().map(|f| (f.kind, f.denies)).collect();
        assert_eq!(left, [(FactKind::Transfer, true), (FactKind::Retraction, false)]);
    }
}
