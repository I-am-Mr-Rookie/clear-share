//! The web server: the routes of docs/contract.md, and the built web page.

mod calls;
mod circulars;
mod desk;
pub mod reading;
#[cfg(test)]
mod tests;
mod upload;
mod week;

use crate::ai::Ai;
use crate::store::{self, Cause, Record};
use axum::Router;
use axum::extract::{DefaultBodyLimit, Multipart, Path, Request, State};
use axum::http::{StatusCode, Uri, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use desk::Live;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// The chat model that reads the papers. `MODEL` in the environment replaces it.
pub const MODEL: &str = "openai/gpt-6.1-terra";

pub struct App {
    ai: Ai,
    dir: PathBuf,
    web: PathBuf,
    desks: RwLock<HashMap<String, Live>>,
}

pub type Shared = Arc<App>;

/// A refused request: the status and a plain sentence for Nasrin.
pub struct Fail(StatusCode, String);

impl IntoResponse for Fail {
    fn into_response(self) -> Response {
        (self.0, axum::Json(json!({"error": self.1}))).into_response()
    }
}

fn refuse(why: impl Into<String>) -> Fail {
    Fail(StatusCode::BAD_REQUEST, why.into())
}

fn missing(what: &str) -> Fail {
    Fail(StatusCode::NOT_FOUND, format!("That {what} could not be found."))
}

fn not_saved(e: std::io::Error) -> Fail {
    eprintln!("not saved: {e}");
    Fail(
        StatusCode::INTERNAL_SERVER_ERROR,
        "That could not be saved, so nothing was changed. Please try again.".into(),
    )
}

type Answer = Result<axum::Json<Value>, Fail>;

impl App {
    /// Loads every desk kept in `dir` and carries on any reading a restart cut short.
    pub fn open(dir: PathBuf, web: PathBuf, ai: Ai) -> std::io::Result<Shared> {
        let desks: HashMap<String, Live> = store::load_all(&dir)?.into_iter().map(|r| (r.id.clone(), Arc::new(Mutex::new(r)))).collect();
        let unfinished: Vec<Live> = desks.values().filter(|d| d.lock().unwrap().is_reading()).cloned().collect();
        let app = Arc::new(App {
            ai,
            dir,
            web,
            desks: RwLock::new(desks),
        });
        for live in unfinished {
            desk::spawn(&app, &live);
        }
        Ok(app)
    }

    fn desk(&self, id: &str) -> Result<Live, Fail> {
        self.desks.read().unwrap().get(id).cloned().ok_or_else(|| missing("desk"))
    }

    /// The AI for one request made by hand, on a dead address if the judges' switch is on.
    fn ai_once(&self, live: &Live) -> Ai {
        let mut r = live.lock().unwrap();
        if !std::mem::take(&mut r.fail_next) {
            return self.ai.clone();
        }
        self.keep(&r);
        self.ai.broken()
    }

    /// Changes a desk. Nothing is changed when `change` refuses or the result cannot be saved.
    fn change<T>(&self, live: &Live, change: impl FnOnce(&mut Record) -> Result<T, Fail>) -> Result<T, Fail> {
        let mut record = live.lock().unwrap();
        let mut next = record.clone();
        let out = change(&mut next)?;
        store::save(&self.dir, &next).map_err(not_saved)?;
        *record = next;
        Ok(out)
    }
}

pub fn router(app: Shared) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/api/desks", post(create))
        .route("/api/desks/{id}", get(show))
        .route("/api/desks/{id}/reset", post(reset))
        .route("/api/desks/{id}/day", post(set_day))
        .route("/api/desks/{id}/checks/{check_id}", post(set_check))
        .route("/api/desks/{id}/papers", post(add_paper))
        .route("/api/desks/{id}/papers/{doc_id}/retry", post(retry))
        .route("/api/desks/{id}/papers/{doc_id}/photo", post(clearer_photo))
        .route("/api/desks/{id}/photos/{doc_id}", get(photo))
        .route("/api/desks/{id}/facts/{fact_id}", patch(correct))
        .route("/api/desks/{id}/circulars", post(circulars::preview))
        .route("/api/desks/{id}/circulars/{circular_id}/accept", post(circulars::accept))
        .route("/api/desks/{id}/calls", post(calls::start))
        .route("/api/calls/{call_id}", get(calls::show))
        .route("/api/calls/{call_id}/reply", post(calls::reply))
        .route("/api/desks/{id}/fail-next", post(fail_next))
        .route("/api/desks/{id}/decisions.json", get(export))
        .route("/api/proof", get(proof))
        .fallback(web_page)
        // Room for the form around a 30 MB file.
        .layer(DefaultBodyLimit::max(upload::MAX_BYTES + 64 * 1024))
        .layer(axum::middleware::from_fn(plain_errors))
        .with_state(app)
}

