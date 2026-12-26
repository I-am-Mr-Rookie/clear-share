//! Desk CRUD, paper upload/retry, fact corrections, fail-next, reset, and decisions.json export.

use crate::model::{Paper, Person, Policy};
use crate::server::reading::{read_single_paper, relink_and_recalculate, run_initial_read, take_ai_for_desk};
use crate::server::upload::parse_desk_zip;
use crate::server::{AppState, ApiError, api_err};
use crate::store::{
    CheckStatus, DeskRecord, FactCorrection, HistoryEntry, StoredFileState, UnreadDoc, round2,
};
use axum::Json;
use axum::extract::{Multipart, Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize)]
pub struct StateResponse {
    pub id: String,
    pub desk_id: String,
    pub day: u32,
    pub assistant_days: u32,
    pub calls_allowed: u32,
    pub calls_used: u32,
    pub reading: Vec<String>,
    pub read: usize,
    pub total: usize,
    pub unread: Vec<UnreadDoc>,
    pub files: Vec<FileStateView>,
    pub plan: PlanView,
    pub papers: Vec<PaperView>,
    pub people: Vec<Person>,
    pub circulars: Vec<Value>,
    pub history: Vec<HistoryEntry>,
}

#[derive(Serialize)]
pub struct FileStateView {
    pub file_id: String,
    pub borrower: String,
    pub plot: String,
    pub requested: i64,
    pub decision: String,
    pub result: Option<Value>,
    pub problem: Option<String>,
    pub next_check: Option<String>,
}

#[derive(Serialize)]
pub struct PlanView {
    pub checks: Vec<Value>,
    pub calls: Vec<Value>,
    pub not_worth_it: Vec<Value>,
}

#[derive(Serialize)]
pub struct PaperView {
    pub doc_id: String,
    pub file_ids: Vec<String>,
    pub received_on: String,
    pub given_by: String,
    pub kind: String,
    pub text: String,
    pub transcript: Option<String>,
    pub photo_url: Option<String>,
    pub facts: Vec<crate::model::Fact>,
}

pub fn build_state_response(record: &DeskRecord) -> StateResponse {
    let total = record.desk.documents.len();
    let read = record.readings.len();
    let reading: Vec<String> = record.reading.iter().cloned().collect();

    let files = record
        .desk
        .files
        .iter()
        .map(|f| {
            let st = record.file_states.get(&f.file_id);
            FileStateView {
                file_id: f.file_id.clone(),
                borrower: f.borrower.clone(),
                plot: f.plot.clone(),
                requested: f.requested,
                decision: st.map(|s| s.decision.clone()).unwrap_or_else(|| "PENDING".into()),
                result: st.and_then(|s| s.result.clone()),
                problem: st.and_then(|s| s.problem.clone()),
                next_check: st.and_then(|s| s.next_check.clone()),
            }
        })
        .collect();

    let mut papers_sorted = record.desk.documents.clone();
    papers_sorted.sort_by(|a, b| a.doc_id.cmp(&b.doc_id));

    let papers = papers_sorted
        .into_iter()
        .map(|p| {
            let facts: Vec<_> = record
                .linked_facts
                .iter()
                .filter(|f| f.doc_id == p.doc_id)
                .cloned()
                .collect();
            let mut fids: BTreeSet<String> = facts.iter().map(|f| f.file_id.clone()).collect();
            if fids.is_empty() && !p.file_id.is_empty() {
                fids.insert(p.file_id.clone());
            }
            let transcript = record.readings.get(&p.doc_id).and_then(|r| r.transcript.clone());
            let photo_url = p
                .photo
                .as_ref()
                .map(|rel| format!("/photos/{}/{}", record.id, rel.trim_start_matches('/')));

            PaperView {
                doc_id: p.doc_id,
                file_ids: fids.into_iter().collect(),
                received_on: p.received_on,
                given_by: p.given_by,
                kind: p.kind,
                text: p.typed_text,
                transcript,
                photo_url,
                facts,
            }
        })
        .collect();

    StateResponse {
        id: record.id.clone(),
        desk_id: record.desk.desk_id.clone(),
        day: record.day,
        assistant_days: record.desk.assistant_days,
        calls_allowed: record.desk.calls_allowed,
        calls_used: record.calls_used,
        reading,
        read,
        total,
        unread: record.unread.clone(),
        files,
        plan: PlanView {
            checks: vec![],
            calls: vec![],
            not_worth_it: vec![],
        },
        papers,
        people: record.desk.people.clone(),
        circulars: vec![],
        history: record.history.clone(),
    }
}

