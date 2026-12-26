//! Integration tests for the R2 desk server using a local fake AI server.

use crate::ai::Ai;
use crate::server::{AppState, router};
use crate::store::Store;
use axum::Router;
use axum::routing::post;
use axum::{Json, extract::State as AxState};
use serde_json::{Value, json};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use tokio::net::TcpListener;
use zip::write::SimpleFileOptions;

static MOCK_AI_URL: OnceLock<String> = OnceLock::new();

fn ensure_mock_ai() -> String {
    MOCK_AI_URL
        .get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let rt = tokio::runtime::Runtime::new().unwrap();
                rt.block_on(async move {
                    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
                    let addr = listener.local_addr().unwrap();
                    let url = format!("http://{addr}/v1");
                    let app = Router::new()
                        .route("/v1/chat/completions", post(mock_chat))
                        .with_state(Arc::new(()));
                    let _ = tx.send(url);
                    let _ = axum::serve(listener, app).await;
                });
            });
            let url = rx.recv().unwrap();
            let cache_dir = temp_dir("shared_cache");
            unsafe {
                std::env::set_var("AI_URL", &url);
                std::env::set_var("OPENROUTER_API_KEY", "test-key");
                std::env::set_var("CACHE_DIR", cache_dir.to_str().unwrap());
            }
            url
        })
        .clone()
}

async fn mock_chat(AxState(_): AxState<Arc<()>>, Json(body): Json<Value>) -> Json<Value> {
    let user_text = body["messages"][1]["content"][0]["text"]
        .as_str()
        .unwrap_or("");

    let content = if user_text.contains("FACTS\n") {
        json!({"names": {}, "retractions": {}}).to_string()
    } else if user_text.contains("There is no paper here.") {
        json!({
            "facts": [{
                "doc_id": "F1-START",
                "file_id": "F1",
                "kind": "start_share",
                "quote": "On 1 January 1990 Rahim owned the whole plot (16 annas).",
                "speaker": "Starting record",
                "speaker_is_office": true,
                "firsthand": true,
                "a": "Rahim",
                "share": "16-0-0-0",
                "date": "1990-01-01"
            }]
        })
        .to_string()
    } else if user_text.contains("PAPER T-01") {
        json!({
            "facts": [{
                "file_id": "F1",
                "kind": "death",
                "quote": "Rahim died on 10/05/2010.",
                "speaker": "Union Parishad",
                "speaker_is_office": true,
                "firsthand": true,
                "a": "Rahim",
                "date": "2010-05-10"
            }, {
                "file_id": "F1",
                "kind": "child",
                "quote": "Only son Karim.",
                "speaker": "Union Parishad",
                "speaker_is_office": true,
                "firsthand": true,
                "a": "Karim",
                "b": "Rahim",
                "sex": "m"
            }, {
                "file_id": "F1",
                "kind": "children_complete",
                "quote": "Only son Karim.",
                "speaker": "Union Parishad",
                "speaker_is_office": true,
                "firsthand": true,
                "a": "Rahim"
            }]
        })
        .to_string()
    } else if user_text.contains("Sale deed 101") {
        json!({
            "facts": [{
                "file_id": "F1",
                "kind": "transfer",
                "quote": "Sale deed 101: Karim sold 10 decimals to outsider.",
                "speaker": "Sub-Registry",
                "speaker_is_office": true,
                "firsthand": true,
                "a": "Karim",
                "b": "Outsider",
                "decimals": 10.0,
                "deed_no": "101/2015",
                "date": "2015-03-01",
                "registered": "2015-03-02"
            }]
        })
        .to_string()
    } else if user_text.contains("Mortgage 202") {
        json!({
            "facts": [{
                "file_id": "F1",
                "kind": "mortgage",
                "quote": "Mortgage 202: Karim mortgaged 5 decimals to Sonali Bank.",
                "speaker": "Sub-Registry",
                "speaker_is_office": true,
                "firsthand": true,
                "a": "Karim",
                "b": "Sonali Bank",
                "decimals": 5.0,
                "deed_no": "202/2018",
                "loan_no": "L-202",
                "date": "2018-06-01",
                "registered": "2018-06-01"
            }]
        })
        .to_string()
    } else if user_text.contains("Release 303") {
        json!({
            "facts": [{
                "file_id": "F1",
                "kind": "release",
                "quote": "Release 303: Mortgage 202/2018 was released.",
                "speaker": "Sonali Bank",
                "speaker_is_office": true,
                "firsthand": true,
                "a": "Karim",
                "b": "Sonali Bank",
                "deed_no": "202/2018",
                "loan_no": "L-202",
                "date": "2022-01-10",
                "registered": "2022-01-10"
            }]
        })
        .to_string()
    } else {
        json!({"facts": []}).to_string()
    };

    Json(json!({
        "choices": [{
            "finish_reason": "stop",
            "message": { "content": content }
        }],
        "usage": { "cost": 0.0 }
    }))
}