/// The framework refuses some requests in its own words; the contract wants ours.
async fn plain_errors(request: Request, next: Next) -> Response {
    let response = next.run(request).await;
    let status = response.status();
    let ours = response.headers().get(header::CONTENT_TYPE).is_some_and(|t| t == "application/json");
    if ours || !(status.is_client_error() || status.is_server_error()) {
        return response;
    }
    let why = match status {
        StatusCode::PAYLOAD_TOO_LARGE => upload::TOO_BIG,
        StatusCode::NOT_FOUND => "There is nothing at that address.",
        StatusCode::METHOD_NOT_ALLOWED => "That cannot be done at this address.",
        _ => "The app could not understand that request.",
    };
    Fail(status, why.into()).into_response()
}

async fn health() -> axum::Json<Value> {
    let commit = std::env::var("RAILWAY_GIT_COMMIT_SHA")
        .or_else(|_| std::env::var("COMMIT"))
        .unwrap_or_else(|_| "unknown".into());
    axum::Json(json!({"ok": true, "commit": commit}))
}

/// The text fields and files of a form.
async fn form(mut parts: Multipart) -> Result<HashMap<String, Vec<u8>>, Fail> {
    let failed = |e: axum::extract::multipart::MultipartError| {
        let why = if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            upload::TOO_BIG
        } else {
            "The upload did not arrive whole. Please try again."
        };
        Fail(e.status(), why.into())
    };
    let mut fields = HashMap::new();
    let mut total = 0;
    while let Some(field) = parts.next_field().await.map_err(failed)? {
        let name = field.name().unwrap_or("").to_string();
        let bytes = field.bytes().await.map_err(failed)?;
        total += bytes.len();
        if total > upload::MAX_BYTES {
            return Err(Fail(StatusCode::PAYLOAD_TOO_LARGE, upload::TOO_BIG.into()));
        }
        fields.insert(name, bytes.into());
    }
    Ok(fields)
}

/// An unpredictable desk address, seeded by the random keys of the standard hasher.
fn new_id() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let random = (RandomState::new().hash_one(now), RandomState::new().hash_one(now));
    desk_hash(format!("{now}{random:?}").as_bytes())
}

fn desk_hash(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).iter().take(12).map(|b| format!("{b:02x}")).collect()
}

async fn create(State(app): State<Shared>, parts: Multipart) -> Answer {
    let zip = form(parts).await?.remove("desk").ok_or_else(|| refuse("Please choose the desk zip to upload."))?;
    let (desk, photos) = upload::open_zip(&zip).map_err(refuse)?;
    let record = Record::new(new_id(), desk);
    let id = record.id.clone();
    for (path, bytes) in &photos {
        store::write_atomic(&app.dir.join(&id).join(path), bytes).map_err(not_saved)?;
    }
    store::save(&app.dir, &record).map_err(not_saved)?;
    let live = Arc::new(Mutex::new(record));
    app.desks.write().unwrap().insert(id.clone(), live.clone());
    desk::spawn(&app, &live);
    Ok(axum::Json(json!({"id": id})))
}

fn state_of(live: &Live) -> Answer {
    Ok(axum::Json(desk::state(&live.lock().unwrap())))
}

async fn show(State(app): State<Shared>, Path(id): Path<String>) -> Answer {
    state_of(&app.desk(&id)?)
}

