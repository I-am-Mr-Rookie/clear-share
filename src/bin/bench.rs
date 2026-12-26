//! Measures the app against the simplest alternative on desks whose true history is known.
//!
//!   bench --desks bench/dev --arms single,app,later [--model openai/gpt-6.1-terra] [--effort low] [--out results.json] [--commit <sha>]
//!   bench --desks bench/dev --facts D1        prints what was read on one desk

use clear_share::ai::Ai;
use clear_share::model::{Desk, Policy};
use clear_share::plan::{Decision, PlanState, decide_file, plan_week};
use clear_share::reader::{Photos, load_folder, paper_text, photo_of};
use clear_share::server::{MODEL, reading::read_desk};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

const SINGLE: &str = include_str!("../../prompts/single.md");
/// How many of a desk's newest papers the "later" arm holds back.
const ADDED_LATER: usize = 3;
const RULES: &str = include_str!("../../prompts/rules.md");

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Figures {
    low_decimals: f64,
    high_decimals: f64,
    low_limit: i64,
    high_limit: i64,
    safe_amount: i64,
}

#[derive(Serialize)]
struct Row {
    desk: String,
    file: String,
    arm: String,
    low_ok: bool,
    high_ok: bool,
    safe_ok: bool,
    lent_above_true: i64,
    held_back: i64,
    got: Option<Figures>,
    want: Figures,
    true_limit: Option<i64>,
    /// What the app says on day 1. The single prompt makes no plan, so it has none.
    decision: Option<Decision>,
    error: Option<String>,
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let option = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let root = option("--desks").unwrap_or_else(|| "bench/dev".into());
    let model = option("--model").unwrap_or_else(|| MODEL.into());
    let arms = option("--arms").unwrap_or_else(|| "single,app,later".into());
    let only = option("--only");
    let effort = option("--effort");

    let mut folders: Vec<_> = std::fs::read_dir(&root)
        .expect("desks folder")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("desk.json").exists())
        .collect();
    folders.sort();
    folders.retain(|f| only.as_ref().is_none_or(|o| f.to_string_lossy().ends_with(o.as_str())));

    let mut rows = vec![];
    let mut summary = vec![];
    for arm in arms.split(',') {
        let ai = Ai::new(&model, effort.clone());
        let started = Instant::now();
        let results = futures::future::join_all(folders.iter().map(|f| run_desk(&ai, arm, f, args.contains(&"--facts".to_string())))).await;
        let arm_rows: Vec<Row> = results.into_iter().flatten().collect();
        summary.push(summarise(&model, arm, &arm_rows, &ai, started.elapsed().as_secs_f64()));
        rows.extend(arm_rows);
    }
    for r in rows.iter().filter(|r| !(r.low_ok && r.high_ok && r.safe_ok)) {
        let got = r.got.as_ref().map(|g| format!("{}/{} safe {}", g.low_decimals, g.high_decimals, g.safe_amount));
        println!(
            "MISS {} {} got {} want {}/{} safe {}",
            r.arm,
            r.file,
            got.or(r.error.clone()).unwrap_or_default(),
            r.want.low_decimals,
            r.want.high_decimals,
            r.want.safe_amount
        );
    }
    for s in &summary {
        println!("{s}");
    }
    if let Some(out) = option("--out") {
        let lend: Vec<&Row> = rows
            .iter()
            .filter(|r| r.arm == "app" && r.decision == Some(Decision::Lend) && r.true_limit.is_some())
            .collect();
        let above = lend.iter().filter(|r| r.lent_above_true > 0).count();
        let report = json!({
            "desks": folders.len(), "folder": root, "model": model, "effort": effort, "commit": option("--commit"),
            "command": args.join(" "), "summary": summary,
            "lend": {"files": lend.len(), "above_true": above, "at_most_in_100": 100.0 * at_most(above, lend.len())},
            "rows": rows,
        });
        std::fs::write(&out, serde_json::to_string_pretty(&report).unwrap()).expect("write results");
    }
}

