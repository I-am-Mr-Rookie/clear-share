//! The server over real HTTP, with a stand-in for the AI service that reads a tiny grammar:
//! `SALE <decimals> <year>`, `MORTGAGE <decimals> <year>`, `NOTHING`, `SLOW`, and `FAIL` (the
//! first request that covers that paper is refused).
//! Each test uses its own plot, so no test meets another's stored answers.

use super::{App, MODEL, router};
use crate::ai::Ai;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

const OFFICE: &str = "Sub-Registry Office (sent straight to the branch)";

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("clear-share-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

async fn fake_answer(body: axum::Json<Value>) -> Response {
    static REFUSED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);
    // The second reading, which has nothing to say about these papers.
    if body["messages"][0]["content"]
        .as_str()
        .is_some_and(|s| s.starts_with("You are a careful bank credit officer"))
    {
        return axum::Json(json!({"choices": [{"message": {"content": "{\"files\": []}"}}]})).into_response();
    }
    let content = body["messages"][1]["content"].as_array().unwrap();
    let user = content[0]["text"].as_str().unwrap();
    if let Some((_, circular)) = user.split_once("Circular text:\n") {
        let change = json!({"change": {"type": "set_loan_percent", "value": circular.trim().parse::<f64>().unwrap()}});
        let answer = json!({"status": "exact", "understood": "A new rate", "readings": [{"label": "one", "changes": [change]}]});
        return axum::Json(json!({"choices": [{"message": {"content": answer.to_string()}}]})).into_response();
    }
    let fact = |kind: &str, quote: &str| json!({"doc_id": "x", "file_id": "F1", "kind": kind, "quote": quote, "speaker": "Office", "speaker_is_office": true});
    let refused = || (StatusCode::UNAUTHORIZED, axum::Json(json!({"error": {"message": "test refusal"}}))).into_response();
    // Only the papers this request is for: all of the first ones, or the one after "NEW PAPER".
    let asked = user.split_once("NEW PAPER").map_or(user, |(_, new)| new);
    let mut facts = vec![];
    if asked.len() == user.len() {
        let mut start = fact("start_share", "Karim owned it all");
        start["doc_id"] = json!("F1-START");
        start["a"] = json!("Karim");
        start["share"] = json!("all");
        facts.push(start);
    }
    let mut transcripts = json!({});
    let mut unreadable = json!({});
    for paper in asked.split("PAPER ").skip(1).filter(|p| p.contains("typed text: ")) {
        let doc = paper.lines().next().unwrap();
        let text = paper.split_once("typed text: ").unwrap().1.lines().next().unwrap();
        let words: Vec<&str> = text.split_whitespace().collect();
        if words.contains(&"FAIL") && REFUSED.lock().unwrap().insert(user.to_string()) {
            return refused();
        }
        if words.contains(&"SLOW") {
            tokio::time::sleep(Duration::from_millis(1800)).await;
        }
        facts.extend(words.windows(3).filter(|w| w[0] == "SALE" || w[0] == "MORTGAGE").map(|w| {
            let mut f = fact(if w[0] == "SALE" { "transfer" } else { "mortgage" }, text);
            f["doc_id"] = json!(doc);
            f["a"] = json!("Karim");
            f["b"] = json!(if w[0] == "SALE" { "Jamal" } else { "Padma Bank" });
            f["decimals"] = json!(w[1].parse::<f64>().unwrap());
            f["date"] = json!(w[2]);
            f["registered"] = json!("yes");
            f
        }));
        if paper.contains("photo: attached") {
            transcripts[doc] = json!(text);
            if words.contains(&"BLURRED") && image_is(&content[1], &[0xff, 0xd8, 0xff, 0x00]) {
                unreadable[doc] = json!("the date");
            }
        }
    }
    let transcript = transcripts.as_object().unwrap().values().next().cloned();
    let answer = json!({"facts": facts, "transcripts": transcripts, "transcript": transcript, "unreadable": unreadable});
    axum::Json(json!({"choices": [{"message": {"content": answer.to_string()}}]})).into_response()
}