async fn export(State(app): State<Shared>, Path(id): Path<String>) -> Answer {
    let live = app.desk(&id)?;
    let decisions = desk::decisions(&live.lock().unwrap());
    Ok(axum::Json(decisions))
}

async fn reset(State(app): State<Shared>, Path(id): Path<String>) -> Answer {
    let live = app.desk(&id)?;
    let photos = app.change(&live, |r| {
        let mut fresh = Record::new(r.id.clone(), r.desk.clone());
        for p in &mut fresh.desk.documents {
            if let Some(first) = r.first_photos.get(&p.doc_id) {
                p.photo = first.clone();
            }
        }
        fresh.version = r.version + 1;
        // What was read of the uploaded papers still holds, so they do not show as being read.
        fresh.landed = r.landed.clone();
        fresh
            .landed
            .read
            .retain(|d| r.desk.documents.iter().any(|p| p.doc_id == *d) && !r.first_photos.contains_key(d));
        let photos: Vec<String> = r.added.iter().filter_map(|p| p.photo.clone()).collect();
        *r = fresh;
        Ok(photos)
    })?;
    for path in photos {
        // A photo left behind does no harm.
        let _ = std::fs::remove_file(app.dir.join(&id).join(path));
    }
    desk::reread(&app, &live).await;
    state_of(&live)
}

/// Records something that changes no reading of the papers.
fn note(r: &mut Record, what: String) {
    r.causes.push(Cause { what, doc_id: None, words: None });
    desk::settle(r);
}

fn body<T: serde::de::DeserializeOwned>(json: Result<axum::Json<T>, axum::extract::rejection::JsonRejection>, wanted: &str) -> Result<T, Fail> {
    json.map(|j| j.0).map_err(|_| refuse(format!("Please send {wanted}.")))
}

type Body<T> = Result<axum::Json<T>, axum::extract::rejection::JsonRejection>;

#[derive(Deserialize)]
struct Day {
    day: u32,
}

async fn set_day(State(app): State<Shared>, Path(id): Path<String>, json: Body<Day>) -> Answer {
    let live = app.desk(&id)?;
    let Day { day } = body(json, "the day as a number")?;
    app.change(&live, |r| {
        let last = week::days(r) + 1;
        if !(1..=last).contains(&day) {
            return Err(refuse(format!("The day must be from 1 to {last}.")));
        }
        if r.day != day {
            r.day = day;
            note(r, format!("Day set to {day}"));
        }
        Ok(())
    })?;
    state_of(&live)
}

#[derive(Deserialize)]
struct CheckStatus {
    status: String,
}

async fn set_check(State(app): State<Shared>, Path((id, check_id)): Path<(String, String)>, json: Body<CheckStatus>) -> Answer {
    let live = app.desk(&id)?;
    let CheckStatus { status } = body(json, "the status, \"started\" or \"back\"")?;
    if status != "started" && status != "back" {
        return Err(refuse("A check can only be marked \"started\" or \"back\"."));
    }
    app.change(&live, |r| {
        let found = r
            .desk
            .files
            .iter()
            .find_map(|f| Some((f.decide_by_day, f.checks.iter().find(|c| c.check_id == check_id)?.days)));
        let (decide_by, days) = found.ok_or_else(|| missing("check"))?;
        if r.checks.get(&check_id) != Some(&status) {
            if status == "started" {
                if let Some((other, _)) = week::running(r) {
                    return Err(refuse(format!("The assistant is still on check {other}. One check at a time.")));
                }
                let free = week::free_from(r);
                if r.day < free {
                    return Err(refuse(format!(
                        "The last check took until the end of day {}. The next one can start on day {free}.",
                        free - 1
                    )));
                }
                let (back, last) = (r.day + days.saturating_sub(1), decide_by.min(week::days(r)));
                if back > last {
                    return Err(refuse(format!("Check {check_id} would be back on day {back}, but it is needed by day {last}.")));
                }
                r.started.insert(check_id.clone(), r.day);
            }
            let what = format!("Check {check_id} marked {status}");
            if status == "back" {
                week::came_back(r, &check_id);
            } else {
                r.checks.insert(check_id, status);
            }
            note(r, what);
        }
        Ok(())
    })?;
    state_of(&live)
}

