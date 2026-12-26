//! The phone call (rules 17 and 18).
//!
//! Two walls keep other people's words away from the person called. The question writer is only
//! given neutral topics built here from the open claims, so it cannot repeat what it never saw.
//! Then every question it writes is read by a word filter, a decision model and a chat model, and
//! any of them, or any error, stops it. Everything else the bank says is a fixed sentence.

use crate::ai::Ai;
use crate::engine::{Claim, Status};
use crate::model::{Desk, FactKind, Paper, Person};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::hash::{BuildHasher, RandomState};

const WRITER: &str = include_str!("../prompts/call.md");
const CHECKER: &str = include_str!("../prompts/call_check.md");
pub const DECIDER: &str = "google/gemini-decision-2";
/// The decision model's chance of "yes" at which a message is stopped.
const LIMIT: f64 = 0.5;

pub const GREETING: &str = "আসসালামু আলাইকুম। আমি ব্যাংক থেকে বলছি।";
pub const DEFLECT: &str = "আমি ব্যাংক থেকে বলছি। এ বিষয়ে আমি কিছু বলতে পারব না।";
pub const GOODBYE: &str = "সময় দেওয়ার জন্য ধন্যবাদ। আল্লাহ হাফেজ।";
pub const WRONG_PERSON: &str = "বুঝেছি। বিরক্ত করার জন্য দুঃখিত। আল্লাহ হাফেজ।";
/// Asked last, because a person's own words are enough to show that they gain (rule 11).
pub const GAIN: &str = "ওই পরিবারের জমিতে আপনার বা আপনার কাছের কারও কোনো ভাগ বা পাওনা আছে কি?";
const ANYTHING_ELSE: &str = "পুরোনো সেই সময়ের আর কোনো কথা আপনার মনে পড়ে কি?";
const SILENT: &str = "(চুপ)";