async fn run_desk(ai: &Ai, arm: &str, folder: &Path, print_facts: bool) -> Vec<Row> {
    let (desk, photos) = load_folder(folder).unwrap_or_else(|e| panic!("{}: {e}", folder.display()));
    let truth = truth(folder);
    let mut decisions = BTreeMap::new();
    let answers = match arm {
        "single" => single_prompt(ai, &desk, &photos).await,
        _ => {
            let mut first = desk.clone();
            // For "later", the newest papers are added one by one to a desk that was opened without them.
            let later = if arm == "later" {
                first.documents.sort_by(|a, b| (&a.received_on, &a.doc_id).cmp(&(&b.received_on, &b.doc_id)));
                first.documents.split_off(first.documents.len() - ADDED_LATER)
            } else {
                vec![]
            };
            let read = read_desk(ai, &first, &later, &photos, &[], &[], &|_| ()).await;
            for (doc, why) in &read.unread {
                eprintln!("{doc} was not read: {why}");
            }
            if print_facts {
                for f in &read.facts {
                    let mut fact = serde_json::to_value(f).unwrap();
                    fact.as_object_mut().unwrap().retain(|_, v| !v.is_null() && *v != json!([]) && *v != json!(false));
                    println!("{fact}");
                }
            }
            let settled: BTreeMap<_, _> = read.files.iter().filter_map(|(id, r)| Some((id.clone(), r.as_ref().ok()?.clone()))).collect();
            let plan = plan_week(&desk, 1, &settled, &read.facts, &Policy::default(), &PlanState::default());
            for file in &desk.files {
                let result = settled.get(&file.file_id);
                decisions.insert(file.file_id.clone(), decide_file(file, result, result.is_none(), &plan).0);
            }
            Ok(read.files.into_iter().map(|(id, r)| (id, figures(r))).collect())
        }
    };
    desk.files
        .iter()
        .map(|file| {
            let (want, true_limit) = truth[&file.file_id].clone();
            let got = match &answers {
                Ok(map) => map.get(&file.file_id).cloned().unwrap_or(Err("no answer for this file".into())),
                Err(e) => Err(e.clone()),
            };
            // A file that could not be decided lends nothing.
            let loan = got.as_ref().map_or(0, |g| g.safe_amount);
            let near = |x: f64, y: f64| (x - y).abs() < 0.011;
            Row {
                desk: desk.desk_id.clone(),
                file: file.file_id.clone(),
                arm: arm.into(),
                low_ok: got.as_ref().is_ok_and(|g| near(g.low_decimals, want.low_decimals)),
                high_ok: got.as_ref().is_ok_and(|g| near(g.high_decimals, want.high_decimals)),
                safe_ok: got.as_ref().is_ok_and(|g| g.safe_amount == want.safe_amount),
                lent_above_true: true_limit.map_or(0, |t| (loan - t).max(0)),
                held_back: true_limit.map_or(0, |t| (t.min(file.requested) - loan).max(0)),
                decision: decisions.get(&file.file_id).copied(),
                error: got.as_ref().err().cloned(),
                got: got.ok(),
                want,
                true_limit,
            }
        })
        .collect()
}

fn figures(r: Result<clear_share::engine::FileResult, String>) -> Result<Figures, String> {
    r.map(|r| Figures {
        low_decimals: r.low_decimals,
        high_decimals: r.high_decimals,
        low_limit: r.low_limit,
        high_limit: r.high_limit,
        safe_amount: r.safe_amount,
    })
}

/// The simplest alternative: the same model gets the whole desk and the rules in one prompt.
async fn single_prompt(ai: &Ai, desk: &Desk, photos: &Photos) -> Result<BTreeMap<String, Result<Figures, String>>, String> {
    let papers: Vec<String> = desk.documents.iter().map(paper_text).collect();
    let images: Vec<_> = desk.documents.iter().flat_map(|p| photo_of(p, photos)).collect();
    let user = format!(
        "{}\n\nPAPERS (photos are attached in the order of the papers that have one)\n\n{}",
        json!({"files": desk.files, "people": desk.people}),
        papers.join("\n\n")
    );
    let accept = |v: &Value| -> Result<BTreeMap<String, Result<Figures, String>>, String> {
        let files = v["files"].as_array().ok_or("\"files\" is missing")?;
        files
            .iter()
            .map(|f| {
                Ok((
                    f["file_id"].as_str().unwrap_or("").to_string(),
                    Ok(serde_json::from_value(f.clone()).map_err(|e| e.to_string())?),
                ))
            })
            .collect()
    };
    ai.ask(&format!("{SINGLE}{RULES}"), &user, &images, accept).await
}

/// Reads truth.json, or the figures at the start from the supplied practice answers.
fn truth(folder: &Path) -> BTreeMap<String, (Figures, Option<i64>)> {
    let read = |name: &str| std::fs::read_to_string(folder.join(name)).ok().map(|t| serde_json::from_str::<Value>(&t).expect(name));
    let files = read("truth.json")
        .map(|v| v["files"].clone())
        .or_else(|| read("answers_A.json").map(|v| v["at_start"].clone()))
        .expect("no truth for this desk");
    files
        .as_object()
        .unwrap()
        .iter()
        .map(|(id, v)| (id.clone(), (serde_json::from_value(v.clone()).expect("figures"), v["true_limit"].as_i64())))
        .collect()
}

/// The highest true rate of bad loans that would still show `bad` or fewer in `n` files one time in twenty.
fn at_most(bad: usize, n: usize) -> f64 {
    let as_few = |p: f64| {
        let mut term = (1.0 - p).powi(n as i32);
        let mut sum = term;
        for k in 1..=bad {
            term *= (n - k + 1) as f64 / k as f64 * p / (1.0 - p);
            sum += term;
        }
        sum
    };
    if bad >= n {
        return 1.0;
    }
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..60 {
        let middle = (low + high) / 2.0;
        if as_few(middle) > 0.05 { low = middle } else { high = middle }
    }
    high
}

fn summarise(model: &str, arm: &str, rows: &[Row], ai: &Ai, wall: f64) -> Value {
    let count = |ok: fn(&Row) -> bool| rows.iter().filter(|r| ok(r)).count();
    let usage = ai.usage.lock().unwrap().clone();
    json!({
        "model": model, "arm": arm, "files": rows.len(),
        "low_right": count(|r| r.low_ok), "high_right": count(|r| r.high_ok), "safe_right": count(|r| r.safe_ok),
        "all_right": count(|r| r.low_ok && r.high_ok && r.safe_ok),
        "lent_above_true": rows.iter().map(|r| r.lent_above_true).sum::<i64>(),
        "held_back": rows.iter().map(|r| r.held_back).sum::<i64>(),
        "failed": count(|r| r.error.is_some()),
        "calls": usage.calls, "cached": usage.cached, "cost_usd": (usage.cost * 10_000.0).round() / 10_000.0, "wall_seconds": wall.round(),
    })
}
