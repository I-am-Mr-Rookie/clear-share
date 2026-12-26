//! The week's plan (rules 15 to 17). The AI only says which open claims a check's paper would
//! settle and who could know them first-hand; code tries every answer and every set of checks.

use crate::ai::Ai;
use crate::circular::{Change, calculate_under, desk_under};
use crate::engine::{Claim, FileResult, Status};
use crate::model::{Desk, Fact, LoanFile, Person};
use crate::reader::facts_for;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const LEADS: &str = "A bank officer plans one week for one loan file. You get the land, the open claims (numbered), \
the papers on the file, the checks a field assistant can order and the people who can be phoned. Return one JSON object: \
{\"checks\":[{\"check_id\":\"..\",\"claims\":[1]}],\"people\":[{\"person_id\":\"..\",\"claims\":[1]}]}.\n\
checks: the claims that the paper the check brings back would settle, yes or no. An office's record covers only \
the names, plot number, survey (SA is older, RS newer), mouza, deed or account number and years it names. A check \
naming another plot number, survey, person, number or years settles nothing. Another copy of a paper already held, \
a tax receipt or a record of rights settles nothing. The papers on the file show which account, deed and years belong to \
each claim: a check aimed at that same account, deed, case or search does settle it.\n\
people: the claims this person could know first-hand AND would gain nothing by. A person gains if the claim's \
answer, or the loan it supports, brings or saves land or money for them or their husband, wife, parent, child, \
brother or sister. Someone who gives up their own land by the fact does not gain. The borrower gains.";

/// The most claims on one file whose answers are all tried together.
const MAX_ANSWERS: usize = 8;
const MAX_CHECKS: usize = 16;

/// Which open claims (by key) each check and each person could answer.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Leads {
    pub checks: BTreeMap<String, Vec<String>>,
    pub people: BTreeMap<String, Vec<String>>,
}

pub struct Week<'a> {
    pub desk: &'a Desk,
    pub facts: &'a [Fact],
    /// Accepted circulars, oldest first.
    pub accepted: &'a [Vec<Change>],
    /// The working day about to start.
    pub day: u32,
    /// Checks whose answer is back.
    pub back: &'a [String],
    /// The check the assistant is on, and the day at whose end it is back.
    pub started: Option<(&'a str, u32)>,
    /// People already called.
    pub called: &'a [String],
    pub calls_used: u32,
    pub leads: &'a Leads,
}

