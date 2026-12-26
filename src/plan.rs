//! Week planner: orders paid checks within assistant_days and decide_by_day to maximize
//! expected branch gain (20% of possible extra safe loan * 1/2 - fee), suggests free calls
//! to people who know a moving claim first-hand and gain nothing, and assigns LEND/CHECK/DECLINE.

use crate::engine::{Claim, FileResult, Status, Weight, calculate};
use crate::model::{Check, Desk, Fact, FactKind, LoanFile, Person, Policy};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedCheck {
    pub check_id: String,
    pub start_day: u32,
    pub back_day: u32,
    pub why: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedCall {
    pub person_id: String,
    pub why: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejectedItem {
    pub id: String,
    pub why: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeekPlan {
    pub checks: Vec<PlannedCheck>,
    pub calls: Vec<PlannedCall>,
    pub not_worth_it: Vec<RejectedItem>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Decision {
    Lend,
    Check,
    Decline,
    Pending,
}

#[derive(Clone, Debug, Default)]
pub struct PlanState {
    /// Currently running check: (check_id, start_day). Stays first until its answer is back.
    pub in_progress: Option<(String, u32)>,
    /// Checks whose answers have already come back.
    pub completed_checks: HashSet<String>,
    /// People who have already been called.
    pub called_people: HashSet<String>,
    /// Total calls already used on this desk.
    pub calls_used: u32,
    /// Files currently PENDING because an unread paper could affect them.
    pub pending_files: HashSet<String>,
}

/// Decides LEND / CHECK / DECLINE / PENDING for one file given the current week plan.
/// LEND = no check for that file in the plan; CHECK = one is; DECLINE = safe amount 0 and no planned check could change it.
pub fn decide_file(file: &LoanFile, result: Option<&FileResult>, pending: bool, plan: &WeekPlan) -> (Decision, Option<String>) {
    if pending || result.is_none() {
        return (Decision::Pending, None);
    }
    let res = result.unwrap();
    let file_checks: HashSet<&str> = file.checks.iter().map(|c| c.check_id.as_str()).collect();
    if let Some(planned) = plan.checks.iter().find(|c| file_checks.contains(c.check_id.as_str())) {
        return (Decision::Check, Some(planned.check_id.clone()));
    }
    if res.safe_amount <= 0 { (Decision::Decline, None) } else { (Decision::Lend, None) }
}

struct Candidate<'a> {
    file: &'a LoanFile,
    check: &'a Check,
    effective_fee: i64,
    extra_safe: i64,
    value: f64,
    /// A planned call may settle the same claims for free.
    after_call: bool,
    why_pick: String,
}

/// Plans remaining checks (trying every feasible order) and free calls starting on `day`.
pub fn plan_week(desk: &Desk, day: u32, results: &BTreeMap<String, FileResult>, facts: &[Fact], policy: &Policy, state: &PlanState) -> WeekPlan {
    let assistant_days = policy.effective_assistant_days(desk.assistant_days);
    let calls_allowed = policy.effective_calls_allowed(desk.calls_allowed);
    let calls_used = state.calls_used.max(state.called_people.len() as u32);
    let mut plan = WeekPlan::default();

    // 1. Keep any in-progress check first until its answer is back.
    let mut next_day = day.max(1);
    let mut active_id: Option<&str> = None;
    if let Some((cid, started)) = &state.in_progress
        && !state.completed_checks.contains(cid)
        && let Some((_, chk)) = find_check(desk, cid)
    {
        let back_day = started + chk.days.saturating_sub(1);
        plan.checks.push(PlannedCheck {
            check_id: chk.check_id.clone(),
            start_day: *started,
            back_day,
            why: format!("Already started on day {started}; due back at end of day {back_day}."),
        });
        next_day = next_day.max(back_day + 1);
        active_id = Some(cid.as_str());
    }

    // 2. Calls come first: suggest up to `calls_allowed` free calls to neutral people who could
    //    settle a witness-settleable moving claim for free, and record which files are covered.
    let call_covered_files = plan_calls(desk, results, facts, policy, state, calls_allowed.saturating_sub(calls_used), &mut plan);

    // 3. Evaluate every remaining paid check against the file's open moving claims.
    let mut candidates: Vec<Candidate> = vec![];
    let mut max_file_extra: HashMap<&str, i64> = HashMap::new();

    for file in &desk.files {
        let file_facts: Vec<&Fact> = facts.iter().filter(|f| f.file_id == file.file_id).collect();
        let res = results.get(&file.file_id);
        let pending = state.pending_files.contains(&file.file_id) || res.is_none();

        if let Some(r) = res {
            max_file_extra.insert(&file.file_id, (r.best_case_amount - r.safe_amount).max(0));
        }

        for check in &file.checks {
            if state.completed_checks.contains(&check.check_id) || active_id == Some(check.check_id.as_str()) {
                continue;
            }
            if pending {
                plan.not_worth_it.push(RejectedItem {
                    id: check.check_id.clone(),
                    why: format!("File {} has an unread paper; wait until it is read.", file.file_id),
                });
                continue;
            }
            let res = res.unwrap();
            let extra_cap = (res.best_case_amount - res.safe_amount).max(0);
            if extra_cap == 0 {
                plan.not_worth_it.push(RejectedItem {
                    id: check.check_id.clone(),
                    why: format!(
                        "File {} is already at its maximum safe amount ({}); this check cannot raise it.",
                        file.file_id,
                        taka(res.safe_amount)
                    ),
                });
                continue;
            }

            let effective_fee = policy.effective_check_fee(check.fee);
            let finish_if_now = next_day + check.days.saturating_sub(1);
            if check.days == 0 || finish_if_now > assistant_days || finish_if_now > file.decide_by_day {
                plan.not_worth_it.push(RejectedItem {
                    id: check.check_id.clone(),
                    why: format!(
                        "Takes {} day(s) from day {}; would finish on day {}, past assistant limit ({}) or file deadline (day {}).",
                        check.days, next_day, finish_if_now, assistant_days, file.decide_by_day
                    ),
                });
                continue;
            }

            match evaluate_check(file, check, res, &file_facts, policy) {
                Ok((extra_safe, claim_summary, matched_kinds)) => {
                    // A free call may settle the same claims today. The check stays in the plan, because the
                    // call may settle nothing, but goes after equally good checks.
                    let caller = call_covered_files
                        .get(&file.file_id)
                        .filter(|_| !matched_kinds.is_empty() && matched_kinds.iter().all(|&k| claim_can_be_settled_by_call(res, k, policy)));
                    let expected_gain = (extra_safe as f64) * 0.20 * 0.5;
                    let value = expected_gain - (effective_fee as f64);
                    if value <= 0.0 {
                        plan.not_worth_it.push(RejectedItem {
                            id: check.check_id.clone(),
                            why: format!(
                                "Expected gain {} (10% of {} extra loan) does not cover the {} fee.",
                                taka(expected_gain.round() as i64),
                                taka(extra_safe),
                                taka(effective_fee)
                            ),
                        });
                    } else {
                        candidates.push(Candidate {
                            file,
                            check,
                            effective_fee,
                            extra_safe,
                            value,
                            after_call: caller.is_some(),
                            why_pick: format!(
                                "Could unlock up to {} on {} ({}); expected net gain {} after {} fee.{}",
                                taka(extra_safe),
                                file.file_id,
                                claim_summary,
                                taka(value.round() as i64),
                                taka(effective_fee),
                                caller.map(|c| format!(" Call {c} first: a clear answer would make this unnecessary.")).unwrap_or_default()
                            ),
                        });
                    }
                }
                Err(reason) => {
                    plan.not_worth_it.push(RejectedItem {
                        id: check.check_id.clone(),
                        why: reason,
                    });
                }
            }
        }
    }

    candidates.sort_by(|a, b| a.after_call.cmp(&b.after_call).then(b.value.total_cmp(&a.value)));

    // 4. Exhaustively try feasible orders of candidate checks starting at `next_day` (with branch-and-bound pruning).
    let mut best_order: Vec<usize> = vec![];
    let mut best_score = 0.0f64;
    let mut best_days = u32::MAX;
    let mut current: Vec<usize> = vec![];
    let mut used = vec![false; candidates.len()];
    let mut visited: usize = 0;

    search_orders(
        &candidates,
        &max_file_extra,
        next_day,
        assistant_days,
        &mut used,
        &mut current,
        &mut best_order,
        &mut best_score,
        &mut best_days,
        &mut visited,
    );

    let chosen_set: HashSet<usize> = best_order.iter().copied().collect();
    let mut cur_day = next_day;
    for &idx in &best_order {
        let c = &candidates[idx];
        let start_day = cur_day;
        let back_day = start_day + c.check.days.saturating_sub(1);
        plan.checks.push(PlannedCheck {
            check_id: c.check.check_id.clone(),
            start_day,
            back_day,
            why: c.why_pick.clone(),
        });
        cur_day = back_day + 1;
    }

    for (idx, c) in candidates.iter().enumerate() {
        if !chosen_set.contains(&idx) {
            plan.not_worth_it.push(RejectedItem {
                id: c.check.check_id.clone(),
                why: format!(
                    "Worth {} net, but displaced by higher-value checks within the {} assistant days and file deadlines.",
                    taka(c.value.round() as i64),
                    assistant_days
                ),
            });
        }
    }

    plan
}

/// Money as it is written in Bangladesh: Tk 3,70,000.
fn taka(amount: i64) -> String {
    let digits = amount.unsigned_abs().to_string();
    let mut out = String::from(if amount < 0 { "Tk -" } else { "Tk " });
    for (i, d) in digits.chars().enumerate() {
        let left = digits.len() - i;
        if i > 0 && (left == 3 || left > 3 && left % 2 == 1) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

fn find_check<'a>(desk: &'a Desk, check_id: &str) -> Option<(&'a LoanFile, &'a Check)> {
    for f in &desk.files {
        if let Some(c) = f.checks.iter().find(|c| c.check_id == check_id) {
            return Some((f, c));
        }
    }
    None
}

const MAX_SEARCH_NODES: usize = 200_000;

#[allow(clippy::too_many_arguments)]
fn search_orders(
    candidates: &[Candidate],
    max_file_extra: &HashMap<&str, i64>,
    cur_day: u32,
    assistant_days: u32,
    used: &mut [bool],
    current: &mut Vec<usize>,
    best_order: &mut Vec<usize>,
    best_score: &mut f64,
    best_days: &mut u32,
    visited: &mut usize,
) {
    *visited += 1;
    if *visited > MAX_SEARCH_NODES {
        return;
    }

    let score = schedule_value(candidates, max_file_extra, current);
    let total_days: u32 = current.iter().map(|&i| candidates[i].check.days).sum();
    if score > *best_score + 1e-6 || ((score - *best_score).abs() <= 1e-6 && score > 0.0 && total_days < *best_days) {
        *best_score = score;
        *best_days = total_days;
        *best_order = current.clone();
    }

    // Optimistic upper bound: sum of positive values of all remaining checks that still fit.
    let remaining_bound: f64 = (0..candidates.len())
        .filter(|&i| !used[i])
        .filter(|&i| {
            let back_day = cur_day + candidates[i].check.days.saturating_sub(1);
            back_day <= assistant_days && back_day <= candidates[i].file.decide_by_day
        })
        .map(|i| candidates[i].value.max(0.0))
        .sum();
    if score + remaining_bound < *best_score - 1e-6 {
        return;
    }

    for i in 0..candidates.len() {
        if used[i] {
            continue;
        }
        let c = &candidates[i];
        let back_day = cur_day + c.check.days.saturating_sub(1);
        if back_day <= assistant_days && back_day <= c.file.decide_by_day {
            used[i] = true;
            current.push(i);
            search_orders(
                candidates,
                max_file_extra,
                back_day + 1,
                assistant_days,
                used,
                current,
                best_order,
                best_score,
                best_days,
                visited,
            );
            current.pop();
            used[i] = false;
        }
    }
}

/// Computes total expected net value of a check subset, capping combined extra safe loan per file.
fn schedule_value(candidates: &[Candidate], max_file_extra: &HashMap<&str, i64>, order: &[usize]) -> f64 {
    let mut extra_by_file: HashMap<&str, i64> = HashMap::new();
    let mut total_fees = 0i64;
    for &i in order {
        let c = &candidates[i];
        let entry = extra_by_file.entry(&c.file.file_id).or_insert(0);
        *entry += c.extra_safe;
        total_fees += c.effective_fee;
    }
    let total_extra: i64 = extra_by_file.into_iter().map(|(fid, sum)| sum.min(*max_file_extra.get(fid).unwrap_or(&sum))).sum();
    (total_extra as f64) * 0.20 * 0.5 - (total_fees as f64)
}

/// Evaluates whether a check can settle at least one moving open claim on `file`,
/// rejecting checks that target the wrong plot, survey, or years.
fn evaluate_check(file: &LoanFile, check: &Check, res: &FileResult, file_facts: &[&Fact], policy: &Policy) -> Result<(i64, String, Vec<FactKind>), String> {
    let moving: Vec<&Claim> = res.claims.iter().filter(|c| c.status == Status::Open && c.moves).collect();
    if moving.is_empty() {
        return Err(format!("No open claim on {} moves the safe amount.", file.file_id));
    }

    let what_lower = check.what.to_lowercase();
    let what_years = extract_years(&check.what);

    // Trap 1: Wrong survey (SA vs RS) for the searched years.
    let rs_starts = file_facts.iter().filter(|f| f.kind == FactKind::PlotAlias).filter_map(|f| f.from_year).min();
    let mentions_rs = has_word(&what_lower, "rs");
    let mentions_sa = has_word(&what_lower, "sa");
    if let Some(y) = rs_starts
        && !what_years.is_empty()
    {
        if mentions_rs && !mentions_sa && what_years.iter().all(|&yr| yr < y) {
            return Err(format!("RS survey started in {y}, so searching the RS index for {:?} answers nothing.", what_years));
        }
        if mentions_sa && !mentions_rs && what_years.iter().all(|&yr| yr >= y) {
            return Err(format!(
                "SA survey was replaced by RS in {y}, so searching the SA index for {:?} answers nothing.",
                what_years
            ));
        }
    }

    // Trap 2: Wrong plot number.
    let valid_plots = valid_plot_numbers(file, file_facts);
    for mentioned in extract_plot_numbers(&check.what) {
        if !valid_plots.contains(&mentioned) {
            return Err(format!("Searches plot {mentioned}, which does not match {} ({}).", file.file_id, file.plot));
        }
    }

    // Match check against each moving open claim.
    let what_refs = extract_ref_numbers(&check.what);
    let mut matched: Vec<&Claim> = vec![];
    for c in &moving {
        if check_matches_claim(&what_lower, &what_years, &what_refs, c, file_facts) {
            matched.push(c);
        }
    }

    if matched.is_empty() {
        return Err(format!("Does not address any open claim that moves {}'s safe amount.", file.file_id));
    }

    let full_extra = (res.best_case_amount - res.safe_amount).max(0);
    let extra = if matched.len() == moving.len() {
        full_extra
    } else {
        estimate_subset_extra(file, file_facts, policy, res.safe_amount, &matched).unwrap_or_else(|| full_extra / (moving.len() as i64).max(1))
    };

    let summary = matched.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join("; ");
    let matched_kinds: Vec<FactKind> = matched.iter().map(|c| c.kind).collect();
    Ok((extra.min(full_extra), summary, matched_kinds))
}

fn check_matches_claim(what_lower: &str, what_years: &[i64], what_refs: &HashSet<String>, claim: &Claim, file_facts: &[&Fact]) -> bool {
    let claim_facts: Vec<&Fact> = claim
        .evidence
        .iter()
        .filter_map(|e| file_facts.iter().copied().find(|f| f.id == e.fact_id || (f.doc_id == e.doc_id && f.quote == e.quote)))
        .collect();

    // If the check explicitly names deed/loan/suit numbers, check if any matches the claim.
    let claim_refs: HashSet<String> = claim_facts
        .iter()
        .flat_map(|f| [f.deed_no.as_deref(), f.loan_no.as_deref()])
        .flatten()
        .map(norm_ref)
        .filter(|s| !s.is_empty())
        .collect();

    if !what_refs.is_empty() && !claim_refs.is_empty() {
        let exact_ref = what_refs.iter().any(|wr| {
            claim_refs
                .iter()
                .any(|cr| cr == wr || cr.starts_with(&format!("{wr}/")) || wr.starts_with(&format!("{cr}/")))
        });
        if exact_ref {
            return true;
        }
        // Check named specific deed/account/suit numbers, none of which match this claim's numbers.
        return false;
    }

    // If the check searches specific years, check overlap with claim's known years.
    if !what_years.is_empty() {
        let (y_min, y_max) = (*what_years.iter().min().unwrap(), *what_years.iter().max().unwrap());
        let claim_years: Vec<i64> = claim_facts.iter().copied().filter_map(fact_year).collect();
        if !claim_years.is_empty() {
            let overlaps = claim_years.iter().any(|&cy| cy >= y_min && cy <= y_max);
            if !overlaps {
                return false;
            }
        }
    }

    // Keyword match by claim kind.
    let kind_match = match claim.kind {
        FactKind::Child | FactKind::Spouse => has_any(what_lower, &["birth", "child", "heir", "warish", "family", "marriage", "nikah", "daughter", "son"]),
        FactKind::Death | FactKind::DeathOrder => has_any(what_lower, &["death", "burial", "graveyard", "clinic", "hospital", "dates", "died", "funeral"]),
        FactKind::Transfer => has_any(
            what_lower,
            &[
                "sale",
                "gift",
                "heba",
                "deed",
                "transfer",
                "seller",
                "buyer",
                "endorsement",
                "index",
                "search",
                "register",
                "volume",
            ],
        ),
        FactKind::Mortgage | FactKind::Release => has_any(
            what_lower,
            &["mortgage", "release", "discharge", "loan", "account", "bank", "repaid", "redemption", "charge"],
        ),
        FactKind::CourtOrder | FactKind::CourtOrderLifted => has_any(what_lower, &["court", "injunction", "suit", "order", "stay", "restraint", "case", "lifted"]),
        _ => false,
    };
    if !kind_match {
        return false;
    }

    // For Transfer claims, if the check names specific people, verify at least one matches the claim.
    if claim.kind == FactKind::Transfer {
        let claim_people: Vec<String> = claim_facts
            .iter()
            .flat_map(|f| [f.a.as_deref(), f.b.as_deref()])
            .flatten()
            .map(|s| s.to_lowercase())
            .collect();
        if !claim_people.is_empty() {
            // Check if another claim's person is explicitly named while none of this claim's people are.
            let mentions_this = claim_people.iter().any(|p| p.split_whitespace().any(|w| w.len() >= 4 && what_lower.contains(w)));
            let mentions_deed_or_generic = what_refs.is_empty() && !mentions_this && what_lower.contains(" for ") && !what_lower.contains("plot");
            if mentions_deed_or_generic {
                return false;
            }
        }
    }

    true
}

/// Estimates how much safe_amount rises if `matched` claims are settled favorably by an office.
fn estimate_subset_extra(file: &LoanFile, file_facts: &[&Fact], policy: &Policy, base_safe: i64, matched: &[&Claim]) -> Option<i64> {
    let base_facts: Vec<Fact> = file_facts.iter().map(|f| (*f).clone()).collect();
    // Try settling all matched claims as true and as false (for 1-2 claims, try all combinations).
    let n = matched.len().min(3);
    let mut best_safe = base_safe;
    for mask in 0..(1usize << n) {
        let mut trial = base_facts.clone();
        for (bit, claim) in matched.iter().take(n).enumerate() {
            let denies = (mask >> bit) & 1 == 1;
            if let Some(ev) = claim.evidence.first()
                && let Some(orig) = file_facts.iter().find(|f| f.id == ev.fact_id || (f.doc_id == ev.doc_id && f.quote == ev.quote))
            {
                let mut synth = (*orig).clone();
                synth.id = format!("SYNTH-{bit}");
                synth.doc_id = format!("SYNTH-DOC-{bit}");
                synth.speaker = "Planned check office".into();
                synth.speaker_is_office = true;
                synth.firsthand = true;
                synth.denies = denies;
                trial.push(synth);
            }
        }
        if let Ok(r) = calculate(file, &trial, policy) {
            best_safe = best_safe.max(r.safe_amount);
        }
    }
    let diff = best_safe - base_safe;
    (diff > 0).then_some(diff)
}

/// Returns true if an open moving claim of `kind` on `res` can still be settled by a neutral witness call
/// under `policy` (not office-only, and not already deadlocked by a contrary neutral witness).
fn claim_can_be_settled_by_call(res: &FileResult, kind: FactKind, policy: &Policy) -> bool {
    if policy.is_office_only(kind) {
        return false;
    }
    res.claims.iter().filter(|c| c.status == Status::Open && c.moves && c.kind == kind).any(|c| {
        if policy.contrary_witness_blocks {
            let has_agree = c.evidence.iter().any(|e| e.weight == Weight::Witness && e.supports);
            let has_deny = c.evidence.iter().any(|e| e.weight == Weight::Witness && !e.supports);
            !(has_agree && has_deny)
        } else {
            true
        }
    })
}

fn plan_calls(
    desk: &Desk,
    results: &BTreeMap<String, FileResult>,
    facts: &[Fact],
    policy: &Policy,
    state: &PlanState,
    calls_remaining: u32,
    plan: &mut WeekPlan,
) -> HashMap<String, String> {
    let mut eligible: Vec<(&Person, i64, String)> = vec![];
    let mut covered_files: HashMap<String, String> = HashMap::new();

    for person in &desk.people {
        if state.called_people.contains(&person.person_id) {
            continue;
        }
        let Some(file) = desk.files.iter().find(|f| f.file_id == person.file_id) else {
            plan.not_worth_it.push(RejectedItem {
                id: person.person_id.clone(),
                why: format!("Linked file {} is not on this desk.", person.file_id),
            });
            continue;
        };
        if state.pending_files.contains(&file.file_id) {
            plan.not_worth_it.push(RejectedItem {
                id: person.person_id.clone(),
                why: format!("File {} has an unread paper; wait before calling.", file.file_id),
            });
            continue;
        }
        let Some(res) = results.get(&file.file_id) else {
            continue;
        };
        let extra = (res.best_case_amount - res.safe_amount).max(0);
        let moving: Vec<&Claim> = res.claims.iter().filter(|c| c.status == Status::Open && c.moves).collect();
        if extra == 0 || moving.is_empty() {
            plan.not_worth_it.push(RejectedItem {
                id: person.person_id.clone(),
                why: format!("File {} has no open claim that can change the safe amount.", file.file_id),
            });
            continue;
        }

        // Check whether at least one open moving claim on this file can actually be settled by a witness call.
        let settleable: Vec<&Claim> = moving.iter().copied().filter(|c| claim_can_be_settled_by_call(res, c.kind, policy)).collect();
        if settleable.is_empty() {
            plan.not_worth_it.push(RejectedItem {
                id: person.person_id.clone(),
                why: format!(
                    "Open claims on {} require an office record or already have conflicting neutral witnesses; a call cannot settle them.",
                    file.file_id
                ),
            });
            continue;
        }

        // Rule 11: cannot settle if the person gains from the loan or outcome.
        if person.name.eq_ignore_ascii_case(&file.borrower) {
            plan.not_worth_it.push(RejectedItem {
                id: person.person_id.clone(),
                why: format!("{} is the borrower and gains from the loan, so their word cannot settle a claim.", person.name),
            });
            continue;
        }
        let has_money_interest = facts.iter().any(|f| {
            f.kind == FactKind::MoneyInterest
                && !f.denies
                && f.a.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(&person.name))
                && f.b.as_deref().is_none_or(|b| b.eq_ignore_ascii_case(&file.borrower))
        });
        if has_money_interest {
            plan.not_worth_it.push(RejectedItem {
                id: person.person_id.clone(),
                why: format!("{} has a money interest in {}'s loan and cannot settle a claim.", person.name, file.file_id),
            });
            continue;
        }
        let already_gains = settleable
            .iter()
            .all(|c| c.evidence.iter().any(|e| e.speaker.eq_ignore_ascii_case(&person.name) && e.weight == Weight::Gains));
        if already_gains {
            plan.not_worth_it.push(RejectedItem {
                id: person.person_id.clone(),
                why: format!("{} stands to gain from the outcome on {}, so their word cannot settle it.", person.name, file.file_id),
            });
            continue;
        }

        let saves_paid_check = !file.checks.is_empty();
        let priority_bonus = if saves_paid_check { 1 } else { 0 };
        let why = if saves_paid_check {
            format!(
                "Free call to {} ({}) on {} (up to {} at stake) can settle an open claim before paying for a check.",
                person.name,
                person.known_as,
                file.file_id,
                taka(extra)
            )
        } else {
            format!(
                "Free call to {} ({}) on {} (up to {} at stake) from a neutral first-hand contact.",
                person.name,
                person.known_as,
                file.file_id,
                taka(extra)
            )
        };
        eligible.push((person, extra + priority_bonus * 1_000_000_000, why));
    }

    // Highest-value calls first (preferring files where a free call can save a paid check).
    eligible.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.person_id.cmp(&b.0.person_id)));

    for (i, (person, _, why)) in eligible.into_iter().enumerate() {
        if (i as u32) < calls_remaining {
            covered_files.entry(person.file_id.clone()).or_insert_with(|| person.name.clone());
            plan.calls.push(PlannedCall {
                person_id: person.person_id.clone(),
                why,
            });
        } else {
            plan.not_worth_it.push(RejectedItem {
                id: person.person_id.clone(),
                why: "Call limit reached; higher-value calls take priority.".into(),
            });
        }
    }
    covered_files
}

// ---------------------------------------------------------------- text helpers

fn has_any(text: &str, words: &[&str]) -> bool {
    words.iter().any(|w| text.contains(w))
}

fn has_word(text: &str, word: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric()).any(|t| t == word)
}

