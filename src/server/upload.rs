//! Zip upload validation and extraction for `POST /api/desks`.

use crate::model::Desk;
use crate::reader::Photos;
use crate::store::sanitize_rel_path;
use std::collections::{BTreeSet, HashMap};
use std::io::{Cursor, Read};
use zip::ZipArchive;

pub const MAX_ZIP_BYTES: usize = 30 * 1024 * 1024;

pub fn parse_desk_zip(bytes: &[u8]) -> Result<(Desk, Photos), String> {
    if bytes.is_empty() {
        return Err("The uploaded zip file is empty".into());
    }
    if bytes.len() > MAX_ZIP_BYTES {
        return Err("The uploaded zip file is larger than 30 MB".into());
    }

    let cursor = Cursor::new(bytes);
    let mut archive = ZipArchive::new(cursor).map_err(|_| "The uploaded file is not a valid zip archive".to_string())?;

    let mut top_folders = BTreeSet::new();
    let mut files: HashMap<String, Vec<u8>> = HashMap::new();

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|_| "Could not read an entry in the zip archive".to_string())?;
        let raw_name = entry
            .name()
            .map_err(|_| "Could not read an entry name in the zip archive".to_string())?
            .replace('\\', "/");
        if raw_name.starts_with('/') || raw_name.contains("..") {
            return Err("The zip archive contains an unsafe path".into());
        }
        let Some(enclosed) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            return Err("The zip archive contains an unsafe path".into());
        };
        let mut comps = enclosed.components();
        let Some(std::path::Component::Normal(top)) = comps.next() else {
            continue;
        };
        let top_str = top.to_string_lossy().to_string();
        if top_str.starts_with("__MACOSX") || top_str.starts_with('.') {
            continue;
        }
        top_folders.insert(top_str);

        if entry.is_dir() {
            continue;
        }

        let rel: std::path::PathBuf = comps.collect();
        if rel.as_os_str().is_empty() {
            return Err("Files must be inside the desk folder, not at the zip root".into());
        }
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        if rel_str.starts_with('.') || rel_str.contains("/.") {
            continue;
        }

        let mut buf = Vec::new();
        entry
            .read_to_end(&mut buf)
            .map_err(|_| format!("Could not read {rel_str} from the zip archive"))?;
        files.insert(rel_str, buf);
    }

    if top_folders.len() != 1 {
        return Err("The zip archive must contain exactly one top-level desk folder".into());
    }

    let desk_bytes = files
        .remove("desk.json")
        .ok_or_else(|| "The zip archive is missing desk.json inside the desk folder".to_string())?;
    let desk: Desk = serde_json::from_slice(&desk_bytes).map_err(|e| format!("desk.json could not be read: {e}"))?;

    let mut photos = Photos::new();
    for (rel, data) in files {
        if rel.starts_with("photos/") {
            sanitize_rel_path(&rel)?;
            photos.insert(rel, data);
        }
    }

    for doc in &desk.documents {
        if let Some(photo_path) = &doc.photo {
            let normalized = photo_path.replace('\\', "/");
            if !photos.contains_key(&normalized) {
                return Err(format!("Photo {normalized} for {} is missing from the zip archive", doc.doc_id));
            }
        }
    }

    Ok((desk, photos))
}