pub async fn create_desk(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> Result<Json<Value>, ApiError> {
    let mut zip_bytes: Option<Vec<u8>> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| api_err(StatusCode::BAD_REQUEST, format!("Invalid upload form: {e}")))?
    {
        if field.name() == Some("desk") {
            let bytes = field
                .bytes()
                .await
                .map_err(|e| api_err(StatusCode::BAD_REQUEST, format!("Could not read uploaded file: {e}")))?;
            zip_bytes = Some(bytes.to_vec());
            break;
        }
    }

    let bytes = zip_bytes.ok_or_else(|| api_err(StatusCode::BAD_REQUEST, "Missing 'desk' zip file"))?;
    let (desk, photos) =
        parse_desk_zip(&bytes).map_err(|e| api_err(StatusCode::BAD_REQUEST, e))?;

    let id = new_desk_id();
    state
        .store
        .save_original(&id, &desk)
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    for (rel, data) in &photos {
        state
            .store
            .save_photo(&id, rel, data)
            .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    }

    let mut reading = BTreeSet::new();
    reading.insert("START".to_string());
    for doc in &desk.documents {
        reading.insert(doc.doc_id.clone());
    }

    let mut file_states = BTreeMap::new();
    for f in &desk.files {
        file_states.insert(
            f.file_id.clone(),
            StoredFileState {
                file_id: f.file_id.clone(),
                decision: "PENDING".into(),
                result: None,
                problem: None,
                next_check: None,
            },
        );
    }

    let record = DeskRecord {
        id: id.clone(),
        desk,
        day: 1,
        calls_used: 0,
        policy: Policy::default(),
        fail_next: false,
        reading,
        unread: vec![],
        start_facts: vec![],
        readings: BTreeMap::new(),
        linked_facts: vec![],
        corrections: vec![],
        check_states: BTreeMap::new(),
        file_states,
        last_snapshots: BTreeMap::new(),
        history: vec![],
        next_paper_seq: 1,
    };

    state
        .store
        .save_state(&record)
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    tokio::spawn(run_initial_read(state, id.clone()));

    Ok(Json(json!({"id": id})))
}

pub async fn get_desk(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<StateResponse>, ApiError> {
    let lock = state.desk_lock(&id).await;
    let _guard = lock.lock().await;
    let record = state
        .store
        .load_state(&id)
        .map_err(|_| api_err(StatusCode::NOT_FOUND, "Desk not found"))?;
    Ok(Json(build_state_response(&record)))
}

pub async fn reset_desk(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<StateResponse>, ApiError> {
    let original = state
        .store
        .load_original(&id)
        .map_err(|_| api_err(StatusCode::NOT_FOUND, "Desk not found"))?;

    {
        let lock = state.desk_lock(&id).await;
        let _guard = lock.lock().await;

        let mut reading = BTreeSet::new();
        reading.insert("START".to_string());
        for doc in &original.documents {
            reading.insert(doc.doc_id.clone());
        }

        let mut file_states = BTreeMap::new();
        for f in &original.files {
            file_states.insert(
                f.file_id.clone(),
                StoredFileState {
                    file_id: f.file_id.clone(),
                    decision: "PENDING".into(),
                    result: None,
                    problem: None,
                    next_check: None,
                },
            );
        }

        let record = DeskRecord {
            id: id.clone(),
            desk: original,
            day: 1,
            calls_used: 0,
            policy: Policy::default(),
            fail_next: false,
            reading,
            unread: vec![],
            start_facts: vec![],
            readings: BTreeMap::new(),
            linked_facts: vec![],
            corrections: vec![],
            check_states: BTreeMap::new(),
            file_states,
            last_snapshots: BTreeMap::new(),
            history: vec![],
            next_paper_seq: 1,
        };
        state
            .store
            .save_state(&record)
            .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    }

    run_initial_read(state.clone(), id.clone()).await;

    let lock = state.desk_lock(&id).await;
    let _guard = lock.lock().await;
    let record = state
        .store
        .load_state(&id)
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(build_state_response(&record)))
}

#[derive(Deserialize)]
pub struct DayBody {
    pub day: u32,
}

pub async fn set_day(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<DayBody>,
) -> Result<Json<StateResponse>, ApiError> {
    let lock = state.desk_lock(&id).await;
    let _guard = lock.lock().await;
    let mut record = state
        .store
        .load_state(&id)
        .map_err(|_| api_err(StatusCode::NOT_FOUND, "Desk not found"))?;
    if body.day == 0 || body.day > record.desk.assistant_days {
        return Err(api_err(
            StatusCode::BAD_REQUEST,
            format!("Day must be between 1 and {}", record.desk.assistant_days),
        ));
    }
    record.day = body.day;
    state
        .store
        .save_state(&record)
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(build_state_response(&record)))
}

