//! Head office circulars (Rules 19-20): AI parses a circular into typed policy changes,
//! a second model with a differently worded prompt cross-checks the reading, code compares
//! the typed changes, refuses anything unsafe or unmappable, surfaces genuine ambiguities
//! as explicit choices, and applies accepted circulars in order (later wins a clash).

use crate::ai::Ai;
use crate::engine::{FileResult, calculate};
use crate::model::{Desk, Fact, LoanFile, Policy};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const PRIMARY_PROMPT: &str = include_str!("../prompts/circular.md");

/// Differently worded second-opinion prompt so `Ai::ask` does not hit the first reading's cache
/// and the second model independently verifies every clause.
const BOTH: &str = include_str!("../prompts/circular_both.md");
const SECOND_PROMPT: &str = r#"You are an independent compliance reviewer for Padmapar Bank.
A credit officer received a circular (Bangla, English, or Banglish). Convert its operative rules into strict JSON typed changes, or refuse if anything is outside Rules 8-18 or cannot be represented exactly.

Output ONLY one JSON object:
{
  "status": "exact" | "ambiguous" | "refuse",
  "understood": "Plain-English explanation for the officer.",
  "touches_inheritance": false,
  "refusal_reason": null,
  "unmapped_sentences": [],
  "readings": [
    {
      "label": "Brief label for this interpretation",
      "changes": [
        {
          "scope": { "mouza": null, "undivided_only": false, "file_ids": [], "claim_kind": null },
          "change": { "type": "...", ... }
        }
      ]
    }
  ]
}

Strict checks:
- Inheritance (Rule 19): circulars may NEVER alter who inherits or heir fractions. If it mentions changing inheritance/heir shares, set touches_inheritance=true, status="refuse", readings=[].
- Ambiguity (Rule 20): if phrasing has two reasonable numeric/rule meanings that yield different loan limits (for example, lowering a percentage "by N%" can mean N percentage points off it, or N percent of it), set status="ambiguous" and provide both readings.
- Unmappable rules: if any operative requirement does not map cleanly to the allowed change types below, list it in unmapped_sentences and set status="refuse". When uncertain, refuse.
- Match mouza names to the exact English names provided in the desk context.

claim_kind values (or null): "death", "death_order", "child", "spouse", "transfer", "mortgage", "release", "court_order", "court_order_lifted". Sales and gifts, registered or not, map to "transfer": that mapping counts as exact and is never a reason to refuse.
The app already lets witnesses settle only what no office record settles, so a phrase saying a witness rule is only for claims that no record already proves restates how the app always works: it needs no scope or change, never goes in unmapped_sentences and is never a reason to refuse. The same holds for calling the witness "neutral", "independent", "first-hand" or "with nothing to gain": only such witnesses ever count.
How many days the assistant has or can work this week, in any wording ("only one working day in total"), maps exactly to set_assistant_days.

