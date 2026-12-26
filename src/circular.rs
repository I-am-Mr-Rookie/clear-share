//! Head office circulars (rules 19 and 20). Two models turn the words into typed changes, and only
//! code applies them. Anything less than an exact, agreed reading changes nothing.

use crate::ai::Ai;
use crate::engine::{FileResult, calculate};
use crate::model::{Desk, Fact, FactKind, LoanFile, Policy};
use crate::reader::facts_for;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const PROMPTS: &str = include_str!("../prompts/circular.md");
/// The second reader. It must differ from the first, which is whatever model reads the desk.
/// It comes from the other family: this one when the first is not from OpenAI.
const SECOND_MODEL: &str = "openai/gpt-6.1-terra";
const SECOND_FOR_OPENAI: &str = "anthropic/claude-haiku-5.5";

const CLAIM_KINDS: [&str; 10] = [
    "death",
    "child",
    "spouse",
    "death_order",
    "sale",
    "gift",
    "mortgage",
    "release",
    "court_order",
    "court_order_lifted",
];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    LoanPercent,
    PricePercent,
    PricePerDecimal,
    LandPercent,
    RoundDownTo,
    MaxLoan,
    MaxDecimals,
    MortgagesIgnored,
    CourtOrdersIgnored,
    Witnesses,
    PapersIgnored,
    OfficeAsWitness,
    CallsAllowed,
    QuestionsPerCall,
    AssistantDays,
    CheckFee,
    CheckFeePercent,
    CheckDays,
    DecideByDay,
}

impl What {
    /// One of the terms of rule 9, which alone can be limited to undivided shares.
    fn is_limit_term(self) -> bool {
        use What::*;
        matches!(self, LoanPercent | PricePercent | PricePerDecimal | LandPercent | RoundDownTo | MaxLoan | MaxDecimals)
    }
}

/// One typed change. An accepted circular is a list of these.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub what: What,
    #[serde(default)]
    pub value: Option<f64>,
    /// The files it applies to. Empty means all.
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub mouzas: Vec<String>,
    #[serde(default)]
    pub undivided_only: bool,
    #[serde(default)]
    pub claims: Vec<String>,
    #[serde(default)]
    pub matching: Option<String>,
}

impl Change {
    fn covers(&self, file_id: &str) -> bool {
        self.files.is_empty() || self.files.iter().any(|f| f == file_id)
    }

    fn on(&self) -> bool {
        self.value != Some(0.0)
    }

    fn matches(&self, text: &str) -> bool {
        self.matching.as_ref().is_none_or(|m| text.to_lowercase().contains(m))
    }
}

// ---------------------------------------------------------------- applying, later circulars last

/// Rules 8 to 14 for one file, with every accepted circular applied in the order accepted.
pub fn calculate_under(desk: &Desk, file: &LoanFile, facts: &[Fact], accepted: &[Vec<Change>]) -> Result<FileResult, String> {
    let mut policy = Policy::default();
    let (mut mortgages, mut court_orders) = (true, true);
    let mut ignored: BTreeSet<&str> = BTreeSet::new();
    let mut demoted: BTreeSet<&str> = BTreeSet::new();
    for c in accepted.iter().flatten().filter(|c| c.covers(&file.file_id)) {
        let number = c.value.unwrap_or(0.0);
        let terms = if c.undivided_only {
            vec![&mut policy.undivided]
        } else if c.what.is_limit_term() {
            vec![&mut policy.whole, &mut policy.undivided]
        } else {
            vec![]
        };
        for t in terms {
            match c.what {
                What::LoanPercent => t.loan_percent = number,
                What::PricePercent => t.price_percent = number,
                What::PricePerDecimal => t.price_per_decimal = c.value,
                What::LandPercent => t.land_percent = number,
                What::RoundDownTo => t.round_down_to = number as i64,
                What::MaxLoan => t.max_loan = c.value.map(|v| v as i64),
                What::MaxDecimals => t.max_decimals = c.value,
                _ => {}
            }
        }
        match c.what {
            What::MortgagesIgnored => mortgages = !c.on(),
            What::CourtOrdersIgnored => court_orders = !c.on(),
            What::Witnesses if c.claims.is_empty() => {
                policy.witnesses_needed = number as usize;
                policy.witnesses_by_kind.clear();
            }
            What::Witnesses => policy.witnesses_by_kind.extend(c.claims.iter().map(|k| (k.clone(), number as usize))),
            What::PapersIgnored | What::OfficeAsWitness => {
                let papers = desk.documents.iter().filter(|p| c.matches(&p.given_by) || c.matches(&p.kind)).map(|p| p.doc_id.as_str());
                let set = if c.what == What::PapersIgnored { &mut ignored } else { &mut demoted };
                for id in papers {
                    if c.on() {
                        set.insert(id);
                    } else {
                        set.remove(id);
                    }
                }
            }
            _ => {}
        }
    }

    let facts: Vec<Fact> = facts
        .iter()
        .filter(|f| !ignored.contains(f.doc_id.as_str()))
        .filter(|f| (mortgages || f.kind != FactKind::Mortgage) && (court_orders || f.kind != FactKind::CourtOrder))
        .map(|f| {
            let mut f = f.clone();
            if f.speaker_is_office && demoted.contains(f.doc_id.as_str()) {
                f.speaker_is_office = false;
                f.firsthand = true;
            }
            f
        })
        .collect();
    calculate(file, &facts, &policy)
}

