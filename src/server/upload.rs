//! Turns what was uploaded into a desk or a paper, refusing anything unsafe.

use super::reading::START;
use crate::model::{Desk, Paper};
use crate::reader::Photos;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};
use std::path::{Component, Path};

pub const MAX_BYTES: usize = 30 * 1024 * 1024;
pub const TOO_BIG: &str = "The upload is bigger than 30 MB.";
const ONE_FOLDER: &str = "The zip must hold one folder with desk.json and photos inside it.";

/// A relative path that stays inside the folder it is joined to.
pub fn is_inside(path: &str) -> bool {
    !path.is_empty() && !path.contains(['\\', ':']) && Path::new(path).components().all(|c| matches!(c, Component::Normal(_)))
}

/// Opens a desk zip: one top folder holding desk.json and the photos it names.
pub fn open_zip(bytes: &[u8]) -> Result<(Desk, Photos), String> {
    let bad = |_| "That file is not a zip that can be opened.".to_string();
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(bad)?;
    let mut files = HashMap::new();
    let mut tops = HashSet::new();
    let mut left = MAX_BYTES as u64;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(bad)?;
        let name = entry.name().map_err(bad)?.replace('\\', "/");
        let trimmed = name.trim_end_matches('/');
        if !is_inside(trimmed) {
            return Err("The zip has a file path that points outside the desk folder.".into());
        }
        // Macs add these beside the real folder.
        if trimmed.starts_with("__MACOSX") || trimmed.ends_with(".DS_Store") {
            continue;
        }
        let (top, rest) = match trimmed.split_once('/') {
            Some((top, rest)) => (top, rest),
            None if entry.is_dir() => (trimmed, ""),
            None => return Err(ONE_FOLDER.into()),
        };
        tops.insert(top.to_string());
        if entry.is_dir() {
            continue;
        }
        // Read with a limit, because the size a zip states cannot be trusted.
        let mut data = vec![];
        (&mut entry)
            .take(left + 1)
            .read_to_end(&mut data)
            .map_err(|_| "A file inside the zip is damaged.".to_string())?;
        left = left.checked_sub(data.len() as u64).ok_or(TOO_BIG)?;
        files.insert(rest.to_string(), data);
    }
    if tops.len() != 1 {
        return Err(ONE_FOLDER.into());
    }
    let text = files.get("desk.json").ok_or("There is no desk.json in the desk folder.")?;
    let text = text.strip_prefix("\u{feff}".as_bytes()).unwrap_or(text);
    let desk: Desk = serde_json::from_slice(text).map_err(|e| format!("desk.json could not be read: {e}."))?;
    check_desk(&desk)?;
    let mut photos = Photos::new();
    for path in desk.documents.iter().filter_map(|d| d.photo.as_ref()) {
        if !is_inside(path) || !path.starts_with("photos/") {
            return Err(format!("The photo path {path} is not inside the photos folder."));
        }
        let data = files.get(path).ok_or_else(|| format!("The photo {path} is missing from the zip."))?;
        photos.insert(path.clone(), data.clone());
    }
    Ok((desk, photos))
}

fn check_desk(desk: &Desk) -> Result<(), String> {
    if desk.files.is_empty() {
        return Err("desk.json has no loan files.".into());
    }
    let unique = |ids: Vec<&str>, what: &str| {
        let mut seen = HashSet::new();
        match ids.into_iter().find(|id| id.is_empty() || !seen.insert(*id)) {
            Some(id) => Err(format!("desk.json has an empty or repeated {what} \"{id}\".")),
            None => Ok(()),
        }
    };
    unique(desk.files.iter().map(|f| f.file_id.as_str()).collect(), "file_id")?;
    unique(desk.documents.iter().map(|d| d.doc_id.as_str()).chain([START]).collect(), "doc_id")?;
    unique(desk.files.iter().flat_map(|f| &f.checks).map(|c| c.check_id.as_str()).collect(), "check_id")
}

/// The fields of a paper Nasrin adds.
#[derive(Default)]
pub struct NewPaper {
    pub given_by: String,
    pub received_on: String,
    pub kind: String,
    pub text: String,
    pub file_id: String,
    pub check_id: String,
    pub photo: Vec<u8>,
}

pub fn photo_type(photo: &[u8]) -> Result<&'static str, String> {
    match photo {
        [0xff, 0xd8, 0xff, ..] => Ok("jpg"),
        [0x89, b'P', b'N', b'G', ..] => Ok("png"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Ok("webp"),
        _ => Err("The photo must be a JPEG, PNG or WebP picture.".into()),
    }
}

impl NewPaper {
    /// The paper's id comes from what is on it, so the same papers get the same ids in any order.
    pub fn into_paper(self, desk: &Desk) -> Result<(Paper, Vec<u8>), String> {
        for (value, name) in [
            (&self.given_by, "who sent the paper"),
            (&self.received_on, "the date it came"),
            (&self.kind, "what kind of paper it is"),
        ] {
            if value.is_empty() {
                return Err(format!("Please enter {name}."));
            }
        }
        if self.text.is_empty() && self.photo.is_empty() {
            return Err("Please type the paper's words or add a photo of it.".into());
        }
        if !self.file_id.is_empty() && !desk.files.iter().any(|f| f.file_id == self.file_id) {
            return Err(format!("There is no file {} on this desk.", self.file_id));
        }
        if !self.check_id.is_empty() && !desk.files.iter().flat_map(|f| &f.checks).any(|c| c.check_id == self.check_id) {
            return Err(format!("There is no check {} on this desk.", self.check_id));
        }
        let extension = if self.photo.is_empty() { None } else { Some(photo_type(&self.photo)?) };
        let mut hash = Sha256::new();
        for part in [&self.given_by, &self.received_on, &self.kind, &self.text, &self.file_id, &self.check_id] {
            hash.update((part.len() as u64).to_le_bytes());
            hash.update(part);
        }
        hash.update(&self.photo);
        let digest: String = hash.finalize().iter().take(5).map(|b| format!("{b:02x}")).collect();
        let doc_id = format!("N-{digest}");
        let paper = Paper {
            photo: extension.map(|e| format!("photos/added-{doc_id}.{e}")),
            doc_id,
            file_id: if self.file_id.is_empty() { "not known".into() } else { self.file_id },
            received_on: self.received_on,
            given_by: self.given_by,
            kind: self.kind,
            typed_text: self.text,
        };
        Ok((paper, self.photo))
    }
}
