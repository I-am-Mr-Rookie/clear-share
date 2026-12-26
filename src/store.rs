//! What is kept for each desk: one JSON file and its photos under `DATA_DIR/<id>/`. Every file is
//! written beside its target and renamed, so a crash leaves the old one or the new one.

use crate::call::Call;
use crate::circular::{AcceptedCircular, CircularProposal};
use crate::model::{Desk, Fact, Paper};
use crate::server::reading::Correction;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

const STATE: &str = "state.json";

/// What the last finished reading of the desk found.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Landed {
    /// The version of the desk that was read.
    pub version: u64,
    /// The papers that were read.
    pub read: BTreeSet<String>,
    /// By file_id: the result as sent to the page, or why there is none.
    pub files: BTreeMap<String, Result<Value, String>>,
    pub facts: Vec<Fact>,
    pub transcripts: BTreeMap<String, String>,
    pub unread: BTreeMap<String, String>,
}

/// Something that happened and is not yet in the history, because some file is still pending.
#[derive(Clone, Serialize, Deserialize)]
pub struct Cause {
    pub what: String,
    pub doc_id: Option<String>,
    /// The exact words. When empty they are taken from the paper's facts.
    pub words: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    /// The desk as uploaded, except for photos she has replaced.
    pub desk: Desk,
    /// The uploaded photo of each paper whose photo was replaced, by doc_id.
    #[serde(default)]
    pub first_photos: BTreeMap<String, Option<String>>,
    /// Papers added since, in the order they came.
    pub added: Vec<Paper>,
    /// Goes up with every change that needs the desk read again.
    pub version: u64,
    pub landed: Landed,
    pub corrections: Vec<Correction>,
    pub day: u32,
    /// "started" or "back", by check_id.
    pub checks: BTreeMap<String, String>,
    /// The day each check was started.
    #[serde(default)]
    pub started: BTreeMap<String, u32>,
    /// Accepted circulars, in the order she accepted them.
    #[serde(default)]
    pub circulars: Vec<AcceptedCircular>,
    /// The last circular shown to her and not yet accepted.
    #[serde(default)]
    pub proposal: Option<CircularProposal>,
    /// What the desk stood at when that circular was previewed.
    #[serde(default)]
    pub previewed_at: Value,
    #[serde(default)]
    pub calls: Vec<Call>,
    pub causes: Vec<Cause>,
    /// Each file's figures the last time nothing was pending.
    pub settled: BTreeMap<String, Value>,
    pub history: Vec<Value>,
    pub fail_next: bool,
    /// Papers the reading now running has finished with.
    #[serde(skip)]
    pub done: BTreeSet<String>,
}

impl Record {
    pub fn new(id: String, desk: Desk) -> Self {
        Record {
            id,
            desk,
            first_photos: BTreeMap::new(),
            added: vec![],
            version: 1,
            landed: Landed::default(),
            corrections: vec![],
            day: 1,
            checks: BTreeMap::new(),
            started: BTreeMap::new(),
            circulars: vec![],
            proposal: None,
            previewed_at: Value::Null,
            calls: vec![],
            causes: vec![],
            settled: BTreeMap::new(),
            history: vec![],
            fail_next: false,
            done: BTreeSet::new(),
        }
    }

    pub fn papers(&self) -> impl Iterator<Item = &Paper> {
        self.desk.documents.iter().chain(&self.added)
    }

    /// The desk has changed since it was last read.
    pub fn is_reading(&self) -> bool {
        self.landed.version != self.version
    }
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    let mut file = std::fs::File::create(&temp)?;
    io::Write::write_all(&mut file, bytes)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&temp, path)
}

pub fn save(dir: &Path, record: &Record) -> io::Result<()> {
    write_atomic(&dir.join(&record.id).join(STATE), &serde_json::to_vec(record)?)
}

/// Every desk in the folder. A desk that cannot be read is reported and left on disk.
pub fn load_all(dir: &Path) -> io::Result<Vec<Record>> {
    std::fs::create_dir_all(dir)?;
    let mut records = vec![];
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path().join(STATE);
        if !path.exists() {
            continue;
        }
        match std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string()))
        {
            Ok(record) => records.push(record),
            Err(e) => eprintln!("{}: {e}", path.display()),
        }
    }
    Ok(records)
}
