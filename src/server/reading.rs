//! Background paper reading, order-independent linking, recalculation, and history diffing.

use crate::ai::Ai;
use crate::engine::{self, FileResult};
use crate::model::{Fact, Paper};
use crate::reader::{self, Photos};
use crate::server::AppState;
use crate::store::{
    DeskRecord, FactCorrection, FileSnapshot, HistoryChange, HistoryEntry, StoredFileState, UnreadDoc,
};
use futures::future::join_all;
use std::collections::BTreeMap;

/// Take `fail_next` if armed on the desk, returning `Ai::broken()` for that single AI request.
pub async fn take_ai_for_desk(state: &AppState, id: &str) -> Result<Ai, String> {
    let lock = state.desk_lock(id).await;
    let _guard = lock.lock().await;
    let mut record = state.store.load_state(id)?;
    if record.fail_next {
        record.fail_next = false;
        state.store.save_state(&record)?;
        Ok(state.ai.broken())
    } else {
        Ok(state.ai.clone())
    }
}

/// Read starting records and all initial papers in parallel, then link and calculate.
pub async fn run_initial_read(state: AppState, id: String) {
    let (desk, photos) = {
        let lock = state.desk_lock(&id).await;
        let _guard = lock.lock().await;
        let Ok(record) = state.store.load_state(&id) else {
            return;
        };
        let Ok(photos) = state.store.load_photos(&id, &record.desk) else {
            return;
        };
        (record.desk, photos)
    };

    let starts_ai = match take_ai_for_desk(&state, &id).await {
        Ok(ai) => ai,
        Err(_) => return,
    };

    let starts_fut = reader::read_starts(&starts_ai, &desk);
    let paper_futs = desk.documents.iter().map(|paper| {
        let state = state.clone();
        let id = id.clone();
        let desk = desk.clone();
        let photos = photos.clone();
        async move {
            let ai = take_ai_for_desk(&state, &id).await.unwrap_or_else(|_| state.ai.clone());
            let res = reader::read_paper(&ai, &desk, paper, &photos).await;
            (paper.doc_id.clone(), res)
        }
    });

    let (starts_res, paper_results) = futures::join!(starts_fut, join_all(paper_futs));

    let link_ai = take_ai_for_desk(&state, &id).await.unwrap_or_else(|_| state.ai.clone());

    let lock = state.desk_lock(&id).await;
    let _guard = lock.lock().await;
    let Ok(mut record) = state.store.load_state(&id) else {
        return;
    };

    let all_file_ids: Vec<String> = record.desk.files.iter().map(|f| f.file_id.clone()).collect();
    record.reading.clear();
    record.unread.clear();

    match starts_res {
        Ok(facts) => record.start_facts = facts,
        Err(reason) => {
            record.unread.push(UnreadDoc {
                doc_id: "START".into(),
                reason,
                may_affect: all_file_ids.clone(),
            });
        }
    }

    for (doc_id, res) in paper_results {
        match res {
            Ok(reading) => {
                record.readings.insert(doc_id, reading);
            }
            Err(reason) => {
                record.unread.push(UnreadDoc {
                    doc_id,
                    reason,
                    may_affect: all_file_ids.clone(),
                });
            }
        }
    }

    let _ = relink_and_recalculate(&mut record, &link_ai, None, None).await;
    let _ = state.store.save_state(&record);
}

/// Read a single paper (for `POST /papers` or `POST /papers/{doc_id}/retry`).
pub async fn read_single_paper(
    state: &AppState,
    id: &str,
    paper: &Paper,
    photos: &Photos,
) -> Result<crate::reader::Reading, String> {
    let ai = take_ai_for_desk(state, id).await?;
    let desk = {
        let lock = state.desk_lock(id).await;
        let _guard = lock.lock().await;
        state.store.load_state(id)?.desk
    };
    reader::read_paper(&ai, &desk, paper, photos).await
}