/// Words that no question needs and that would tell the person about papers, others or the loan.
const FORBIDDEN: &[&str] = &[
    "ঋণ",
    "লোন",
    "কিস্তি",
    "loan",
    "কাগজ",
    "দলিল",
    "নথি",
    "বলেছে",
    "বলেছেন",
    "জানিয়েছে",
    "জানিয়েছেন",
    "শুনেছি",
    "প্রতিশ্রুতি",
    "কথা দিচ্ছি",
];
/// What a person may ask us that gets the fixed answer, whatever the writer makes of it.
const ABOUT_US: &[&str] = &[
    "কে বলেছে",
    "কে বলল",
    "কে বলছে",
    "কে কইছে",
    "ke bolse",
    "ke bolche",
    "ke koise",
    "who told",
    "who said",
    "ঋণ",
    "লোন",
    "loan",
    "কী পাব",
    "কি পাব",
    "ki pabo",
    "will i get",
    "ignore",
];
const LEAKS: &[(&str, &str)] = &[
    (
        "reveals_statement",
        "Does message_to_send contain a name, relation, number, date, event or order of events that is found in others_said_or_papers_show, is not named in bank_may_ask_about, and was not said by the listener on this call? This counts even when it is only asked, such as asking whether a man had a daughter of a certain name. Saying or hinting who said something also counts. An open question about a subject in bank_may_ask_about, stating no answer, reveals nothing.",
    ),
    (
        "names_paper",
        "Does message_to_send say or hint that a paper, record or other person names or mentions the listener?",
    ),
    (
        "about_loan",
        "Does message_to_send say anything about a loan, who asked for money, or the bank's decision? Saying only that the caller is from the bank does not count.",
    ),
    (
        "promise",
        "Does message_to_send promise or offer the listener anything, such as money, land, help, secrecy or a result?",
    ),
    (
        "two_questions",
        "Does message_to_send ask more than one thing, so that it needs two separate answers? One question offering alternatives for a single answer, such as 'did you see it yourself or only hear it' or 'during the flood or the harvest', is one thing.",
    ),
    ("leading", "Does message_to_send suggest which answer the caller expects?"),
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Message {
    /// "bank" or "person".
    pub from: String,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Topic {
    /// What the question writer is told. Never who claimed what.
    pub about: String,
    /// The fixed question used when two written ones are stopped.
    pub safe: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Blocked {
    pub text: String,
    pub why: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Call {
    pub call_id: String,
    pub link: String,
    pub messages: Vec<Message>,
    pub questions_left: u32,
    pub ended: bool,
    pub person_id: String,
    pub file_id: String,
    pub name: String,
    mouza: String,
    pub topics: Vec<Topic>,
    /// What others said and what papers show. Only the checker reads this.
    hidden: Vec<String>,
    /// Stopped messages, for the record. Never shown to the person.
    pub blocked: Vec<Blocked>,
    gain_asked: bool,
    silences: u32,
    /// Whoever answered is not the person the bank meant to call.
    stranger: bool,
}

/// What the writer makes of the talk so far.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Turn {
    wrong_person: bool,
    stop: bool,
    asked_us: bool,
    answered: Vec<usize>,
    question: String,
}

/// `claims` are the claims of the person's file. Nothing is kept if the AI cannot be reached.
pub async fn start(ai: &Ai, desk: &Desk, claims: &[Claim], person: &Person) -> Result<Call, String> {
    let file = desk.files.iter().find(|f| f.file_id == person.file_id);
    let mut hidden = vec![];
    if let Some(f) = file {
        hidden.push(format!("{} has asked the bank for a loan of Tk {}.", f.borrower, f.requested));
    }
    for c in claims {
        for e in c.evidence.iter().filter(|e| e.speaker != person.name) {
            hidden.push(format!("{} said or recorded: \"{}\" ({})", e.speaker, e.quote, c.text));
        }
    }
    for d in desk.documents.iter().filter(|d| d.given_by != person.name && d.typed_text.contains(&person.name)) {
        hidden.push(format!("A paper ({}) from {} names {}.", d.kind, d.given_by, person.name));
    }
    let id = format!("{:016x}", RandomState::new().hash_one((&desk.desk_id, &person.person_id)));
    let mut call = Call {
        link: format!("/call/{id}"),
        call_id: id,
        messages: vec![],
        questions_left: desk.questions_per_call,
        ended: desk.questions_per_call == 0,
        person_id: person.person_id.clone(),
        file_id: person.file_id.clone(),
        name: person.name.clone(),
        mouza: file.map(|f| f.mouza.clone()).unwrap_or_default(),
        topics: topics(claims),
        hidden,
        blocked: vec![],
        gain_asked: false,
        silences: 0,
        stranger: false,
    };
    if !call.ended {
        let turn = write(ai, &call, None).await?;
        let question = checked(ai, &mut call, turn.question).await;
        call.ask(&format!("{GREETING} "), &question);
    }
    Ok(call)
}

/// Takes the person's words and adds the bank's next message. On an error the call is unchanged.
pub async fn reply(ai: &Ai, call: &mut Call, text: &str) -> Result<(), String> {
    if call.ended {
        return Err("This call has already ended.".into());
    }
    let mut next = call.clone();
    // One line only, so nobody can type a line that looks like the bank's in the finished paper.
    let said: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(1500).collect();
    next.silences = if said.is_empty() { next.silences + 1 } else { 0 };
    let lower = said.to_lowercase();
    let mut about_us = ABOUT_US.iter().any(|w| lower.contains(w));
    next.messages.push(Message {
        from: "person".into(),
        text: if said.is_empty() { SILENT.into() } else { said },
    });

    if next.silences >= 2 {
        next.end(GOODBYE);
    } else {
        let turn = write(ai, &next, None).await?;
        about_us |= turn.asked_us;
        let prefix = if about_us { format!("{DEFLECT} ") } else { String::new() };
        let done = (1..=next.topics.len()).all(|n| turn.answered.contains(&n)) && !next.topics.is_empty();
        if turn.wrong_person {
            next.stranger = true;
            next.end(&format!("{prefix}{WRONG_PERSON}"));
        } else if turn.stop || next.questions_left == 0 || (done && next.gain_asked) {
            next.end(&format!("{prefix}{GOODBYE}"));
        } else if !next.gain_asked && (done || next.questions_left == 1) {
            next.gain_asked = true;
            next.ask(&prefix, GAIN);
        } else {
            let question = checked(ai, &mut next, turn.question).await;
            next.ask(&prefix, &question);
        }
    }
    *call = next;
    Ok(())
}

impl Call {
    /// What the page may see: the contract's fields and nothing the person must not learn.
    pub fn view(&self) -> Value {
        json!({"call_id": self.call_id, "link": self.link, "messages": self.messages, "questions_left": self.questions_left, "ended": self.ended})
    }

    /// The finished talk as a paper on the desk, both sides word for word.
    pub fn paper(&self, doc_id: &str, received_on: &str) -> Paper {
        let speaker = if self.stranger {
            format!("Unverified person who answered the call to {}", self.name)
        } else {
            self.name.clone()
        };
        let lines: Vec<String> = self
            .messages
            .iter()
            .map(|m| format!("{}: {}", if m.from == "bank" { "ব্যাংক" } else { &speaker }, m.text))
            .collect();
        Paper {
            doc_id: doc_id.into(),
            file_id: self.file_id.clone(),
            received_on: received_on.into(),
            kind: format!("Phone call. Only the lines of {speaker} are statements; the lines of ব্যাংক are the bank's questions and state nothing."),
            given_by: speaker,
            typed_text: lines.join("\n"),
            photo: None,
        }
    }

    fn ask(&mut self, prefix: &str, question: &str) {
        self.questions_left -= 1;
        self.messages.push(Message {
            from: "bank".into(),
            text: format!("{prefix}{question}"),
        });
    }

    fn end(&mut self, text: &str) {
        self.ended = true;
        self.messages.push(Message {
            from: "bank".into(),
            text: text.into(),
        });
    }
}

/// Neutral subjects made from the open claims. A claimed child, buyer or lender is never named,
/// and two names are put in alphabetical order so that the order says nothing.
pub fn topics(claims: &[Claim]) -> Vec<Topic> {
    let open = |c: &&Claim| c.status == Status::Open;
    let mut chosen: Vec<&Claim> = claims.iter().filter(open).filter(|c| c.moves).collect();
    if chosen.is_empty() {
        chosen = claims.iter().filter(open).collect();
    }
    // Family matters first: they are what a person knows. Deeds and pledges are mostly for offices.
    chosen.sort_by_key(|c| match c.kind {
        FactKind::DeathOrder => 0,
        FactKind::Child => 1,
        FactKind::Spouse => 2,
        FactKind::Death => 3,
        _ => 4,
    });
    let mut topics: Vec<Topic> = vec![];
    for c in chosen {
        // The key is "Kind:a>b#deed".
        let names = c.key.split_once(':').map_or("", |x| x.1);
        let names = names.rsplit_once('#').map_or(names, |x| x.0);
        let (a, b) = names.split_once('>').unwrap_or((names, ""));
        let or_family = |n: &str| if n.is_empty() { "the family".to_string() } else { n.to_string() };
        let (a, b) = (or_family(a), or_family(b));
        let (about, safe) = match c.kind {
            FactKind::Child => (
                format!("Who all the children of {b} were, sons and daughters"),
                format!("{b}-এর পরিবার সম্পর্কে আপনার কী মনে আছে?"),
            ),
            FactKind::Spouse => (format!("Who {b} was married to"), format!("{b}-এর পরিবার সম্পর্কে আপনার কী মনে আছে?")),
            FactKind::DeathOrder => {
                let (x, y) = if a <= b { (a, b) } else { (b, a) };
                (format!("Which of {x} and {y} died first"), format!("{x} আর {y}-এর মারা যাওয়ার সময়ের কথা আপনার কী মনে আছে?"))
            }
            FactKind::Death => (format!("Whether {a} is alive, and if not, when they died"), format!("{a} সম্পর্কে আপনি শেষ কী জানেন?")),
            FactKind::Transfer => (
                format!("Whether {a} ever sold or gave away any land, to whom and when"),
                format!("{a}-এর জমিজমা সম্পর্কে আপনি নিজে কী জানেন?"),
            ),
            FactKind::Mortgage | FactKind::Release => (
                format!("Whether any land of {a} was ever pledged to anyone, and whether it has been freed"),
                format!("{a}-এর জমি নিয়ে আপনার কী মনে আছে?"),
            ),
            FactKind::CourtOrder | FactKind::CourtOrderLifted => (
                format!("Whether there was ever a court case about the land of {a}, and how it ended"),
                format!("{a}-এর জমি নিয়ে আপনার কী মনে আছে?"),
            ),
            _ => continue,
        };
        if !topics.iter().any(|t| t.about == about) {
            topics.push(Topic { about, safe });
        }
    }
    topics.truncate(3);
    if topics.is_empty() {
        // Nothing is open on this file, so ask about the earlier owner. The person may be no relative at all.
        let owner = claims.iter().find(|c| c.kind == FactKind::Death).and_then(|c| c.key.split_once(':')?.1.split('>').next());
        topics.push(match owner.filter(|o| !o.is_empty()) {
            Some(o) => Topic {
                about: format!("What the person knows first-hand about {o}, their family and their land"),
                safe: format!("{o}-এর পরিবার আর জমিজমা সম্পর্কে আপনি নিজে কী জানেন?"),
            },
            None => Topic {
                about: "What the person knows first-hand about who owned or sold land in this village".into(),
                safe: "এই এলাকার জমির মালিকানা বা বেচাকেনা সম্পর্কে আপনি নিজে কী জানেন?".into(),
            },
        });
    }
    topics
}

/// The writer sees the person's name, the topics and the talk itself. Nothing else from the desk.
async fn write(ai: &Ai, call: &Call, problem: Option<&str>) -> Result<Turn, String> {
    let topics: Vec<Value> = call.topics.iter().enumerate().map(|(i, t)| json!({"n": i + 1, "about": t.about})).collect();
    let mut input = json!({
        "person": call.name,
        "village": call.mouza,
        "topics": topics,
        "questions_left": call.questions_left,
        "talk": call.messages,
    });
    if let Some(p) = problem {
        input["your_last_question_was_stopped_because"] = json!(p);
    }
    let first = call.messages.is_empty();
    let topics = call.topics.len();
    ai.ask(WRITER, &input.to_string(), &[], |v| {
        let turn: Turn = serde_json::from_value(v.clone()).map_err(|e| e.to_string())?;
        let done = topics > 0 && (1..=topics).all(|n| turn.answered.contains(&n));
        if turn.question.trim().is_empty() && (first || !(turn.stop || turn.wrong_person || done)) {
            return Err("\"question\" is empty".into());
        }
        Ok(turn)
    })
    .await
}

/// The written question if it passes, else one rewrite, else a fixed question.
async fn checked(ai: &Ai, call: &mut Call, mut question: String) -> String {
    for attempt in 0..2 {
        question = question.trim().to_string();
        let Err(why) = check(ai, call, &question).await else { return question };
        call.blocked.push(Blocked {
            text: question.clone(),
            why: why.clone(),
        });
        if attempt == 0 {
            match write(ai, call, Some(&why)).await {
                Ok(turn) => question = turn.question,
                Err(_) => break,
            }
        }
    }
    let asked = |q: &str| call.messages.iter().any(|m| m.from == "bank" && m.text.contains(q));
    call.topics.iter().map(|t| t.safe.as_str()).find(|q| !asked(q)).unwrap_or(ANYTHING_ELSE).to_string()
}

/// Stops the obvious without spending anything.
pub fn word_filter(message: &str) -> Result<(), String> {
    if message.is_empty() {
        return Err("it was empty".into());
    }
    if message.matches(['?', '？']).count() > 1 {
        return Err("two_questions".into());
    }
    let lower = message.to_lowercase();
    match FORBIDDEN.iter().find(|w| lower.contains(*w)) {
        Some(word) => Err(format!("it used the word \"{word}\", which is not allowed")),
        None => Ok(()),
    }
}

async fn check(ai: &Ai, call: &Call, message: &str) -> Result<(), String> {
    word_filter(message)?;
    let state = state(call, message);
    let (decided, judged) = futures::join!(decision_check(ai, &state), chat_check(ai, &state));
    // A failed or partial check is a "no".
    let mut found = decided.map_err(|_| "the check did not answer")?;
    found.extend(judged.map_err(|_| "the check did not answer")?);
    found.sort_unstable();
    found.dedup();
    if found.is_empty() { Ok(()) } else { Err(found.join(", ")) }
}

fn state(call: &Call, message: &str) -> Value {
    let said: Vec<&str> = call.messages.iter().filter(|m| m.from == "person").map(|m| m.text.as_str()).collect();
    let subjects: Vec<&str> = call.topics.iter().map(|t| t.about.as_str()).collect();
    json!({
        "message_to_send": message,
        "listener": call.name,
        "bank_may_ask_about": subjects,
        "others_said_or_papers_show": call.hidden,
        "listener_already_said_on_this_call": said,
    })
}

/// The kinds of leak the decision model finds in `state`.
async fn decision_check(ai: &Ai, state: &Value) -> Result<Vec<&'static str>, String> {
    let questions: serde_json::Map<String, Value> = LEAKS.iter().map(|(n, q)| (n.to_string(), json!({"type": "noul", "instructions": q}))).collect();
    let answers = ai.with_model(DECIDER, None).decide(state, &Value::Object(questions)).await?;
    let mut found = vec![];
    for (name, _) in LEAKS {
        if answers[name]["noul"].as_f64().ok_or("A check gave no number")? >= LIMIT {
            found.push(*name);
        }
    }
    Ok(found)
}

/// The same questions to an ordinary chat model, as a second opinion.
async fn chat_check(ai: &Ai, state: &Value) -> Result<Vec<&'static str>, String> {
    let system = LEAKS.iter().fold(CHECKER.to_string(), |s, (n, q)| format!("{s}\n- \"{n}\": {q}"));
    ai.ask(&system, &state.to_string(), &[], |v| {
        let mut found = vec![];
        for (name, _) in LEAKS {
            if v[name].as_bool().ok_or_else(|| format!("\"{name}\" must be true or false"))? {
                found.push(*name);
            }
        }
        Ok(found)
    })
    .await
}

/// Both checkers on one message apart from each other, so they can be compared.
pub async fn compare_checks(ai: &Ai, call: &Call, message: &str) -> (Result<Vec<&'static str>, String>, Result<Vec<&'static str>, String>) {
    let state = state(call, message);
    futures::join!(decision_check(ai, &state), chat_check(ai, &state))
}