fn extract_years(text: &str) -> Vec<i64> {
    let mut years = vec![];
    for tok in text.split(|c: char| !c.is_ascii_digit()) {
        if tok.len() == 4
            && let Ok(y) = tok.parse::<i64>()
            && (1900..=2099).contains(&y)
        {
            years.push(y);
        }
    }
    years
}

fn extract_plot_numbers(text: &str) -> Vec<String> {
    let tokens: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()).collect();
    let mut out = vec![];
    for w in tokens.windows(2) {
        let prefix = w[0].to_lowercase();
        if matches!(prefix.as_str(), "rs" | "sa" | "plot" | "dag") && w[1].chars().all(|c| c.is_ascii_digit()) && !w[1].is_empty() {
            out.push(w[1].trim_start_matches('0').to_string());
        }
    }
    out
}

fn valid_plot_numbers(file: &LoanFile, file_facts: &[&Fact]) -> HashSet<String> {
    let mut set: HashSet<String> = extract_plot_numbers(&file.plot).into_iter().collect();
    for tok in file.plot.split(|c: char| !c.is_ascii_digit()) {
        if !tok.is_empty() {
            set.insert(tok.trim_start_matches('0').to_string());
        }
    }
    for f in file_facts.iter().filter(|f| f.kind == FactKind::PlotAlias) {
        for num in f.plot.iter().flat_map(|p| p.split(|c: char| !c.is_ascii_digit())).filter(|n| !n.is_empty()) {
            set.insert(num.trim_start_matches('0').to_string());
        }
    }
    set
}

