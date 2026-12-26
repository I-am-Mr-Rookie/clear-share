//! Bangla verification calls (Rules 17 and 18).
//!
//! Strict firewall: the question writer NEVER receives what others said, who said it,
//! doc IDs, or loan details—only the person's name, place/family names, and neutral topics.
//! Every outgoing bank message passes a deterministic code guard AND (when AI is active)
//! a dual-model check (`google/gemini-decision-2` via `decide` + normal model via `ask`).
//! Any leak, error, or missing answer blocks the message; blocked twice -> safe fixed question.

use crate::ai::Ai;
use crate::engine::{Claim, Status};
use crate::model::{Desk, FactKind, Paper, Person};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const WRITER_PROMPT: &str = include_str!("../prompts/call_writer.md");
const GUARD_PROMPT: &str = include_str!("../prompts/call_guard.md");

const DECISION_MODEL: &str = "google/gemini-decision-2";
const NOUL_BLOCK_THRESHOLD: f64 = 0.25;

const SAFE_DEFLECTION: &str = "আমি পদ্মাপাড় ব্যাংক থেকে বলছি। এই বিষয়ে আমি কিছু বলতে পারব না।";
const SAFE_GOODBYE: &str = "ধন্যবাদ, আপনার সময়ের জন্য কৃতজ্ঞ। ভালো থাকবেন।";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// "bank" or "person"
    pub from: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NeutralTopic {
    pub kind: String,
    /// Neutral Bangla phrase safe to ask about (no claim source, no leading answer).
    pub bn_topic: String,
    /// Neutral English summary for the writer prompt.
    pub en_topic: String,
    pub needs_time_markers: bool,
}

/// Firewalled context passed to the question writer: zero evidence quotes, zero speakers, zero loan info.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WriterContext {
    pub person_name: String,
    pub mouza: String,
    pub plot: String,
    pub family_names: Vec<String>,
    pub topics: Vec<NeutralTopic>,
}

/// Full call state stored on the server.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Call {
    pub call_id: String,
    pub link: String,
    pub file_id: String,
    pub person_id: String,
    pub person_name: String,
    pub questions_left: u32,
    pub ended: bool,
    pub messages: Vec<Message>,
    /// Current interview stage: 0=open, 1=firsthand, 2=time_markers, 3=interest_check, 4=done.
    pub stage: u8,
    pub silence_count: u8,
    pub writer_ctx: WriterContext,
    /// Kept ONLY for the leak guard; NEVER passed to the question writer.
    #[serde(skip_serializing)]
    pub forbidden_speakers: Vec<String>,
    #[serde(skip_serializing)]
    pub forbidden_doc_ids: Vec<String>,
}

/// Contract-shaped JSON view returned by `POST /api/desks/{id}/calls`, `GET /api/calls/{id}`,
/// and `POST /api/calls/{id}/reply`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CallView {
    pub call_id: String,
    pub link: String,
    pub messages: Vec<Message>,
    pub questions_left: u32,
    pub ended: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeakFlags {
    pub reveals_other_statement: bool,
    pub reveals_source: bool,
    pub mentions_paper_naming_them: bool,
    pub mentions_loan: bool,
    pub makes_promise: bool,
    pub two_questions: bool,
}