#[derive(Clone, Debug, Serialize)]
pub struct PlannedCheck {
    pub check_id: String,
    pub start_day: u32,
    pub back_day: u32,
    pub why: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct PlannedCall {
    pub person_id: String,
    pub why: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Rejected {
    pub id: String,
    pub why: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Plan {
    pub checks: Vec<PlannedCheck>,
    pub calls: Vec<PlannedCall>,
    pub not_worth_it: Vec<Rejected>,
    /// "LEND", "CHECK" or "DECLINE" for every file that could be calculated.
    #[serde(skip)]
    pub decisions: BTreeMap<String, &'static str>,
}

/// Asks the AI what could answer each file's open claims. Stored answers make repeats free.
pub async fn leads(ai: &Ai, desk: &Desk, facts: &[Fact], accepted: &[Vec<Change>]) -> Result<Leads, String> {
    let jobs = desk.files.iter().map(|file| async move {
        let Ok(result) = calculate_under(desk, file, &facts_for(&file.file_id, facts), accepted) else {
            return Ok(Leads::default());
        };
        let people: Vec<&Person> = desk.people.iter().filter(|p| p.file_id == file.file_id).collect();
        let papers: Vec<&str> = desk
            .documents
            .iter()
            .filter(|p| p.file_id == file.file_id || result.claims.iter().any(|c| c.evidence.iter().any(|e| e.doc_id == p.doc_id)))
            .map(|p| p.typed_text.as_str())
            .collect();
        file_leads(ai, file, &result, &papers, &people).await
    });
    let mut all = Leads::default();
    for found in futures::future::join_all(jobs).await {
        let found: Leads = found?;
        all.checks.extend(found.checks);
        all.people.extend(found.people);
    }
    Ok(all)
}

async fn file_leads(ai: &Ai, file: &LoanFile, result: &FileResult, papers: &[&str], people: &[&Person]) -> Result<Leads, String> {
    let open: Vec<&Claim> = result.claims.iter().filter(|c| c.status == Status::Open).collect();
    if open.is_empty() || (file.checks.is_empty() && people.is_empty()) {
        return Ok(Leads::default());
    }
    let claims: Vec<Value> = open
        .iter()
        .enumerate()
        .map(|(i, c)| json!({"n": i + 1, "claim": c.text, "said": c.evidence.iter().map(|e| json!({"by": e.speaker, "words": e.quote})).collect::<Vec<_>>()}))
        .collect();
    let user = json!({
        "borrower": file.borrower, "mouza": file.mouza, "plot": file.plot,
        "open_claims": claims,
        "papers": papers,
        "checks": file.checks.iter().map(|c| json!({"check_id": c.check_id, "what": c.what})).collect::<Vec<_>>(),
        "people": people,
    });
    let accept = |v: &Value| -> Result<Leads, String> {
        let read = |list: &str, id: &str| -> Result<BTreeMap<String, Vec<String>>, String> {
            let mut out = BTreeMap::new();
            for item in v[list].as_array().ok_or(format!("\"{list}\" is missing"))? {
                let name = item[id].as_str().ok_or(format!("\"{id}\" is missing"))?;
                let numbers = item["claims"].as_array().ok_or("\"claims\" is missing")?;
                let keys = numbers
                    .iter()
                    .map(|n| n.as_u64().and_then(|n| open.get((n as usize).checked_sub(1)?)).map(|c| c.key.clone()))
                    .collect::<Option<Vec<_>>>()
                    .ok_or("a claim number is not in the list")?;
                out.insert(name.to_string(), keys);
            }
            Ok(out)
        };
        Ok(Leads {
            checks: read("checks", "check_id")?,
            people: read("people", "person_id")?,
        })
    };
    ai.ask(LEADS, &user.to_string(), &[], accept).await
}

/// The highest safe amount any answer to these claims could give. An answer is tried as the
/// office's own record saying yes or no.
fn best_safe(desk: &Desk, file: &LoanFile, facts: &[Fact], accepted: &[Vec<Change>], result: &FileResult, keys: &BTreeSet<&str>) -> i64 {
    let asked: Vec<(&Claim, &Fact)> = result
        .claims
        .iter()
        .filter(|c| c.status == Status::Open && keys.contains(c.key.as_str()))
        .filter_map(|c| {
            let said = c.evidence.iter().filter_map(|e| facts.iter().find(|f| f.id == e.fact_id && f.kind == c.kind));
            Some((c, said.max_by_key(|f| !f.denies)?))
        })
        .take(MAX_ANSWERS)
        .collect();
    let mut best = result.safe_amount;
    for mask in 0..if asked.is_empty() { 0 } else { 1usize << asked.len() } {
        let mut tried = facts.to_vec();
        for (i, (claim, fact)) in asked.iter().enumerate() {
            let mut answer = (*fact).clone();
            answer.id = format!("CHECK.{i}");
            answer.doc_id = "CHECK".into();
            answer.speaker = "the check".into();
            answer.speaker_is_office = true;
            answer.denies = mask >> i & 1 == 0;
            // The key holds the claim's own order of names, which matters for who died first.
            if let Some((a, b)) = claim.key.split_once(':').and_then(|(_, k)| k.rsplit_once('#')).and_then(|(k, _)| k.split_once('>')) {
                answer.a = (!a.is_empty()).then(|| a.to_string());
                answer.b = (!b.is_empty()).then(|| b.to_string());
            }
            tried.push(answer);
        }
        // Answers that contradict each other are not possible outcomes.
        if let Ok(r) = calculate_under(desk, file, &tried, accepted) {
            best = best.max(r.safe_amount);
        }
    }
    best
}

struct Case<'a> {
    file: &'a LoanFile,
    facts: Vec<Fact>,
    result: FileResult,
}

/// Tries every set of checks that fits. Within a set, the nearest decide-by day goes first: if any
/// order meets every deadline, that order does.
pub fn plan(w: &Week) -> Plan {
    let desk = desk_under(w.desk, w.accepted);
    let cases: Vec<Case> = desk
        .files
        .iter()
        .filter_map(|file| {
            let facts = facts_for(&file.file_id, w.facts);
            let result = calculate_under(w.desk, file, &facts, w.accepted).ok()?;
            Some(Case { file, facts, result })
        })
        .collect();
    let keys_of = |id: &str| w.leads.checks.get(id).into_iter().flatten().map(String::as_str);
    let running = w.started.filter(|(id, _)| !w.back.iter().any(|b| b == id));
    let free_from = running.map_or(w.day, |(_, back)| back.max(w.day) + 1);

    let mut candidates = vec![];
    let mut running_keys: Vec<BTreeSet<&str>> = vec![BTreeSet::new(); cases.len()];
    for (f, case) in cases.iter().enumerate() {
        for check in &case.file.checks {
            if running.is_some_and(|(id, _)| id == check.check_id) {
                running_keys[f].extend(keys_of(&check.check_id));
            } else if !w.back.contains(&check.check_id) {
                candidates.push((f, check));
            }
        }
    }

    let mut memo: BTreeMap<(usize, BTreeSet<&str>), i64> = BTreeMap::new();
    let mut safe_with = |f: usize, keys: BTreeSet<&'_ str>| -> i64 {
        let case = &cases[f];
        let keys: BTreeSet<&str> = case.result.claims.iter().map(|c| c.key.as_str()).filter(|k| keys.contains(k)).collect();
        *memo
            .entry((f, keys))
            .or_insert_with_key(|(_, keys)| best_safe(w.desk, case.file, &case.facts, w.accepted, &case.result, keys))
    };
    let last_day = |f: usize| cases[f].file.decide_by_day.min(desk.assistant_days);

    // Alone: what each check could add, and whether it can be back in time at all.
    let mut rejected = vec![];
    let mut useful = vec![];
    for &(f, check) in &candidates {
        let case = &cases[f];
        let gain = safe_with(f, running_keys[f].iter().copied().chain(keys_of(&check.check_id)).collect()) - safe_with(f, running_keys[f].clone());
        let answers_open = keys_of(&check.check_id).any(|k| case.result.claims.iter().any(|c| c.key == k && c.status == Status::Open));
        let reject = if !answers_open {
            Some(format!("Its answer would settle nothing that is still open on {}.", case.file.file_id))
        } else if free_from + check.days - 1 > last_day(f) {
            Some(format!("It could not be back by the end of day {}.", last_day(f)))
        } else {
            None
        };
        match reject {
            Some(why) => rejected.push(Rejected { id: check.check_id.clone(), why }),
            None => useful.push((f, check, gain)),
        }
    }
    useful.sort_by_key(|(f, c, gain)| (-(gain / 10 - c.fee), last_day(*f)));
    useful.truncate(MAX_CHECKS);
    useful.sort_by_key(|(f, c, _)| (last_day(*f), c.days, c.check_id.clone()));

    // Value = 20% of the possible extra safe loan, halved because the answer is unknown, less fees.
    let mut best: (i64, usize, usize) = (0, 0, 0);
    'sets: for mask in 1..1usize << useful.len() {
        let mut day = free_from;
        let mut fees = 0;
        let mut keys = running_keys.clone();
        for (_, &(f, check, _)) in useful.iter().enumerate().filter(|(i, _)| mask >> i & 1 == 1) {
            day += check.days;
            if day - 1 > last_day(f) {
                continue 'sets;
            }
            fees += check.fee;
            keys[f].extend(keys_of(&check.check_id));
        }
        let mut value = -fees;
        for (f, set) in keys.into_iter().enumerate() {
            if set.len() > running_keys[f].len() {
                value += (safe_with(f, set) - safe_with(f, running_keys[f].clone())) / 10;
            }
        }
        let size = mask.count_ones() as usize;
        if value > best.0 || (value == best.0 && best.2 != 0 && size < best.1) {
            best = (value, size, mask);
        }
    }