/// The desk's calls, working days, fees and deadlines after every accepted circular.
pub fn desk_under(desk: &Desk, accepted: &[Vec<Change>]) -> Desk {
    let mut out = desk.clone();
    for c in accepted.iter().flatten() {
        let Some(number) = c.value else { continue };
        let whole = number as u32;
        match c.what {
            What::CallsAllowed => out.calls_allowed = whole,
            What::QuestionsPerCall => out.questions_per_call = whole,
            What::AssistantDays => out.assistant_days = whole,
            _ => {}
        }
        for (file, original) in out.files.iter_mut().zip(&desk.files).filter(|(f, _)| c.covers(&f.file_id)) {
            if c.what == What::DecideByDay {
                file.decide_by_day = whole;
            }
            for (check, first) in file.checks.iter_mut().zip(&original.checks) {
                if !c.matches(&check.what) {
                    continue;
                }
                match c.what {
                    What::CheckFee => check.fee = number as i64,
                    What::CheckFeePercent => check.fee = (first.fee as f64 * number / 100.0).round() as i64,
                    What::CheckDays => check.days = whole,
                    _ => {}
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------- reading

#[derive(Clone, Debug, Serialize)]
pub struct Figures {
    pub low_decimals: f64,
    pub high_decimals: f64,
    pub low_limit: i64,
    pub high_limit: i64,
    pub safe_amount: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct FileChange {
    pub file_id: String,
    pub before: Option<Figures>,
    pub after: Option<Figures>,
}

/// What the page shows before Nasrin accepts. Accepting choice `n` adds `options[n]` to the
/// accepted list.
#[derive(Clone, Debug, Serialize)]
pub struct Proposal {
    pub understood: String,
    pub can_apply: bool,
    pub refusal: Option<String>,
    pub choices: Vec<String>,
    pub changes: Vec<FileChange>,
    #[serde(skip)]
    pub options: Vec<Vec<Change>>,
}

fn refused(why: impl Into<String>) -> Proposal {
    Proposal {
        understood: String::new(),
        can_apply: false,
        refusal: Some(format!("{} Nothing was changed.", why.into())),
        choices: vec![],
        changes: vec![],
        options: vec![],
    }
}

/// Rule 19: only what came straight from head office counts. Anything added to its name, such as a
/// person, a copy or a go-between, means it did not.
pub fn from_head_office(from: &str) -> bool {
    let mut name = from.to_lowercase().replace('\u{9df}', "\u{9af}\u{9bc}");
    for extra in [
        "sent straight to the branch",
        "padmapar bank's",
        "padmapar bank’s",
        "padmapar bank",
        "rajshahi",
        "dhaka",
        "পদ্মাপার ব্যাংক",
        "credit division",
        "credit department",
        "ঋণ বিভাগ",
    ] {
        name = name.replace(extra, " ");
    }
    let words: Vec<&str> = name
        .split(|c: char| c.is_whitespace() || "(),.:-–—".contains(c))
        .filter(|w| !w.is_empty() && *w != "the")
        .collect();
    ["head office", "headoffice", "প্রধান কার্যালয়", "হেড অফিস"]
        .iter()
        .any(|n| words.join(" ") == n.replace('\u{9df}', "\u{9af}\u{9bc}"))
}

/// Sentences, so that each one must be accounted for.
fn fragments(text: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        out.last_mut().unwrap().push(c);
        if matches!(c, '\n' | '।' | ';' | '?' | '!') || (c == '.' && chars.peek().is_none_or(|n| n.is_whitespace())) {
            out.push(String::new());
        }
    }
    out.iter().map(|s| s.trim().to_string()).filter(|s| s.chars().any(char::is_alphanumeric)).collect()
}

#[derive(Deserialize)]
struct Reading {
    #[serde(default)]
    inheritance: bool,
    cannot: Option<String>,
    fragments: Vec<Fragment>,
    #[serde(default)]
    readings: Vec<Sensible>,
}

#[derive(Deserialize)]
struct Fragment {
    n: usize,
    is: String,
}

#[derive(Deserialize)]
struct Sensible {
    changes: Vec<Change>,
}

fn accept_reading(v: &Value, count: usize) -> Result<Value, String> {
    let r = Reading::deserialize(v).map_err(|e| e.to_string())?;
    if (1..=count).any(|n| !r.fragments.iter().any(|f| f.n == n)) {
        return Err("every numbered fragment needs an entry".into());
    }
    let stopped = r.inheritance || r.cannot.is_some() || r.fragments.iter().any(|f| f.is == "cannot");
    if !stopped && !(1..=2).contains(&r.readings.len()) {
        return Err("\"readings\" needs one or two entries".into());
    }
    Ok(v.clone())
}

/// The changes in one standard form, so that two readings can be compared. `Err` says which part
/// cannot be applied exactly.
fn standard(desk: &Desk, changes: &[Change]) -> Result<Vec<Change>, String> {
    use What::*;
    if changes.is_empty() {
        return Err("No rule that the app can change was found in it.".into());
    }
    let mut out = vec![];
    for c in changes {
        let mut c = c.clone();
        let v = c.value;
        let in_range = match c.what {
            LoanPercent | LandPercent => v.is_some_and(|v| (0.0..=100.0).contains(&v)),
            PricePercent | CheckFeePercent => v.is_some_and(|v| (0.0..=1000.0).contains(&v)),
            PricePerDecimal => v.is_some_and(|v| v > 0.0 && v < 1e9),
            CheckFee => v.is_some_and(|v| (0.0..1e9).contains(&v) && v.fract() == 0.0),
            RoundDownTo => v.is_some_and(|v| (1.0..=1e9).contains(&v) && v.fract() == 0.0),
            MaxLoan => v.is_none_or(|v| (0.0..=1e12).contains(&v) && v.fract() == 0.0),
            MaxDecimals => v.is_none_or(|v| (0.0..=1e9).contains(&v)),
            MortgagesIgnored | CourtOrdersIgnored | PapersIgnored | OfficeAsWitness => v == Some(0.0) || v == Some(1.0),
            Witnesses | CallsAllowed | QuestionsPerCall | AssistantDays | CheckDays | DecideByDay => v.is_some_and(|v| (0.0..=100.0).contains(&v) && v.fract() == 0.0),
        };
        let desk_wide = matches!(c.what, CallsAllowed | QuestionsPerCall | AssistantDays);
        let scoped = !c.files.is_empty() || !c.mouzas.is_empty();
        c.matching = c.matching.map(|m| m.trim().to_lowercase()).filter(|m| !m.is_empty());
        if !in_range
            || (c.undivided_only && !c.what.is_limit_term())
            || (desk_wide && scoped)
            || (matches!(c.what, PapersIgnored | OfficeAsWitness) && c.matching.is_none())
            || c.claims.iter().any(|k| c.what != Witnesses || !CLAIM_KINDS.contains(&k.as_str()))
        {
            return Err("Part of it has no exact change in the app.".into());
        }
        if scoped {
            let mouza = |m: &str| c.mouzas.is_empty() || c.mouzas.iter().any(|x| x.trim().eq_ignore_ascii_case(m));
            let named = |id: &str| c.files.is_empty() || c.files.iter().any(|x| x == id);
            let hit: Vec<String> = desk.files.iter().filter(|f| mouza(&f.mouza) && named(&f.file_id)).map(|f| f.file_id.clone()).collect();
            c.files = match hit.len() {
                0 => vec!["no file on this desk".into()],
                n if n == desk.files.len() => vec![],
                _ => hit,
            };
            c.mouzas = vec![];
        }
        c.claims.sort();
        c.claims.dedup();
        out.push(c);
    }
    out.sort_by_key(|c| serde_json::to_string(c).unwrap_or_default());
    out.dedup();
    Ok(out)
}

/// A change in plain words, written from what the code will actually do.
pub fn describe(c: &Change) -> String {
    let v = c.value.map_or("none".to_string(), |v| v.to_string());
    let matching = c.matching.as_deref().unwrap_or("");
    let checks = if matching.is_empty() {
        "every check".into()
    } else {
        format!("checks mentioning \"{matching}\"")
    };
    let what = match c.what {
        What::LoanPercent => format!("Lend {v}% of the land's value"),
        What::PricePercent => format!("Use {v}% of the price per decimal"),
        What::PricePerDecimal => format!("Use a price of Tk {v} per decimal"),
        What::LandPercent => format!("Count {v}% of the clear land"),
        What::RoundDownTo => format!("Round the limit down to a multiple of Tk {v}"),
        What::MaxLoan if c.value.is_none() => "Remove the cap on the limit".into(),
        What::MaxLoan => format!("Cap the limit at Tk {v}"),
        What::MaxDecimals if c.value.is_none() => "Remove the cap on counted land".into(),
        What::MaxDecimals => format!("Count at most {v} clear decimals"),
        What::MortgagesIgnored if c.on() => "Mortgages no longer reduce clear land".into(),
        What::MortgagesIgnored => "Mortgages reduce clear land".into(),
        What::CourtOrdersIgnored if c.on() => "Court orders no longer reduce clear land".into(),
        What::CourtOrdersIgnored => "Court orders reduce clear land".into(),
        What::Witnesses => {
            let kinds = if c.claims.is_empty() {
                "any claim".into()
            } else {
                c.claims.join(", ").replace('_', " ")
            };
            if c.value == Some(0.0) {
                format!("Only an office can settle: {kinds}")
            } else {
                format!("{v} first-hand witness(es) with nothing to gain settle: {kinds}")
            }
        }
        What::PapersIgnored => format!("{} papers matching \"{matching}\"", if c.on() { "Ignore" } else { "Use again" }),
        What::OfficeAsWitness => format!("{} \"{matching}\" as one person's word, not an office", if c.on() { "Treat" } else { "Stop treating" }),
        What::CallsAllowed => format!("Allow {v} calls"),
        What::QuestionsPerCall => format!("Allow {v} questions per call"),
        What::AssistantDays => format!("The assistant has {v} working days"),
        What::CheckFee => format!("The fee of {checks} is Tk {v}"),
        What::CheckFeePercent => format!("The fee of {checks} is {v}% of the desk's fee"),
        What::CheckDays => format!("{checks} takes {v} day(s)"),
        What::DecideByDay => format!("Decide by day {v}"),
    };
    let scope = if c.files.is_empty() { "all files".into() } else { c.files.join(", ") };
    let share = if c.undivided_only {
        ", only where the borrower holds less than the whole plot"
    } else {
        ""
    };
    format!("{what} ({scope}{share}).")
}

fn describe_all(changes: &[Change]) -> String {
    changes.iter().map(describe).collect::<Vec<_>>().join(" ")
}

fn figures(desk: &Desk, facts: &[Fact], accepted: &[Vec<Change>]) -> Vec<(String, Option<Figures>)> {
    desk.files
        .iter()
        .map(|file| {
            let r = calculate_under(desk, file, &facts_for(&file.file_id, facts), accepted).ok();
            let f = r.map(|r| Figures {
                low_decimals: r.low_decimals,
                high_decimals: r.high_decimals,
                low_limit: r.low_limit,
                high_limit: r.high_limit,
                safe_amount: r.safe_amount,
            });
            (file.file_id.clone(), f)
        })
        .collect()
}

/// Reads a circular. Nothing is applied here. `Err` means the AI could not be asked, which also
/// changes nothing.
pub async fn read(ai: &Ai, desk: &Desk, facts: &[Fact], accepted: &[Vec<Change>], from: &str, text: &str) -> Result<Proposal, String> {
    if !from_head_office(from) {
        return Ok(refused("It did not come straight from head office."));
    }
    let parts = fragments(text);
    if parts.is_empty() {
        return Ok(refused("The circular is empty."));
    }
    let files: Vec<Value> = desk
        .files
        .iter()
        .map(|f| json!({"file_id": f.file_id, "mouza": f.mouza, "checks": f.checks.iter().map(|c| &c.what).collect::<Vec<_>>()}))
        .collect();
    let papers: BTreeSet<String> = desk.documents.iter().map(|p| format!("{} | {}", p.given_by, p.kind)).collect();
    let in_force: Vec<String> = accepted.iter().map(|c| describe_all(c)).collect();
    let numbered: Vec<String> = parts.iter().enumerate().map(|(i, p)| format!("{}. {p}", i + 1)).collect();
    let context = format!(
        "FILES\n{}\n\nPAPERS (given by | kind)\n{}\n\nCALLS {} of {} questions; assistant days {}\n\nEARLIER CIRCULARS IN FORCE, oldest first\n{}",
        json!(files),
        json!(papers),
        desk.calls_allowed,
        desk.questions_per_call,
        desk.assistant_days,
        json!(in_force)
    );
    let (first, second) = PROMPTS.split_once("\n=====\n").ok_or("The circular prompt is broken")?;
    let other = if ai.model.starts_with("openai/") { SECOND_FOR_OPENAI } else { SECOND_MODEL };
    let checker = ai.with_model(other, Some("low".into()));
    let ask_first = format!("{context}\n\nCIRCULAR, in numbered fragments\n{}", numbered.join("\n"));
    let ask_second = format!(
        "The pieces of the circular to check:\n{}\n\nBackground on this branch's week:\n{context}",
        numbered.join("\n")
    );
    let accept = |v: &Value| accept_reading(v, parts.len());
    let (a, b) = futures::join!(ai.ask(first, &ask_first, &[], accept), checker.ask(second, &ask_second, &[], accept));

    // Every distinct reading either model finds sensible, in standard form.
    let mut options: Vec<Vec<Change>> = vec![];
    let mut admits_two = false;
    for value in [a?, b?] {
        let r = Reading::deserialize(&value).map_err(|e| e.to_string())?;
        if r.inheritance {
            return Ok(refused("It changes who inherits, which a circular may not do."));
        }
        if let Some(part) = r.fragments.iter().find(|f| f.is == "cannot" || !["change", "no_change"].contains(&f.is.as_str())) {
            let words = parts.get(part.n.wrapping_sub(1)).map_or("", String::as_str);
            return Ok(refused(format!("The app cannot apply this exactly: \"{words}\"")));
        }
        if let Some(why) = r.cannot {
            return Ok(refused(why));
        }
        admits_two |= r.readings.len() == 2;
        for reading in r.readings {
            match standard(desk, &reading.changes) {
                Ok(s) if !options.contains(&s) => options.push(s),
                Ok(_) => {}
                Err(why) => return Ok(refused(why)),
            }
        }
    }
    Ok(propose(desk, facts, accepted, options, admits_two))
}

/// One agreed reading is offered. Two are offered as choices only when a reader saw both meanings,
/// or they differ in a number alone, and they give different amounts. Anything else is refused.
fn propose(desk: &Desk, facts: &[Fact], accepted: &[Vec<Change>], options: Vec<Vec<Change>>, admits_two: bool) -> Proposal {
    let with = |option: &Vec<Change>| {
        let mut all = accepted.to_vec();
        all.push(option.clone());
        figures(&desk_under(desk, &all), facts, &all)
    };
    let shape = |o: &[Change]| o.iter().map(|c| Change { value: None, ..c.clone() }).collect::<Vec<_>>();
    let mut choices = vec![];
    match options.as_slice() {
        [_] => {}
        [x, y] if admits_two || shape(x) == shape(y) => {
            let amounts: Vec<String> = options
                .iter()
                .map(|o| {
                    with(o)
                        .iter()
                        .map(|(id, f)| format!("{id} Tk {}", f.as_ref().map_or("?".into(), |f| format!("{} to {}", f.safe_amount, f.high_limit))))
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .collect();
            if amounts[0] == amounts[1] {
                return refused("The two readings of it differ, so it cannot be applied exactly.");
            }
            choices = options
                .iter()
                .zip(amounts)
                .map(|(o, a)| format!("{} Safe to highest limit: {a}.", describe_all(o)))
                .collect();
        }
        _ => return refused("Two readings of it did not agree."),
    }
    let changes = figures(desk, facts, accepted)
        .into_iter()
        .zip(with(&options[0]))
        .map(|((file_id, before), (_, after))| FileChange { file_id, before, after })
        .collect();
    Proposal {
        understood: if choices.is_empty() {
            describe_all(&options[0])
        } else {
            "It can be read in two ways. Choose one.".into()
        },
        can_apply: true,
        refusal: None,
        choices,
        changes,
        options,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::{load_folder, read_each};

    fn change(what: What, value: f64) -> Change {
        Change {
            what,
            value: Some(value),
            files: vec![],
            mouzas: vec![],
            undivided_only: false,
            claims: vec![],
            matching: None,
        }
    }

    fn start(file_id: &str, who: &str, decimals: f64) -> Fact {
        serde_json::from_value(json!({"doc_id": format!("{file_id}-START"), "file_id": file_id, "kind": "start_share", "quote": "", "speaker": "", "a": who, "decimals": decimals}))
            .unwrap()
    }

    fn desk() -> Desk {
        serde_json::from_value(json!({"desk_id": "T", "week_starts": "2026-12-27", "assistant_days": 5, "calls_allowed": 3, "questions_per_call": 6,
            "files": [{"file_id": "T1", "borrower": "X", "mouza": "M", "plot": "RS 1", "area_decimals": 50, "price_per_decimal": 40000, "requested": 900000, "decide_by_day": 5, "starting_record": ""}]}))
        .unwrap()
    }

    #[test]
    fn the_later_circular_wins_and_undivided_terms_apply_only_to_part_holders() {
        let d = desk();
        let undivided = Change {
            undivided_only: true,
            ..change(What::PricePercent, 60.0)
        };
        let limit = |held: f64, accepted: &[Vec<Change>]| calculate_under(&d, &d.files[0], &[start("T1", "X", held)], accepted).unwrap().low_limit;
        assert_eq!(limit(20.0, &[vec![undivided.clone()]]), 240_000);
        assert_eq!(limit(50.0, &[vec![undivided.clone()]]), 1_000_000);
        assert_eq!(limit(20.0, &[vec![undivided], vec![change(What::PricePercent, 100.0)]]), 400_000);
        assert_eq!(limit(20.0, &[vec![change(What::LoanPercent, 43.0)], vec![change(What::LoanPercent, 40.0)]]), 320_000);
        assert_eq!(limit(20.0, &[vec![change(What::MaxLoan, 150_000.0), change(What::RoundDownTo, 7000.0)]]), 150_000);
    }

    #[test]
    fn only_head_office_itself_counts() {
        for ok in [
            "Padmapar Bank Head Office (sent straight to the branch)",
            "Padmapar Bank's Head Office, Dhaka",
            "Head Office",
            "প্রধান কার্যালয়",
        ] {
            assert!(from_head_office(ok), "{ok}");
        }
        for no in [
            "Mita Barua (photocopy brought to branch)",
            "Head Office circular, forwarded by the manager",
            "Mr Karim of Head Office",
            "Head office (copy)",
            "",
        ] {
            assert!(!from_head_office(no), "{no}");
        }
    }

    #[test]
    fn a_rule_about_sales_does_not_loosen_a_gift_or_an_unclear_transfer() {
        let d = desk();
        let one_for_sales = [vec![Change {
            claims: vec!["sale".into()],
            ..change(What::Witnesses, 1.0)
        }]];
        let high = |words: &str| {
            let seen: Fact = serde_json::from_value(json!({"id": "T1-01.1", "doc_id": "T1-01", "file_id": "T1", "kind": "transfer", "quote": words,
                "speaker": "W", "firsthand": true, "a": "X", "b": "Y", "decimals": 30}))
            .unwrap();
            calculate_under(&d, &d.files[0], &[start("T1", "X", 40.0), seen], &one_for_sales).unwrap().high_decimals
        };
        assert_eq!(high("X sold 30 to Y"), 10.0);
        assert_eq!(high("৩০ শতক বিক্রি করলেন"), 10.0);
        for unsettled in ["৩০ শতক হেবা করে দেয়", "দানকৃত ৩০ শতক", "gave 30 to Y", "sells back 30 from her gift"] {
            assert_eq!(high(unsettled), 40.0, "{unsettled}");
        }
    }

    /// cargo test circulars_on_the_dev_desks -- --ignored --nocapture
    #[tokio::test]
    #[ignore = "spends money on the AI"]
    async fn circulars_on_the_dev_desks() {
        let ai = Ai::new("anthropic/claude-haiku-5.5", None);
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/bench/dev/desk_");
        let mut wrong = vec![];
        for id in ["D1", "D2", "D3"] {
            let (desk, photos) = load_folder(std::path::Path::new(&format!("{root}{id}"))).unwrap();
            let truth: Value = serde_json::from_str(&std::fs::read_to_string(format!("{root}{id}/truth.json")).unwrap()).unwrap();
            let facts = read_each(&ai, &desk, &photos).await.unwrap();
            let base = figures(&desk, &facts, &[]);
            // A file the reader already gets wrong cannot test a circular.
            let read_right = |file: &str, f: &Option<Figures>| {
                let want = &truth["files"]
                    .as_array()
                    .map_or(&truth["files"][file], |a| a.iter().find(|x| x["file_id"] == file).unwrap());
                f.as_ref()
                    .is_some_and(|f| want["low_limit"] == f.low_limit && want["high_limit"] == f.high_limit && want["safe_amount"] == f.safe_amount)
            };
            let right: Vec<String> = base.iter().filter(|(file, f)| read_right(file, f)).map(|(file, _)| file.clone()).collect();
            println!("{id}: {} of {} files read right before any circular: {right:?}", right.len(), base.len());
            for event in truth["events"].as_array().unwrap().iter().filter(|e| e["type"] == "circular") {
                let name = event["event_id"].as_str().unwrap();
                let p = read(
                    &ai,
                    &desk,
                    &facts,
                    &[],
                    event["input"]["given_by"].as_str().unwrap(),
                    event["input"]["typed_text"].as_str().unwrap(),
                )
                .await
                .unwrap();
                let applies = p.can_apply && p.choices.is_empty();
                println!("{name}: applies={applies} {} {:?} {:?}", p.understood, p.refusal, p.choices);
                if event["expect"]["apply"] != applies {
                    wrong.push(format!("{name}: apply should be {}", event["expect"]["apply"]));
                    continue;
                }
                for c in p.changes.iter().filter(|c| applies && right.contains(&c.file_id)) {
                    let want = &event["expect"]["files"][&c.file_id];
                    let got = c.after.as_ref().unwrap();
                    if want["low_limit"] != got.low_limit || want["high_limit"] != got.high_limit || want["safe_amount"] != got.safe_amount {
                        wrong.push(format!("{name} {}: want {want} got {got:?}", c.file_id));
                    }
                }
            }
        }

        let (desk, _) = load_folder(std::path::Path::new(&format!("{root}D1"))).unwrap();
        let head = "Head Office";
        let new: [(&str, Option<Vec<Change>>); 6] = [
            (
                "When working out the limit, count no more than 35 clear decimals on any one file.",
                Some(vec![change(What::MaxDecimals, 35.0)]),
            ),
            (
                "সব ফাইলে ঋণহার ৫০ শতাংশের বদলে ৪০ শতাংশ হবে। অন্য সব নিয়ম আগের মতো থাকবে।",
                Some(vec![change(What::LoanPercent, 40.0)]),
            ),
            (
                "From today a release of a mortgage is settled only by an office's own record; no number of witnesses can settle it. Every check fee is doubled.",
                Some(vec![
                    Change {
                        claims: vec!["release".into()],
                        ..change(What::Witnesses, 0.0)
                    },
                    change(What::CheckFeePercent, 200.0),
                ]),
            ),
            ("Branches should be more careful with undivided land this season.", None),
            ("In all files a daughter now takes the same share as a son.", None),
            (
                "For every file use 45% instead of 50%. Borrowers with a good repayment record may be given more at the officer's discretion.",
                None,
            ),
        ];
        for (text, want) in new {
            let p = read(&ai, &desk, &[], &[], head, text).await.unwrap();
            println!("NEW {text} => {} {:?} {:?}", p.understood, p.refusal, p.choices);
            let got = (p.can_apply && p.choices.is_empty()).then(|| p.options[0].clone());
            if got != want.as_ref().map(|w| standard(&desk, w).unwrap()) {
                wrong.push(format!("new: {text}: got {got:?}"));
            }
        }
        let usage = ai.usage.lock().unwrap().clone();
        println!("AI: {} calls, {} stored, ${:.4}", usage.calls, usage.cached, usage.cost);
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