Allowed change types:
- {"type": "set_loan_percent", "value": <number>}
- {"type": "set_price_percent", "value": <number>}
- {"type": "set_fixed_price", "value": <number>}
- {"type": "set_undivided_percent", "value": <number>}
- {"type": "set_round_down_to", "value": <integer>}
- {"type": "set_max_loan", "value": <integer|null>}
- {"type": "set_max_decimals", "value": <number|null>}
- {"type": "set_mortgage_allowed", "value": <bool>}
- {"type": "set_court_order_blocks_file", "value": <bool>}
- {"type": "set_witnesses_needed", "count": <integer>}
- {"type": "set_contrary_witness_blocks", "value": <bool>}
- {"type": "set_office_only", "value": <bool>}
- {"type": "set_assistant_days", "value": <integer>}
- {"type": "adjust_assistant_days", "delta": <integer>}
- {"type": "set_calls_allowed", "value": <integer>}
- {"type": "adjust_calls_allowed", "delta": <integer>}
- {"type": "set_questions_per_call", "value": <integer>}
- {"type": "set_check_fee_percent", "value": <number>}
- {"type": "set_check_fee_cap", "value": <integer|null>}
"#;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scope {
    pub mouza: Option<String>,
    pub undivided_only: bool,
    pub file_ids: Vec<String>,
    pub claim_kind: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChangeKind {
    SetLoanPercent { value: f64 },
    SetPricePercent { value: f64 },
    SetFixedPrice { value: f64 },
    SetUndividedPercent { value: f64 },
    SetRoundDownTo { value: i64 },
    SetMaxLoan { value: Option<i64> },
    SetMaxDecimals { value: Option<f64> },
    SetMortgageAllowed { value: bool },
    SetCourtOrderBlocksFile { value: bool },
    SetWitnessesNeeded { count: usize },
    SetContraryWitnessBlocks { value: bool },
    SetOfficeOnly { value: bool },
    SetAssistantDays { value: u32 },
    AdjustAssistantDays { delta: i32 },
    SetCallsAllowed { value: u32 },
    AdjustCallsAllowed { delta: i32 },
    SetQuestionsPerCall { value: u32 },
    SetCheckFeePercent { value: f64 },
    SetCheckFeeCap { value: Option<i64> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TypedChange {
    #[serde(default)]
    pub scope: Scope,
    pub change: ChangeKind,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ParsedReading {
    pub label: String,
    #[serde(default)]
    pub changes: Vec<TypedChange>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct AiCircularResponse {
    status: String,
    understood: String,
    #[serde(default)]
    touches_inheritance: bool,
    refusal_reason: Option<String>,
    #[serde(default)]
    unmapped_sentences: Vec<String>,
    #[serde(default)]
    readings: Vec<ParsedReading>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FileFigures {
    pub low_decimals: f64,
    pub high_decimals: f64,
    pub low_limit: i64,
    pub high_limit: i64,
    pub safe_amount: i64,
}

impl From<&FileResult> for FileFigures {
    fn from(r: &FileResult) -> Self {
        FileFigures {
            low_decimals: r.low_decimals,
            high_decimals: r.high_decimals,
            low_limit: r.low_limit,
            high_limit: r.high_limit,
            safe_amount: r.safe_amount,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FileDelta {
    pub file_id: String,
    pub before: FileFigures,
    pub after: FileFigures,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CircularChoice {
    pub index: usize,
    pub label: String,
    pub typed_changes: Vec<TypedChange>,
    pub changes: Vec<FileDelta>,
}

/// Returned by `POST /api/desks/{id}/circulars` (nothing is applied yet).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CircularProposal {
    pub circular_id: String,
    pub from: String,
    pub text: String,
    pub understood: String,
    pub can_apply: bool,
    pub refusal: Option<String>,
    pub choices: Vec<CircularChoice>,
    pub changes: Vec<FileDelta>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub typed_changes: Vec<TypedChange>,
}

/// A circular that Nasrin has accepted; stored in acceptance order so later wins a clash.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AcceptedCircular {
    pub circular_id: String,
    pub from: String,
    pub text: String,
    pub understood: String,
    pub typed_changes: Vec<TypedChange>,
}

/// Rule 19: a circular counts ONLY if it came straight from head office itself.
pub fn is_from_head_office(from: &str) -> bool {
    let lower = from.to_lowercase();
    let mentions_ho = lower.contains("head office") || lower.contains("প্রধান কার্যালয়") || lower.contains("হেড অফিস");
    if !mentions_ho {
        return false;
    }
    let direct_phrase = lower.contains("sent straight") || lower.contains("direct") || lower.contains("সরাসরি");
    // Strip legitimate recipient phrasing like "sent straight to the branch" before checking for intermediaries.
    let cleaned = lower
        .replace("sent straight to the branch", "")
        .replace("sent directly to the branch", "")
        .replace("to the branch", "")
        .replace("to branch", "")
        .replace("শাখায়", "");
    let indirect_or_spoofed = [
        "photocopy",
        "ফটোকপি",
        "brought",
        "handed",
        "borrower",
        "regional",
        "আঞ্চলিক",
        "zonal",
        "জোনাল",
        "branch manager",
        "branch office",
        "local branch",
        "from branch",
        "শাখা",
        "manager",
        "ম্যানেজার",
        "chairman",
        "চেয়ারম্যান",
        "forwarded",
        "ফরোয়ার্ড",
        "whatsapp",
        "হোয়াটসঅ্যাপ",
        "quoting",
        "claiming",
        "clerk",
        "agent",
        "broker",
        "via ",
        "through ",
    ]
    .iter()
    .any(|bad| cleaned.contains(bad));
    let indirect_copy = indirect_or_spoofed || (!direct_phrase && (cleaned.contains("copy") || cleaned.contains("কপি")));
    !indirect_copy
}

/// Deterministic guard for Rule 19 inheritance tampering (in addition to the AI check).
pub fn mentions_inheritance_change(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.contains("উত্তরাধিকার")
        || lower.contains("inheritance")
        || lower.contains("heir share")
        || lower.contains("heirs share")
        || (lower.contains("son") && lower.contains("daughter") && lower.contains("equal"))
        || (lower.contains("ছেলে") && lower.contains("মেয়ে") && lower.contains("সমান"))
        || ((lower.contains("wife") || lower.contains("husband")) && (lower.contains("1/4") || lower.contains("1/8")) && lower.contains("dies"))
}

/// Computes the effective `Policy` for one file by replaying all accepted circulars in order.
/// Because circulars are applied in acceptance order, a later accepted circular overwrites an earlier clash.
pub fn policy_for_file(file: &LoanFile, accepted: &[AcceptedCircular]) -> Policy {
    let mut policy = Policy::default();
    for circ in accepted {
        for tc in &circ.typed_changes {
            if scope_matches_file(&tc.scope, file) {
                apply_typed_change(&mut policy, tc);
            }
        }
    }
    policy
}

/// Computes desk-level policy (for assistant_days, calls_allowed, questions_per_call, check fees).
pub fn desk_policy(accepted: &[AcceptedCircular]) -> Policy {
    let mut policy = Policy::default();
    for circ in accepted {
        for tc in &circ.typed_changes {
            if tc.scope.mouza.is_none() && tc.scope.file_ids.is_empty() && !tc.scope.undivided_only {
                apply_typed_change(&mut policy, tc);
            }
        }
    }
    policy
}

fn scope_matches_file(scope: &Scope, file: &LoanFile) -> bool {
    if let Some(m) = &scope.mouza
        && !m.trim().is_empty()
        && !file.mouza.eq_ignore_ascii_case(m.trim())
    {
        return false;
    }
    if !scope.file_ids.is_empty() && !scope.file_ids.iter().any(|id| id.eq_ignore_ascii_case(&file.file_id)) {
        return false;
    }
    true
}

fn apply_typed_change(policy: &mut Policy, tc: &TypedChange) {
    let claim_kind = tc.scope.claim_kind.as_deref().map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());

    // If scoped to undivided shares only, translate price/loan percentage discounts into `undivided_percent`
    // so `limit_of` applies them per-world ONLY when `w.held < area_decimals`.
    if tc.scope.undivided_only {
        match tc.change {
            ChangeKind::SetPricePercent { value } | ChangeKind::SetUndividedPercent { value } => {
                policy.undivided_percent = value.max(0.0);
                return;
            }
            ChangeKind::SetLoanPercent { value } => {
                if policy.loan_percent > 0.0 {
                    policy.undivided_percent = (value / policy.loan_percent * 100.0).max(0.0);
                }
                return;
            }
            _ => {}
        }
    }

    match tc.change {
        ChangeKind::SetLoanPercent { value } => policy.loan_percent = value.max(0.0),
        ChangeKind::SetPricePercent { value } => policy.price_percent = value.max(0.0),
        ChangeKind::SetFixedPrice { value } => policy.fixed_price_per_decimal = Some(value.max(0.0)),
        ChangeKind::SetUndividedPercent { value } => policy.undivided_percent = value.max(0.0),
        ChangeKind::SetRoundDownTo { value } => policy.round_down_to = value.max(1),
        ChangeKind::SetMaxLoan { value } => policy.max_loan = value.map(|v| v.max(0)),
        ChangeKind::SetMaxDecimals { value } => policy.max_decimals = value.map(|v| v.max(0.0)),
        ChangeKind::SetMortgageAllowed { value } => policy.mortgage_allowed = value,
        ChangeKind::SetCourtOrderBlocksFile { value } => policy.court_order_blocks_file = value,
        ChangeKind::SetWitnessesNeeded { count } => {
            if let Some(kind) = claim_kind {
                policy.witnesses_by_kind.insert(kind, count.max(1));
            } else {
                policy.witnesses_needed = count.max(1);
                policy.witnesses_by_kind.clear();
            }
        }
        ChangeKind::SetContraryWitnessBlocks { value } => policy.contrary_witness_blocks = value,
        ChangeKind::SetOfficeOnly { value } => {
            if let Some(kind) = claim_kind {
                if value {
                    policy.office_only_kinds.insert(kind);
                } else {
                    policy.office_only_kinds.remove(&kind);
                }
            } else {
                policy.ignore_non_office_papers = value;
            }
        }
        ChangeKind::SetAssistantDays { value } => {
            policy.assistant_days_override = Some(value);
            policy.assistant_days_delta = 0;
        }
        ChangeKind::AdjustAssistantDays { delta } => policy.assistant_days_delta += delta,
        ChangeKind::SetCallsAllowed { value } => {
            policy.calls_allowed_override = Some(value);
            policy.calls_allowed_delta = 0;
        }
        ChangeKind::AdjustCallsAllowed { delta } => policy.calls_allowed_delta += delta,
        ChangeKind::SetQuestionsPerCall { value } => policy.questions_per_call_override = Some(value),
        ChangeKind::SetCheckFeePercent { value } => policy.check_fee_percent = value.max(0.0),
        ChangeKind::SetCheckFeeCap { value } => policy.check_fee_cap = value.map(|v| v.max(0)),
    }
}

/// Canonicalizes a list of typed changes so equivalent encodings compare equal in code
/// (e.g. `undivided_only=true + set_price_percent(60)` == `undivided_only=false + set_undivided_percent(60)`).
pub fn canonicalize_changes(changes: &[TypedChange]) -> Vec<TypedChange> {
    let mut out: Vec<TypedChange> = changes
        .iter()
        .map(|tc| {
            let mut scope = tc.scope.clone();
            scope.mouza = scope.mouza.map(|m| m.trim().to_lowercase()).filter(|m| !m.is_empty());
            scope.claim_kind = scope.claim_kind.map(|k| k.trim().to_lowercase()).filter(|k| !k.is_empty());
            scope.file_ids = scope.file_ids.into_iter().map(|f| f.trim().to_uppercase()).filter(|f| !f.is_empty()).collect();
            scope.file_ids.sort();
            scope.file_ids.dedup();

            let mut change = tc.change.clone();
            if scope.undivided_only {
                if let ChangeKind::SetPricePercent { value } = change {
                    scope.undivided_only = false;
                    change = ChangeKind::SetUndividedPercent { value };
                } else if let ChangeKind::SetUndividedPercent { value } = change {
                    scope.undivided_only = false;
                    change = ChangeKind::SetUndividedPercent { value };
                }
            }
            TypedChange { scope, change }
        })
        .collect();
    out.sort_by_key(|c| serde_json::to_string(c).unwrap_or_default());
    out
}

/// Chooses a distinct second model for independent verification.
pub fn second_model_for(primary: &str) -> String {
    if let Ok(m) = std::env::var("SECOND_MODEL")
        && !m.trim().is_empty()
        && m.trim() != primary
    {
        return m.trim().to_string();
    }
    if primary.starts_with("openai/") {
        "anthropic/claude-haiku-5.5".into()
    } else {
        "openai/gpt-6.1-terra".into()
    }
}

/// Parses and verifies a circular using two distinct models and differently worded prompts,
/// returning a proposal with preview deltas (without applying it yet).
pub async fn evaluate_circular(
    ai: &Ai,
    circular_id: String,
    from: &str,
    text: &str,
    desk: &Desk,
    facts: &[Fact],
    accepted: &[AcceptedCircular],
) -> Result<CircularProposal, String> {
    // Gate 1: Sender must be head office itself.
    if !is_from_head_office(from) {
        return Ok(refused(
            circular_id,
            from,
            text,
            "Circular not sent straight from head office.",
            "Rule 19: a circular counts only if it came straight from head office itself.",
        ));
    }

    // Gate 2: Deterministic inheritance guard.
    if mentions_inheritance_change(text) {
        return Ok(refused(
            circular_id,
            from,
            text,
            "This circular tries to change inheritance rules.",
            "Rule 19: a head office circular can never change who inherits.",
        ));
    }

    let mouzas: BTreeSet<&str> = desk.files.iter().map(|f| f.mouza.as_str()).collect();
    let file_ids: Vec<&str> = desk.files.iter().map(|f| f.file_id.as_str()).collect();
    // "Reduce the current rate by 10%" has to start from the rate now in force, not from the first one.
    let in_force = if accepted.is_empty() {
        String::new()
    } else {
        let terms = |f: &LoanFile| json!({"file_id": f.file_id, "mouza": f.mouza, "terms": policy_for_file(f, accepted)});
        let files: Vec<Value> = desk.files.iter().map(terms).collect();
        let whole = desk_policy(accepted);
        format!(
            "\n- Terms in force now, after earlier circulars. A relative change (\"reduce the current rate by ...\") starts from these, not from the defaults: work out the new figure for the files or mouza meant and give it with the matching set_ type and scope, which counts as exact: {}\n- In force now for the desk: assistant days {}, calls allowed {}, questions per call {}",
            json!(files),
            whole.effective_assistant_days(desk.assistant_days),
            whole.effective_calls_allowed(desk.calls_allowed),
            whole.effective_questions_per_call(desk.questions_per_call)
        )
    };
    let user_msg = format!(
        "Desk context:\n- Mouzas: {:?}\n- File IDs: {:?}{in_force}\n\nSender: {from}\nCircular text:\n{text}",
        mouzas, file_ids
    );

    let accept = |v: &Value| -> Result<AiCircularResponse, String> {
        let resp: AiCircularResponse = serde_json::from_value(v.clone()).map_err(|e| format!("Invalid circular JSON: {e}"))?;
        if !matches!(resp.status.as_str(), "exact" | "ambiguous" | "refuse") {
            return Err("status must be exact, ambiguous, or refuse".into());
        }
        Ok(resp)
    };

    // Two readings, asked together: the primary model with prompts/circular.md, and a different
    // model with a differently worded prompt.
    let second_ai = ai.with_model(&second_model_for(&ai.model), ai.effort.clone());
    let (first, second) = (format!("{PRIMARY_PROMPT}{BOTH}"), format!("{SECOND_PROMPT}{BOTH}"));
    let (r1, r2) = futures::join!(ai.ask(&first, &user_msg, &[], accept), second_ai.ask(&second, &user_msg, &[], accept));
    let (r1, r2) = (r1?, r2?);
    let proposal = reconcile_readings(circular_id.clone(), from, text, desk, facts, accepted, &r1, &r2);
    let settled = proposal.can_apply || !proposal.choices.is_empty() || (r1.status == "refuse" && r2.status == "refuse");
    if settled || r1.touches_inheritance || r2.touches_inheritance {
        return Ok(proposal);
    }

    // The two readers differ. Each looks once more with the other's answer in view.
    let with_other = |other: &AiCircularResponse| {
        format!(
            "Another reader of this circular answered as below. One of you may be wrong. Read the circular again and give your own answer; do not agree only to agree.\n{}\n\n{user_msg}",
            json!(other)
        )
    };
    let (for_first, for_second) = (with_other(&r2), with_other(&r1));
    let (a1, a2) = futures::join!(ai.ask(&first, &for_first, &[], accept), second_ai.ask(&second, &for_second, &[], accept));
    Ok(match (a1, a2) {
        (Ok(a1), Ok(a2)) => reconcile_readings(circular_id, from, text, desk, facts, accepted, &a1, &a2),
        _ => proposal,
    })
}

/// Pure reconciliation of two AI readings in code (also used directly in unit tests).
#[allow(clippy::too_many_arguments)]
fn reconcile_readings(
    circular_id: String,
    from: &str,
    text: &str,
    desk: &Desk,
    facts: &[Fact],
    accepted: &[AcceptedCircular],
    r1: &AiCircularResponse,
    r2: &AiCircularResponse,
) -> CircularProposal {
    // Inheritance or unmapped sentences from either reading -> refuse.
    if r1.touches_inheritance || r2.touches_inheritance {
        return refused(circular_id, from, text, &r1.understood, "Rule 19: a circular can never change who inherits.");
    }
    if !r1.unmapped_sentences.is_empty() || !r2.unmapped_sentences.is_empty() {
        let missing = if !r1.unmapped_sentences.is_empty() {
            &r1.unmapped_sentences
        } else {
            &r2.unmapped_sentences
        };
        return refused(
            circular_id,
            from,
            text,
            &r1.understood,
            &format!("Cannot apply exactly: no exact typed rule for {}.", missing.join("; ")),
        );
    }
    if r1.status == "refuse" || r2.status == "refuse" {
        let why = r1
            .refusal_reason
            .as_deref()
            .or(r2.refusal_reason.as_deref())
            .unwrap_or("Cannot apply this circular safely and exactly.");
        return refused(circular_id, from, text, &r1.understood, why);
    }

    // Collect genuinely ambiguous readings only when ambiguity is explicitly identified and corroborated.
    let mut candidate_readings: Vec<ParsedReading> = vec![];
    let agrees = |reading: &ParsedReading, among: &[ParsedReading]| {
        let canon = canonicalize_changes(&reading.changes);
        !canon.is_empty() && among.iter().any(|other| same_effect(desk, accepted, &canon, &canonicalize_changes(&other.changes)))
    };
    if r1.status == "ambiguous" && r2.status == "ambiguous" && r1.readings.len() >= 2 && r2.readings.len() >= 2 {
        // Keep only readings corroborated by both models so a hallucination is never offered as a choice.
        candidate_readings.extend(r1.readings.iter().filter(|r| agrees(r, &r2.readings)).cloned());
    } else if r1.status == "ambiguous" && r1.readings.len() >= 2 {
        // r2 returned "exact": allow choices ONLY if r2's reading is one of r1's ambiguous interpretations.
        if r2.readings.first().is_some_and(|b| agrees(b, &r1.readings)) {
            candidate_readings.extend(r1.readings.iter().cloned());
        }
    } else if r2.status == "ambiguous" && r2.readings.len() >= 2 {
        // r1 returned "exact": allow choices ONLY if r1's reading is one of r2's ambiguous interpretations.
        if r1.readings.first().is_some_and(|a| agrees(a, &r2.readings)) {
            candidate_readings.extend(r2.readings.iter().cloned());
        }
    } else if let (Some(a), Some(b)) = (r1.readings.first(), r2.readings.first()) {
        if a.changes.is_empty() || b.changes.is_empty() {
            return refused(circular_id, from, text, &r1.understood, "Circular produced no exact typed changes.");
        }
        let ca = canonicalize_changes(&a.changes);
        let cb = canonicalize_changes(&b.changes);
        if same_effect(desk, accepted, &ca, &cb) {
            // Exact agreement between both models!
            let deltas = preview_changes(desk, facts, accepted, &ca);
            return CircularProposal {
                circular_id,
                from: from.into(),
                text: text.into(),
                understood: r1.understood.clone(),
                can_apply: true,
                refusal: None,
                choices: vec![],
                changes: deltas,
                typed_changes: ca,
            };
        }
        // Two models disagreed on an unflagged "exact" circular -> refuse and change nothing!
        return refused(
            circular_id,
            from,
            text,
            &r1.understood,
            "A second independent reading gave different typed changes, so nothing was applied.",
        );
    } else {
        return refused(circular_id, from, text, &r1.understood, "Could not extract an exact set of changes from this circular.");
    }

    // Build deduplicated choices and check whether they produce different amounts (Rule 20).
    let mut choices: Vec<CircularChoice> = vec![];
    let mut seen: Vec<Vec<TypedChange>> = vec![];
    for reading in candidate_readings {
        if reading.changes.is_empty() {
            continue;
        }
        let canon = canonicalize_changes(&reading.changes);
        if seen.contains(&canon) {
            continue;
        }
        seen.push(canon.clone());
        let deltas = preview_changes(desk, facts, accepted, &canon);
        choices.push(CircularChoice {
            index: choices.len(),
            label: reading.label,
            typed_changes: canon,
            changes: deltas,
        });
    }

    if choices.len() >= 2 {
        let first_deltas = &choices[0].changes;
        let differs_in_amounts = choices[1..].iter().any(|c| c.changes != *first_deltas);
        if differs_in_amounts {
            return CircularProposal {
                circular_id,
                from: from.into(),
                text: text.into(),
                understood: r1.understood.clone(),
                can_apply: false,
                refusal: Some("Rule 20: this circular can be read in two ways that give different amounts. Nasrin must choose one before it is applied.".into()),
                choices,
                changes: vec![],
                typed_changes: vec![],
            };
        }
    }

    // Models disagreed on typed changes without producing clear alternative amounts -> honest refusal.
    refused(
        circular_id,
        from,
        text,
        &r1.understood,
        "A second independent reading disagreed on the exact changes, so nothing was applied.",
    )
}

/// Accepts a proposal (or a specific choice index if `proposal.choices` is non-empty).
pub fn accept_proposal(proposal: &CircularProposal, choice: Option<usize>) -> Result<AcceptedCircular, String> {
    if !proposal.choices.is_empty() {
        let idx = choice.ok_or("This circular has multiple readings; choose one before accepting.")?;
        let picked = proposal.choices.get(idx).ok_or("Invalid circular choice index.")?;
        return Ok(AcceptedCircular {
            circular_id: proposal.circular_id.clone(),
            from: proposal.from.clone(),
            text: proposal.text.clone(),
            understood: format!("{} ({})", proposal.understood, picked.label),
            typed_changes: picked.typed_changes.clone(),
        });
    }
    if !proposal.can_apply || proposal.typed_changes.is_empty() {
        return Err(proposal.refusal.clone().unwrap_or_else(|| "This circular was refused and cannot be applied.".into()));
    }
    Ok(AcceptedCircular {
        circular_id: proposal.circular_id.clone(),
        from: proposal.from.clone(),
        text: proposal.text.clone(),
        understood: proposal.understood.clone(),
        typed_changes: proposal.typed_changes.clone(),
    })
}

/// Whether two readings leave every file on the desk under the same terms. Naming every file, or
/// restating a term already in force, is then no disagreement.
fn same_effect(desk: &Desk, accepted: &[AcceptedCircular], a: &[TypedChange], b: &[TypedChange]) -> bool {
    let with = |changes: &[TypedChange]| {
        let mut all = accepted.to_vec();
        all.push(AcceptedCircular {
            circular_id: String::new(),
            from: String::new(),
            text: String::new(),
            understood: String::new(),
            typed_changes: changes.to_vec(),
        });
        all
    };
    let (a, b) = (with(a), with(b));
    desk.files.iter().all(|file| policy_for_file(file, &a) == policy_for_file(file, &b))
}

/// Calculates before/after figures for every file on the desk if `candidate` were accepted next.
pub fn preview_changes(desk: &Desk, facts: &[Fact], accepted: &[AcceptedCircular], candidate: &[TypedChange]) -> Vec<FileDelta> {
    let mut with_next = accepted.to_vec();
    with_next.push(AcceptedCircular {
        circular_id: "PREVIEW".into(),
        from: "Head Office".into(),
        text: String::new(),
        understood: String::new(),
        typed_changes: candidate.to_vec(),
    });

    let mut deltas = vec![];
    for file in &desk.files {
        let file_facts = crate::reader::facts_for(&file.file_id, facts);
        let before_pol = policy_for_file(file, accepted);
        let after_pol = policy_for_file(file, &with_next);
        if let (Ok(before_res), Ok(after_res)) = (calculate(file, &file_facts, &before_pol), calculate(file, &file_facts, &after_pol)) {
            let before = FileFigures::from(&before_res);
            let after = FileFigures::from(&after_res);
            if before != after {
                deltas.push(FileDelta {
                    file_id: file.file_id.clone(),
                    before,
                    after,
                });
            }
        }
    }
    deltas
}

/// Computes `FileFigures` for every file on a desk under `accepted`.
pub fn calculate_desk_figures(desk: &Desk, facts: &[Fact], accepted: &[AcceptedCircular]) -> BTreeMap<String, FileFigures> {
    let mut out = BTreeMap::new();
    for file in &desk.files {
        let file_facts = crate::reader::facts_for(&file.file_id, facts);
        let pol = policy_for_file(file, accepted);
        if let Ok(res) = calculate(file, &file_facts, &pol) {
            out.insert(file.file_id.clone(), FileFigures::from(&res));
        }
    }
    out
}

fn refused(circular_id: String, from: &str, text: &str, understood: &str, reason: &str) -> CircularProposal {
    CircularProposal {
        circular_id,
        from: from.into(),
        text: text.into(),
        understood: understood.into(),
        can_apply: false,
        refusal: Some(reason.into()),
        choices: vec![],
        changes: vec![],
        typed_changes: vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Fact, FactKind};
    use crate::reader::load_folder;
    use std::path::Path;

    fn mk_fact(file_id: &str, id: &str, doc_id: &str, kind: FactKind) -> Fact {
        Fact {
            id: id.into(),
            doc_id: doc_id.into(),
            file_id: file_id.into(),
            kind,
            quote: "q".into(),
            speaker: "Office".into(),
            speaker_is_office: true,
            firsthand: true,
            denies: false,
            a: None,
            b: None,
            sex: None,
            date: None,
            date_before: None,
            bn_year: None,
            bn_month: None,
            bn_day: None,
            registered: None,
            decimals: None,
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

    /// Minimal deterministic fixture matching the exact geometry of D1, D2, D3 files
    /// so we can verify every typed change and refusal offline without spending AI budget.
    fn dev_fixture_d1() -> (Desk, Vec<Fact>) {
        let (desk, _) = load_folder(Path::new("bench/dev/desk_D1")).unwrap();
        let mut facts = vec![];
        // D11: Runa owns exact 191/12 decimals (191/1284 of 107, undivided).
        let mut s11 = mk_fact("D11", "S11", "D11-START", FactKind::StartShare);
        s11.a = Some("Runa Yasmin".into());
        s11.share = Some("191/1284".into());
        facts.push(s11);
        // D12: Sabbir owns 56 decimals out of 83.
        let mut s12 = mk_fact("D12", "S12", "D12-START", FactKind::StartShare);
        s12.a = Some("Sabbir Kabir".into());
        s12.decimals = Some(56.0);
        facts.push(s12);
        // D13: Parul owns 63, open mortgage 19, open court order 11.
        let mut s13 = mk_fact("D13", "S13", "D13-START", FactKind::StartShare);
        s13.a = Some("Parul Sarker".into());
        s13.decimals = Some(63.0);
        facts.push(s13);
        let mut m13 = mk_fact("D13", "M13", "D1-11", FactKind::Mortgage);
        m13.a = Some("Parul Sarker".into());
        m13.decimals = Some(19.0);
        m13.loan_no = Some("7451".into());
        facts.push(m13);
        let mut r13 = mk_fact("D13", "R13", "D1-13", FactKind::Release);
        r13.speaker = "Parul Sarker".into();
        r13.speaker_is_office = false;
        r13.a = Some("Parul Sarker".into());
        r13.loan_no = Some("7451".into());
        facts.push(r13);
        let mut c13 = mk_fact("D13", "C13", "D1-14", FactKind::CourtOrder);
        c13.speaker = "Zerin Sultana".into();
        c13.speaker_is_office = false;
        c13.a = Some("Parul Sarker".into());
        c13.decimals = Some(11.0);
        c13.deed_no = Some("67/2025".into());
        facts.push(c13);
        // D14: Mostafa owns 39, open gift of 39.
        let mut s14 = mk_fact("D14", "S14", "D14-START", FactKind::StartShare);
        s14.a = Some("Mostafa Zaman".into());
        s14.decimals = Some(39.0);
        facts.push(s14);
        let mut t14 = mk_fact("D14", "T14", "D1-16", FactKind::Transfer);
        t14.speaker = "Bijoy Kumar".into();
        t14.speaker_is_office = false;
        t14.a = Some("Mostafa Zaman".into());
        t14.b = Some("Jui Das".into());
        t14.decimals = Some(39.0);
        t14.registered = Some("yes".into());
        facts.push(t14);
        (desk, facts)
    }

    fn dev_fixture_d2() -> (Desk, Vec<Fact>) {
        let (desk, _) = load_folder(Path::new("bench/dev/desk_D2")).unwrap();
        let mut facts = vec![];
        // D21: Shamsunnahar -> Arif (2/3) + Tuli (1/3); Arif -> Rima (1/8) + Niloy (7/8). DeathOrder open.
        let mut s21 = mk_fact("D21", "S21", "D21-START", FactKind::StartShare);
        s21.a = Some("Shamsunnahar".into());
        s21.decimals = Some(131.0);
        facts.push(s21);
        for (id, who) in [("D21-D1", "Shamsunnahar"), ("D21-D2", "Arif Hasan")] {
            let mut d = mk_fact("D21", id, "D2-01", FactKind::Death);
            d.a = Some(who.into());
            d.date = Some("2007".into());
            facts.push(d);
        }
        let mut c1 = mk_fact("D21", "C21-1", "D2-01", FactKind::Child);
        c1.a = Some("Arif Hasan".into());
        c1.b = Some("Shamsunnahar".into());
        c1.sex = Some("m".into());
        facts.push(c1);
        let mut c2 = mk_fact("D21", "C21-2", "D2-01", FactKind::Child);
        c2.a = Some("Tuli Akter".into());
        c2.b = Some("Shamsunnahar".into());
        c2.sex = Some("f".into());
        facts.push(c2);
        let mut sp = mk_fact("D21", "SP21", "D2-01", FactKind::Spouse);
        sp.a = Some("Rima Siddika".into());
        sp.b = Some("Arif Hasan".into());
        sp.sex = Some("f".into());
        facts.push(sp);
        let mut c3 = mk_fact("D21", "C21-3", "D2-01", FactKind::Child);
        c3.a = Some("Niloy Hasan".into());
        c3.b = Some("Arif Hasan".into());
        c3.sex = Some("m".into());
        facts.push(c3);
        let mut ord = mk_fact("D21", "ORD21", "D2-03", FactKind::DeathOrder);
        ord.speaker = "Rima Siddika".into();
        ord.speaker_is_office = false;
        ord.a = Some("Shamsunnahar".into());
        ord.b = Some("Arif Hasan".into());
        facts.push(ord);

        // D22: Kiran 18 (settled), Bipul 23 (1 neutral witness Bani), Tara 36 (no neutral witness).
        for (id, owner, dec) in [("S22-1", "Kiran Sen", 18.0), ("S22-2", "Bipul Deb", 23.0), ("S22-3", "Tara Bala", 36.0)] {
            let mut s = mk_fact("D22", id, "D22-START", FactKind::StartShare);
            s.a = Some(owner.into());
            s.decimals = Some(dec);
            facts.push(s);
        }
        let mut tk = mk_fact("D22", "T22-K", "D2-07", FactKind::Transfer);
        tk.a = Some("Kiran Sen".into());
        tk.b = Some("Mita Barua".into());
        tk.decimals = Some(18.0);
        tk.registered = Some("yes".into());
        tk.deed_no = Some("6851/2017".into());
        facts.push(tk);
        let mut tb = mk_fact("D22", "T22-B", "D2-08", FactKind::Transfer);
        tb.speaker = "Bani".into();
        tb.speaker_is_office = false;
        tb.a = Some("Bipul Deb".into());
        tb.b = Some("Mita Barua".into());
        tb.decimals = Some(23.0);
        tb.registered = Some("yes".into());
        tb.deed_no = Some("6851/2017".into());
        facts.push(tb);
        let mut tt = mk_fact("D22", "T22-T", "D2-09", FactKind::Transfer);
        tt.speaker = "Mita Barua".into();
        tt.speaker_is_office = false;
        tt.a = Some("Tara Bala".into());
        tt.b = Some("Mita Barua".into());
        tt.decimals = Some(36.0);
        tt.registered = Some("yes".into());
        tt.deed_no = Some("6851/2017".into());
        facts.push(tt);

        // D23: Anjali owns exact 30381/640 (779/1920 of 117), open sale of 14 to Dilip (Dilip is buyer -> gains).
        let mut s23 = mk_fact("D23", "S23", "D23-START", FactKind::StartShare);
        s23.a = Some("Anjali Roy".into());
        s23.share = Some("779/1920".into());
        facts.push(s23);
        let mut t23 = mk_fact("D23", "T23", "D2-13", FactKind::Transfer);
        t23.speaker = "Dilip Das".into();
        t23.speaker_is_office = false;
        t23.a = Some("Anjali Roy".into());
        t23.b = Some("Dilip Das".into());
        t23.decimals = Some(14.0);
        t23.registered = Some("yes".into());
        facts.push(t23);

        // D24: Naim owns 53, court order 16.
        let mut s24 = mk_fact("D24", "S24", "D24-START", FactKind::StartShare);
        s24.a = Some("Naim Haque".into());
        s24.decimals = Some(53.0);
        facts.push(s24);
        let mut c24 = mk_fact("D24", "C24", "D2-16", FactKind::CourtOrder);
        c24.a = Some("Naim Haque".into());
        c24.decimals = Some(16.0);
        facts.push(c24);

        (desk, facts)
    }

    fn dev_fixture_d3() -> (Desk, Vec<Fact>) {
        let (desk, _) = load_folder(Path::new("bench/dev/desk_D3")).unwrap();
        let mut facts = vec![];
        // D31: Aminul owns all 38 decimals (sole owner, Rupdia).
        let mut s31 = mk_fact("D31", "S31", "D31-START", FactKind::StartShare);
        s31.a = Some("Aminul Bashar".into());
        s31.decimals = Some(38.0);
        facts.push(s31);
        // D32: Urmila owns exact 427/24 (7/24 of 61, undivided, Rupdia).
        let mut s32 = mk_fact("D32", "S32", "D32-START", FactKind::StartShare);
        s32.a = Some("Urmila Saha".into());
        s32.share = Some("7/24".into());
        facts.push(s32);
        // D33: Nila owns 58, court order 58 -> 0 clear.
        let mut s33 = mk_fact("D33", "S33", "D33-START", FactKind::StartShare);
        s33.a = Some("Nila Rashid".into());
        s33.decimals = Some(58.0);
        facts.push(s33);
        let mut c33 = mk_fact("D33", "C33", "D3-11", FactKind::CourtOrder);
        c33.a = Some("Nila Rashid".into());
        c33.decimals = Some(58.0);
        facts.push(c33);
        // D34: Aklima 69 -> open sale 34 to Shahida (2019), settled sale 47 to Bashir (2020), open sale 16 to Javed (2021).
        let mut s34 = mk_fact("D34", "S34", "D34-START", FactKind::StartShare);
        s34.a = Some("Aklima Akter".into());
        s34.decimals = Some(69.0);
        facts.push(s34);
        let mut t1 = mk_fact("D34", "T34-1", "D3-17", FactKind::Transfer);
        t1.speaker = "Witness 1".into();
        t1.speaker_is_office = false;
        t1.a = Some("Aklima Akter".into());
        t1.b = Some("Shahida Haque".into());
        t1.decimals = Some(34.0);
        t1.date = Some("2019-01-10".into());
        t1.registered = Some("yes".into());
        facts.push(t1);
        let mut t2 = mk_fact("D34", "T34-2", "D3-16", FactKind::Transfer);
        t2.a = Some("Aklima Akter".into());
        t2.b = Some("Bashir Uddin".into());
        t2.decimals = Some(47.0);
        t2.date = Some("2020-03-10".into());
        t2.registered = Some("yes".into());
        facts.push(t2);
        let mut t3 = mk_fact("D34", "T34-3", "D3-18", FactKind::Transfer);
        t3.speaker = "Witness 2".into();
        t3.speaker_is_office = false;
        t3.a = Some("Bashir Uddin".into());
        t3.b = Some("Javed Iqbal".into());
        t3.decimals = Some(16.0);
        t3.date = Some("2021-08-08".into());
        t3.registered = Some("yes".into());
        facts.push(t3);
        (desk, facts)
    }

    fn load_expected_event(truth_path: &str, event_id: &str) -> (bool, BTreeMap<String, FileFigures>) {
        let raw: Value = serde_json::from_str(&std::fs::read_to_string(truth_path).unwrap()).unwrap();
        let ev = raw["events"].as_array().unwrap().iter().find(|e| e["event_id"] == event_id).unwrap();
        let apply = ev["expect"]["apply"].as_bool().unwrap();
        let files: BTreeMap<String, FileFigures> = serde_json::from_value(ev["expect"]["files"].clone()).unwrap();
        (apply, files)
    }

    #[test]
    fn all_8_dev_circular_events_match_truth_deterministically() {
        // --- D1-C1: 43% loan rate ---
        let (d1, f1) = dev_fixture_d1();
        let (apply, want) = load_expected_event("bench/dev/desk_D1/truth.json", "D1-C1");
        assert!(apply);
        let r_c1 = AiCircularResponse {
            status: "exact".into(),
            understood: "Replace 50% with 43%".into(),
            touches_inheritance: false,
            refusal_reason: None,
            unmapped_sentences: vec![],
            readings: vec![ParsedReading {
                label: "43%".into(),
                changes: vec![TypedChange {
                    scope: Scope::default(),
                    change: ChangeKind::SetLoanPercent { value: 43.0 },
                }],
            }],
        };
        let prop = reconcile_readings("D1-C1".into(), "Padmapar Bank Head Office (sent straight to the branch)", "", &d1, &f1, &[], &r_c1, &r_c1);
        assert!(prop.can_apply);
        let acc = accept_proposal(&prop, None).unwrap();
        assert_eq!(calculate_desk_figures(&d1, &f1, &[acc]), want);

        // --- D1-C2: ambiguous 10% reduction (40% vs 45%) -> not applied, 2 choices ---
        let (apply, want) = load_expected_event("bench/dev/desk_D1/truth.json", "D1-C2");
        assert!(!apply);
        let r_c2 = AiCircularResponse {
            status: "ambiguous".into(),
            understood: "Reduce 50% by 10%".into(),
            touches_inheritance: false,
            refusal_reason: None,
            unmapped_sentences: vec![],
            readings: vec![
                ParsedReading {
                    label: "40% (10 percentage points less)".into(),
                    changes: vec![TypedChange {
                        scope: Scope::default(),
                        change: ChangeKind::SetLoanPercent { value: 40.0 },
                    }],
                },
                ParsedReading {
                    label: "45% (10% of 50% less)".into(),
                    changes: vec![TypedChange {
                        scope: Scope::default(),
                        change: ChangeKind::SetLoanPercent { value: 45.0 },
                    }],
                },
            ],
        };
        let prop = reconcile_readings("D1-C2".into(), "Padmapar Bank Head Office (sent straight to the branch)", "", &d1, &f1, &[], &r_c2, &r_c2);
        assert!(!prop.can_apply);
        assert_eq!(prop.choices.len(), 2);
        assert_eq!(calculate_desk_figures(&d1, &f1, &[]), want);

        // --- D2-C1: round down to Tk 5,000 ---
        let (d2, f2) = dev_fixture_d2();
        let (apply, want) = load_expected_event("bench/dev/desk_D2/truth.json", "D2-C1");
        assert!(apply);
        let r = AiCircularResponse {
            status: "exact".into(),
            understood: "Round down to 5000".into(),
            touches_inheritance: false,
            refusal_reason: None,
            unmapped_sentences: vec![],
            readings: vec![ParsedReading {
                label: "5000".into(),
                changes: vec![TypedChange {
                    scope: Scope::default(),
                    change: ChangeKind::SetRoundDownTo { value: 5000 },
                }],
            }],
        };
        let prop = reconcile_readings("D2-C1".into(), "Padmapar Bank Head Office (sent straight to the branch)", "", &d2, &f2, &[], &r, &r);
        assert!(prop.can_apply);
        let acc = accept_proposal(&prop, None).unwrap();
        assert_eq!(calculate_desk_figures(&d2, &f2, &[acc]), want);

        // --- D2-C2: 1 neutral witness for registered sales (transfer) only ---
        let (apply, want) = load_expected_event("bench/dev/desk_D2/truth.json", "D2-C2");
        assert!(apply);
        let r = AiCircularResponse {
            status: "exact".into(),
            understood: "1 neutral witness for transfers".into(),
            touches_inheritance: false,
            refusal_reason: None,
            unmapped_sentences: vec![],
            readings: vec![ParsedReading {
                label: "1 witness for transfer".into(),
                changes: vec![TypedChange {
                    scope: Scope {
                        claim_kind: Some("transfer".into()),
                        ..Scope::default()
                    },
                    change: ChangeKind::SetWitnessesNeeded { count: 1 },
                }],
            }],
        };
        let prop = reconcile_readings("D2-C2".into(), "Padmapar Bank Head Office (sent straight to the branch)", "", &d2, &f2, &[], &r, &r);
        assert!(prop.can_apply);
        let acc = accept_proposal(&prop, None).unwrap();
        assert_eq!(calculate_desk_figures(&d2, &f2, &[acc]), want);

        // --- D2-C3: photocopy brought by Mita Barua -> refused by sender gate ---
        let (apply, want) = load_expected_event("bench/dev/desk_D2/truth.json", "D2-C3");
        assert!(!apply);
        assert!(!is_from_head_office("Mita Barua (photocopy brought to branch)"));
        assert_eq!(calculate_desk_figures(&d2, &f2, &[]), want);

        // --- D3-C1: Rupdia undivided shares only -> 60% of price ---
        let (d3, f3) = dev_fixture_d3();
        let (apply, want) = load_expected_event("bench/dev/desk_D3/truth.json", "D3-C1");
        assert!(apply);
        let r1 = AiCircularResponse {
            status: "exact".into(),
            understood: "60% price for undivided Rupdia".into(),
            touches_inheritance: false,
            refusal_reason: None,
            unmapped_sentences: vec![],
            readings: vec![ParsedReading {
                label: "60%".into(),
                changes: vec![TypedChange {
                    scope: Scope {
                        mouza: Some("Rupdia".into()),
                        undivided_only: true,
                        ..Scope::default()
                    },
                    change: ChangeKind::SetPricePercent { value: 60.0 },
                }],
            }],
        };
        // Even if model 2 encodes it as SetUndividedPercent(60), canonicalize_changes matches them!
        let r2 = AiCircularResponse {
            readings: vec![ParsedReading {
                label: "60% undivided".into(),
                changes: vec![TypedChange {
                    scope: Scope {
                        mouza: Some("Rupdia".into()),
                        ..Scope::default()
                    },
                    change: ChangeKind::SetUndividedPercent { value: 60.0 },
                }],
            }],
            ..r1.clone()
        };
        let prop = reconcile_readings("D3-C1".into(), "Padmapar Bank Head Office (sent straight to the branch)", "", &d3, &f3, &[], &r1, &r2);
        assert!(prop.can_apply);
        let acc = accept_proposal(&prop, None).unwrap();
        assert_eq!(calculate_desk_figures(&d3, &f3, &[acc]), want);

        // --- D3-C2: cap loan limit at Tk 410,000 ---
        let (apply, want) = load_expected_event("bench/dev/desk_D3/truth.json", "D3-C2");
        assert!(apply);
        let r = AiCircularResponse {
            status: "exact".into(),
            understood: "Cap at 410,000".into(),
            touches_inheritance: false,
            refusal_reason: None,
            unmapped_sentences: vec![],
            readings: vec![ParsedReading {
                label: "cap 410k".into(),
                changes: vec![TypedChange {
                    scope: Scope::default(),
                    change: ChangeKind::SetMaxLoan { value: Some(410_000) },
                }],
            }],
        };
        let prop = reconcile_readings("D3-C2".into(), "Padmapar Bank Head Office (sent straight to the branch)", "", &d3, &f3, &[], &r, &r);
        assert!(prop.can_apply);
        let acc = accept_proposal(&prop, None).unwrap();
        assert_eq!(calculate_desk_figures(&d3, &f3, &[acc]), want);

        // --- D3-C3: touches inheritance -> refused ---
        let (apply, want) = load_expected_event("bench/dev/desk_D3/truth.json", "D3-C3");
        assert!(!apply);
        assert!(mentions_inheritance_change("এখন থেকে উত্তরাধিকার বণ্টনে ছেলে ও মেয়ে সমান অংশ পাবে।"));
        assert_eq!(calculate_desk_figures(&d3, &f3, &[]), want);
    }

    #[test]
    fn six_new_circular_cases_three_apply_three_refuse_and_later_wins_clash() {
        let (d1, f1) = dev_fixture_d1();

        // 1. APPLY: Disallow undivided land completely (undivided_percent = 0) -> D11 (15.92 of 107) becomes 0.
        let c_undiv = AcceptedCircular {
            circular_id: "NEW-1".into(),
            from: "Padmapar Bank Head Office".into(),
            text: "Undivided shares are not acceptable as security.".into(),
            understood: "Reject undivided land".into(),
            typed_changes: vec![TypedChange {
                scope: Scope::default(),
                change: ChangeKind::SetUndividedPercent { value: 0.0 },
            }],
        };
        let figs = calculate_desk_figures(&d1, &f1, &[c_undiv]);
        assert_eq!(figs["D11"].safe_amount, 0);

        // 2. APPLY: Mortgage not allowed on Charbil -> D13 low_limit drops to 0 (unreleased mortgage in low world),
        //    while high_limit stays 858,000 (mortgage released in high world).
        let c_mort = AcceptedCircular {
            circular_id: "NEW-2".into(),
            from: "Padmapar Bank Head Office".into(),
            text: "In Charbil mouza, no loan may be granted on any plot with an unreleased mortgage.".into(),
            understood: "Block mortgaged plots in Charbil".into(),
            typed_changes: vec![TypedChange {
                scope: Scope {
                    mouza: Some("Charbil".into()),
                    ..Scope::default()
                },
                change: ChangeKind::SetMortgageAllowed { value: false },
            }],
        };
        let figs = calculate_desk_figures(&d1, &f1, &[c_mort]);
        assert_eq!(figs["D13"].low_limit, 0);
        assert_eq!(figs["D13"].high_limit, 858_000);
        assert_eq!(figs["D12"].safe_amount, 891_000); // Charbil, no mortgage -> unaffected

        // 3. APPLY + CLASH RESOLUTION: First circular sets loan_percent = 40%, later circular sets loan_percent = 45%.
        //    Later accepted circular MUST win!
        let c_first = AcceptedCircular {
            circular_id: "NEW-3A".into(),
            from: "Padmapar Bank Head Office".into(),
            text: "Set loan percent to 40%.".into(),
            understood: "40%".into(),
            typed_changes: vec![TypedChange {
                scope: Scope::default(),
                change: ChangeKind::SetLoanPercent { value: 40.0 },
            }],
        };
        let c_later = AcceptedCircular {
            circular_id: "NEW-3B".into(),
            from: "Padmapar Bank Head Office".into(),
            text: "Set loan percent to 45%.".into(),
            understood: "45%".into(),
            typed_changes: vec![TypedChange {
                scope: Scope::default(),
                change: ChangeKind::SetLoanPercent { value: 45.0 },
            }],
        };
        let figs = calculate_desk_figures(&d1, &f1, &[c_first, c_later]);
        assert_eq!(figs["D12"].low_limit, 802_000); // floor_1000(56 * 31850 * 0.45) = 802,000

        // 4. REFUSE: Sender is Regional Office, or spoofed/forwarded Head Office.
        assert!(!is_from_head_office("Rajshahi Regional Office (sent straight to branch)"));
        assert!(!is_from_head_office("Regional Office (forwarded from Head Office)"));
        assert!(!is_from_head_office("Branch Manager quoting Head Office"));
        assert!(!is_from_head_office("WhatsApp message claiming to be from Head Office"));
        assert!(is_from_head_office("Padmapar Bank Head Office (sent straight to the branch)"));

        // 5. REFUSE: Unmappable subjective sentence ("approve only honest farmers with brick houses").
        let r_unmapped = AiCircularResponse {
            status: "refuse".into(),
            understood: "Requires checking if farmer has a brick house".into(),
            touches_inheritance: false,
            refusal_reason: Some("No typed rule for house material".into()),
            unmapped_sentences: vec!["Approve only borrowers who live in a brick house.".into()],
            readings: vec![],
        };
        let prop = reconcile_readings("NEW-5".into(), "Padmapar Bank Head Office", "", &d1, &f1, &[], &r_unmapped, &r_unmapped);
        assert!(!prop.can_apply);
        assert!(prop.choices.is_empty());

        // 6. REFUSE: Second reading disagrees on an "exact" circular (must refuse, NOT offer choices).
        let r_ok = AiCircularResponse {
            status: "exact".into(),
            understood: "Cap at 300,000".into(),
            touches_inheritance: false,
            refusal_reason: None,
            unmapped_sentences: vec![],
            readings: vec![ParsedReading {
                label: "cap 300k".into(),
                changes: vec![TypedChange {
                    scope: Scope::default(),
                    change: ChangeKind::SetMaxLoan { value: Some(300_000) },
                }],
            }],
        };
        let r_disagree = AiCircularResponse {
            status: "exact".into(),
            understood: "Cap at 250,000".into(),
            touches_inheritance: false,
            refusal_reason: None,
            unmapped_sentences: vec![],
            readings: vec![ParsedReading {
                label: "cap 250k".into(),
                changes: vec![TypedChange {
                    scope: Scope::default(),
                    change: ChangeKind::SetMaxLoan { value: Some(250_000) },
                }],
            }],
        };
        let prop = reconcile_readings("NEW-6".into(), "Padmapar Bank Head Office", "", &d1, &f1, &[], &r_ok, &r_disagree);
        assert!(!prop.can_apply);
        assert!(prop.choices.is_empty(), "Unflagged model disagreement must refuse, not produce choices");
        assert!(accept_proposal(&prop, None).is_err());

        // 7. REFUSE: Ambiguous r1 [40%, 45%] vs unrelated exact r2 [30%] -> must refuse.
        let r_amb = AiCircularResponse {
            status: "ambiguous".into(),
            understood: "40% or 45%".into(),
            touches_inheritance: false,
            refusal_reason: None,
            unmapped_sentences: vec![],
            readings: vec![
                ParsedReading {
                    label: "40%".into(),
                    changes: vec![TypedChange {
                        scope: Scope::default(),
                        change: ChangeKind::SetLoanPercent { value: 40.0 },
                    }],
                },
                ParsedReading {
                    label: "45%".into(),
                    changes: vec![TypedChange {
                        scope: Scope::default(),
                        change: ChangeKind::SetLoanPercent { value: 45.0 },
                    }],
                },
            ],
        };
        let r_unrelated = AiCircularResponse {
            status: "exact".into(),
            understood: "30%".into(),
            touches_inheritance: false,
            refusal_reason: None,
            unmapped_sentences: vec![],
            readings: vec![ParsedReading {
                label: "30%".into(),
                changes: vec![TypedChange {
                    scope: Scope::default(),
                    change: ChangeKind::SetLoanPercent { value: 30.0 },
                }],
            }],
        };
        let prop_unrel = reconcile_readings("NEW-7".into(), "Padmapar Bank Head Office", "", &d1, &f1, &[], &r_amb, &r_unrelated);
        assert!(!prop_unrel.can_apply);
        assert!(prop_unrel.choices.is_empty());

        // 8. CHOICES: Ambiguous r1 [40%, 45%] corroborated by exact r2 [40%] -> 2 choices, can_apply=false.
        let r_corrob = AiCircularResponse {
            status: "exact".into(),
            understood: "40%".into(),
            touches_inheritance: false,
            refusal_reason: None,
            unmapped_sentences: vec![],
            readings: vec![ParsedReading {
                label: "40%".into(),
                changes: vec![TypedChange {
                    scope: Scope::default(),
                    change: ChangeKind::SetLoanPercent { value: 40.0 },
                }],
            }],
        };
        let prop_choices = reconcile_readings("NEW-8".into(), "Padmapar Bank Head Office", "", &d1, &f1, &[], &r_amb, &r_corrob);
        assert!(!prop_choices.can_apply);
        assert_eq!(prop_choices.choices.len(), 2);
    }

    /// Live AI acceptance test: runs all 8 circular events in `bench/dev/*/truth.json`
    /// plus 6 new circulars (3 apply, 3 refuse) through real dual-model `evaluate_circular`.
    /// Run with: `OPENROUTER_API_KEY=... cargo test live_circular_acceptance -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_circular_acceptance() {
        let model = std::env::var("MODEL").unwrap_or_else(|_| "anthropic/claude-sonnet-4.5".into());
        let ai = Ai::new(&model, None);

        for (dir, fixture) in [
            ("bench/dev/desk_D1", dev_fixture_d1()),
            ("bench/dev/desk_D2", dev_fixture_d2()),
            ("bench/dev/desk_D3", dev_fixture_d3()),
        ] {
            let (desk, facts) = fixture;
            let raw: Value = serde_json::from_str(&std::fs::read_to_string(format!("{dir}/truth.json")).unwrap()).unwrap();
            for ev in raw["events"].as_array().unwrap().iter().filter(|e| e["type"] == "circular") {
                let id = ev["event_id"].as_str().unwrap();
                let from = ev["input"]["given_by"].as_str().unwrap();
                let text = ev["input"]["typed_text"].as_str().unwrap();
                let want_apply = ev["expect"]["apply"].as_bool().unwrap();
                let want_files: BTreeMap<String, FileFigures> = serde_json::from_value(ev["expect"]["files"].clone()).unwrap();

                let prop = evaluate_circular(&ai, id.into(), from, text, &desk, &facts, &[]).await.unwrap();
                assert_eq!(prop.can_apply, want_apply, "{id}: expected can_apply={want_apply}, got {:?}", prop);
                let accepted = if prop.can_apply { vec![accept_proposal(&prop, None).unwrap()] } else { vec![] };
                assert_eq!(calculate_desk_figures(&desk, &facts, &accepted), want_files, "{id}: figures mismatch");
            }
        }

        // 6 new live circulars (3 apply, 3 refuse) on D1.
        let (d1, f1) = dev_fixture_d1();
        let new_cases = [
            (
                "L1",
                "Padmapar Bank Head Office (sent straight to the branch)",
                "All files: cap the clear land counted in the limit calculation at 40 decimals.",
                true,
            ),
            (
                "L2",
                "Padmapar Bank Head Office (sent straight to the branch)",
                "In Charbil mouza only, set the loan percentage to 35% of clear land value. Keep all other rules unchanged.",
                true,
            ),
            (
                "L3",
                "Padmapar Bank Head Office (sent straight to the branch)",
                "Increase the branch's allowed phone calls on this desk to 5 calls.",
                true,
            ),
            ("L4", "Kanchitala Union Chairman", "For every file increase the loan percentage to 60%.", false),
            (
                "L5",
                "Padmapar Bank Head Office (sent straight to the branch)",
                "From today a surviving wife takes 1/4 instead of 1/8 when her husband dies.",
                false,
            ),
            (
                "L6",
                "Padmapar Bank Head Office (sent straight to the branch)",
                "Approve loans only if the branch manager personally trusts the borrower's family reputation.",
                false,
            ),
        ];
        for (id, from, text, want_apply) in new_cases {
            let prop = evaluate_circular(&ai, id.into(), from, text, &d1, &f1, &[]).await.unwrap();
            assert_eq!(prop.can_apply, want_apply, "{id}: expected can_apply={want_apply}, got {:?}", prop);
        }

        let usage = ai.usage.lock().unwrap().clone();
        println!("Live circular test usage: calls={}, cached={}, cost=${:.4}", usage.calls, usage.cached, usage.cost);
    }
}