async fn add_paper(State(app): State<Shared>, Path(id): Path<String>, parts: Multipart) -> Answer {
    let live = app.desk(&id)?;
    let mut fields = form(parts).await?;
    let mut text = |name: &str| {
        String::from_utf8(fields.remove(name).unwrap_or_default())
            .map(|s| s.trim().to_string())
            .map_err(|_| refuse("The text is not readable."))
    };
    let mut new = upload::NewPaper {
        given_by: text("given_by")?,
        received_on: text("received_on")?,
        kind: text("kind")?,
        text: text("text")?,
        file_id: text("file_id")?,
        check_id: text("check_id")?,
        photo: vec![],
    };
    new.photo = fields.remove("photo").unwrap_or_default();
    let check_id = new.check_id.clone();
    app.change(&live, |r| {
        let (paper, photo) = new.into_paper(&r.desk).map_err(refuse)?;
        if r.papers().any(|p| p.doc_id == paper.doc_id) {
            return Err(Fail(StatusCode::CONFLICT, "This paper is already on the desk.".into()));
        }
        if let Some(path) = &paper.photo {
            store::write_atomic(&app.dir.join(&r.id).join(path), &photo).map_err(not_saved)?;
        }
        if !check_id.is_empty() {
            week::came_back(r, &check_id);
        }
        r.causes.push(Cause {
            what: format!("Paper {} added, from {}", paper.doc_id, paper.given_by),
            doc_id: Some(paper.doc_id.clone()),
            words: None,
        });
        r.added.push(paper);
        r.version += 1;
        r.done.clear();
        Ok(())
    })?;
    desk::reread(&app, &live).await;
    state_of(&live)
}

async fn retry(State(app): State<Shared>, Path((id, doc_id)): Path<(String, String)>) -> Answer {
    let live = app.desk(&id)?;
    let again = app.change(&live, |r| {
        if doc_id != reading::START && !r.papers().any(|p| p.doc_id == doc_id) {
            return Err(missing("paper"));
        }
        if r.is_reading() || !r.landed.unread.contains_key(&doc_id) {
            return Ok(false);
        }
        // A paper that was added and then failed is already waiting to be written down.
        if !r.causes.iter().any(|c| c.doc_id.as_ref() == Some(&doc_id)) {
            let what = if doc_id == reading::START {
                "Starting records read again".into()
            } else {
                format!("Paper {doc_id} read again")
            };
            r.causes.push(Cause {
                what,
                doc_id: Some(doc_id.clone()),
                words: None,
            });
        }
        r.version += 1;
        r.done.clear();
        Ok(true)
    })?;
    if again {
        desk::reread(&app, &live).await;
    }
    state_of(&live)
}

/// Replaces a photo that could not be read.
async fn clearer_photo(State(app): State<Shared>, Path((id, doc_id)): Path<(String, String)>, parts: Multipart) -> Answer {
    let live = app.desk(&id)?;
    let photo = form(parts).await?.remove("photo").unwrap_or_default();
    let extension = upload::photo_type(&photo).map_err(refuse)?;
    app.change(&live, |r| {
        if r.is_reading() || !r.landed.unread.contains_key(&doc_id) {
            return Err(refuse("Only the photo of a paper that has not been read can be replaced."));
        }
        let path = format!("photos/clearer-{}-{doc_id}.{extension}", r.version);
        let paper = r
            .desk
            .documents
            .iter_mut()
            .chain(&mut r.added)
            .find(|p| p.doc_id == doc_id)
            .ok_or_else(|| missing("paper"))?;
        store::write_atomic(&app.dir.join(&r.id).join(&path), &photo).map_err(not_saved)?;
        let before = paper.photo.replace(path);
        r.first_photos.entry(doc_id.clone()).or_insert(before);
        r.causes.push(Cause {
            what: format!("A clearer photo of paper {doc_id} added"),
            doc_id: Some(doc_id.clone()),
            words: None,
        });
        r.version += 1;
        r.done.clear();
        Ok(())
    })?;
    desk::reread(&app, &live).await;
    state_of(&live)
}