fn temp_dir(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("clear_share_test_{name}_{nanos}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn make_test_zip() -> Vec<u8> {
    let desk = json!({
        "desk_id": "T",
        "week_starts": "2026-12-27",
        "assistant_days": 5,
        "calls_allowed": 2,
        "questions_per_call": 5,
        "files": [{
            "file_id": "F1",
            "borrower": "Karim",
            "mouza": "Shibpur",
            "plot": "RS 10",
            "area_decimals": 40.0,
            "price_per_decimal": 10000.0,
            "requested": 250000,
            "decide_by_day": 5,
            "starting_record": "On 1 January 1990 Rahim owned the whole plot (16 annas).",
            "checks": []
        }],
        "people": [],
        "documents": [{
            "doc_id": "T-01",
            "file_id": "F1",
            "received_on": "2026-12-20",
            "given_by": "Union Parishad (sent straight to the branch)",
            "kind": "Death and family register",
            "typed_text": "Rahim died on 10/05/2010. Only son Karim.",
            "photo": null
        }]
    });

    let mut buf = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
        let opts = SimpleFileOptions::default();
        zip.start_file("desk_T/desk.json", opts).unwrap();
        zip.write_all(desk.to_string().as_bytes()).unwrap();
        zip.finish().unwrap();
    }
    buf
}

fn multipart_body(boundary: &str, fields: &[(&str, Option<&str>, &[u8])]) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, filename, data) in fields {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        if let Some(fname) = filename {
            body.extend_from_slice(
                format!(
                    "Content-Disposition: form-data; name=\"{name}\"; filename=\"{fname}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
                )
                .as_bytes(),
            );
        } else {
            body.extend_from_slice(
                format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
            );
        }
        body.extend_from_slice(data);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    body
}