fn image_is(content: &Value, bytes: &[u8]) -> bool {
    let data = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, bytes);
    content["image_url"]["url"].as_str().is_some_and(|url| url.ends_with(&data))
}

/// Starts the stand-in once and points every `Ai` made afterwards at it.
fn fake_ai() -> Ai {
    static STARTED: LazyLock<()> = LazyLock::new(|| {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        // SAFETY: every test comes through here before it reads the environment.
        unsafe {
            std::env::set_var("AI_URL", url);
            std::env::set_var("CACHE_DIR", scratch("cache"));
        }
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            runtime.block_on(async {
                let listener = tokio::net::TcpListener::from_std(listener).unwrap();
                axum::serve(listener, axum::Router::new().route("/chat/completions", post(fake_answer))).await.unwrap();
            });
        });
    });
    LazyLock::force(&STARTED);
    Ai::new(MODEL, None)
}

struct Server {
    base: String,
    http: reqwest::Client,
}

impl Server {
    async fn start(dir: &Path) -> Server {
        let app = App::open(dir.to_path_buf(), dir.join("web"), fake_ai()).unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, router(app)).await.unwrap() });
        Server {
            base,
            http: reqwest::Client::new(),
        }
    }

    async fn read(response: reqwest::Response) -> (u16, Value) {
        let status = response.status().as_u16();
        (status, response.json().await.expect("a JSON answer"))
    }

    async fn get(&self, path: &str) -> (u16, Value) {
        Self::read(self.http.get(format!("{}{path}", self.base)).send().await.unwrap()).await
    }

    async fn post(&self, path: &str, body: Value) -> (u16, Value) {
        Self::read(self.http.post(format!("{}{path}", self.base)).json(&body).send().await.unwrap()).await
    }

    async fn patch(&self, path: &str, body: Value) -> (u16, Value) {
        Self::read(self.http.patch(format!("{}{path}", self.base)).json(&body).send().await.unwrap()).await
    }

    async fn form(&self, path: &str, fields: &[(&str, &[u8])]) -> (u16, Value) {
        let mut body = vec![];
        for (name, value) in fields {
            write!(body, "--XyZ\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"f\"\r\n\r\n").unwrap();
            body.extend_from_slice(value);
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(b"--XyZ--\r\n");
        let request = self.http.post(format!("{}{path}", self.base)).header("content-type", "multipart/form-data; boundary=XyZ");
        Self::read(request.body(body).send().await.unwrap()).await
    }

    /// Waits until nothing is being read.
    async fn settled(&self, id: &str) -> Value {
        for _ in 0..300 {
            let (_, state) = self.get(&format!("/api/desks/{id}")).await;
            if state["reading"] == json!([]) {
                return state;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the desk was never read");
    }

    async fn upload(&self, plot: &str, papers: &[&str]) -> (String, Value) {
        let (status, answer) = self.form("/api/desks", &[("desk", &desk_zip(plot, papers))]).await;
        assert_eq!(status, 200, "{answer}");
        let id = answer["id"].as_str().unwrap().to_string();
        let state = self.settled(&id).await;
        (id, state)
    }

    async fn add(&self, id: &str, text: &str) -> Value {
        let fields: [(&str, &[u8]); 4] = [
            ("given_by", OFFICE.as_bytes()),
            ("received_on", b"2026-12-27"),
            ("kind", b"Deed"),
            ("text", text.as_bytes()),
        ];
        let (status, state) = self.form(&format!("/api/desks/{id}/papers"), &fields).await;
        assert_eq!(status, 200, "{state}");
        state
    }
}

fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
    for (name, data) in entries {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// 100 decimals at Tk 1,000: the limit is Tk 500 a clear decimal. The first paper has a photo.
fn desk_zip(plot: &str, papers: &[&str]) -> Vec<u8> {
    let documents: Vec<Value> = papers
        .iter()
        .enumerate()
        .map(|(i, text)| {
            json!({"doc_id": format!("P-{}", i + 1), "file_id": "F1", "received_on": "2026-12-19", "given_by": OFFICE,
                   "kind": "Deed", "typed_text": text, "photo": (i == 0).then_some("photos/one.jpg")})
        })
        .collect();
    let desk = json!({
        "desk_id": "T", "week_starts": "2026-12-27", "assistant_days": 5, "calls_allowed": 3, "questions_per_call": 6,
        "files": [{"file_id": "F1", "borrower": "Karim", "mouza": "Testpur", "plot": plot, "area_decimals": 100, "price_per_decimal": 1000,
                   "requested": 1000000, "decide_by_day": 5, "starting_record": "Karim owned it all",
                   "checks": [{"check_id": "F1-K1", "what": "Search", "days": 1, "fee": 100}]}],
        "documents": documents,
    });
    zip_of(&[("desk_T/desk.json", desk.to_string().as_bytes()), ("desk_T/photos/one.jpg", &[0xff, 0xd8, 0xff, 0x00])])
}

fn file(state: &Value) -> (&str, &Value) {
    let file = &state["files"][0];
    (file["decision"].as_str().unwrap(), &file["result"]["safe_amount"])
}

#[tokio::test]
async fn upload_reads_the_desk_and_bad_requests_change_nothing() {
    let dir = scratch("upload");
    std::fs::create_dir_all(dir.join("web")).unwrap();
    std::fs::write(dir.join("web/index.html"), "<p>page</p>").unwrap();
    let server = Server::start(&dir).await;

    let (id, state) = server.upload("upload", &["SALE 20 2010"]).await;
    assert_eq!(file(&state), ("LEND", &json!(40_000)));
    assert_eq!((&state["read"], &state["total"], &state["history"]), (&json!(1), &json!(1), &json!([])));
    assert_eq!(state["papers"][0]["transcript"], "SALE 20 2010");
    let url = state["papers"][0]["photo_url"].as_str().unwrap();
    let photo = server.http.get(format!("{}{url}", server.base)).send().await.unwrap();
    assert_eq!((photo.status().as_u16(), photo.bytes().await.unwrap().len()), (200, 4));
    let (_, export) = server.get(&format!("/api/desks/{id}/decisions.json")).await;
    assert_eq!(
        (&export["files"][0]["safe_amount"], &export["files"][0]["documents_used"]),
        (&json!(40_000), &json!(["P-1"]))
    );

    let big = vec![0u8; super::upload::MAX_BYTES + 1];
    let bomb = zip_of(&[("d/desk.json", b"{}"), ("d/photos/big", &big)]);
    let refused: [(&[u8], u16, &str); 6] = [
        (b"not a zip", 400, "not a zip"),
        (&zip_of(&[("d/../../desk.json", b"{}")]), 400, "outside"),
        (&zip_of(&[("a/desk.json", b"{}"), ("b/desk.json", b"{}")]), 400, "one folder"),
        (&zip_of(&[("desk.json", b"{}")]), 400, "one folder"),
        (&bomb, 400, "30 MB"),
        (&big, 413, "30 MB"),
    ];
    for (zip, status, words) in refused {
        let (got, answer) = server.form("/api/desks", &[("desk", zip)]).await;
        assert!(got == status && answer["error"].as_str().is_some_and(|e| e.contains(words)), "{got} {answer}");
    }
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "only the good desk and the web folder");

    for (status, (got, answer)) in [
        (404, server.get("/api/desks/nothing").await),
        (404, server.get("/api/nothing").await),
        (400, server.post(&format!("/api/desks/{id}/day"), json!({"day": "soon"})).await),
        (400, server.post(&format!("/api/desks/{id}/day"), json!({"day": 9})).await),
        (404, server.post(&format!("/api/desks/{id}/checks/no"), json!({"status": "back"})).await),
        (400, server.post(&format!("/api/desks/{id}/circulars"), json!({"from": "x", "text": " "})).await),
        (404, server.post(&format!("/api/desks/{id}/calls"), json!({"person_id": "x"})).await),
    ] {
        assert!(got == status && answer["error"].is_string(), "{got} {answer}");
    }
    assert_eq!(server.get(&format!("/api/desks/{id}")).await.1, state);
    let page = server.http.get(format!("{}/call/abc", server.base)).send().await.unwrap();
    assert_eq!(page.text().await.unwrap(), "<p>page</p>");
    assert_eq!(server.get("/health").await.1["ok"], true);
}

#[tokio::test]
async fn an_unread_paper_leaves_files_pending_until_it_is_read() {
    let server = Server::start(&scratch("retry")).await;
    let (id, _) = server.upload("retry", &["SALE 20 2010"]).await;
    server.add(&id, "MORTGAGE 10 2012 FAIL").await;
    let state = server.settled(&id).await;
    let doc = state["papers"][1]["doc_id"].clone();
    assert_eq!(file(&state), ("PENDING", &Value::Null));
    assert_eq!(state["files"][0]["result"], Value::Null);
    assert_eq!((&state["read"], &state["total"]), (&json!(1), &json!(2)));
    assert_eq!((&state["unread"][0]["doc_id"], &state["unread"][0]["may_affect"]), (&doc, &json!(["F1"])));
    let (_, export) = server.get(&format!("/api/desks/{id}/decisions.json")).await;
    assert_eq!((&export["unread_documents"], &export["files"][0]["safe_amount"]), (&json!([doc]), &Value::Null));

    let (status, _) = server.post(&format!("/api/desks/{id}/papers/{}/retry", doc.as_str().unwrap()), json!({})).await;
    assert_eq!(status, 200);
    let state = server.settled(&id).await;
    assert_eq!(file(&state), ("LEND", &json!(35_000)));
    assert_eq!(state["unread"], json!([]));
    let change = &state["history"][0]["changes"][0];
    assert_eq!((&change["from"]["safe_amount"], &change["to"]["safe_amount"]), (&json!(40_000), &json!(35_000)));
    assert_eq!(change["because"], "MORTGAGE 10 2012 FAIL");
}

#[tokio::test]
async fn the_assistant_is_busy_until_a_check_is_over() {
    let server = Server::start(&scratch("busy")).await;
    let (id, _) = server.upload("busy", &["SALE 20 2010"]).await;
    let state = server.post(&format!("/api/desks/{id}/day"), json!({"day": 1})).await.1;
    let days = state["files"][0]["checks"][0]["days"].as_u64().unwrap();
    let check = async |status: &str| server.post(&format!("/api/desks/{id}/checks/F1-K1"), json!({"status": status})).await;
    server.post(&format!("/api/desks/{id}/day"), json!({"day": 6})).await;
    assert_eq!(check("started").await.0, 400);
    server.post(&format!("/api/desks/{id}/day"), json!({"day": 5})).await;
    assert_eq!(check("started").await.0, 200);

    // Back without anyone saying it had started: its days are still gone.
    server.post(&format!("/api/desks/{id}/reset"), json!({})).await;
    server.settled(&id).await;
    assert_eq!(check("back").await.0, 200);
    let (status, refusal) = check("started").await;
    assert_eq!(status, 400);
    assert!(refusal["error"].as_str().unwrap().contains(&format!("start on day {}", days + 1)), "{refusal}");
}

#[tokio::test]
async fn a_circular_shown_before_a_new_paper_must_be_shown_again() {
    let server = Server::start(&scratch("stale")).await;
    let (id, _) = server.upload("stale", &["SALE 20 2010"]).await;
    let circulars = format!("/api/desks/{id}/circulars");
    let show = async || server.post(&circulars, json!({"from": "Head Office", "text": "25"})).await.1;
    let accept = async |shown: &Value| server.post(&format!("{circulars}/{}/accept", shown["circular_id"].as_str().unwrap()), json!({})).await;

    let shown = show().await;
    assert_eq!(shown["changes"][0]["after"]["safe_amount"], 20_000, "{shown}");
    server.add(&id, "SALE 10 2011").await;
    server.settled(&id).await;
    assert_eq!(accept(&shown).await.0, 409);
    assert_eq!(accept(&show().await).await.0, 200);
    assert_eq!(file(&server.settled(&id).await), ("LEND", &json!(17_000)));
}

#[tokio::test]
async fn a_blurred_photo_keeps_files_pending_until_a_clearer_one_comes() {
    let server = Server::start(&scratch("blurred")).await;
    let (id, state) = server.upload("blurred", &["SALE 20 2010 BLURRED", "MORTGAGE 10 2012"]).await;
    assert_eq!(file(&state), ("PENDING", &Value::Null));
    assert_eq!(state["unread"][0]["doc_id"], "P-1");
    assert_eq!(state["unread"].as_array().unwrap().len(), 1);

    let photo: [(&str, &[u8]); 1] = [("photo", &[0xff, 0xd8, 0xff, 0x01])];
    assert_eq!(server.form(&format!("/api/desks/{id}/papers/P-1/photo"), &photo).await.0, 200);
    assert_eq!(file(&server.settled(&id).await), ("LEND", &json!(35_000)));

    server.post(&format!("/api/desks/{id}/reset"), json!({})).await;
    assert_eq!(file(&server.settled(&id).await), ("PENDING", &Value::Null));
}

#[tokio::test]
async fn a_failed_request_over_every_paper_leaves_them_all_unread() {
    let server = Server::start(&scratch("all")).await;
    let (id, state) = server.upload("all", &["SALE 20 2010", "NOTHING FAIL"]).await;
    assert_eq!(file(&state), ("PENDING", &Value::Null));
    let unread: Vec<&Value> = state["unread"].as_array().unwrap().iter().map(|u| &u["doc_id"]).collect();
    assert_eq!(unread, [&json!("P-1"), &json!("P-2")]);
    server.post(&format!("/api/desks/{id}/papers/P-2/retry"), json!({})).await;
    assert_eq!(file(&server.settled(&id).await), ("LEND", &json!(40_000)));
}

#[tokio::test]
async fn the_order_papers_arrive_in_does_not_change_the_figures() {
    let server = Server::start(&scratch("order")).await;
    let papers = ["SALE 20 2010", "MORTGAGE 10 2012", "SALE 5 2014"];
    let mut seen = vec![];
    for order in [[0, 1, 2], [2, 0, 1], [1, 2, 0]] {
        let (id, _) = server.upload("order", &["NOTHING"]).await;
        for i in order {
            server.add(&id, papers[i]).await;
        }
        let state = server.settled(&id).await;
        let mut ids: Vec<String> = state["papers"].as_array().unwrap().iter().map(|p| p["doc_id"].to_string()).collect();
        ids.sort();
        seen.push((state["files"][0]["result"].clone(), ids));
    }
    assert_eq!(seen[0].0["safe_amount"], 32_000);
    assert!(seen.iter().all(|s| *s == seen[0]), "{seen:#?}");
}

#[tokio::test]
async fn a_correction_is_recorded_and_reset_undoes_everything() {
    let server = Server::start(&scratch("correct")).await;
    let (id, uploaded) = server.upload("correct", &["SALE 20 2010"]).await;

    let state = server.add(&id, "NOTHING").await;
    assert_eq!(file(&state), ("LEND", &json!(40_000)));
    assert_eq!(state["history"][0]["changes"], json!([]), "no figure changed, so no file is listed");

    let fact = state["papers"][0]["facts"][0]["id"].as_str().unwrap().to_string();
    for bad in [json!({}), json!({"nonsense": 1}), json!({"decimals": "many"}), json!({"file_id": "F9"}), json!({"id": "x"})] {
        let (status, answer) = server.patch(&format!("/api/desks/{id}/facts/{fact}"), bad).await;
        assert!(status == 400 && answer["error"].is_string(), "{status} {answer}");
    }
    let (_, state) = server.patch(&format!("/api/desks/{id}/facts/{fact}"), json!({"decimals": 30})).await;
    assert_eq!(file(&state), ("LEND", &json!(35_000)));
    assert_eq!(state["papers"][0]["facts"][0]["corrected_by"], "Nasrin");
    let entry = &state["history"][1];
    assert!(entry["what"].as_str().unwrap().contains("corrected by Nasrin"), "{entry}");
    let change = &entry["changes"][0];
    assert_eq!(
        (&change["from"]["safe_amount"], &change["to"]["safe_amount"], &change["because"]),
        (&json!(40_000), &json!(35_000), &json!("SALE 20 2010"))
    );

    let (_, state) = server.patch(&format!("/api/desks/{id}/facts/{fact}"), json!({"removed": true})).await;
    assert_eq!(file(&state), ("LEND", &json!(50_000)));

    server.patch(&format!("/api/desks/{id}/facts/{fact}"), json!({"removed": false, "decimals": 1e300})).await;
    server.patch(&format!("/api/desks/{id}/facts/{}", "F1-START.1"), json!({"decimals": 1e300})).await;
    server.settled(&id).await;
    server.post(&format!("/api/desks/{id}/day"), json!({"day": 3})).await;
    server.post(&format!("/api/desks/{id}/checks/F1-K1"), json!({"status": "started"})).await;
    let (_, state) = server.post(&format!("/api/desks/{id}/reset"), json!({})).await;
    assert_eq!(state, uploaded);
}

#[tokio::test]
async fn a_restart_loses_nothing_and_finishes_what_it_was_reading() {
    let dir = scratch("restart");
    let server = Server::start(&dir).await;
    let (id, _) = server.upload("restart", &["SALE 20 2010"]).await;
    server.add(&id, "MORTGAGE 10 2012").await;
    server.post(&format!("/api/desks/{id}/day"), json!({"day": 2})).await;
    let before = server.settled(&id).await;
    assert_eq!(Server::start(&dir).await.settled(&id).await, before);

    // As if the process had stopped before the last reading landed.
    let mut record = crate::store::load_all(&dir).unwrap().remove(0);
    record.version += 1;
    crate::store::save(&dir, &record).unwrap();
    let after = Server::start(&dir).await.settled(&id).await;
    assert_eq!(file(&after), ("LEND", &json!(35_000)));
    assert_eq!(after["history"], before["history"]);
}

#[tokio::test]
async fn the_failure_switch_breaks_the_next_real_request_only() {
    let server = Server::start(&scratch("switch")).await;
    let (id, state) = server.upload("switch", &["SALE 20 2010"]).await;
    assert_eq!(server.post(&format!("/api/desks/{id}/fail-next"), json!({})).await.1, json!({"armed": true}));
    // A correction asks the AI nothing new, so the switch stays armed.
    let fact = state["papers"][0]["facts"][0]["id"].as_str().unwrap().to_string();
    let (_, state) = server.patch(&format!("/api/desks/{id}/facts/{fact}"), json!({"decimals": 20})).await;
    assert_eq!(state["unread"], json!([]));

    let state = server.add(&id, "MORTGAGE 10 2012").await;
    let doc = state["papers"][1]["doc_id"].as_str().unwrap().to_string();
    assert_eq!(file(&state).0, "PENDING");
    let state = server.settled(&id).await;
    assert_eq!((file(&state).0, &state["unread"][0]["doc_id"]), ("PENDING", &json!(doc)));
    assert_eq!(state["unread"].as_array().unwrap().len(), 1);
    assert_eq!(state["unread"][0]["reason"], "The AI service could not be reached");

    server.post(&format!("/api/desks/{id}/papers/{doc}/retry"), json!({})).await;
    assert_eq!(file(&server.settled(&id).await), ("LEND", &json!(35_000)));
}

#[tokio::test]
async fn a_reading_overtaken_by_a_newer_change_is_dropped() {
    let server = Server::start(&scratch("overtaken")).await;
    let (id, _) = server.upload("overtaken", &["SALE 20 2010"]).await;
    let state = server.add(&id, "MORTGAGE 10 2012 SLOW").await;
    assert_eq!(file(&state).0, "PENDING");
    assert_eq!(state["reading"].as_array().unwrap().len(), 1);
    server.add(&id, "SALE 5 2014").await;
    let state = server.settled(&id).await;
    assert_eq!(file(&state), ("LEND", &json!(32_000)));
    // The older reading finishes later and must not replace the newer one.
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert_eq!(server.settled(&id).await, state);
    assert_eq!(state["history"].as_array().unwrap().len(), 1);
}
