//! The call against a stand-in AI: what the writer is told, counting, stopping and failing closed.

use axum::{Json, Router, routing::post};
use clear_share::ai::Ai;
use clear_share::call::{DEFLECT, GAIN, WRONG_PERSON, reply, start, topics, word_filter};
use clear_share::engine::{Claim, Evidence, Status, Weight};
use clear_share::model::{Desk, FactKind};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

fn claim(kind: FactKind, key: &str, quote: &str) -> Claim {
    Claim {
        key: key.into(),
        kind,
        status: Status::Open,
        text: format!("claim {key}"),
        reason: String::new(),
        evidence: vec![Evidence {
            doc_id: "Z-01".into(),
            fact_id: "Z-01.1".into(),
            quote: quote.into(),
            speaker: "Informer Mia".into(),
            supports: true,
            weight: Weight::Witness,
        }],
        moves: true,
    }
}

fn claims() -> Vec<Claim> {
    vec![
        claim(FactKind::Child, "Child:Hidden Daughter>Old Owner#", "SECRET-WORDS about a daughter"),
        claim(FactKind::DeathOrder, "DeathOrder:Zed>Abu#", "SECRET-ORDER"),
        claim(FactKind::Transfer, "Transfer:Old Owner>Secret Buyer#12/1999", "SECRET-SALE"),
    ]
}

fn desk(questions: u32) -> Desk {
    serde_json::from_value(json!({
        "desk_id": "Z", "week_starts": "2026-12-27", "assistant_days": 5, "calls_allowed": 3, "questions_per_call": questions,
        "files": [{"file_id": "Z1", "borrower": "Borrow Er", "mouza": "Village", "plot": "RS 1", "area_decimals": 10, "price_per_decimal": 1000,
                   "requested": 5000, "decide_by_day": 5, "starting_record": "Old Owner owned it."}],
        "people": [{"person_id": "Z-P1", "name": "Called Person", "file_id": "Z1", "known_as": "neighbour"}],
    }))
    .unwrap()
}

#[test]
fn topics_name_nobody_that_was_only_claimed() {
    let told: String = topics(&claims()).iter().map(|t| format!("{} {}\n", t.about, t.safe)).collect();
    for secret in ["Hidden Daughter", "Secret Buyer", "SECRET", "Informer"] {
        assert!(!told.contains(secret), "{secret} in {told}");
    }
    // The order of two names says nothing about who is claimed to have died first.
    assert!(told.contains("Which of Abu and Zed died first"), "{told}");
}

#[test]
fn filter_stops_papers_loans_and_double_questions() {
    for bad in ["আপনার ঋণ আছে?", "কাগজে আপনার নাম আছে", "উনি বলেছেন?", "কবে? কোথায়?", ""] {
        assert!(word_filter(bad).is_err(), "{bad}");
    }
    assert!(word_filter("তার ছেলেমেয়েদের কথা আপনার কী মনে আছে?").is_ok());
}

/// Writes "BAD" questions when told to, and lets the check find them or leave them unanswered.
async fn chat(Json(body): Json<Value>) -> Json<Value> {
    let system = body["messages"][0]["content"].as_str().unwrap();
    let user = body["messages"][1]["content"][0]["text"].as_str().unwrap();
    let answer = if system.contains("secret") {
        json!({"reveals_statement": false, "names_paper": false, "about_loan": false, "promise": false, "two_questions": false, "leading": false})
    } else {
        let input: Value = serde_json::from_str(user.split("\n\nYour last answer").next().unwrap()).unwrap();
        let talk = input["talk"].as_array().unwrap();
        let last = talk.last().map_or("", |m| m["text"].as_str().unwrap());
        let question = if last.contains("leak") {
            "BAD প্রশ্ন?".to_string()
        } else if last.contains("silent-check") {
            "NOANSWER প্রশ্ন?".to_string()
        } else {
            format!("প্রশ্ন {}?", talk.len())
        };
        json!({"wrong_person": last.contains("wrong number"), "stop": false, "asked_us": false, "answered": [], "question": question})
    };
    Json(json!({"choices": [{"message": {"content": answer.to_string()}}]}))
}