async fn spawn_server(dir: &PathBuf) -> String {
    ensure_mock_ai();
    let store = Store::new(dir.join("desks")).unwrap();
    let ai = Ai::new("test-model", None);
    let state = AppState::new(store, ai, "test-commit".into(), dir.join("web"));
    let app = router(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    format!("http://{addr}")
}

async fn wait_until_read(client: &reqwest::Client, base: &str, id: &str) -> Value {
    let mut last = Value::Null;
    for _ in 0..80 {
        let res: Value = client
            .get(format!("{base}/api/desks/{id}"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        if res["reading"].as_array().map(|a| a.is_empty()).unwrap_or(false) {
            return res;
        }
        last = res;
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("Desk {id} did not finish reading in time. Last state: {last}");
}

async fn upload_zip(client: &reqwest::Client, base: &str, zip_bytes: Vec<u8>) -> reqwest::Response {
    let boundary = "BOUNDARY123";
    let body = multipart_body(boundary, &[("desk", Some("desk_T.zip"), &zip_bytes)]);
    client
        .post(format!("{base}/api/desks"))
        .header("content-type", format!("multipart/form-data; boundary={boundary}"))
        .body(body)
        .send()
        .await
        .unwrap()
}

async fn add_paper_req(
    client: &reqwest::Client,
    base: &str,
    id: &str,
    given_by: &str,
    kind: &str,
    text: &str,
) -> Value {
    let boundary = "PAPERBOUNDARY";
    let body = multipart_body(
        boundary,
        &[
            ("given_by", None, given_by.as_bytes()),
            ("received_on", None, b"2026-12-27"),
            ("kind", None, kind.as_bytes()),
            ("text", None, text.as_bytes()),
            ("file_id", None, b"F1"),
        ],
    );
    client
        .post(format!("{base}/api/desks/{id}/papers"))
        .header("content-type", format!("multipart/form-data; boundary={boundary}"))
        .body(body)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

#[tokio::test]
async fn upload_validation_and_501_stubs() {
    let dir = temp_dir("validation");
    let base = spawn_server(&dir).await;
    let client = reqwest::Client::new();

    // Bad zip
    let r = upload_zip(&client, &base, b"not a zip".to_vec()).await;
    assert_eq!(r.status(), 400);

    // Path escape zip
    let mut bad_buf = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut bad_buf));
        zip.start_file("desk_T/../evil.txt", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"x").unwrap();
        zip.finish().unwrap();
    }
    let r = upload_zip(&client, &base, bad_buf).await;
    assert_eq!(r.status(), 400);

    // Valid upload + 501 stubs
    let r = upload_zip(&client, &base, make_test_zip()).await;
    assert_eq!(r.status(), 200);
    let created: Value = r.json().await.unwrap();
    let id = created["id"].as_str().unwrap();

    let call_res = client
        .post(format!("{base}/api/desks/{id}/calls"))
        .json(&json!({"person_id": "P1"}))
        .send()
        .await
        .unwrap();
    assert_eq!(call_res.status(), 501);

    let circ_res = client
        .post(format!("{base}/api/desks/{id}/circulars"))
        .json(&json!({"from": "HO", "text": "test"}))
        .send()
        .await
        .unwrap();
    assert_eq!(circ_res.status(), 501);
}

#[tokio::test]
async fn fail_next_leaves_pending_and_retry_recovers() {
    let dir = temp_dir("retry");
    let base = spawn_server(&dir).await;
    let client = reqwest::Client::new();

    let created: Value = upload_zip(&client, &base, make_test_zip())
        .await
        .json()
        .await
        .unwrap();
    let id = created["id"].as_str().unwrap();
    let st = wait_until_read(&client, &base, id).await;
    assert_eq!(st["files"][0]["decision"], "LEND");
    assert_eq!(st["files"][0]["result"]["safe_amount"], 200000);

    // Arm fail-next
    let armed: Value = client
        .post(format!("{base}/api/desks/{id}/fail-next"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(armed["armed"], true);

    // Add paper -> fails -> unread & PENDING
    let st = add_paper_req(
        &client,
        &base,
        id,
        "Sub-Registry (sent straight to the branch)",
        "Sale deed",
        "Sale deed 101: Karim sold 10 decimals to outsider.",
    )
    .await;
    assert_eq!(st["unread"].as_array().unwrap().len(), 1);
    assert_eq!(st["files"][0]["decision"], "PENDING");
    assert!(st["files"][0]["result"].is_null());

    let dec: Value = client
        .get(format!("{base}/api/desks/{id}/decisions.json"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(dec["files"][0]["decision"], "PENDING");
    assert!(dec["files"][0]["safe_amount"].is_null());

    // Retry -> succeeds -> safe_amount drops from 200000 to 150000
    let doc_id = st["unread"][0]["doc_id"].as_str().unwrap();
    let st: Value = client
        .post(format!("{base}/api/desks/{id}/papers/{doc_id}/retry"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(st["unread"].as_array().unwrap().is_empty());
    assert_eq!(st["files"][0]["decision"], "LEND");
    assert_eq!(st["files"][0]["result"]["safe_amount"], 150000);
    assert!(!st["history"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn arrival_order_independence_across_three_orders() {
    let dir = temp_dir("order");
    let base = spawn_server(&dir).await;
    let client = reqwest::Client::new();

    let papers = [
        (
            "Sub-Registry (sent straight to the branch)",
            "Sale deed",
            "Sale deed 101: Karim sold 10 decimals to outsider.",
        ),
        (
            "Sub-Registry (sent straight to the branch)",
            "Mortgage deed",
            "Mortgage 202: Karim mortgaged 5 decimals to Sonali Bank.",
        ),
        (
            "Sonali Bank (sent straight to the branch)",
            "Release",
            "Release 303: Mortgage 202/2018 was released.",
        ),
    ];
    let orders = [[0, 1, 2], [2, 0, 1], [1, 2, 0]];
    let mut results = Vec::new();

    for order in orders {
        let created: Value = upload_zip(&client, &base, make_test_zip())
            .await
            .json()
            .await
            .unwrap();
        let id = created["id"].as_str().unwrap().to_string();
        wait_until_read(&client, &base, &id).await;
        for idx in order {
            let (g, k, t) = papers[idx];
            add_paper_req(&client, &base, &id, g, k, t).await;
        }
        let dec: Value = client
            .get(format!("{base}/api/desks/{id}/decisions.json"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        results.push(dec["files"][0].clone());
    }

    assert_eq!(results[0]["low_decimals"], results[1]["low_decimals"]);
    assert_eq!(results[1]["low_decimals"], results[2]["low_decimals"]);
    assert_eq!(results[0]["safe_amount"], results[1]["safe_amount"]);
    assert_eq!(results[1]["safe_amount"], results[2]["safe_amount"]);
}

#[tokio::test]
async fn correction_reset_and_restart_persistence() {
    let dir = temp_dir("persist");
    let base = spawn_server(&dir).await;
    let client = reqwest::Client::new();

    let created: Value = upload_zip(&client, &base, make_test_zip())
        .await
        .json()
        .await
        .unwrap();
    let id = created["id"].as_str().unwrap().to_string();
    let _st = wait_until_read(&client, &base, &id).await;

    // Add sale deed -> safe_amount 150000
    let st = add_paper_req(
        &client,
        &base,
        &id,
        "Sub-Registry (sent straight to the branch)",
        "Sale deed",
        "Sale deed 101: Karim sold 10 decimals to outsider.",
    )
    .await;
    assert_eq!(st["files"][0]["result"]["safe_amount"], 150000);

    // Find transfer fact_id and correct decimals from 10 to 20 -> safe_amount 100000
    let transfer_fact_id = st["papers"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|p| p["facts"].as_array().unwrap())
        .find(|f| f["kind"] == "transfer")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    let patched: Value = client
        .patch(format!("{base}/api/desks/{id}/facts/{transfer_fact_id}"))
        .json(&json!({"decimals": 20.0}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(patched["files"][0]["result"]["safe_amount"], 100000);

    // Restart: new server instance pointing at the same DATA_DIR
    let base2 = spawn_server(&dir).await;
    let after_restart: Value = client
        .get(format!("{base2}/api/desks/{id}"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(after_restart["files"][0]["result"]["safe_amount"], 100000);

    // Reset: restores original uploaded state (no added sale deed, safe_amount back to 200000)
    let after_reset: Value = client
        .post(format!("{base2}/api/desks/{id}/reset"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(after_reset["files"][0]["result"]["safe_amount"], 200000);
    assert!(after_reset["history"].as_array().unwrap().is_empty());
}