/// Sort all read facts by `doc_id`, link names/retractions, apply Nasrin's corrections,
/// recalculate every file, and append a history entry if any file's figures changed.
pub async fn relink_and_recalculate(
    record: &mut DeskRecord,
    ai: &Ai,
    history_what: Option<&str>,
    history_doc_id: Option<&str>,
) -> Result<(), String> {
    let mut facts: Vec<Fact> = record.start_facts.clone();

    // Sort by doc_id so linking and calculation are 100% independent of arrival order.
    let mut doc_ids: Vec<String> = record.readings.keys().cloned().collect();
    doc_ids.sort();
    for doc_id in &doc_ids {
        if let Some(reading) = record.readings.get(doc_id) {
            facts.extend(reading.facts.clone());
        }
    }

    let link_err = if facts.is_empty() {
        None
    } else {
        reader::link(ai, &record.desk, &mut facts).await.err()
    };

    apply_corrections(&mut facts, &record.corrections);
    record.linked_facts = facts;

    let mut new_snapshots: BTreeMap<String, FileSnapshot> = BTreeMap::new();
    let mut changes: Vec<HistoryChange> = Vec::new();

    for file in &record.desk.files {
        let is_reading = !record.reading.is_empty();
        let is_unread_for_file = record
            .unread
            .iter()
            .any(|u| u.may_affect.is_empty() || u.may_affect.contains(&file.file_id));

        if is_reading || is_unread_for_file {
            record.file_states.insert(
                file.file_id.clone(),
                StoredFileState {
                    file_id: file.file_id.clone(),
                    decision: "PENDING".into(),
                    result: None,
                    problem: None,
                    next_check: None,
                },
            );
            continue;
        }

        if let Some(err) = &link_err {
            record.file_states.insert(
                file.file_id.clone(),
                StoredFileState {
                    file_id: file.file_id.clone(),
                    decision: "PENDING".into(),
                    result: None,
                    problem: Some(err.clone()),
                    next_check: None,
                },
            );
            continue;
        }

        let file_facts = reader::facts_for(&file.file_id, &record.linked_facts);
        match engine::calculate(file, &file_facts, &record.policy) {
            Ok(res) => {
                let snap = FileSnapshot::from_result(&res);
                if let Some(prev) = record.last_snapshots.get(&file.file_id) {
                    if !prev.same_figures(&snap) {
                        let because = find_reason_words(record, &res, history_doc_id);
                        changes.push(HistoryChange {
                            file_id: file.file_id.clone(),
                            from: Some(prev.clone()),
                            to: Some(snap.clone()),
                            because,
                        });
                    }
                }
                new_snapshots.insert(file.file_id.clone(), snap);

                let decision = if res.high_limit == 0 { "DECLINE" } else { "LEND" };
                record.file_states.insert(
                    file.file_id.clone(),
                    StoredFileState {
                        file_id: file.file_id.clone(),
                        decision: decision.into(),
                        result: serde_json::to_value(&res).ok(),
                        problem: None,
                        next_check: None,
                    },
                );
            }
            Err(err) => {
                record.file_states.insert(
                    file.file_id.clone(),
                    StoredFileState {
                        file_id: file.file_id.clone(),
                        decision: "PENDING".into(),
                        result: None,
                        problem: Some(err),
                        next_check: None,
                    },
                );
            }
        }
    }

    for (fid, snap) in new_snapshots {
        record.last_snapshots.insert(fid, snap);
    }

    if let Some(what) = history_what {
        if !changes.is_empty() {
            record.history.push(HistoryEntry {
                at: now_iso(),
                what: what.to_string(),
                doc_id: history_doc_id.map(String::from),
                changes,
            });
        }
    }

    Ok(())
}

fn apply_corrections(facts: &mut Vec<Fact>, corrections: &[FactCorrection]) {
    for corr in corrections {
        match corr {
            FactCorrection::Remove { fact_id } => {
                facts.retain(|f| f.id != *fact_id);
            }
            FactCorrection::Patch { fact_id, patch } => {
                if let Some(fact) = facts.iter_mut().find(|f| f.id == *fact_id) {
                    if let Ok(mut val) = serde_json::to_value(&*fact) {
                        if let (Some(base), Some(obj)) = (val.as_object_mut(), patch.as_object()) {
                            for (k, v) in obj {
                                base.insert(k.clone(), v.clone());
                            }
                            if let Ok(mut updated) = serde_json::from_value::<Fact>(val) {
                                updated.corrected_by = Some("corrected by Nasrin".into());
                                *fact = updated;
                            }
                        }
                    }
                }
            }
        }
    }
}

fn find_reason_words(record: &DeskRecord, res: &FileResult, doc_id: Option<&str>) -> String {
    if let Some(id) = doc_id {
        if let Some(fact) = record.linked_facts.iter().find(|f| f.doc_id == id) {
            return fact.quote.clone();
        }
        if let Some(paper) = record.desk.documents.iter().find(|d| d.doc_id == id) {
            return paper.typed_text.clone();
        }
    }
    res.claims
        .iter()
        .flat_map(|c| c.evidence.iter())
        .next()
        .map(|e| e.quote.clone())
        .unwrap_or_else(|| "Updated readings".into())
}

fn now_iso() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}