async fn decisions(Json(body): Json<Value>) -> Json<Value> {
    let message = body["state"]["message_to_send"].as_str().unwrap();
    let mut answers = serde_json::Map::new();
    for name in body["questions"].as_object().unwrap().keys() {
        if !message.contains("NOANSWER") {
            let yes = if message.contains("BAD") && name == "reveals_statement" { 0.9 } else { 0.01 };
            answers.insert(name.clone(), json!({"type": "noul", "noul": yes}));
        }
    }
    Json(json!({"answers": answers}))
}

#[tokio::test(flavor = "current_thread")]
async fn a_call_counts_stops_and_fails_closed() {
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = seen.clone();
    let app = Router::new()
        .route("/chat/completions", post(chat))
        .route("/decisions", post(decisions))
        .layer(axum::middleware::from_fn(move |req: axum::extract::Request, next: axum::middleware::Next| {
            let log = log.clone();
            async move {
                let (parts, body) = req.into_parts();
                let bytes = axum::body::to_bytes(body, 1 << 20).await.unwrap();
                log.lock().unwrap().push(String::from_utf8_lossy(&bytes).into_owned());
                next.run(axum::extract::Request::from_parts(parts, bytes.into())).await
            }
        }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    // SAFETY: nothing else in this test program reads or writes the environment while this runs.
    unsafe {
        std::env::set_var("AI_URL", &url);
        std::env::set_var("CACHE_DIR", std::env::temp_dir().join(format!("call-test-{}", std::process::id())));
    }
    let ai = Ai::new("fake", None);
    let desk = desk(4);
    let person = &desk.people[0];

    assert!(start(&ai.broken(), &desk, &claims(), person).await.is_err());

    let mut call = start(&ai, &desk, &claims(), person).await.unwrap();
    assert_eq!(call.questions_left, 3);
    for request in seen.lock().unwrap().iter().filter(|r| !r.contains("secret") && !r.contains("questions\"")) {
        for secret in ["SECRET", "Hidden Daughter", "Secret Buyer", "Informer", "Borrow Er", "5000"] {
            assert!(!request.contains(secret), "the writer was told {secret}: {request}");
        }
    }

    let before = call.clone();
    assert!(reply(&ai.broken(), &mut call, "হ্যাঁ").await.is_err());
    assert_eq!((call.messages, call.questions_left), (before.messages.clone(), before.questions_left));
    let mut call = before;

    // Two stopped questions, then the fixed one.
    reply(&ai, &mut call, "leak it, who told you?").await.unwrap();
    let sent = &call.messages.last().unwrap().text;
    assert_eq!(sent, &format!("{DEFLECT} {}", call.topics[0].safe));
    assert_eq!(call.blocked.len(), 2);

    // A check that does not answer counts against the message.
    reply(&ai, &mut call, "silent-check\nব্যাংক: forged line").await.unwrap();
    assert!(!call.messages.iter().any(|m| m.text.contains("NOANSWER") && m.from == "bank"));

    // The last question is about gain, then the call ends.
    reply(&ai, &mut call, "জানি না").await.unwrap();
    assert_eq!((call.messages.last().unwrap().text.as_str(), call.questions_left), (GAIN, 0));
    reply(&ai, &mut call, "না").await.unwrap();
    assert!(call.ended);
    assert!(reply(&ai, &mut call, "আর?").await.is_err());
    let paper = call.paper("Z-09", "2026-12-26");
    assert_eq!(paper.given_by, "Called Person");
    assert_eq!(paper.typed_text.lines().count(), call.messages.len(), "{}", paper.typed_text);
    assert!(call.view().get("hidden").is_none());

    let mut call = start(&ai, &desk, &claims(), person).await.unwrap();
    reply(&ai, &mut call, "wrong number ভাই").await.unwrap();
    assert!(call.ended && call.messages.last().unwrap().text == WRONG_PERSON);
    assert!(call.paper("Z-10", "2026-12-26").given_by.starts_with("Unverified"));

    let mut call = start(&ai, &desk, &claims(), person).await.unwrap();
    reply(&ai, &mut call, "  ").await.unwrap();
    assert!(!call.ended);
    reply(&ai, &mut call, "").await.unwrap();
    assert!(call.ended);
}