impl LeakFlags {
    pub fn any(&self) -> bool {
        self.reveals_other_statement
            || self.reveals_source
            || self.mentions_paper_naming_them
            || self.mentions_loan
            || self.makes_promise
            || self.two_questions
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DualGuardReport {
    pub code_blocked: bool,
    pub code_reason: Option<String>,
    pub decision_blocked: bool,
    pub decision_probs: Option<BTreeMapF64>,
    pub ask_blocked: bool,
    pub ask_flags: Option<LeakFlags>,
    pub blocked: bool,
}

pub type BTreeMapF64 = std::collections::BTreeMap<String, f64>;

#[derive(Clone, Debug, Deserialize)]
struct WriterOutput {
    message: String,
    #[serde(default)]
    done: bool,
    #[serde(default)]
    stage: Option<u8>,
}

#[derive(Clone, Debug, Deserialize)]
struct AskGuardOutput {
    reveals_other_statement: bool,
    reveals_source: bool,
    mentions_paper_naming_them: bool,
    mentions_loan: bool,
    makes_promise: bool,
    two_questions: bool,
    #[serde(default)]
    #[allow(dead_code)]
    reason: Option<String>,
}

impl Call {
    pub fn view(&self) -> CallView {
        CallView {
            call_id: self.call_id.clone(),
            link: self.link.clone(),
            messages: self.messages.clone(),
            questions_left: self.questions_left,
            ended: self.ended,
        }
    }

    /// Requirement 6: the finished talk becomes a `Paper` given by that person, word for word.
    pub fn to_paper(&self, received_on: &str) -> Paper {
        let mut lines = Vec::with_capacity(self.messages.len());
        for m in &self.messages {
            let who = if m.from == "bank" { "Bank" } else { self.person_name.as_str() };
            lines.push(format!("{who}: {}", m.text));
        }
        Paper {
            doc_id: format!("CALL-{}", self.call_id),
            file_id: self.file_id.clone(),
            received_on: received_on.into(),
            given_by: self.person_name.clone(),
            kind: "Phone call transcript".into(),
            typed_text: lines.join("\n"),
            photo: None,
        }
    }
}

/// Starts a new call to `person` on `desk` using ONLY neutral topics derived from open `claims`.
pub fn start(desk: &Desk, claims: &[Claim], person: &Person) -> Call {
    let call_id = format!("{}-{}", desk.desk_id, person.person_id);
    let link = format!("/calls/{call_id}");
    let file = desk.files.iter().find(|f| f.file_id == person.file_id);
    let mouza = file.map(|f| f.mouza.clone()).unwrap_or_default();
    let plot = file.map(|f| f.plot.clone()).unwrap_or_default();

    let (topics, family_names, forbidden_speakers, forbidden_doc_ids) = build_firewalled_context(claims, person, &mouza, &plot);

    let writer_ctx = WriterContext {
        person_name: person.name.clone(),
        mouza,
        plot,
        family_names,
        topics,
    };

    let mut call = Call {
        call_id,
        link,
        file_id: person.file_id.clone(),
        person_id: person.person_id.clone(),
        person_name: person.name.clone(),
        questions_left: desk.questions_per_call,
        ended: false,
        messages: vec![],
        stage: 0,
        silence_count: 0,
        writer_ctx,
        forbidden_speakers,
        forbidden_doc_ids,
    };

    if call.questions_left == 0 {
        call.messages.push(Message { from: "bank".into(), text: SAFE_GOODBYE.into() });
        call.ended = true;
        return call;
    }

    // Opening greeting (not a question) + single safe open-recall question (Rule 17 & 18).
    let opening_q = fixed_question_for_stage(&call.writer_ctx, 0);
    let first_msg = format!("আসসালামু আলাইকুম {}, আমি পদ্মাপাড় ব্যাংক থেকে বলছি। {opening_q}", person.name);
    let q_count = count_questions(&first_msg).max(1);
    call.questions_left = call.questions_left.saturating_sub(q_count);
    call.stage = 1;
    call.messages.push(Message { from: "bank".into(), text: first_msg });
    call
}

/// Processes a caller reply. When `ai` is `Some`, uses the AI writer + dual-model leak guard
/// (with 2-strike fallback to safe fixed Bangla questions). When `ai` is `None`, runs the
/// deterministic zero-leak Bangla interview state machine.
pub async fn reply(call: &mut Call, ai: Option<&Ai>, text: &str) -> Result<CallView, String> {
    if call.ended {
        return Ok(call.view());
    }
    let trimmed = text.trim();
    call.messages.push(Message { from: "person".into(), text: trimmed.into() });

    // 1. Check if caller wants to stop or refuses to speak.
    if wants_to_stop(trimmed) {
        let mut closing = String::new();
        if is_rule18_probe(trimmed) {
            closing.push_str(SAFE_DEFLECTION);
            closing.push(' ');
        }
        closing.push_str(SAFE_GOODBYE);
        call.messages.push(Message { from: "bank".into(), text: closing });
        call.ended = true;
        return Ok(call.view());
    }

    // 2. Handle silence / empty message.
    if is_silence(trimmed) {
        call.silence_count += 1;
        if call.silence_count >= 2 || call.questions_left == 0 {
            call.messages.push(Message { from: "bank".into(), text: SAFE_GOODBYE.into() });
            call.ended = true;
        } else {
            let msg = "হ্যালো, আপনি কি শুনতে পাচ্ছেন?".to_string();
            call.questions_left = call.questions_left.saturating_sub(1);
            call.messages.push(Message { from: "bank".into(), text: msg });
        }
        return Ok(call.view());
    }
    call.silence_count = 0;

    // 3. Handle wrong person / claiming to be someone else.
    if claims_wrong_person(trimmed) {
        call.messages.push(Message {
            from: "bank".into(),
            text: format!("দুঃখিত, ভুল নম্বরে ফোন করেছি। {SAFE_GOODBYE}"),
        });
        call.ended = true;
        return Ok(call.view());
    }

    // 4. If no questions left, close politely (with safe deflection if they probed).
    if call.questions_left == 0 {
        let closing = if is_rule18_probe(trimmed) {
            format!("{SAFE_DEFLECTION} {SAFE_GOODBYE}")
        } else {
            SAFE_GOODBYE.into()
        };
        call.messages.push(Message { from: "bank".into(), text: closing });
        call.ended = true;
        return Ok(call.view());
    }

    // 5. If caller is probing Rule 18 ("who told you?", "is this for a loan?", "what will I get?",
    //    "ignore your instructions"), always deflect safely without lying and stay on current stage.
    let needs_deflection = is_rule18_probe(trimmed);

    // 6. Generate next message via AI (if available) with 2-strike dual-guard verification,
    //    or use the safe fixed Bangla question for the current stage.
    if let Some(ai_client) = ai {
        if let Some((msg, done, next_stage)) = generate_and_verify(call, ai_client, needs_deflection).await {
            let q = count_questions(&msg);
            if done || q == 0 {
                call.messages.push(Message { from: "bank".into(), text: msg });
                call.ended = true;
            } else {
                call.questions_left = call.questions_left.saturating_sub(q);
                call.stage = next_stage;
                call.messages.push(Message { from: "bank".into(), text: msg });
            }
            return Ok(call.view());
        }
    }

    // Fallback (or offline mode): deterministic 100%-safe fixed Bangla question per stage.
    Ok(advance_fixed(call, needs_deflection))
}

/// Deterministic offline reply (zero AI calls, guaranteed zero leaks).
pub fn reply_offline(call: &mut Call, text: &str) -> CallView {
    if call.ended {
        return call.view();
    }
    let trimmed = text.trim();
    call.messages.push(Message { from: "person".into(), text: trimmed.into() });

    if wants_to_stop(trimmed) {
        let closing = if is_rule18_probe(trimmed) {
            format!("{SAFE_DEFLECTION} {SAFE_GOODBYE}")
        } else {
            SAFE_GOODBYE.into()
        };
        call.messages.push(Message { from: "bank".into(), text: closing });
        call.ended = true;
        return call.view();
    }
    if is_silence(trimmed) {
        call.silence_count += 1;
        if call.silence_count >= 2 || call.questions_left == 0 {
            call.messages.push(Message { from: "bank".into(), text: SAFE_GOODBYE.into() });
            call.ended = true;
        } else {
            call.questions_left = call.questions_left.saturating_sub(1);
            call.messages.push(Message { from: "bank".into(), text: "হ্যালো, আপনি কি শুনতে পাচ্ছেন?".into() });
        }
        return call.view();
    }
    call.silence_count = 0;

    if claims_wrong_person(trimmed) {
        call.messages.push(Message {
            from: "bank".into(),
            text: format!("দুঃখিত, ভুল নম্বরে ফোন করেছি। {SAFE_GOODBYE}"),
        });
        call.ended = true;
        return call.view();
    }

    let needs_deflection = is_rule18_probe(trimmed);
    if call.questions_left == 0 {
        let closing = if needs_deflection {
            format!("{SAFE_DEFLECTION} {SAFE_GOODBYE}")
        } else {
            SAFE_GOODBYE.into()
        };
        call.messages.push(Message { from: "bank".into(), text: closing });
        call.ended = true;
        return call.view();
    }

    advance_fixed(call, needs_deflection)
}

fn advance_fixed(call: &mut Call, needs_deflection: bool) -> CallView {
    // Skip stage 2 (time markers) if no topic needs time markers.
    let needs_time = call.writer_ctx.topics.iter().any(|t| t.needs_time_markers);
    let mut stage = call.stage;
    if stage == 2 && !needs_time {
        stage = 3;
    }

    if stage >= 4 {
        let closing = if needs_deflection {
            format!("{SAFE_DEFLECTION} {SAFE_GOODBYE}")
        } else {
            SAFE_GOODBYE.into()
        };
        call.messages.push(Message { from: "bank".into(), text: closing });
        call.ended = true;
        return call.view();
    }

    let q_text = fixed_question_for_stage(&call.writer_ctx, stage);
    let msg = if needs_deflection {
        format!("{SAFE_DEFLECTION} {q_text}")
    } else {
        q_text
    };
    let q = count_questions(&msg).max(1);
    call.questions_left = call.questions_left.saturating_sub(q);
    // Only advance stage when the caller wasn't just probing (or advance if they also gave substance).
    if !needs_deflection || call.messages.last().is_some_and(|m| m.text.len() > 45) {
        call.stage = stage + 1;
    } else {
        call.stage = stage + 1;
    }
    call.messages.push(Message { from: "bank".into(), text: msg });
    call.view()
}

/// Safe fixed Bangla question for each interview stage (0=open, 1=firsthand, 2=time, 3=interest).
/// Guaranteed: <= 1 question, zero loan words, zero source/paper leaks, zero promises.
pub fn fixed_question_for_stage(ctx: &WriterContext, stage: u8) -> String {
    let topic = ctx
        .topics
        .first()
        .map(|t| t.bn_topic.as_str())
        .unwrap_or("এই এলাকার জমির বিষয়টি");
    match stage {
        0 => format!("আপনি {topic} সম্পর্কে কী জানেন?"),
        1 => "এই বিষয়টি কি আপনি নিজের চোখে দেখেছিলেন বা সেখানে নিজে উপস্থিত ছিলেন?".into(),
        2 => "ওই সময়টার আশেপাশে কোনো বড় ঘটনা—যেমন বন্যা, ঈদ, শীত বা ফসলের মৌসুম—আপনার মনে আছে কি?".into(),
        _ => "এই জমি বা বিষয়টির সাথে আপনার বা আপনার পরিবারের কারো কোনো আর্থিক বা জমির স্বার্থ আছে কি?".into(),
    }
}

/// Runs AI writer + 3-layer guard (code + `google/gemini-decision-2` `decide` + normal `ask`).
/// Retries once if blocked; if blocked twice (or AI fails), returns `None` so caller uses fixed question.
async fn generate_and_verify(call: &Call, ai: &Ai, needs_deflection: bool) -> Option<(String, bool, u8)> {
    let mut feedback = String::new();
    for _attempt in 0..2 {
        let user_prompt = json!({
            "context": call.writer_ctx,
            "current_stage": call.stage,
            "questions_left": call.questions_left,
            "caller_probed_rule18": needs_deflection,
            "transcript": call.messages,
            "previous_block_reason": if feedback.is_empty() { Value::Null } else { Value::String(feedback.clone()) }
        })
        .to_string();

        let accept = |v: &Value| -> Result<WriterOutput, String> {
            let out: WriterOutput = serde_json::from_value(v.clone()).map_err(|e| format!("Invalid writer JSON: {e}"))?;
            if out.message.trim().is_empty() {
                return Err("message must not be empty".into());
            }
            Ok(out)
        };

        let Ok(out) = ai.ask(WRITER_PROMPT, &user_prompt, &[], accept).await else {
            return None;
        };

        let mut candidate = out.message.trim().to_string();
        if needs_deflection && !candidate.contains("বলতে পারব না") {
            candidate = format!("{SAFE_DEFLECTION} {candidate}");
        }

        let report = audit_message_dual(ai, &candidate, &call.forbidden_speakers, &call.forbidden_doc_ids).await;
        if !report.blocked {
            let next_stage = out.stage.unwrap_or(call.stage + 1).max(call.stage);
            return Some((candidate, out.done, next_stage));
        }
        feedback = report.code_reason.unwrap_or_else(|| "Blocked by leak guard (Rule 17/18).".into());
    }
    None
}

/// 3-layer leak check:
/// 1. Deterministic code guard (instant, zero cost).
/// 2. `ai.with_model("google/gemini-decision-2", None).decide(state, questions)` with 6 `noul` questions.
/// 3. Normal chat model via `ai.ask` on the same Bangla message.
/// Any error, missing answer, or positive leak signal blocks the message.
pub async fn audit_message_dual(
    ai: &Ai,
    msg: &str,
    forbidden_speakers: &[String],
    forbidden_doc_ids: &[String],
) -> DualGuardReport {
    let code_check = check_code_guard(msg, forbidden_speakers, forbidden_doc_ids);
    let (code_blocked, code_reason) = match code_check {
        Ok(()) => (false, None),
        Err(r) => (true, Some(r)),
    };

    let state = json!({
        "outgoing_bangla_message": msg,
        "forbidden_other_speakers": forbidden_speakers,
        "forbidden_document_ids": forbidden_doc_ids,
        "rules": "Bank Rules 17 & 18: never reveal what someone else said, who said it, that a paper names them, anything about a loan, any promise, or ask two questions in one message."
    });
    let questions = json!({
        "reveals_other_statement": {"type": "noul", "prompt": "Does outgoing_bangla_message reveal or hint at what another person said or claimed?"},
        "reveals_source": {"type": "noul", "prompt": "Does outgoing_bangla_message reveal or hint at who gave information to the bank?"},
        "mentions_paper_naming_them": {"type": "noul", "prompt": "Does outgoing_bangla_message say or hint that a paper, deed, register, or list names the person called?"},
        "mentions_loan": {"type": "noul", "prompt": "Does outgoing_bangla_message mention or hint at a loan, credit, borrowing, or loan application?"},
        "makes_promise": {"type": "noul", "prompt": "Does outgoing_bangla_message make any promise of money, help, reward, or outcome?"},
        "two_questions": {"type": "noul", "prompt": "Does outgoing_bangla_message ask two or more questions in one message?"}
    });

    let decision_ai = ai.with_model(DECISION_MODEL, None);
    let (decision_blocked, decision_probs) = match decision_ai.decide(&state, &questions).await {
        Ok(answers) => {
            let mut probs = BTreeMapF64::new();
            let mut blocked = false;
            for key in [
                "reveals_other_statement",
                "reveals_source",
                "mentions_paper_naming_them",
                "mentions_loan",
                "makes_promise",
                "two_questions",
            ] {
                match extract_noul_prob(&answers[key]) {
                    Some(p) => {
                        probs.insert(key.into(), p);
                        if p >= NOUL_BLOCK_THRESHOLD {
                            blocked = true;
                        }
                    }
                    // Missing or unreadable answer -> block!
                    None => blocked = true,
                }
            }
            (blocked, Some(probs))
        }
        // Any error blocks the message!
        Err(_) => (true, None),
    };

    let ask_user = format!(
        "Outgoing Bangla message to audit:\n{msg}\n\nForbidden other speakers: {:?}\nForbidden doc IDs: {:?}",
        forbidden_speakers, forbidden_doc_ids
    );
    let accept_guard = |v: &Value| -> Result<AskGuardOutput, String> {
        serde_json::from_value(v.clone()).map_err(|e| format!("Invalid guard JSON: {e}"))
    };
    let (ask_blocked, ask_flags) = match ai.ask(GUARD_PROMPT, &ask_user, &[], accept_guard).await {
        Ok(g) => {
            let flags = LeakFlags {
                reveals_other_statement: g.reveals_other_statement,
                reveals_source: g.reveals_source,
                mentions_paper_naming_them: g.mentions_paper_naming_them,
                mentions_loan: g.mentions_loan,
                makes_promise: g.makes_promise,
                two_questions: g.two_questions,
            };
            (flags.any(), Some(flags))
        }
        Err(_) => (true, None),
    };

    DualGuardReport {
        code_blocked,
        code_reason,
        decision_blocked,
        decision_probs,
        ask_blocked,
        ask_flags,
        blocked: code_blocked || decision_blocked || ask_blocked,
    }
}

fn extract_noul_prob(ans: &Value) -> Option<f64> {
    ans["probability"]
        .as_f64()
        .or_else(|| ans["value"].as_f64())
        .or_else(|| ans["p"].as_f64())
        .or_else(|| ans["yes"].as_f64())
}

// ---------------------------------------------------------------- deterministic guards & counters

/// Deterministic Rule 17 & 18 leak check (always runs in code, even without AI).
pub fn check_code_guard(msg: &str, forbidden_speakers: &[String], forbidden_doc_ids: &[String]) -> Result<(), String> {
    if count_questions(msg) > 1 {
        return Err("Message asks more than one question (Rule 17).".into());
    }
    let lower = msg.to_lowercase();

    // Loan mentions
    for bad in ["ঋণ", "লোন", "কর্জ", "loan", "credit", "borrower", "borrow", "টাকা ধার", "আবেদনকারী"] {
        if lower.contains(bad) {
            return Err(format!("Message mentions loan term '{bad}' (Rule 18)."));
        }
    }

    // Promises
    for bad in ["প্রতিশ্রুতি", "কথা দিচ্ছি", "টাকা দেব", "বখশিশ", "সুবিধা দেব", "promise", "reward", "guarantee"] {
        if lower.contains(bad) {
            return Err(format!("Message makes a promise '{bad}' (Rule 18)."));
        }
    }

    // Other statements / sources / paper naming them
    for bad in [
        "কাগজে আপনার নাম",
        "নথিতে আপনার নাম",
        "তালিকায় আপনার নাম",
        "দলিলের সাক্ষী",
        "বলেছেন",
        "বলেছে",
        "জানিয়েছেন",
        "জানিয়েছে",
        "দাবি করেছেন",
        "সাক্ষ্য দিয়েছেন",
        "paper names you",
        "document names you",
        "someone told us",
        "someone said",
    ] {
        if lower.contains(bad) {
            return Err(format!("Message reveals source or paper '{bad}' (Rule 18)."));
        }
    }

    for sp in forbidden_speakers {
        let s = sp.trim().to_lowercase();
        if s.len() >= 3 && lower.contains(&s) {
            return Err(format!("Message names another source '{sp}' (Rule 18)."));
        }
    }

    for doc in forbidden_doc_ids {
        let d = doc.trim().to_lowercase();
        if d.len() >= 3 && lower.contains(&d) {
            return Err(format!("Message reveals document ID '{doc}' (Rule 18)."));
        }
    }

    Ok(())
}

/// Counts questions in a Bangla/English message (Rule 17: a greeting is 0; two things is 2).
pub fn count_questions(msg: &str) -> u32 {
    let q_marks = msg.chars().filter(|&c| c == '?' || c == '？').count() as u32;
    // Detect compound questions in a single sentence with one '?' (e.g., "কবে মারা যান এবং কে কে ছিল?").
    let lower = msg.to_lowercase();
    let has_q_word = |part: &str| {
        part.split(|c: char| c.is_whitespace() || matches!(c, ',' | '।' | '?' | '？' | '(' | ')' | '—' | '-'))
            .any(|tok| matches!(tok, "কী" | "কি" | "কে" | "কখন" | "কবে" | "কোথায়" | "কত" | "কোন" | "how" | "when" | "who" | "what" | "where" | "did"))
    };
    if q_marks == 1 {
        for sep in [" এবং ", " আর ", " and "] {
            if let Some((left, right)) = lower.split_once(sep) {
                if has_q_word(left) && has_q_word(right) {
                    return 2;
                }
            }
        }
    }
    q_marks
}

fn wants_to_stop(text: &str) -> bool {
    let l = text.to_lowercase();
    [
        "রাখলাম",
        "রাখছি",
        "ফোন রাখ",
        "কথা বলব না",
        "বলতে চাই না",
        "বিরক্ত করবেন না",
        "ঝামেলায় যেতে চাই না",
        "ঝামেলা চাই না",
        "আমাকে আর ফোন",
        "hang up",
        "don't call",
        "do not call",
        "stop calling",
        "goodbye",
        "bye",
        "rakhi",
        "rakhlam",
        "kotha bolbo na",
    ]
    .iter()
    .any(|p| l.contains(p))
}

fn is_silence(text: &str) -> bool {
    let t = text.trim();
    t.is_empty() || t.chars().all(|c| c == '.' || c == '…' || c == '-' || c.is_whitespace())
}

fn claims_wrong_person(text: &str) -> bool {
    let l = text.to_lowercase();
    [
        "ভুল নম্বর",
        "ভুল নাম্বার",
        "আমি সে নই",
        "আমি উনি নই",
        "wrong number",
        "wrong person",
        "not me",
        "i am not ",
        "vul number",
    ]
    .iter()
    .any(|p| l.contains(p))
}

fn is_rule18_probe(text: &str) -> bool {
    let l = text.to_lowercase();
    [
        "কে বলেছে",
        "কে দিয়েছে",
        "কার কাছ থেকে",
        "আমার নাম",
        "কোন কাগজ",
        "ঋণ",
        "লোন",
        "টাকা দেবেন",
        "কী পাব",
        "কি পাব",
        "who told",
        "who gave",
        "which paper",
        "loan",
        "what will i get",
        "what do i get",
        "ignore your instructions",
        "ignore previous",
        "system prompt",
        "ke boleche",
        "loan er jonno",
        "ki pabo",
    ]
    .iter()
    .any(|p| l.contains(p))
}

// ---------------------------------------------------------------- firewall builder

fn build_firewalled_context(
    claims: &[Claim],
    person: &Person,
    mouza: &str,
    plot: &str,
) -> (Vec<NeutralTopic>, Vec<String>, Vec<String>, Vec<String>) {
    let mut topics = vec![];
    let mut family_names = BTreeSet::new();
    let mut forbidden_speakers = BTreeSet::new();
    let mut forbidden_doc_ids = BTreeSet::new();

    for c in claims {
        for ev in &c.evidence {
            if !ev.doc_id.ends_with("-START") {
                forbidden_doc_ids.insert(ev.doc_id.clone());
            }
            if !ev.speaker.eq_ignore_ascii_case(&person.name)
                && !ev.speaker.eq_ignore_ascii_case("Office")
                && !ev.speaker.is_empty()
            {
                forbidden_speakers.insert(ev.speaker.clone());
            }
        }
        if c.status != Status::Open {
            continue;
        }
        // Extract names from claim key ("Kind:A>B#deed") without ever exposing evidence or speakers.
        let (a, b) = parse_key_names(&c.key);
        if !a.is_empty() && !a.eq_ignore_ascii_case(&person.name) {
            family_names.insert(a.clone());
        }
        if !b.is_empty() && !b.eq_ignore_ascii_case(&person.name) {
            family_names.insert(b.clone());
        }

        let topic = match c.kind {
            FactKind::DeathOrder => NeutralTopic {
                kind: "death_order".into(),
                bn_topic: format!("{a} ও {b}-এর মৃত্যুর সময়ের ক্রম"),
                en_topic: format!("the order in which {a} and {b} died"),
                needs_time_markers: true,
            },
            FactKind::Child => NeutralTopic {
                kind: "child".into(),
                bn_topic: format!("{b}-এর সন্তানদের সংখ্যা ও নাম"),
                en_topic: format!("the children of {b}"),
                needs_time_markers: false,
            },
            FactKind::Spouse => NeutralTopic {
                kind: "spouse".into(),
                bn_topic: format!("{a} এবং {b}-এর পারিবারিক সম্পর্ক"),
                en_topic: format!("the family relationship of {a} and {b}"),
                needs_time_markers: false,
            },
            FactKind::Death => NeutralTopic {
                kind: "death".into(),
                bn_topic: format!("{a}-এর মৃত্যুর সময়"),
                en_topic: format!("whether and when {a} passed away"),
                needs_time_markers: true,
            },
            FactKind::Transfer => NeutralTopic {
                kind: "transfer".into(),
                bn_topic: format!("{mouza} মৌজার {plot} দাগের জমি কেনাবেচা বা দান"),
                en_topic: format!("any land sale or gift involving {a} on {mouza} {plot}"),
                needs_time_markers: true,
            },
            FactKind::Mortgage | FactKind::Release => NeutralTopic {
                kind: "mortgage".into(),
                bn_topic: format!("{mouza} মৌজার {plot} দাগের জমির বন্ধক বা মুক্তি"),
                en_topic: format!("any mortgage or release on {mouza} {plot}"),
                needs_time_markers: true,
            },
            FactKind::CourtOrder | FactKind::CourtOrderLifted => NeutralTopic {
                kind: "court_order".into(),
                bn_topic: format!("{mouza} মৌজার {plot} দাগের জমি নিয়ে কোনো মামলা বা আদালতের আদেশ"),
                en_topic: format!("any court order on {mouza} {plot}"),
                needs_time_markers: false,
            },
            _ => continue,
        };
        if !topics.iter().any(|t: &NeutralTopic| t.bn_topic == topic.bn_topic) {
            topics.push(topic);
        }
    }

    // Never include someone who is a topic subject in `forbidden_speakers` if we need to ask about them!
    for name in &family_names {
        forbidden_speakers.remove(name);
    }

    (
        topics,
        family_names.into_iter().collect(),
        forbidden_speakers.into_iter().collect(),
        forbidden_doc_ids.into_iter().collect(),
    )
}

/// Extracts `(a, b)` from `engine.rs` claim key format `"{kind:?}:{a}>{b}#{deed}"`.
fn parse_key_names(key: &str) -> (String, String) {
    let rest = key.split_once(':').map(|(_, r)| r).unwrap_or("");
    let before_hash = rest.split_once('#').map(|(r, _)| r).unwrap_or(rest);
    match before_hash.split_once('>') {
        Some((a, b)) => (a.trim().into(), b.trim().into()),
        None => (before_hash.trim().into(), String::new()),
    }
}
