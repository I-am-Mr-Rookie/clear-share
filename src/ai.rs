//! One way to ask the AI for a JSON object, with retries, a cost record and a cache.

use base64::Engine as _;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default)]
pub struct Usage {
    pub calls: u32,
    pub cached: u32,
    pub cost: f64,
    pub seconds: f64,
}

#[derive(Clone)]
pub struct Ai {
    http: reqwest::Client,
    pub model: String,
    pub effort: Option<String>,
    key: String,
    url: String,
    cache: PathBuf,
    pub usage: Arc<Mutex<Usage>>,
}

pub struct Photo {
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

enum Failure {
    /// Worth asking again.
    Passing(String),
    /// Asking again will not help, such as a bad key or no credit.
    Lasting(String),
}

const ATTEMPTS: u32 = 3;
const UNPLUGGED: &str = "http://127.0.0.1:9";

impl Ai {
    pub fn new(model: &str, effort: Option<String>) -> Self {
        Ai {
            http: reqwest::Client::builder().timeout(Duration::from_secs(150)).build().expect("HTTP client"),
            model: model.into(),
            effort,
            key: std::env::var("OPENROUTER_API_KEY").unwrap_or_default(),
            url: std::env::var("AI_URL").unwrap_or_else(|_| "https://openrouter.ai/api/v1".into()),
            cache: std::env::var("CACHE_DIR").unwrap_or_else(|_| "data/cache".into()).into(),
            usage: Arc::default(),
        }
    }

    /// A copy whose next requests go to an address that never answers, for the judges' failure switch.
    pub fn broken(&self) -> Self {
        Ai {
            url: UNPLUGGED.into(),
            ..self.clone()
        }
    }

    /// The same connection and cost record with another model, for a second opinion.
    /// Answers are stored per model and prompt, so asking the same model the same thing again
    /// only returns its first answer.
    pub fn with_model(&self, model: &str, effort: Option<String>) -> Self {
        Ai {
            model: model.into(),
            effort,
            ..self.clone()
        }
    }

    /// Typed questions about `state`, answered by a decision model with probabilities. Nothing is stored.
    /// Fails unless every question got an answer of the type it asked for, so a missing answer
    /// can never pass for a "no".
    pub async fn decide(&self, state: &Value, questions: &Value) -> Result<Value, String> {
        let body = json!({"model": self.model, "state": state, "questions": questions});
        let mut problem = String::new();
        for attempt in 0..ATTEMPTS {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_millis(700 << attempt)).await;
            }
            match self.send("decisions", &body).await {
                Ok(answer) => {
                    let answers = &answer["answers"];
                    let asked = questions.as_object().ok_or("Questions must be an object")?;
                    match asked.iter().find(|(name, q)| answers[name.as_str()]["type"] != q["type"]) {
                        None => return Ok(answers.clone()),
                        Some((name, _)) => problem = format!("The AI did not answer \"{name}\""),
                    }
                }
                Err(Failure::Passing(e)) => problem = e,
                Err(Failure::Lasting(e)) => return Err(e),
            }
        }
        Err(problem)
    }

    /// `accept` turns the answer into something usable or says what is wrong with it.
    /// Good answers are stored under a hash of the whole request, so the same papers give the same
    /// reading whatever order they arrive in.
    pub async fn ask<T>(&self, system: &str, user: &str, photos: &[Photo], accept: impl Fn(&Value) -> Result<T, String>) -> Result<T, String> {
        let mut hash = Sha256::new();
        for part in [self.model.as_str(), self.effort.as_deref().unwrap_or(""), system, user] {
            hash.update((part.len() as u64).to_le_bytes());
            hash.update(part);
        }
        for p in photos {
            hash.update(&p.bytes);
        }
        let name: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        let stored = self.cache.join(format!("{name}.json"));
        let working = self.url != UNPLUGGED;
        if working
            && let Ok(text) = tokio::fs::read(&stored).await
            && let Ok(value) = serde_json::from_slice(&text)
            && let Ok(good) = accept(&value)
        {
            self.usage.lock().unwrap().cached += 1;
            return Ok(good);
        }

        let mut problem = String::new();
        for attempt in 0..ATTEMPTS {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_millis(700 << attempt)).await;
            }
            match self.request(system, user, photos, &problem).await {
                Ok(value) => match accept(&value) {
                    Ok(good) => {
                        // Losing the stored copy only costs a repeat request.
                        let _ = tokio::fs::create_dir_all(&self.cache).await;
                        let _ = tokio::fs::write(&stored, value.to_string()).await;
                        return Ok(good);
                    }
                    Err(e) => problem = e,
                },
                Err(Failure::Passing(e)) => problem = e,
                Err(Failure::Lasting(e)) => return Err(e),
            }
        }
        Err(problem)
    }

    async fn request(&self, system: &str, user: &str, photos: &[Photo], problem: &str) -> Result<Value, Failure> {
        let mut text = user.to_string();
        if !problem.is_empty() {
            text += &format!("\n\nYour last answer could not be used: {problem}. Answer again with one valid JSON object.");
        }
        let mut content = vec![json!({"type": "text", "text": text})];
        for p in photos {
            let data = base64::engine::general_purpose::STANDARD.encode(&p.bytes);
            content.push(json!({"type": "image_url", "image_url": {"url": format!("data:{};base64,{data}", p.mime)}}));
        }
        let mut body = json!({
            "model": self.model,
            "messages": [{"role": "system", "content": system}, {"role": "user", "content": content}],
            "response_format": {"type": "json_object"},
            "max_tokens": 24_000,
            "usage": {"include": true},
        });
        if let Some(effort) = &self.effort {
            body["reasoning"] = json!({"effort": effort});
        }
        let answer = self.send("chat/completions", &body).await?;
        let choice = &answer["choices"][0];
        if choice["finish_reason"] == "length" {
            return Err(Failure::Passing("The answer was cut off".into()));
        }
        let text = choice["message"]["content"].as_str().unwrap_or("");
        let json = text.find('{').zip(text.rfind('}')).filter(|(a, b)| a < b).map(|(a, b)| &text[a..=b]);
        json.and_then(|j| serde_json::from_str(j).ok())
            .ok_or_else(|| Failure::Passing("The answer was not valid JSON".into()))
    }

    async fn send(&self, path: &str, body: &Value) -> Result<Value, Failure> {
        let started = Instant::now();
        let sent = self.http.post(format!("{}/{path}", self.url)).bearer_auth(&self.key).json(body).send().await;
        let response = sent.map_err(|e| {
            Failure::Passing(if e.is_timeout() {
                "The AI service took too long".into()
            } else {
                "The AI service could not be reached".into()
            })
        })?;
        let status = response.status();
        let answer: Value = response.json().await.map_err(|_| Failure::Passing("The AI service sent an unreadable answer".into()))?;
        {
            let mut usage = self.usage.lock().unwrap();
            usage.calls += 1;
            usage.cost += answer["usage"]["cost"].as_f64().unwrap_or(0.0);
            usage.seconds += started.elapsed().as_secs_f64();
        }
        if !status.is_success() || !answer["error"].is_null() {
            let reason: String = answer["error"]["message"].as_str().unwrap_or("no reason given").chars().take(200).collect();
            let text = format!("The AI service refused the request ({}): {reason}", status.as_u16());
            let again = status.is_success() || status.is_server_error() || matches!(status.as_u16(), 408 | 409 | 429);
            return Err(if again { Failure::Passing(text) } else { Failure::Lasting(text) });
        }
        Ok(answer)
    }
}