#[derive(Deserialize)]
pub struct CheckBody {
    pub status: CheckStatus,
}

pub async fn set_check_status(
    State(state): State<AppState>,
    Path((id, check_id)): Path<(String, String)>,
    Json(body): Json<CheckBody>,
) -> Result<Json<StateResponse>, ApiError> {
    let lock = state.desk_lock(&id).await;
    let _guard = lock.lock().await;
    let mut record = state
        .store
        .load_state(&id)
        .map_err(|_| api_err(StatusCode::NOT_FOUND, "Desk not found"))?;

    let exists = record
        .desk
        .files
        .iter()
        .any(|f| f.checks.iter().any(|c| c.check_id == check_id));
    if !exists {
        return Err(api_err(StatusCode::NOT_FOUND, format!("Check {check_id} not found")));
    }

    record.check_states.insert(check_id, body.status);
    state
        .store
        .save_state(&record)
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(build_state_response(&record)))
}

pub async fn add_paper(
    State(state): State<AppState>,
    Path(id): Path<String>,
    mut multipart: Multipart,
) -> Result<Json<StateResponse>, ApiError> {
    let mut given_by = String::new();
    let mut received_on = String::new();
    let mut kind = String::new();
    let mut text = String::new();
    let mut file_id = String::new();
    let mut check_id: Option<String> = None;
    let mut photo_data: Option<(String, Vec<u8>)> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| api_err(StatusCode::BAD_REQUEST, format!("Invalid paper form: {e}")))?
    {
        let name = field.name().unwrap_or("").to_string();
        match name.as_str() {
            "given_by" => given_by = field.text().await.unwrap_or_default(),
            "received_on" => received_on = field.text().await.unwrap_or_default(),
            "kind" => kind = field.text().await.unwrap_or_default(),
            "text" => text = field.text().await.unwrap_or_default(),
            "file_id" => file_id = field.text().await.unwrap_or_default(),
            "check_id" => {
                let v = field.text().await.unwrap_or_default();
                if !v.trim().is_empty() {
                    check_id = Some(v);
                }
            }
            "photo" => {
                let filename = field.file_name().unwrap_or("photo.jpg").to_string();
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|e| api_err(StatusCode::BAD_REQUEST, format!("Could not read photo: {e}")))?;
                if !bytes.is_empty() {
                    photo_data = Some((filename, bytes.to_vec()));
                }
            }
            _ => {}
        }
    }

    if given_by.trim().is_empty() || kind.trim().is_empty() {
        return Err(api_err(StatusCode::BAD_REQUEST, "given_by and kind are required"));
    }
    if text.trim().is_empty() && photo_data.is_none() {
        return Err(api_err(StatusCode::BAD_REQUEST, "Provide paper text or a photo"));
    }

    let (paper, photos, all_file_ids) = {
        let lock = state.desk_lock(&id).await;
        let _guard = lock.lock().await;
        let mut record = state
            .store
            .load_state(&id)
            .map_err(|_| api_err(StatusCode::NOT_FOUND, "Desk not found"))?;

        let seq = record.next_paper_seq;
        record.next_paper_seq += 1;
        let doc_id = format!("{}-N{:02}", record.desk.desk_id, seq);

        let photo_rel = if let Some((orig_name, bytes)) = photo_data {
            let ext = orig_name.rsplit('.').next().unwrap_or("jpg");
            let rel = format!("photos/{doc_id}.{ext}");
            state
                .store
                .save_photo(&id, &rel, &bytes)
                .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;
            Some(rel)
        } else {
            None
        };

        let paper = Paper {
            doc_id: doc_id.clone(),
            file_id,
            received_on: if received_on.trim().is_empty() {
                format!("day-{}", record.day)
            } else {
                received_on
            },
            given_by,
            kind,
            typed_text: text,
            photo: photo_rel,
        };

        if let Some(cid) = check_id {
            record.check_states.insert(cid, CheckStatus::Back);
        }

        record.desk.documents.push(paper.clone());
        record.reading.insert(doc_id.clone());
        state
            .store
            .save_state(&record)
            .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;

        let photos = state
            .store
            .load_photos(&id, &record.desk)
            .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;
        let fids: Vec<String> = record.desk.files.iter().map(|f| f.file_id.clone()).collect();
        (paper, photos, fids)
    };

    let read_res = read_single_paper(&state, &id, &paper, &photos).await;
    let link_ai = take_ai_for_desk(&state, &id)
        .await
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let lock = state.desk_lock(&id).await;
    let _guard = lock.lock().await;
    let mut record = state
        .store
        .load_state(&id)
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    record.reading.remove(&paper.doc_id);
    match read_res {
        Ok(reading) => {
            record.readings.insert(paper.doc_id.clone(), reading);
            record.unread.retain(|u| u.doc_id != paper.doc_id);
        }
        Err(reason) => {
            record.unread.retain(|u| u.doc_id != paper.doc_id);
            record.unread.push(UnreadDoc {
                doc_id: paper.doc_id.clone(),
                reason,
                may_affect: all_file_ids,
            });
        }
    }

    relink_and_recalculate(
        &mut record,
        &link_ai,
        Some(&format!("Added paper {}", paper.doc_id)),
        Some(&paper.doc_id),
    )
    .await
    .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    state
        .store
        .save_state(&record)
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(build_state_response(&record)))
}

