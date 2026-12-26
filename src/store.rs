//! Atomic on-disk persistence for desks and their photos under `DATA_DIR`.

use crate::engine::FileResult;
use crate::model::{Desk, Fact, Policy};
use crate::reader::Reading;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    Started,
    Back,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnreadDoc {
    pub doc_id: String,
    pub reason: String,
    pub may_affect: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileSnapshot {
    pub low_decimals: f64,
    pub high_decimals: f64,
    pub low_limit: i64,
    pub high_limit: i64,
    pub safe_amount: i64,
    pub best_case_amount: i64,
}

impl FileSnapshot {
    pub fn from_result(r: &FileResult) -> Self {
        Self {
            low_decimals: round2(r.low_decimals),
            high_decimals: round2(r.high_decimals),
            low_limit: r.low_limit,
            high_limit: r.high_limit,
            safe_amount: r.safe_amount,
            best_case_amount: r.best_case_amount,
        }
    }

    pub fn same_figures(&self, other: &Self) -> bool {
        (self.low_decimals - other.low_decimals).abs() < 1e-6
            && (self.high_decimals - other.high_decimals).abs() < 1e-6
            && self.low_limit == other.low_limit
            && self.high_limit == other.high_limit
            && self.safe_amount == other.safe_amount
            && self.best_case_amount == other.best_case_amount
    }
}

pub fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryChange {
    pub file_id: String,
    pub from: Option<FileSnapshot>,
    pub to: Option<FileSnapshot>,
    pub because: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub at: String,
    pub what: String,
    pub doc_id: Option<String>,
    pub changes: Vec<HistoryChange>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum FactCorrection {
    Patch {
        fact_id: String,
        patch: serde_json::Value,
    },
    Remove {
        fact_id: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StoredFileState {
    pub file_id: String,
    pub decision: String,
    pub result: Option<serde_json::Value>,
    pub problem: Option<String>,
    pub next_check: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeskRecord {
    pub id: String,
    pub desk: Desk,
    pub day: u32,
    pub calls_used: u32,
    pub policy: Policy,
    pub fail_next: bool,
    /// Document IDs currently being read (plus `"START"` if starting records are being read).
    pub reading: BTreeSet<String>,
    /// Unread documents that failed to be read.
    pub unread: Vec<UnreadDoc>,
    /// Starting-record facts from `reader::read_starts`.
    pub start_facts: Vec<Fact>,
    /// Per-paper readings keyed by `doc_id`.
    pub readings: BTreeMap<String, Reading>,
    /// Linked facts (after `reader::link` and `corrections`), sorted deterministically.
    pub linked_facts: Vec<Fact>,
    /// Nasrin's corrections, applied deterministically after linking.
    pub corrections: Vec<FactCorrection>,
    /// Check statuses keyed by `check_id`.
    pub check_states: BTreeMap<String, CheckStatus>,
    /// Latest calculated file states, keyed by `file_id`.
    pub file_states: BTreeMap<String, StoredFileState>,
    /// Latest snapshots for diffing history.
    pub last_snapshots: BTreeMap<String, FileSnapshot>,
    /// History of figure changes.
    pub history: Vec<HistoryEntry>,
    /// Counter for newly added paper IDs.
    pub next_paper_seq: u32,
}

#[derive(Clone)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn new(root: impl Into<PathBuf>) -> Result<Self, String> {
        let root = root.into();
        std::fs::create_dir_all(&root).map_err(|e| format!("create DATA_DIR: {e}"))?;
        Ok(Self { root })
    }

    pub fn desk_dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    pub fn photos_dir(&self, id: &str) -> PathBuf {
        self.desk_dir(id).join("photos")
    }

    pub fn exists(&self, id: &str) -> bool {
        self.desk_dir(id).join("state.json").is_file()
    }

    pub fn list_ids(&self) -> Result<Vec<String>, String> {
        let mut ids = Vec::new();
        let entries = std::fs::read_dir(&self.root).map_err(|e| format!("read DATA_DIR: {e}"))?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && path.join("state.json").is_file() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    ids.push(name.to_string());
                }
            }
        }
        Ok(ids)
    }

    pub fn save_original(&self, id: &str, desk: &Desk) -> Result<(), String> {
        let dir = self.desk_dir(id);
        std::fs::create_dir_all(&dir).map_err(|e| format!("create desk dir: {e}"))?;
        atomic_write(&dir.join("original.json"), &serde_json::to_vec_pretty(desk).map_err(|e| e.to_string())?)
    }

    pub fn load_original(&self, id: &str) -> Result<Desk, String> {
        let path = self.desk_dir(id).join("original.json");
        let bytes = std::fs::read(&path).map_err(|e| format!("load original.json: {e}"))?;
        serde_json::from_slice(&bytes).map_err(|e| format!("parse original.json: {e}"))
    }

    pub fn save_state(&self, record: &DeskRecord) -> Result<(), String> {
        let dir = self.desk_dir(&record.id);
        std::fs::create_dir_all(&dir).map_err(|e| format!("create desk dir: {e}"))?;
        let bytes = serde_json::to_vec_pretty(record).map_err(|e| format!("serialize state: {e}"))?;
        atomic_write(&dir.join("state.json"), &bytes)
    }

    pub fn load_state(&self, id: &str) -> Result<DeskRecord, String> {
        let path = self.desk_dir(id).join("state.json");
        let bytes = std::fs::read(&path).map_err(|e| format!("Desk not found: {e}"))?;
        serde_json::from_slice(&bytes).map_err(|e| format!("parse state.json: {e}"))
    }

    pub fn save_photo(&self, id: &str, rel_path: &str, bytes: &[u8]) -> Result<(), String> {
        let clean = sanitize_rel_path(rel_path)?;
        let full = self.desk_dir(id).join(&clean);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create photo dir: {e}"))?;
        }
        atomic_write(&full, bytes)
    }

    pub fn load_photos(&self, id: &str, desk: &Desk) -> Result<crate::reader::Photos, String> {
        let mut photos = crate::reader::Photos::new();
        for rel in desk.documents.iter().filter_map(|d| d.photo.as_ref()) {
            let clean = sanitize_rel_path(rel)?;
            let full = self.desk_dir(id).join(&clean);
            let bytes = std::fs::read(&full).map_err(|e| format!("read photo {rel}: {e}"))?;
            photos.insert(rel.clone(), bytes);
        }
        Ok(photos)
    }
}

pub fn sanitize_rel_path(rel: &str) -> Result<PathBuf, String> {
    let p = Path::new(rel);
    if p.is_absolute() {
        return Err("Absolute paths are not allowed".into());
    }
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            std::path::Component::Normal(seg) => out.push(seg),
            std::path::Component::CurDir => {}
            _ => return Err("Invalid path component".into()),
        }
    }
    if out.as_os_str().is_empty() {
        return Err("Empty path".into());
    }
    Ok(out)
}

fn atomic_write(target: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = target.with_extension("json.tmp");
    std::fs::write(&tmp, bytes).map_err(|e| format!("write temp file: {e}"))?;
    std::fs::rename(&tmp, target).map_err(|e| format!("rename temp file: {e}"))?;
    Ok(())
}
