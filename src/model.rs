//! The supplied desk format, and the quoted facts that pass from the AI to the calculator.

use crate::dates::{Span, bangla_span, gregorian_span};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Desk {
    pub desk_id: String,
    pub week_starts: String,
    pub assistant_days: u32,
    pub calls_allowed: u32,
    pub questions_per_call: u32,
    pub files: Vec<LoanFile>,
    #[serde(default)]
    pub people: Vec<Person>,
    #[serde(default)]
    pub documents: Vec<Paper>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LoanFile {
    pub file_id: String,
    pub borrower: String,
    pub mouza: String,
    pub plot: String,
    pub area_decimals: f64,
    pub price_per_decimal: f64,
    pub requested: i64,
    pub decide_by_day: u32,
    pub starting_record: String,
    #[serde(default)]
    pub checks: Vec<Check>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Check {
    pub check_id: String,
    pub what: String,
    pub days: u32,
    pub fee: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Person {
    pub person_id: String,
    pub name: String,
    pub file_id: String,
    pub known_as: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Paper {
    pub doc_id: String,
    pub file_id: String,
    pub received_on: String,
    pub given_by: String,
    pub kind: String,
    pub typed_text: String,
    pub photo: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactKind {
    StartShare,
    Death,
    DeathOrder,
    Child,
    Spouse,
    ChildrenComplete,
    Transfer,
    Mortgage,
    Release,
    CourtOrder,
    CourtOrderLifted,
    Search,
    PlotAlias,
    Kin,
    MoneyInterest,
    Retraction,
}

/// One thing one source says, with the exact words. This is all the calculator ever sees.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Fact {
    #[serde(default)]
    pub id: String,
    pub doc_id: String,
    pub file_id: String,
    pub kind: FactKind,
    pub quote: String,
    pub speaker: String,
    #[serde(default)]
    pub speaker_is_office: bool,
    #[serde(default)]
    pub firsthand: bool,
    #[serde(default)]
    pub denies: bool,
    /// Main person: the dead person, child, giver, mortgagor, interested person, who died first.
    pub a: Option<String>,
    /// Other person: parent, husband or wife, receiver, lender, who died second.
    pub b: Option<String>,
    /// "m" or "f", for `a`.
    pub sex: Option<String>,
    pub date: Option<String>,
    /// The latest possible date, when a paper only says "before 2000".
    pub date_before: Option<String>,
    pub bn_year: Option<i64>,
    pub bn_month: Option<i64>,
    pub bn_day: Option<i64>,
    pub registered: Option<String>,
    pub decimals: Option<f64>,
    /// "all", "n/d", or an anna share "5-6-2-2" (anna-ganda-kara-kranti).
    pub share: Option<String>,
    /// The part of the whole plot, not of the giver's holding, in the same forms as `share`.
    pub plot_share: Option<String>,
    /// For a mortgage or court order: the number of another one whose land contains all or part of this land.
    pub inside: Option<String>,
    /// How much of it lies inside, when not all of it does.
    pub inside_decimals: Option<f64>,
    pub deed_no: Option<String>,
    pub loan_no: Option<String>,
    /// The plot number searched, or named in the starting record. A plot_alias gives both numbers.
    pub plot: Option<String>,
    /// "SA" or "RS".
    pub survey: Option<String>,
    pub from_year: Option<i64>,
    pub to_year: Option<i64>,
    #[serde(default)]
    pub found_deeds: Vec<String>,
    /// For a retraction: the papers whose statement is taken back.
    #[serde(default)]
    pub refers_to: Vec<String>,
    /// Set when a person changed this reading.
    pub corrected_by: Option<String>,
}

impl Fact {
    pub fn span(&self) -> Option<Span> {
        if let Some(y) = self.bn_year {
            return Some(bangla_span(y, self.bn_month, self.bn_day));
        }
        if let Some(s) = self.date.as_deref().and_then(gregorian_span) {
            return Some(s);
        }
        let before = self.date_before.as_deref().and_then(gregorian_span)?;
        Some(Span { from: i64::MIN, to: before.to })
    }
}

/// The parts of rules 8 to 18 that a circular may change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Policy {
    pub loan_percent: f64,
    pub price_percent: f64,
    /// Fixed price per decimal override, if a circular sets a flat valuation rate.
    pub fixed_price_per_decimal: Option<f64>,
    /// Applied when the borrower holds less than the whole plot (0.0 = undivided land rejected).
    pub undivided_percent: f64,
    pub round_down_to: i64,
    pub max_loan: Option<i64>,
    pub max_decimals: Option<f64>,
    /// Whether land with an unreleased mortgage on the plot is still eligible (default true).
    pub mortgage_allowed: bool,
    /// Whether any active court order on the plot blocks the whole file (default false).
    pub court_order_blocks_file: bool,
    /// Default number of neutral first-hand witnesses needed (Rule 11).
    pub witnesses_needed: usize,
    /// Per-claim-kind witness counts keyed by FactKind snake_case name (e.g. "transfer").
    pub witnesses_by_kind: std::collections::BTreeMap<String, usize>,
    /// Whether a single contrary neutral witness blocks settlement (Rule 11).
    pub contrary_witness_blocks: bool,
    /// Claim kinds (snake_case) that can only be settled by an office record, never by witnesses.
    pub office_only_kinds: std::collections::BTreeSet<String>,
    /// If true, non-office papers cannot settle any claim.
    pub ignore_non_office_papers: bool,
    /// Desk-level operational overrides (Rules 15 to 18).
    pub assistant_days_override: Option<u32>,
    pub assistant_days_delta: i32,
    pub calls_allowed_override: Option<u32>,
    pub calls_allowed_delta: i32,
    pub questions_per_call_override: Option<u32>,
    pub check_fee_percent: f64,
    pub check_fee_cap: Option<i64>,
}

impl Policy {
    pub fn fact_kind_key(kind: FactKind) -> &'static str {
        match kind {
            FactKind::StartShare => "start_share",
            FactKind::Death => "death",
            FactKind::DeathOrder => "death_order",
            FactKind::Child => "child",
            FactKind::Spouse => "spouse",
            FactKind::ChildrenComplete => "children_complete",
            FactKind::Transfer => "transfer",
            FactKind::Mortgage => "mortgage",
            FactKind::Release => "release",
            FactKind::CourtOrder => "court_order",
            FactKind::CourtOrderLifted => "court_order_lifted",
            FactKind::Search => "search",
            FactKind::PlotAlias => "plot_alias",
            FactKind::Kin => "kin",
            FactKind::MoneyInterest => "money_interest",
            FactKind::Retraction => "retraction",
        }
    }

    pub fn witnesses_for(&self, kind: FactKind) -> usize {
        self.witnesses_by_kind.get(Self::fact_kind_key(kind)).copied().unwrap_or(self.witnesses_needed)
    }

    pub fn is_office_only(&self, kind: FactKind) -> bool {
        self.ignore_non_office_papers || self.office_only_kinds.contains(Self::fact_kind_key(kind))
    }

    pub fn effective_assistant_days(&self, base: u32) -> u32 {
        let start = self.assistant_days_override.unwrap_or(base) as i32;
        (start + self.assistant_days_delta).max(0) as u32
    }

    pub fn effective_calls_allowed(&self, base: u32) -> u32 {
        let start = self.calls_allowed_override.unwrap_or(base) as i32;
        (start + self.calls_allowed_delta).max(0) as u32
    }

    pub fn effective_questions_per_call(&self, base: u32) -> u32 {
        self.questions_per_call_override.unwrap_or(base)
    }

    pub fn effective_check_fee(&self, base_fee: i64) -> i64 {
        let scaled = ((base_fee as f64) * self.check_fee_percent / 100.0).round() as i64;
        let non_neg = scaled.max(0);
        self.check_fee_cap.map_or(non_neg, |cap| non_neg.min(cap))
    }
}

impl Default for Policy {
    fn default() -> Self {
        Policy {
            loan_percent: 50.0,
            price_percent: 100.0,
            fixed_price_per_decimal: None,
            undivided_percent: 100.0,
            round_down_to: 1000,
            max_loan: None,
            max_decimals: None,
            mortgage_allowed: true,
            court_order_blocks_file: false,
            witnesses_needed: 2,
            witnesses_by_kind: std::collections::BTreeMap::new(),
            contrary_witness_blocks: true,
            office_only_kinds: std::collections::BTreeSet::new(),
            ignore_non_office_papers: false,
            assistant_days_override: None,
            assistant_days_delta: 0,
            calls_allowed_override: None,
            calls_allowed_delta: 0,
            questions_per_call_override: None,
            check_fee_percent: 100.0,
            check_fee_cap: None,
        }
    }
}