    let mut checks = vec![];
    let mut decisions = BTreeMap::new();
    if let Some((id, back)) = running {
        checks.push(PlannedCheck {
            check_id: id.to_string(),
            start_day: cases
                .iter()
                .flat_map(|c| &c.file.checks)
                .find(|c| c.check_id == id)
                .map_or(w.day, |c| (back + 1).saturating_sub(c.days)),
            back_day: back,
            why: "Already started; waiting for its answer.".into(),
        });
    }

    let mut day = free_from;
    let mut planned_files = BTreeSet::new();
    for (i, &(f, check, gain)) in useful.iter().enumerate() {
        let case = &cases[f];
        let safe = case.result.safe_amount;
        if best.2 >> i & 1 == 1 {
            planned_files.insert(f);
            let gain_text = if gain > 0 {
                format!("could raise {}'s safe amount from Tk {safe} to Tk {}", case.file.file_id, safe + gain)
            } else {
                format!("together with the other checks on {} could raise its safe amount above Tk {safe}", case.file.file_id)
            };
            checks.push(PlannedCheck {
                check_id: check.check_id.clone(),
                start_day: day,
                back_day: day + check.days - 1,
                why: format!("Its answer {gain_text}, for a fee of Tk {}.", check.fee),
            });
            day += check.days;
        } else {
            let why = if gain <= 0 {
                format!("Whatever it says alone, {}'s safe amount stays Tk {safe}.", case.file.file_id)
            } else if gain / 10 <= check.fee {
                format!("The possible gain to the bank (Tk {}) does not cover the fee of Tk {}.", gain / 10, check.fee)
            } else {
                "Other checks are worth more in the days left.".into()
            };
            rejected.push(Rejected { id: check.check_id.clone(), why });
        }
    }
    for (f, case) in cases.iter().enumerate() {
        let waiting = planned_files.contains(&f) || running.is_some_and(|(id, _)| case.file.checks.iter().any(|c| c.check_id == id));
        let decision = if waiting {
            "CHECK"
        } else if case.result.safe_amount == 0 {
            "DECLINE"
        } else {
            "LEND"
        };
        decisions.insert(case.file.file_id.clone(), decision);
    }