fn extract_ref_numbers(text: &str) -> HashSet<String> {
    let mut refs = HashSet::new();
    let tokens: Vec<&str> = text.split_whitespace().collect();
    for (i, raw) in tokens.iter().enumerate() {
        let cleaned = raw.trim_matches(|c: char| !c.is_ascii_digit() && c != '/');
        if cleaned.contains('/') && cleaned.chars().all(|c| c.is_ascii_digit() || c == '/') {
            refs.insert(norm_ref(cleaned));
        } else if cleaned.len() >= 3 && cleaned.chars().all(|c| c.is_ascii_digit()) {
            let prev = i.checked_sub(1).and_then(|j| tokens.get(j)).map(|s| s.to_lowercase()).unwrap_or_default();
            if matches!(prev.as_str(), "deed" | "deeds" | "account" | "loan" | "suit" | "sale" | "no" | "no." | "and") {
                refs.insert(norm_ref(cleaned));
            }
        }
    }
    refs
}

fn norm_ref(s: &str) -> String {
    s.chars()
        .filter_map(|c| match c {
            '0'..='9' | '/' => Some(c),
            '০'..='৯' => char::from_digit(c as u32 - '০' as u32, 10),
            _ => None,
        })
        .collect::<String>()
        .trim_start_matches('0')
        .to_string()
}