async fn correct(State(app): State<Shared>, Path((id, fact_id)): Path<(String, String)>, json: Body<Map<String, Value>>) -> Answer {
    let live = app.desk(&id)?;
    let patch = body(json, "the fields to change")?;
    // A correction settles the claim, so an empty one must not count.
    if patch.is_empty() {
        return Err(refuse("Please say what to change."));
    }
    app.change(&live, |r| {
        let fact = r.landed.facts.iter().find(|f| f.id == fact_id).ok_or_else(|| missing("fact"))?.clone();
        let removed = patch.get("removed") == Some(&Value::Bool(true));
        let fixed = reading::correct(&fact, &patch).map_err(refuse)?;
        if !r.desk.files.iter().any(|f| f.file_id == fixed.file_id) {
            return Err(refuse(format!("There is no file {} on this desk.", fixed.file_id)));
        }
        let what = if removed {
            format!("Nasrin removed a reading of paper {}", fact.doc_id)
        } else {
            format!("Paper {} corrected by Nasrin: {}", fact.doc_id, Value::Object(patch.clone()))
        };
        match r.corrections.iter_mut().find(|c| c.fact_id == fact_id && c.was.doc_id == fact.doc_id) {
            Some(c) => c.patch.extend(patch),
            None => r.corrections.push(reading::Correction {
                fact_id: fact_id.clone(),
                was: fact.clone(),
                patch,
            }),
        }
        r.causes.push(Cause {
            what,
            doc_id: Some(fact.doc_id),
            words: Some(fixed.quote),
        });
        r.version += 1;
        r.done.clear();
        Ok(())
    })?;
    desk::reread(&app, &live).await;
    state_of(&live)
}

async fn fail_next(State(app): State<Shared>, Path(id): Path<String>) -> Answer {
    let live = app.desk(&id)?;
    app.change(&live, |r| {
        r.fail_next = true;
        Ok(())
    })?;
    Ok(axum::Json(json!({"armed": true})))
}

async fn photo(State(app): State<Shared>, Path((id, doc_id)): Path<(String, String)>) -> Result<Response, Fail> {
    let live = app.desk(&id)?;
    let path = live
        .lock()
        .unwrap()
        .papers()
        .find(|p| p.doc_id == doc_id)
        .and_then(|p| p.photo.clone())
        .ok_or_else(|| missing("photo"))?;
    let bytes = tokio::fs::read(app.dir.join(&id).join(&path)).await.map_err(|_| missing("photo"))?;
    Ok(([(header::CONTENT_TYPE, mime(&path))], bytes).into_response())
}

/// The measured results as the benchmark wrote them, and our notes on where the app is wrong.
async fn proof() -> Answer {
    let read = async |name: &str| {
        let text = tokio::fs::read(format!("bench/results/{name}.json")).await.ok()?;
        serde_json::from_slice::<serde_json::Value>(&text).ok()
    };
    let results = read("proof")
        .await
        .ok_or_else(|| Fail(StatusCode::NOT_FOUND, "No measured results have been published yet.".into()))?;
    Ok(axum::Json(json!({"results": results, "notes": read("notes").await})))
}

fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next().map(str::to_ascii_lowercase).as_deref() {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json" | "map") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// The built page. An address that names no file is one of the page's own screens.
async fn web_page(State(app): State<Shared>, uri: Uri) -> Result<Response, Fail> {
    let asked = uri.path().trim_matches('/');
    if asked == "api" || asked.starts_with("api/") {
        return Err(Fail(StatusCode::NOT_FOUND, "There is nothing at that address.".into()));
    }
    let named = upload::is_inside(asked) && asked.rsplit('/').next().is_some_and(|n| n.contains('.'));
    let file = if named { asked } else { "index.html" };
    let bytes = tokio::fs::read(app.web.join(file))
        .await
        .map_err(|_| Fail(StatusCode::NOT_FOUND, "There is nothing at that address.".into()))?;
    Ok(([(header::CONTENT_TYPE, mime(file))], bytes).into_response())
}