    // Calls cost nothing, so they go to whoever can speak on the most money still open.
    let mut callers = vec![];
    for person in desk.people.iter().filter(|p| !w.called.contains(&p.person_id)) {
        let known = w.leads.people.get(&person.person_id);
        let found = cases.iter().find(|c| c.file.file_id == person.file_id).map(|case| {
            let claims: Vec<&Claim> = case.result.claims.iter().filter(|c| c.moves && known.is_some_and(|k| k.contains(&c.key))).collect();
            let at_stake = case.result.best_case_amount - case.result.safe_amount;
            (claims, at_stake)
        });
        match found {
            Some((claims, at_stake)) if !claims.is_empty() && at_stake > 0 => callers.push((at_stake, claims.len(), person, claims[0].text.clone())),
            _ => rejected.push(Rejected {
                id: person.person_id.clone(),
                why: format!("{} knows nothing first-hand, without gaining, that would change a safe amount.", person.name),
            }),
        }
    }
    callers.sort_by_key(|(stake, n, p, _)| (-stake, usize::MAX - n, p.person_id.clone()));
    let left = desk.calls_allowed.saturating_sub(w.calls_used) as usize;
    let mut calls = vec![];
    for (i, (_, _, person, claim)) in callers.into_iter().enumerate() {
        if i < left {
            calls.push(PlannedCall {
                person_id: person.person_id.clone(),
                why: format!(
                    "Free: {} may know first-hand whether {claim}. Their word counts only if they gain nothing by it.",
                    person.name
                ),
            });
        } else {
            rejected.push(Rejected {
                id: person.person_id.clone(),
                why: "The calls left are better used on others.".into(),
            });
        }
    }