fn fact_year(f: &Fact) -> Option<i64> {
    if let Some(d) = &f.date
        && d.len() >= 4
        && let Ok(y) = d[..4].parse::<i64>()
    {
        return Some(y);
    }
    f.bn_year.map(|by| by + 593)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Check, Desk, Fact, FactKind, LoanFile, Person, Policy};

    fn mk_file(id: &str, requested: i64, decide_by_day: u32, checks: Vec<Check>) -> LoanFile {
        LoanFile {
            file_id: id.into(),
            borrower: format!("Borrower {id}"),
            mouza: "SampleMouza".into(),
            plot: "RS 1001".into(),
            area_decimals: 100.0,
            price_per_decimal: 20_000.0,
            requested,
            decide_by_day,
            starting_record: format!("Borrower {id} owned 100 decimals."),
            checks,
        }
    }

    fn mk_start(file_id: &str) -> Fact {
        Fact {
            id: format!("{file_id}-S"),
            doc_id: format!("{file_id}-START"),
            file_id: file_id.into(),
            kind: FactKind::StartShare,
            quote: "owned 100".into(),
            speaker: "Office".into(),
            speaker_is_office: true,
            firsthand: true,
            denies: false,
            a: Some(format!("Borrower {file_id}")),
            b: None,
            sex: None,
            date: None,
            date_before: None,
            bn_year: None,
            bn_month: None,
            bn_day: None,
            registered: None,
            decimals: Some(100.0),
            share: None,
            plot_share: None,
            inside: None,
            inside_decimals: None,
            deed_no: None,
            loan_no: None,
            plot: None,
            survey: None,
            from_year: None,
            to_year: None,
            found_deeds: vec![],
            refers_to: vec![],
            corrected_by: None,
        }
    }

    #[test]
    fn rejects_wrong_survey_and_picks_best_order() {
        let f1 = mk_file(
            "F1",
            800_000,
            2,
            vec![
                Check {
                    check_id: "F1-SA".into(),
                    what: "Search the SA 202 sale index for Borrower F1 in 1997".into(),
                    days: 2,
                    fee: 350,
                },
                Check {
                    check_id: "F1-RS".into(),
                    what: "Get the RS 1001 index for 1997".into(),
                    days: 1,
                    fee: 135,
                },
            ],
        );
        let f2 = mk_file(
            "F2",
            900_000,
            5,
            vec![Check {
                check_id: "F2-M".into(),
                what: "Ask bank about mortgage 111/2018".into(),
                days: 3,
                fee: 400,
            }],
        );
        let desk = Desk {
            desk_id: "T".into(),
            week_starts: "2026-12-27".into(),
            assistant_days: 5,
            calls_allowed: 1,
            questions_per_call: 6,
            files: vec![f1.clone(), f2.clone()],
            people: vec![Person {
                person_id: "P1".into(),
                name: "Borrower F1".into(),
                file_id: "F1".into(),
                known_as: "Borrower".into(),
            }],
            documents: vec![],
        };

        let mut facts = vec![mk_start("F1"), mk_start("F2")];
        // F1 has PlotAlias SA 202 -> RS 1001 from 2008, and an open 1997 transfer of 40 decimals.
        facts.push(Fact {
            kind: FactKind::PlotAlias,
            quote: "সাবেক এসএ দাগ ২০২, নতুন নম্বর আরএস দাগ ১০০১".into(),
            plot: Some("SA 202 / RS 1001".into()),
            from_year: Some(2008),
            doc_id: "D1".into(),
            id: "A1".into(),
            ..mk_start("F1")
        });
        facts.push(Fact {
            kind: FactKind::Transfer,
            quote: "sold 40 decimals in 1997".into(),
            speaker: "Witness A".into(),
            speaker_is_office: false,
            firsthand: true,
            a: Some("Borrower F1".into()),
            b: Some("Buyer X".into()),
            date: Some("1997-12-01".into()),
            registered: Some("yes".into()),
            decimals: Some(40.0),
            doc_id: "D2".into(),
            id: "T1".into(),
            ..mk_start("F1")
        });
        // F2 has an open mortgage of 50 decimals (deed 111/2018).
        facts.push(Fact {
            kind: FactKind::Mortgage,
            quote: "mortgaged 50 decimals deed 111/2018".into(),
            speaker: "Witness B".into(),
            speaker_is_office: false,
            firsthand: true,
            a: Some("Borrower F2".into()),
            b: Some("Bank".into()),
            deed_no: Some("111/2018".into()),
            decimals: Some(50.0),
            doc_id: "D3".into(),
            id: "M1".into(),
            ..mk_start("F2")
        });

        let policy = Policy::default();
        let mut results = BTreeMap::new();
        results.insert(
            "F1".into(),
            calculate(&f1, &facts.iter().filter(|f| f.file_id == "F1").cloned().collect::<Vec<_>>(), &policy).unwrap(),
        );
        results.insert(
            "F2".into(),
            calculate(&f2, &facts.iter().filter(|f| f.file_id == "F2").cloned().collect::<Vec<_>>(), &policy).unwrap(),
        );

        let plan = plan_week(&desk, 1, &results, &facts, &policy, &PlanState::default());

        // F1-RS must be rejected (RS started in 2008, check asks for 1997).
        assert!(plan.not_worth_it.iter().any(|r| r.id == "F1-RS"));
        // F1-SA (days 1-2, deadline 2) must run before F2-M (days 3-5, deadline 5).
        assert_eq!(plan.checks.len(), 2);
        assert_eq!(plan.checks[0].check_id, "F1-SA");
        assert_eq!((plan.checks[0].start_day, plan.checks[0].back_day), (1, 2));
        assert_eq!(plan.checks[1].check_id, "F2-M");
        assert_eq!((plan.checks[1].start_day, plan.checks[1].back_day), (3, 5));

        // P1 (borrower) rejected.
        assert!(plan.calls.is_empty());
        assert!(plan.not_worth_it.iter().any(|r| r.id == "P1"));

        // Decisions: both have planned checks -> CHECK.
        assert_eq!(decide_file(&f1, results.get("F1"), false, &plan), (Decision::Check, Some("F1-SA".into())));
    }

    #[test]
    fn a_free_call_keeps_the_check_planned_and_office_only_policy_blocks_calls() {
        let f1 = mk_file(
            "F1",
            800_000,
            5,
            vec![Check {
                check_id: "F1-SA".into(),
                what: "Search the RS 1001 sale index for Borrower F1 in 2019".into(),
                days: 2,
                fee: 350,
            }],
        );
        let desk = Desk {
            desk_id: "T3".into(),
            week_starts: "2026-12-27".into(),
            assistant_days: 5,
            calls_allowed: 1,
            questions_per_call: 6,
            files: vec![f1.clone()],
            people: vec![
                Person {
                    person_id: "P1".into(),
                    name: "Borrower F1".into(),
                    file_id: "F1".into(),
                    known_as: "Borrower".into(),
                },
                Person {
                    person_id: "P2".into(),
                    name: "Neutral Witness".into(),
                    file_id: "F1".into(),
                    known_as: "Neighbour".into(),
                },
            ],
            documents: vec![],
        };
        let mut facts = vec![mk_start("F1")];
        facts.push(Fact {
            kind: FactKind::Transfer,
            quote: "sold 40 decimals in 2019".into(),
            speaker: "Witness A".into(),
            speaker_is_office: false,
            firsthand: true,
            a: Some("Borrower F1".into()),
            b: Some("Buyer X".into()),
            date: Some("2019-06-01".into()),
            registered: Some("yes".into()),
            decimals: Some(40.0),
            doc_id: "D2".into(),
            id: "T1".into(),
            ..mk_start("F1")
        });

        // Under default policy, a free call to P2 is suggested and paid check F1-SA stays planned.
        let policy = Policy::default();
        let mut results = BTreeMap::new();
        results.insert("F1".into(), calculate(&f1, &facts, &policy).unwrap());
        let plan = plan_week(&desk, 1, &results, &facts, &policy, &PlanState::default());
        assert_eq!(plan.calls.len(), 1);
        assert_eq!(plan.calls[0].person_id, "P2");
        assert_eq!(plan.checks[0].check_id, "F1-SA");
        assert!(plan.checks[0].why.contains("Call Neutral Witness first"));

        // Under office-only policy for transfers, call P2 cannot settle it, so paid check F1-SA runs!
        let mut office_policy = Policy::default();
        office_policy.office_only_kinds.insert("transfer".into());
        let mut results2 = BTreeMap::new();
        results2.insert("F1".into(), calculate(&f1, &facts, &office_policy).unwrap());
        let plan2 = plan_week(&desk, 1, &results2, &facts, &office_policy, &PlanState::default());
        assert!(plan2.calls.is_empty());
        assert!(plan2.not_worth_it.iter().any(|r| r.id == "P2"));
        assert_eq!(plan2.checks.len(), 1);
        assert_eq!(plan2.checks[0].check_id, "F1-SA");
    }

    #[test]
    fn in_progress_stays_first_and_decisions_cover_lend_decline_pending() {
        let mut f1 = mk_file(
            "F1",
            800_000,
            5,
            vec![
                Check {
                    check_id: "F1-K1".into(),
                    what: "Ask bank about mortgage 222/2020".into(),
                    days: 3,
                    fee: 200,
                },
                Check {
                    check_id: "F1-WRONG".into(),
                    what: "Search RS 9999 for Borrower F1".into(),
                    days: 1,
                    fee: 100,
                },
            ],
        );
        f1.plot = "RS 739".into();
        let f2 = mk_file("F2", 500_000, 5, vec![]);
        let desk = Desk {
            desk_id: "T2".into(),
            week_starts: "2026-12-27".into(),
            assistant_days: 5,
            calls_allowed: 2,
            questions_per_call: 6,
            files: vec![f1.clone(), f2.clone()],
            people: vec![],
            documents: vec![],
        };
        let mut facts = vec![mk_start("F1"), mk_start("F2")];
        // F1 has an open mortgage of 100 decimals -> safe_amount 0, best_case 800,000.
        facts.push(Fact {
            kind: FactKind::Mortgage,
            quote: "mortgaged 100 decimals deed 222/2020".into(),
            speaker: "Witness".into(),
            speaker_is_office: false,
            firsthand: true,
            a: Some("Borrower F1".into()),
            b: Some("Bank".into()),
            deed_no: Some("222/2020".into()),
            decimals: Some(100.0),
            doc_id: "D1".into(),
            id: "M1".into(),
            ..mk_start("F1")
        });
        // F2 has settled court order over all 100 decimals -> safe_amount 0, no checks -> DECLINE.
        facts.push(Fact {
            kind: FactKind::CourtOrder,
            quote: "court froze 100 decimals".into(),
            speaker: "Court".into(),
            speaker_is_office: true,
            firsthand: true,
            a: Some("Borrower F2".into()),
            decimals: Some(100.0),
            doc_id: "D2".into(),
            id: "C1".into(),
            ..mk_start("F2")
        });

        let policy = Policy::default();
        let mut results = BTreeMap::new();
        results.insert(
            "F1".into(),
            calculate(&f1, &facts.iter().filter(|f| f.file_id == "F1").cloned().collect::<Vec<_>>(), &policy).unwrap(),
        );
        results.insert(
            "F2".into(),
            calculate(&f2, &facts.iter().filter(|f| f.file_id == "F2").cloned().collect::<Vec<_>>(), &policy).unwrap(),
        );

        let state = PlanState {
            in_progress: Some(("F1-K1".into(), 1)),
            ..PlanState::default()
        };
        let plan = plan_week(&desk, 2, &results, &facts, &policy, &state);
        assert_eq!(plan.checks.len(), 1);
        assert_eq!((plan.checks[0].start_day, plan.checks[0].back_day), (1, 3));
        assert!(plan.not_worth_it.iter().any(|r| r.id == "F1-WRONG"));

        assert_eq!(decide_file(&f1, results.get("F1"), false, &plan), (Decision::Check, Some("F1-K1".into())));
        assert_eq!(decide_file(&f2, results.get("F2"), false, &plan), (Decision::Decline, None));
        assert_eq!(decide_file(&f2, results.get("F2"), true, &plan), (Decision::Pending, None));
    }
}
