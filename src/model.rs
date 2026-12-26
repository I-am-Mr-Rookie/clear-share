//! The supplied desk format, and the quoted facts that pass from the AI to the calculator.

use crate::dates::{Span, bangla_span, gregorian_span};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
    pub deed_no: Option<String>,
    pub loan_no: Option<String>,
    /// For a search: the plot number that was searched.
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

/// The parts of rules 8 to 18 that a circular may change, as they bear on one file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Policy {
    /// The limit terms when the borrower holds the whole plot.
    pub whole: Terms,
    /// The limit terms when the borrower holds less than the whole plot.
    pub undivided: Terms,
    pub witnesses_needed: usize,
    /// Kinds of claim that need another number of witnesses. 0 means only an office settles it.
    /// The kinds are "death", "child", "spouse", "death_order", "sale", "gift", "mortgage",
    /// "release", "court_order" and "court_order_lifted".
    pub witnesses_by_kind: BTreeMap<String, usize>,
}

/// Rule 9.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Terms {
    pub loan_percent: f64,
    /// The percentage of the price that is used.
    pub price_percent: f64,
    /// Replaces the price given in the file.
    pub price_per_decimal: Option<f64>,
    /// The percentage of the clear land that is counted.
    pub land_percent: f64,
    pub round_down_to: i64,
    pub max_loan: Option<i64>,
    pub max_decimals: Option<f64>,
}

impl Default for Policy {
    fn default() -> Self {
        let terms = Terms {
            loan_percent: 50.0,
            price_percent: 100.0,
            price_per_decimal: None,
            land_percent: 100.0,
            round_down_to: 1000,
            max_loan: None,
            max_decimals: None,
        };
        Policy {
            whole: terms.clone(),
            undivided: terms,
            witnesses_needed: 2,
            witnesses_by_kind: BTreeMap::new(),
        }
    }
}