pub async fn retry_paper(
    State(state): State<AppState>,
    Path((id, doc_id)): Path<(String, String)>,
) -> Result<Json<StateResponse>, ApiError> {
    let (paper_opt, desk, photos, all_file_ids) = {
        let lock = state.desk_lock(&id).await;
        let _guard = lock.lock().await;
        let record = state
            .store
            .load_state(&id)
            .map_err(|_| api_err(StatusCode::NOT_FOUND, "Desk not found"))?;
        let paper = if doc_id == "START" {
            None
        } else {
            Some(
                record
                    .desk
                    .documents
                    .iter()
                    .find(|d| d.doc_id == doc_id)
                    .cloned()
                    .ok_or_else(|| api_err(StatusCode::NOT_FOUND, format!("Paper {doc_id} not found")))?,
            )
        };
        let photos = state
            .store
            .load_photos(&id, &record.desk)
            .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;
        let fids: Vec<String> = record.desk.files.iter().map(|f| f.file_id.clone()).collect();
        (paper, record.desk, photos, fids)
    };

    let ai = take_ai_for_desk(&state, &id)
        .await
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let (starts_res, paper_res) = if let Some(ref paper) = paper_opt {
        (None, Some(crate::reader::read_paper(&ai, &desk, paper, &photos).await))
    } else {
        (Some(crate::reader::read_starts(&ai, &desk).await), None)
    };

    let link_ai = take_ai_for_desk(&state, &id)
        .await
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let lock = state.desk_lock(&id).await;
    let _guard = lock.lock().await;
    let mut record = state
        .store
        .load_state(&id)
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    if let Some(res) = starts_res {
        match res {
            Ok(facts) => {
                record.start_facts = facts;
                record.unread.retain(|u| u.doc_id != "START");
            }
            Err(reason) => {
                record.unread.retain(|u| u.doc_id != "START");
                record.unread.push(UnreadDoc {
                    doc_id: "START".into(),
                    reason,
                    may_affect: all_file_ids,
                });
            }
        }
    } else if let Some(res) = paper_res {
        match res {
            Ok(reading) => {
                record.readings.insert(doc_id.clone(), reading);
                record.unread.retain(|u| u.doc_id != doc_id);
            }
            Err(reason) => {
                record.unread.retain(|u| u.doc_id != doc_id);
                record.unread.push(UnreadDoc {
                    doc_id: doc_id.clone(),
                    reason,
                    may_affect: all_file_ids,
                });
            }
        }
    }

    relink_and_recalculate(
        &mut record,
        &link_ai,
        Some(&format!("Retried paper {doc_id}")),
        Some(&doc_id),
    )
    .await
    .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    state
        .store
        .save_state(&record)
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(build_state_response(&record)))
}