    Plan {
        checks,
        calls,
        not_worth_it: rejected,
        decisions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fact(id: &str, value: Value) -> Fact {
        let mut base = json!({"doc_id": id, "id": id, "file_id": "T1", "quote": "", "speaker": id});
        base.as_object_mut().unwrap().extend(value.as_object().unwrap().clone());
        serde_json::from_value(base).unwrap()
    }

    /// X holds all 40 decimals unless the open sale of 30 to Y happened.
    fn run(days: u32, fee: i64, day: u32, sold: f64) -> Plan {
        let desk: Desk = serde_json::from_value(json!({"desk_id": "T", "week_starts": "2026-12-27", "assistant_days": 5, "calls_allowed": 1, "questions_per_call": 6,
            "files": [{"file_id": "T1", "borrower": "X", "mouza": "M", "plot": "RS 1", "area_decimals": 40, "price_per_decimal": 40000, "requested": 900000, "decide_by_day": 3, "starting_record": "",
                "checks": [{"check_id": "K1", "what": "search", "days": days, "fee": fee}, {"check_id": "K2", "what": "tax receipt", "days": 1, "fee": 1}]}],
            "people": [{"person_id": "P1", "name": "N", "file_id": "T1", "known_as": "neighbour"}]}))
        .unwrap();
        let facts = [
            fact("T1-START", json!({"kind": "start_share", "a": "X"})),
            fact(
                "T1-01",
                json!({"kind": "transfer", "a": "X", "b": "Y", "decimals": sold, "firsthand": true, "date": "2020"}),
            ),
        ];
        let key = calculate_under(&desk, &desk.files[0], &facts, &[]).unwrap().claims[0].key.clone();
        let leads = Leads {
            checks: BTreeMap::from([("K1".into(), vec![key.clone()]), ("K2".into(), vec![])]),
            people: BTreeMap::from([("P1".into(), vec![key])]),
        };
        plan(&Week {
            desk: &desk,
            facts: &facts,
            accepted: &[],
            day,
            back: &[],
            started: None,
            called: &[],
            calls_used: 0,
            leads: &leads,
        })
    }

    #[test]
    fn buys_only_a_check_that_fits_and_pays_for_itself() {
        let bought = run(2, 500, 1, 30.0);
        assert_eq!(
            bought.checks.iter().map(|c| (c.check_id.as_str(), c.start_day, c.back_day)).collect::<Vec<_>>(),
            [("K1", 1, 2)]
        );
        assert_eq!(bought.decisions["T1"], "CHECK");
        assert_eq!(bought.calls[0].person_id, "P1");
        // Back too late, or a fee above a tenth of the Tk 600,000 it could add.
        assert!(run(2, 500, 3, 30.0).checks.is_empty());
        assert!(run(2, 60_001, 1, 30.0).checks.is_empty());
        // The whole plot may be gone: nothing is safe, and only a planned check keeps it open.
        assert_eq!(run(4, 500, 1, 40.0).decisions["T1"], "DECLINE");
        assert_eq!(run(2, 500, 1, 40.0).decisions["T1"], "CHECK");
    }

    /// cargo test plans_the_dev_desks -- --ignored --nocapture
    #[tokio::test]
    #[ignore = "spends money on the AI"]
    async fn plans_the_dev_desks() {
        let ai = Ai::new("anthropic/claude-haiku-5.5", None);
        for id in ["D1", "D2", "D3"] {
            let folder = format!("{}/bench/dev/desk_{id}", env!("CARGO_MANIFEST_DIR"));
            let (desk, photos) = crate::reader::load_folder(std::path::Path::new(&folder)).unwrap();
            let facts = crate::reader::read_each(&ai, &desk, &photos).await.unwrap();
            let leads = leads(&ai, &desk, &facts, &[]).await.unwrap();
            let p = plan(&Week {
                desk: &desk,
                facts: &facts,
                accepted: &[],
                day: 1,
                back: &[],
                started: None,
                called: &[],
                calls_used: 0,
                leads: &leads,
            });
            println!("{id} {:?}\n{}", p.decisions, serde_json::to_string_pretty(&p).unwrap());
        }
        let usage = ai.usage.lock().unwrap().clone();
        println!("AI: {} calls, {} stored, ${:.4}", usage.calls, usage.cached, usage.cost);
    }
}