pub async fn patch_fact(
    State(state): State<AppState>,
    Path((id, fact_id)): Path<(String, String)>,
    Json(body): Json<Value>,
) -> Result<Json<StateResponse>, ApiError> {
    let link_ai = take_ai_for_desk(&state, &id)
        .await
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let lock = state.desk_lock(&id).await;
    let _guard = lock.lock().await;
    let mut record = state
        .store
        .load_state(&id)
        .map_err(|_| api_err(StatusCode::NOT_FOUND, "Desk not found"))?;

    let Some(existing) = record.linked_facts.iter().find(|f| f.id == fact_id).cloned() else {
        return Err(api_err(StatusCode::NOT_FOUND, format!("Fact {fact_id} not found")));
    };

    if body.get("removed").and_then(|v| v.as_bool()) == Some(true) {
        record.corrections.push(FactCorrection::Remove {
            fact_id: fact_id.clone(),
        });
    } else {
        record.corrections.push(FactCorrection::Patch {
            fact_id: fact_id.clone(),
            patch: body,
        });
    }

    relink_and_recalculate(
        &mut record,
        &link_ai,
        Some(&format!("Fact {fact_id} corrected by Nasrin")),
        Some(&existing.doc_id),
    )
    .await
    .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    state
        .store
        .save_state(&record)
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(build_state_response(&record)))
}

pub async fn fail_next(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let lock = state.desk_lock(&id).await;
    let _guard = lock.lock().await;
    let mut record = state
        .store
        .load_state(&id)
        .map_err(|_| api_err(StatusCode::NOT_FOUND, "Desk not found"))?;
    record.fail_next = true;
    state
        .store
        .save_state(&record)
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(json!({"armed": true})))
}

pub async fn decisions_json(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let lock = state.desk_lock(&id).await;
    let _guard = lock.lock().await;
    let record = state
        .store
        .load_state(&id)
        .map_err(|_| api_err(StatusCode::NOT_FOUND, "Desk not found"))?;

    let unread_documents: Vec<String> = record.unread.iter().map(|u| u.doc_id.clone()).collect();
    let files: Vec<Value> = record
        .desk
        .files
        .iter()
        .map(|f| {
            let st = record.file_states.get(&f.file_id);
            let decision = st.map(|s| s.decision.as_str()).unwrap_or("PENDING");
            if decision == "PENDING" || st.and_then(|s| s.result.as_ref()).is_none() {
                json!({
                    "file_id": f.file_id,
                    "decision": "PENDING",
                    "low_decimals": Value::Null,
                    "high_decimals": Value::Null,
                    "low_limit": Value::Null,
                    "high_limit": Value::Null,
                    "safe_amount": Value::Null,
                    "next_check": Value::Null,
                    "open_claims": [],
                    "documents_used": []
                })
            } else {
                let res = st.unwrap().result.as_ref().unwrap();
                let open_claims: Vec<String> = res["claims"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter(|c| c["status"] == "open")
                            .filter_map(|c| c["text"].as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                json!({
                    "file_id": f.file_id,
                    "decision": decision,
                    "low_decimals": round2(res["low_decimals"].as_f64().unwrap_or(0.0)),
                    "high_decimals": round2(res["high_decimals"].as_f64().unwrap_or(0.0)),
                    "low_limit": res["low_limit"],
                    "high_limit": res["high_limit"],
                    "safe_amount": res["safe_amount"],
                    "next_check": st.unwrap().next_check,
                    "open_claims": open_claims,
                    "documents_used": res["documents_used"]
                })
            }
        })
        .collect();

    Ok(Json(json!({
        "desk_id": record.desk.desk_id,
        "day": record.day,
        "week_plan": [],
        "calls_plan": [],
        "unread_documents": unread_documents,
        "files": files
    })))
}

fn new_desk_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("d{:x}", nanos)
}
