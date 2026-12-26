//! The calculator. It takes quoted facts, decides which claims are settled (rules 10-13), walks the
//! land from the starting owner through every combination of open claims (rules 1-7 and 14), and
//! returns the lowest and highest clear land. No AI is used here.

use crate::dates::{ANY_TIME, Span, day};
use crate::fraction::{Frac, ONE, ZERO};
use crate::model::{Fact, FactKind, LoanFile, Policy};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const MAX_WORLDS: usize = 20_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    True,
    False,
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weight {
    Office,
    Witness,
    Gains,
    Hearsay,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Evidence {
    pub doc_id: String,
    pub fact_id: String,
    pub quote: String,
    pub speaker: String,
    pub supports: bool,
    pub weight: Weight,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Claim {
    pub key: String,
    pub kind: FactKind,
    pub status: Status,
    pub text: String,
    pub reason: String,
    pub evidence: Vec<Evidence>,
    /// The claim is open and its answer can move the clear land.
    pub moves: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Step {
    pub text: String,
    pub docs: Vec<String>,
    /// Decimals held by each person after this step, as exact fractions.
    pub owners: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileResult {
    pub file_id: String,
    pub low_decimals: f64,
    pub high_decimals: f64,
    pub low_limit: i64,
    pub high_limit: i64,
    pub safe_amount: i64,
    pub best_case_amount: i64,
    pub low_exact: String,
    pub high_exact: String,
    pub claims: Vec<Claim>,
    pub low_path: Vec<Step>,
    pub high_path: Vec<Step>,
    pub documents_used: Vec<String>,
    /// Why a second reading of the papers does not back these figures.
    #[serde(default)]
    pub doubt: Option<String>,
}

type Owners = BTreeMap<String, Frac>;

#[derive(Clone)]
struct World {
    clear: Frac,
    held: Frac,
    steps: Vec<Step>,
    owners: Owners,
    /// Answer to each claim, by position in the claim list.
    answers: HashMap<usize, bool>,
}

struct Start {
    owners: Owners,
    docs: Vec<String>,
}

/// One question about the land, with every statement that bears on it.
struct Node<'a> {
    kind: FactKind,
    a: String,
    b: String,
    facts: Vec<&'a Fact>,
    span: Span,
    decimals: Option<Frac>,
    share: Option<Frac>,
    plot_share: Option<Frac>,
    /// Number of the mortgage or court order whose land contains this one's, on an office's word.
    inside: Option<String>,
    inside_decimals: Option<Frac>,
    sex: Option<String>,
    deed_no: Option<String>,
    loan_no: Option<String>,
    status: Status,
    reason: String,
    /// The statements that did not count when witnesses settled it, because the speaker gains.
    gaining: Vec<&'a str>,
}

impl Node<'_> {
    fn has_amount(&self) -> bool {
        self.decimals.is_some() || self.share.is_some() || self.plot_share.is_some()
    }

    /// The land the papers name, when they do not make it depend on what the giver holds.
    fn stated(&self, file: &LoanFile) -> Option<Frac> {
        self.decimals.or(self.plot_share.map(|s| s * Frac::from_f64(file.area_decimals)))
    }

    /// Is this the mortgage or order that a paper calls by this number or lender?
    fn is_called(&self, name: &str) -> bool {
        let key = ref_key(&Some(name.into()));
        name == self.b || (!key.is_empty() && (same_ref(&key, &ref_key(&self.deed_no)) || same_ref(&key, &ref_key(&self.loan_no))))
    }
}

pub fn calculate(file: &LoanFile, input: &[Fact], policy: &Policy) -> Result<FileResult, String> {
    calculate_wider(file, input, policy, 0.0, 0.0)
}

/// As `calculate`, with the lowest case this many decimals lower and the highest this many higher,
/// because another reading of the papers went that far.
pub fn calculate_wider(file: &LoanFile, input: &[Fact], policy: &Policy, lower: f64, higher: f64) -> Result<FileResult, String> {
    let facts: Vec<&Fact> = input.iter().filter(|f| !taken_back(f, input)).collect();
    let start = starting_owners(file, &facts)?;
    let mut nodes = build_claims(&facts);

    settle_by_office(file, &mut nodes, &facts);
    settle_by_witnesses(file, &mut nodes, &facts, &start, policy)?;
    if let Some(n) = nodes.iter().find(|n| n.kind == FactKind::Transfer && n.status == Status::True && !n.has_amount()) {
        return Err(format!("The papers do not say how much land {} passed to {}.", n.a, n.b));
    }

    let worlds = enumerate(file, &nodes, &start)?;
    let mut low = worlds.iter().min_by_key(|w| w.clear).ok_or("No possible history")?.clone();
    let mut high = worlds.iter().max_by_key(|w| w.clear).ok_or("No possible history")?.clone();
    low.clear = (low.clear - Frac::from_f64(lower)).max(Frac::from_f64(0.0));
    high.clear = (high.clear + Frac::from_f64(higher)).min(Frac::from_f64(file.area_decimals));
    let low_limit = limit_of(file, &low, policy);
    let high_limit = limit_of(file, &high, policy);

    let claims: Vec<Claim> = (0..nodes.len()).map(|i| explain(i, &nodes, &worlds, &facts, file)).collect();
    let mut used: BTreeSet<&str> = low.steps.iter().chain(&high.steps).flat_map(|s| &s.docs).map(String::as_str).collect();
    for c in claims.iter().filter(|c| c.moves || c.status != Status::Open) {
        used.extend(c.evidence.iter().map(|e| e.doc_id.as_str()));
    }
    // A statement taken back leaves no claim, so the paper that took it back is named here.
    used.extend(
        input
            .iter()
            .filter(|r| r.kind == FactKind::Retraction && input.iter().any(|f| withdraws(r, f)))
            .map(|r| r.doc_id.as_str()),
    );
    let documents_used = used.into_iter().filter(|d| !d.ends_with("-START")).map(String::from).collect();

    Ok(FileResult {
        file_id: file.file_id.clone(),
        low_decimals: low.clear.round2(),
        high_decimals: high.clear.round2(),
        low_limit,
        high_limit,
        safe_amount: low_limit.min(file.requested),
        best_case_amount: high_limit.min(file.requested),
        low_exact: low.clear.to_string(),
        high_exact: high.clear.to_string(),
        low_path: low.steps.clone(),
        high_path: high.steps.clone(),
        claims,
        documents_used,
        doubt: None,
    })
}

/// Rule 9, with whatever head office has changed.
fn limit_of(file: &LoanFile, w: &World, p: &Policy) -> i64 {
    if !p.mortgage_allowed && w.steps.iter().any(|s| s.text.contains("under a mortgage")) {
        return 0;
    }
    if p.court_order_blocks_file && w.steps.iter().any(|s| s.text.contains("under a court order")) {
        return 0;
    }
    let mut land = w.clear;
    if w.held < Frac::from_f64(file.area_decimals) {
        if p.undivided_percent <= 0.0 {
            return 0;
        }
        land = land * Frac::from_f64(p.undivided_percent) / Frac::new(100, 1);
    }
    if let Some(cap) = p.max_decimals {
        land = land.min(Frac::from_f64(cap));
    }
    let price = p.fixed_price_per_decimal.unwrap_or(file.price_per_decimal);
    let percent = Frac::from_f64(p.loan_percent) * Frac::from_f64(p.price_percent) / Frac::new(10_000, 1);
    let unit = p.round_down_to.max(1);
    let limit = (land * Frac::from_f64(price) * percent).floor_to(unit);
    p.max_loan.map_or(limit, |cap| limit.min(cap)).max(0)
}

// ---------------------------------------------------------------- reading the facts into claims

/// Rule 13: a statement its source has taken back no longer counts.
fn taken_back(f: &Fact, all: &[Fact]) -> bool {
    all.iter().any(|r| withdraws(r, f))
}

fn withdraws(r: &Fact, f: &Fact) -> bool {
    !f.speaker_is_office && r.kind == FactKind::Retraction && r.doc_id != f.doc_id && r.speaker == f.speaker && r.refers_to.contains(&f.doc_id)
}

fn starting_owners(file: &LoanFile, facts: &[&Fact]) -> Result<Start, String> {
    let area = Frac::from_f64(file.area_decimals);
    let all: Vec<&&Fact> = facts.iter().filter(|f| f.kind == FactKind::StartShare && f.a.is_some()).collect();
    let from_header = all.iter().any(|f| f.doc_id.ends_with("-START"));
    let mut start = Start {
        owners: Owners::new(),
        docs: vec![],
    };
    let mut rest = vec![];
    for f in all.into_iter().filter(|f| !from_header || f.doc_id.ends_with("-START")) {
        let owner = f.a.clone().unwrap_or_default();
        let share = f.share.as_deref().or(f.plot_share.as_deref()).and_then(parse_share);
        match f.decimals.map(Frac::from_f64).or(share.map(|s| s * area)) {
            Some(land) => {
                start.owners.insert(owner, land);
            }
            None => rest.push(owner),
        }
        if !start.docs.contains(&f.doc_id) {
            start.docs.push(f.doc_id.clone());
        }
    }
    // "The rest belongs to ..." names no figure.
    rest.retain(|o| !start.owners.contains_key(o));
    rest.dedup();
    let total = start.owners.values().fold(ZERO, |t, v| t + *v);
    match rest.as_slice() {
        [] => {}
        [owner] if total <= area => {
            start.owners.insert(owner.clone(), area - total);
        }
        _ => return Err("The starting shares could not be read.".into()),
    }
    if start.owners.is_empty() {
        return Err("The starting owner could not be read.".into());
    }
    if start.owners.values().fold(ZERO, |t, v| t + *v) > area {
        return Err("The starting shares add up to more than the plot.".into());
    }
    Ok(start)
}

/// "all" is everything the giver holds, "2/3" a part of it, "5-6-2-2" is anna-ganda-kara-kranti.
pub fn parse_share(text: &str) -> Option<Frac> {
    let t = text.trim().to_lowercase();
    if t == "all" {
        return Some(ONE);
    }
    if let Some((n, d)) = t.split_once('/') {
        let (n, d) = (n.trim().parse().ok()?, d.trim().parse().ok()?);
        return (d != 0).then(|| Frac::new(n, d));
    }
    let mut units = [0i128; 4];
    for (i, part) in t.split('-').enumerate() {
        *units.get_mut(i)? = part.trim().parse().ok()?;
    }
    let [anna, ganda, kara, kranti] = units;
    Some(Frac::new(((anna * 20 + ganda) * 4 + kara) * 3 + kranti, 16 * 240))
}

/// The digits of a deed or loan number, so "দলিল ৯০৬/২০১২" and "906/2012" match.
fn ref_key(text: &Option<String>) -> String {
    text.as_deref()
        .unwrap_or("")
        .chars()
        .filter_map(|c| match c {
            '0'..='9' | '/' => Some(c),
            '০'..='৯' => char::from_digit(c as u32 - '০' as u32, 10),
            _ => None,
        })
        .collect::<String>()
        .trim_start_matches('0')
        .to_string()
}

/// The same number, where one paper may leave out the year or shorten it: 826, 826/19 and 826/2019.
fn same_ref(x: &str, y: &str) -> bool {
    match (x.split_once('/'), y.split_once('/')) {
        (Some((a, year)), Some((b, other))) => a == b && (year == other || year.len() != other.len() && (year.ends_with(other) || other.ends_with(year))),
        (Some((a, _)), None) => a == y,
        (None, Some((b, _))) => x == b,
        (None, None) => x == y,
    }
}

fn build_claims<'a>(facts: &[&'a Fact]) -> Vec<Node<'a>> {
    let mut nodes: Vec<Node> = vec![];
    // Statements with a deed number go first, so vaguer accounts of the same deal can join them.
    let mut ordered = facts.to_vec();
    ordered.sort_by_key(|f| (f.deed_no.is_none(), !f.speaker_is_office, f.id.clone()));

    for f in ordered {
        let (a, b) = (f.a.as_deref().unwrap_or(""), f.b.as_deref().unwrap_or(""));
        let same: Box<dyn Fn(&Node) -> bool> = match f.kind {
            FactKind::Death if !a.is_empty() => Box::new(|n| n.a == a),
            FactKind::Child if !a.is_empty() && !b.is_empty() => Box::new(|n| n.a == a && n.b == b),
            FactKind::Spouse | FactKind::DeathOrder if !a.is_empty() && !b.is_empty() => Box::new(|n| (n.a == a && n.b == b) || (n.a == b && n.b == a)),
            // Rule 2: a paper that was never registered moves nothing.
            FactKind::Transfer if !a.is_empty() && f.registered.as_deref() != Some("no") => Box::new(|n| same_deal(n, f)),
            FactKind::Mortgage | FactKind::CourtOrder => Box::new(|n| same_deal(n, f)),
            _ => continue,
        };
        if let Some(n) = nodes.iter_mut().find(|n| n.kind == f.kind && same(n)) {
            n.facts.push(f);
            continue;
        }
        drop(same);
        nodes.push(Node {
            kind: f.kind,
            a: a.into(),
            b: b.into(),
            facts: vec![f],
            span: ANY_TIME,
            decimals: None,
            share: None,
            plot_share: None,
            inside: None,
            inside_decimals: None,
            sex: None,
            deed_no: f.deed_no.clone(),
            loan_no: f.loan_no.clone(),
            status: Status::Open,
            reason: String::new(),
            gaining: vec![],
        });
    }

    for n in &mut nodes {
        summarise(n);
    }
    let endings: Vec<Node> = nodes.iter().flat_map(|n| endings_of(n, &nodes, facts)).collect();
    nodes.extend(endings);
    nodes
}

/// The claims that this one mortgage was released, or this one court order lifted: one for the
/// whole of it, and one for each stated part of it.
fn endings_of<'a>(burden: &Node, all: &[Node], facts: &[&'a Fact]) -> Vec<Node<'a>> {
    let kind = match burden.kind {
        FactKind::Mortgage => FactKind::Release,
        FactKind::CourtOrder => FactKind::CourtOrderLifted,
        _ => return vec![],
    };
    // Words that name a different lender on this file are about that lender's mortgage.
    let other_lender = |b: &String| *b != burden.b && all.iter().any(|n| n.kind == burden.kind && n.b == *b);
    let about_this = |f: &&&Fact| {
        let named = f.deed_no.is_some() || f.loan_no.is_some();
        let same_person = burden.a.is_empty() || f.a.as_ref().is_none_or(|a| *a == burden.a);
        f.kind == kind && same_reference(burden, &f.deed_no, &f.loan_no) && (named || same_person) && !f.b.as_ref().is_some_and(other_lender)
    };
    let part_of = |f: &Fact| {
        let decimals = f.decimals.map(Frac::from_f64).filter(|d| burden.decimals.is_none_or(|all| *d < all));
        let share = f.share.as_deref().or(f.plot_share.as_deref()).filter(|s| parse_share(s) != Some(ONE));
        (decimals, share.map(String::from))
    };
    let mut groups: BTreeMap<_, Vec<&Fact>> = BTreeMap::new();
    for f in facts.iter().filter(about_this) {
        groups.entry(part_of(f)).or_default().push(f);
    }
    // "I signed the release in 2024" is about the part released in 2024, not a second release.
    let parts: Vec<_> = groups.keys().filter(|k| **k != (None, None)).cloned().collect();
    if let [part] = parts.as_slice() {
        let vague = groups.remove(&(None, None)).unwrap_or_default();
        let same_time = |f: &Fact, g: &Fact| f.span().zip(g.span()).is_some_and(|(x, y)| x.from <= y.to && y.from <= x.to);
        let (about_part, rest): (Vec<&Fact>, Vec<&Fact>) = vague
            .into_iter()
            .partition(|f| !f.denies && f.decimals.is_none() && f.share.is_none() && groups[part].iter().any(|g| same_time(f, g)));
        groups.entry(part.clone()).or_default().extend(about_part);
        if !rest.is_empty() {
            groups.insert((None, None), rest);
        }
    }
    groups
        .into_values()
        .map(|said| {
            let mut n = Node {
                kind,
                a: burden.a.clone(),
                b: burden.b.clone(),
                facts: said,
                span: ANY_TIME,
                decimals: None,
                share: None,
                plot_share: None,
                inside: None,
                inside_decimals: None,
                sex: None,
                deed_no: burden.deed_no.clone(),
                loan_no: burden.loan_no.clone(),
                status: Status::Open,
                reason: String::new(),
                gaining: vec![],
            };
            summarise(&mut n);
            // They end this burden, however they refer to it.
            (n.deed_no, n.loan_no) = (burden.deed_no.clone(), burden.loan_no.clone());
            n
        })
        .collect()
}

/// Fills in what the statements in a claim say, an office's own words first.
fn summarise(n: &mut Node) {
    n.facts.sort_by_key(|f| (f.corrected_by.is_none(), !f.speaker_is_office, f.id.clone()));
    let said = || n.facts.iter().filter(|f| !f.denies);
    if n.b.is_empty() {
        n.b = said().find_map(|f| f.b.clone()).unwrap_or_default();
    }
    n.decimals = said().find_map(|f| f.decimals).map(Frac::from_f64);
    n.share = said().find_map(|f| f.share.as_deref().and_then(parse_share));
    n.plot_share = said().find_map(|f| f.plot_share.as_deref().and_then(parse_share));
    n.inside = said().filter(|f| f.speaker_is_office || f.corrected_by.is_some()).find_map(|f| f.inside.clone());
    n.inside_decimals = said()
        .filter(|f| f.inside.is_some() && f.inside == n.inside)
        .find_map(|f| f.inside_decimals)
        .map(Frac::from_f64);
    n.sex = said().find_map(|f| f.sex.clone());
    n.deed_no = said().find_map(|f| f.deed_no.clone()).or(n.deed_no.take());
    n.loan_no = said().find_map(|f| f.loan_no.clone()).or(n.loan_no.take());
    n.span = office_span(n).unwrap_or_else(|| {
        let spans: Vec<Span> = said().filter_map(|f| f.span()).collect();
        let from = spans.iter().map(|s| s.from).min();
        let to = spans.iter().map(|s| s.to).max();
        from.zip(to).map_or(ANY_TIME, |(from, to)| Span { from, to })
    });
}

/// Two accounts describe one deal when the giver matches and nothing they state differs.
fn same_deal(n: &Node, f: &Fact) -> bool {
    let (d1, d2) = (ref_key(&n.deed_no), ref_key(&f.deed_no));
    // A later notice of a court case or a loan need not name the owner again.
    let same_case = f.kind != FactKind::Transfer && !d1.is_empty() && !d2.is_empty() && same_ref(&d1, &d2) && (n.a.is_empty() || f.a.is_none());
    if n.a != f.a.as_deref().unwrap_or("") && !same_case {
        return false;
    }
    if !d1.is_empty() && !d2.is_empty() {
        return same_ref(&d1, &d2);
    }
    if let Some(b) = &f.b
        && !n.b.is_empty()
        && n.b != *b
    {
        return false;
    }
    let first = n.facts[0];
    if let (Some(x), Some(y), false, false) = (first.decimals, f.decimals, first.denies, f.denies)
        && x != y
    {
        return false;
    }
    match (first.span(), f.span()) {
        (Some(x), Some(y)) => x.from <= y.to && y.from <= x.to,
        _ => true,
    }
}

/// Matches a release to a mortgage. A letter about another deed or another loan does not match.
fn same_reference(n: &Node, deed: &Option<String>, loan: &Option<String>) -> bool {
    let (d1, d2) = (ref_key(&n.deed_no), ref_key(deed));
    if !d1.is_empty() && !d2.is_empty() {
        return same_ref(&d1, &d2);
    }
    let (l1, l2) = (ref_key(&n.loan_no), ref_key(loan));
    if !l1.is_empty() && !l2.is_empty() {
        return l1 == l2;
    }
    (d1.is_empty() && l1.is_empty()) || (d2.is_empty() && l2.is_empty())
}

// ---------------------------------------------------------------- rule 10: offices

fn office_span(n: &Node) -> Option<Span> {
    n.facts
        .iter()
        .filter(|f| (f.speaker_is_office || f.corrected_by.is_some()) && !f.denies)
        .find_map(|f| f.span())
}

fn settle_by_office(file: &LoanFile, nodes: &mut [Node], facts: &[&Fact]) {
    // Every number this plot has had: today's, the starting record's, and those an office links to it.
    let settled_alias = |f: &Fact| f.kind == FactKind::PlotAlias && (f.speaker_is_office || f.corrected_by.is_some()) && !f.denies;
    let mut plots = numbers(&file.plot, None);
    let of_start = facts.iter().filter(|f| f.kind == FactKind::StartShare).filter_map(|f| f.plot.as_deref());
    plots.extend(of_start.flat_map(|p| numbers(p, None)));
    // A letter may also say what became of some other plot.
    let ours = plots.clone();
    let settled_alias = |f: &Fact| settled_alias(f) && f.plot.as_deref().is_some_and(|p| same_plot(&numbers(p, None), &ours));
    plots.extend(facts.iter().filter(|f| settled_alias(f)).filter_map(|f| f.plot.as_deref()).flat_map(|p| numbers(p, None)));
    let rs_starts = facts.iter().filter(|f| settled_alias(f)).filter_map(|f| f.from_year).min();
    let death_dates: HashMap<String, Span> = nodes
        .iter()
        .filter(|n| n.kind == FactKind::Death)
        .filter_map(|n| Some((n.a.clone(), office_span(n)?)))
        .collect();

    for n in nodes.iter_mut() {
        if n.kind == FactKind::DeathOrder
            && let (Some(x), Some(y)) = (death_dates.get(&n.a), death_dates.get(&n.b))
            && (x.to < y.from || y.to < x.from)
        {
            n.status = if x.to < y.from { Status::True } else { Status::False };
            n.reason = "An office's death dates settle the order.".into();
            continue;
        }
        let settled = if let Some(f) = n.facts.iter().find(|f| f.corrected_by.is_some()) {
            Some((!f.denies, format!("Corrected by {}.", f.corrected_by.as_deref().unwrap_or("a person"))))
        } else if n.facts.iter().any(|f| f.speaker_is_office && !f.denies) {
            Some((true, "Settled by the office's own record.".into()))
        } else if n.facts.iter().any(|f| f.speaker_is_office && !speaks_of_earlier(f, n)) {
            Some((false, "The office's own record rules it out.".into()))
        } else if n.kind == FactKind::Child
            && facts
                .iter()
                .any(|f| f.kind == FactKind::ChildrenComplete && f.speaker_is_office && f.a.as_deref() == Some(&n.b))
        {
            Some((false, format!("The office's full list of {}'s children does not include this name.", n.b)))
        } else if matches!(n.kind, FactKind::Transfer | FactKind::Mortgage)
            && facts.iter().any(|f| {
                f.kind == FactKind::Search && f.speaker_is_office && f.plot.as_ref().is_some_and(|p| same_plot(&numbers(p, f.survey.as_deref()), &plots)) && covers(f, n, rs_starts)
            })
        {
            Some((false, "The registry searched this plot for these years and found no such deed.".into()))
        } else {
            None
        };
        if let Some((yes, reason)) = settled {
            n.status = if yes { Status::True } else { Status::False };
            n.reason = reason;
        }
    }
}

/// "Not released as of September" says nothing about a release that may have come after it.
fn speaks_of_earlier(denial: &Fact, n: &Node) -> bool {
    matches!(n.kind, FactKind::Release | FactKind::CourtOrderLifted) && denial.span().is_some_and(|s| s.to < n.span.to)
}

/// Plot numbers with their survey ("SA", "RS" or "" when not said). SA 12 and RS 12 are different land.
fn numbers(text: &str, survey: Option<&str>) -> HashSet<(String, String)> {
    let digits: String = text
        .chars()
        .map(|c| {
            if ('০'..='৯').contains(&c) {
                char::from(b'0' + (c as u32 - '০' as u32) as u8)
            } else {
                c
            }
        })
        .collect();
    let named = |w: &str| match w.to_uppercase().as_str() {
        "SA" | "এসএ" => Some("SA"),
        "RS" | "আরএস" => Some("RS"),
        _ => None,
    };
    let mut now = survey.and_then(named).unwrap_or("");
    let mut out = HashSet::new();
    let mut word = String::new();
    for c in digits.replace('.', "").chars().chain([' ']) {
        // A word ends at a space, or where letters turn into digits ("RS340").
        let turns = word.chars().last().is_some_and(|l| l.is_ascii_digit() != c.is_ascii_digit());
        if turns || " /,;:-()=".contains(c) {
            if let Some(s) = named(&word) {
                now = s;
            } else if !word.is_empty() && word.chars().all(|c| c.is_ascii_digit()) {
                out.insert((now.to_string(), word.clone()));
            }
            word.clear();
        }
        if !" /,;:-()=".contains(c) {
            word.push(c);
        }
    }
    out
}

fn same_plot(searched: &HashSet<(String, String)>, plots: &HashSet<(String, String)>) -> bool {
    searched.iter().any(|(s, n)| plots.iter().any(|(t, m)| n == m && (s == t || s.is_empty() || t.is_empty())))
}

/// A search settles only the plot number and years it covers. An RS number has no entries before
/// the RS survey came into use, whatever years the letter names.
fn covers(search: &Fact, n: &Node, rs_starts: Option<i64>) -> bool {
    let deed = ref_key(&n.deed_no);
    if n.span.from == i64::MIN || n.span.to == i64::MAX || (!deed.is_empty() && search.found_deeds.iter().any(|d| same_ref(&ref_key(&Some(d.clone())), &deed))) {
        return false;
    }
    let (Some(mut from), Some(mut to)) = (search.from_year, search.to_year) else {
        return false;
    };
    match (rs_starts, search.survey.as_deref()) {
        (Some(y), Some("RS")) => from = from.max(y),
        (Some(y), Some("SA")) => to = to.min(y - 1),
        _ => {}
    }
    let last = search.span().map_or(i64::MAX, |s| s.to).min(day(to, 12, 31));
    n.span.from >= day(from, 1, 1) && n.span.to <= last
}

// ---------------------------------------------------------------- rule 11: witnesses

fn settle_by_witnesses<'a>(file: &LoanFile, nodes: &mut [Node<'a>], facts: &[&'a Fact], start: &Start, policy: &Policy) -> Result<(), String> {
    if nodes.iter().all(|n| n.status != Status::Open) {
        return Ok(());
    }
    let worlds = enumerate(file, nodes, start)?;
    let mut decided = vec![];
    for (i, n) in nodes.iter().enumerate().filter(|(_, n)| n.status == Status::Open) {
        let mut agree = HashSet::new();
        let mut deny = HashSet::new();
        let mut gaining = vec![];
        for f in evidence_facts(n, facts).into_iter().filter(|f| f.firsthand && !f.speaker_is_office) {
            let yes = says_yes(n, f);
            if !gains(&f.speaker, yes, i, nodes, &worlds, facts, file) {
                if yes {
                    agree.insert(&f.speaker)
                } else {
                    deny.insert(&f.speaker)
                };
            } else {
                gaining.push(f.id.as_str());
            }
        }
        let opened = n.facts.iter().any(|f| !f.denies && f.firsthand);
        let needed = policy.witnesses_for(n.kind);
        let office_only = policy.is_office_only(n.kind);
        let agree_ok = !office_only && agree.len() >= needed && if policy.contrary_witness_blocks { deny.is_empty() } else { agree.len() > deny.len() };
        let deny_ok = !office_only && deny.len() >= needed && if policy.contrary_witness_blocks { agree.is_empty() } else { deny.len() > agree.len() };
        if agree_ok {
            decided.push((i, Status::True, format!("{} people who know it first-hand and gain nothing agree.", agree.len()), gaining));
        } else if deny_ok {
            decided.push((i, Status::False, format!("{} people who know it first-hand and gain nothing deny it.", deny.len()), gaining));
        } else if !opened {
            decided.push((i, Status::False, "Nobody who knows it first-hand has said this, so it opens nothing.".into(), gaining));
        } else if office_only {
            decided.push((i, Status::Open, "Policy requires an office record for this claim.".into(), gaining));
        } else {
            decided.push((i, Status::Open, "No office has settled it, and not enough people who gain nothing agree.".into(), gaining));
        }
    }
    for (i, status, reason, gaining) in decided {
        nodes[i].status = status;
        nodes[i].reason = reason;
        nodes[i].gaining = gaining;
    }
    Ok(())
}

fn says_yes(n: &Node, f: &Fact) -> bool {
    match f.kind {
        FactKind::ChildrenComplete => false,
        FactKind::DeathOrder => (f.a.as_deref() == Some(&n.a)) != f.denies,
        _ => !f.denies,
    }
}

/// Someone who lists all the children speaks against a child they leave out.
fn evidence_facts<'a>(n: &Node<'a>, facts: &[&'a Fact]) -> Vec<&'a Fact> {
    let mut all = n.facts.clone();
    if n.kind == FactKind::Child {
        let lists = facts.iter().filter(|f| f.kind == FactKind::ChildrenComplete && f.a.as_deref() == Some(&n.b));
        all.extend(lists.filter(|f| !n.facts.iter().any(|x| x.doc_id == f.doc_id)));
    }
    all
}

/// The person with their husband or wife, parents, children, brothers and sisters.
fn close_family(person: &str, nodes: &[Node], facts: &[&Fact]) -> HashSet<String> {
    let known = |kind| nodes.iter().filter(move |n| n.kind == kind && n.status != Status::False);
    let parents: Vec<&str> = known(FactKind::Child).filter(|n| n.a == person).map(|n| n.b.as_str()).collect();
    let mut kin: HashSet<String> = parents.iter().map(|p| p.to_string()).collect();
    kin.insert(person.into());
    kin.extend(known(FactKind::Child).filter(|n| n.b == person || parents.contains(&n.b.as_str())).map(|n| n.a.clone()));
    let stated = facts.iter().filter(|f| f.kind == FactKind::Kin).filter_map(|f| Some((f.a.as_deref()?, f.b.as_deref()?)));
    let married = known(FactKind::Spouse).map(|n| (n.a.as_str(), n.b.as_str()));
    for (a, b) in stated.chain(married) {
        if a == person {
            kin.insert(b.into());
        } else if b == person {
            kin.insert(a.into());
        }
    }
    kin
}

/// Would this person or their close family have more land, or the loan they want be bigger, if their version is true?
fn gains(person: &str, version: bool, claim: usize, nodes: &[Node], worlds: &[World], facts: &[&Fact], file: &LoanFile) -> bool {
    let kin = close_family(person, nodes, facts);
    // Highest and lowest value of something in the worlds where the claim has the given answer.
    let range = |answer: bool, get: &dyn Fn(&World) -> Frac| {
        let values: Vec<Frac> = worlds.iter().filter(|w| w.answers.get(&claim) == Some(&answer)).map(get).collect();
        values.iter().max().copied().zip(values.iter().min().copied())
    };
    let better = |get: &dyn Fn(&World) -> Frac| match (range(version, get), range(!version, get)) {
        (Some((top, bottom)), Some((other_top, other_bottom))) => (top > other_top || bottom > other_bottom, top < other_top || bottom < other_bottom),
        _ => (false, false),
    };
    let land = |p: &str, w: &World| w.owners.get(p).copied().unwrap_or(ZERO);

    let (more, less) = better(&|w| land(person, w));
    if person != file.borrower && less && !more {
        return false;
    }
    if kin.iter().any(|p| better(&|w| land(p, w)).0) {
        return true;
    }
    let owed = facts
        .iter()
        .any(|f| f.kind == FactKind::MoneyInterest && f.a.as_deref() == Some(person) && !f.denies && f.b.as_ref().is_none_or(|b| *b == file.borrower));
    (owed || kin.contains(&file.borrower)) && better(&|w| w.clear).0
}

// ---------------------------------------------------------------- rules 1-7 and 14: possible histories

struct Event<'n> {
    node: &'n Node<'n>,
    span: Span,
}

fn enumerate(file: &LoanFile, nodes: &[Node], start: &Start) -> Result<Vec<World>, String> {
    let orders: Vec<usize> = (0..nodes.len()).filter(|&i| nodes[i].kind == FactKind::DeathOrder).collect();
    let free: Vec<usize> = (0..nodes.len()).filter(|&i| nodes[i].status == Status::Open && !orders.contains(&i)).collect();
    if free.len() > 14 {
        return Err("Too many open claims to work through exactly.".into());
    }
    let mut worlds = vec![];
    for mask in 0..1usize << free.len() {
        let chosen = |i: usize| free.iter().position(|&f| f == i).is_some_and(|bit| mask >> bit & 1 == 1);
        let on: Vec<&Node> = nodes.iter().enumerate().filter(|(i, n)| n.status == Status::True || chosen(*i)).map(|(_, n)| n).collect();
        let events: Vec<Event> = on
            .iter()
            .filter(|n| matches!(n.kind, FactKind::Death | FactKind::Transfer | FactKind::Mortgage | FactKind::CourtOrder))
            .map(|n| {
                // When the order of two deaths is in question, only an office's date fixes them in time.
                let disputed = n.kind == FactKind::Death && orders.iter().any(|&o| nodes[o].a == n.a || nodes[o].b == n.a);
                Event {
                    node: n,
                    span: if disputed { office_span(n).unwrap_or(ANY_TIME) } else { n.span },
                }
            })
            .collect();
        let mut lines = vec![];
        let settled_orders: Vec<(&str, &str)> = orders
            .iter()
            .filter_map(|&o| match nodes[o].status {
                Status::True => Some((nodes[o].a.as_str(), nodes[o].b.as_str())),
                Status::False => Some((nodes[o].b.as_str(), nodes[o].a.as_str())),
                Status::Open => None,
            })
            .collect();
        line_ups(&events, &settled_orders, &mut vec![], &mut lines);
        for line in lines {
            let mut world = walk(file, &events, &line, &on, start);
            world.answers.extend(free.iter().map(|&i| (i, chosen(i))));
            let died_at = |p: &str| line.iter().position(|&e| events[e].node.kind == FactKind::Death && events[e].node.a == p);
            for &o in &orders {
                if let (Some(x), Some(y)) = (died_at(&nodes[o].a), died_at(&nodes[o].b)) {
                    world.answers.insert(o, x < y);
                }
            }
            worlds.push(world);
        }
        if worlds.len() > MAX_WORLDS {
            return Err("Too many possible orders of events to work through exactly.".into());
        }
    }
    if worlds.is_empty() {
        return Err("The settled papers contradict each other about the order of events.".into());
    }
    Ok(worlds)
}

/// Every order of events that the dates and the settled facts allow.
fn line_ups(events: &[Event], settled: &[(&str, &str)], line: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
    if line.len() == events.len() {
        out.push(line.clone());
        return;
    }
    if out.len() > MAX_WORLDS {
        return;
    }
    for i in 0..events.len() {
        let blocked = (0..events.len()).any(|j| j != i && !line.contains(&j) && must_precede(&events[j], &events[i], settled));
        if !line.contains(&i) && !blocked {
            line.push(i);
            line_ups(events, settled, line, out);
            line.pop();
        }
    }
}

fn must_precede(x: &Event, y: &Event, settled: &[(&str, &str)]) -> bool {
    if x.span.to < y.span.from {
        return true;
    }
    if y.span.to < x.span.from {
        return false;
    }
    match (x.node.kind == FactKind::Death, y.node.kind == FactKind::Death) {
        (true, true) => settled.contains(&(x.node.a.as_str(), y.node.a.as_str())),
        // Nobody signs after death.
        (false, true) if x.node.a == y.node.a => true,
        (true, false) if x.node.a == y.node.a => false,
        _ if x.span == y.span && x.span.from == x.span.to => deed_order(x.node) < deed_order(y.node),
        _ => false,
    }
}

/// Deeds signed on one day follow their deed numbers, then deaths.
fn deed_order(n: &Node) -> (bool, u64, String) {
    let number = ref_key(&n.deed_no).split('/').next().and_then(|d| d.parse().ok()).unwrap_or(0);
    (n.kind == FactKind::Death, number, n.a.clone())
}

fn walk(file: &LoanFile, events: &[Event], line: &[usize], on: &[&Node], start: &Start) -> World {
    let mut owners = start.owners.clone();
    let mut dead: HashSet<&str> = HashSet::new();
    let mut burdens: Vec<(&Node, Frac)> = vec![];
    let opening = owners.iter().map(|(p, v)| format!("{p} owns {} decimals", v.round2())).collect::<Vec<_>>().join(", ");
    let mut steps = vec![step(format!("Start: {opening}"), start.docs.clone(), &owners)];

    for &e in line {
        let n = events[e].node;
        let held = owners.get(&n.a).copied().unwrap_or(ZERO);
        match n.kind {
            FactKind::Death => {
                dead.insert(&n.a);
                let shares = heirs(&n.a, on, &dead);
                if held.is_zero() || shares.is_empty() {
                    continue;
                }
                owners.remove(&n.a);
                let mut parts = vec![];
                for (heir, part) in shares {
                    parts.push(format!("{heir} {part} = {}", (held * part).round2()));
                    let slot = owners.entry(heir).or_insert(ZERO);
                    *slot = *slot + held * part;
                }
                let family = on
                    .iter()
                    .filter(|f| (f.kind == FactKind::Child && f.b == n.a) || (f.kind == FactKind::Spouse && (f.a == n.a || f.b == n.a)));
                let docs = family.flat_map(|f| sources(f)).chain(sources(n)).collect();
                steps.push(step(format!("{} dies owning {}. Heirs: {}", n.a, held.round2(), parts.join("; ")), docs, &owners));
            }
            FactKind::Transfer => {
                let had = if dead.contains(n.a.as_str()) { ZERO } else { held };
                let wanted = match (n.share, n.stated(file)) {
                    (Some(s), _) if s == ONE => had,
                    (_, Some(d)) => d,
                    (Some(s), None) => had * s,
                    (None, None) => had,
                };
                let passed = wanted.min(had);
                let receiver = if n.b.is_empty() { "another buyer" } else { &n.b };
                if passed == held {
                    owners.remove(&n.a);
                } else {
                    owners.insert(n.a.clone(), held - passed);
                }
                if !passed.is_zero() {
                    let slot = owners.entry(receiver.into()).or_insert(ZERO);
                    *slot = *slot + passed;
                }
                let deed = n.deed_no.as_ref().map(|d| format!(" by deed {d}")).unwrap_or_default();
                let short = if wanted > had {
                    format!(" The deed says {}, but {} had only {} that day.", wanted.round2(), n.a, had.round2())
                } else {
                    String::new()
                };
                steps.push(step(format!("{} passes {} to {receiver}{deed}.{short}", n.a, passed.round2()), sources(n), &owners));
            }
            _ => {
                let base = if held.is_zero() { Frac::from_f64(file.area_decimals) } else { held };
                let land = n.stated(file).map(|d| d.min(base)).or(n.share.map(|s| s * base)).unwrap_or(base);
                burdens.push((n, land));
            }
        }
    }

    let held = owners.get(&file.borrower).copied().unwrap_or(ZERO);
    let mut clear = held;
    let endings = |n: &Node| {
        let end = if n.kind == FactKind::Mortgage { FactKind::Release } else { FactKind::CourtOrderLifted };
        let same = |r: &Node| r.kind == end && r.a == n.a && r.b == n.b && ref_key(&r.deed_no) == ref_key(&n.deed_no) && ref_key(&r.loan_no) == ref_key(&n.loan_no);
        on.iter().filter(|r| same(r)).copied().collect::<Vec<&Node>>()
    };
    let freed = |n: &Node, land: Frac| {
        let part = |r: &Node| r.stated(file).or(r.share.map(|s| s * land)).unwrap_or(land);
        endings(n).iter().fold(ZERO, |t, r| t + part(r)).min(land)
    };
    // What each one still holds, where no release of a part of it is in question.
    let holding: Vec<(&Node, Frac)> = burdens
        .iter()
        .filter(|(n, _)| endings(n).iter().all(|r| r.status == Status::True))
        .map(|&(n, land)| (n, land - freed(n, land)))
        .collect();
    for (n, mut land) in burdens {
        let what = if n.kind == FactKind::Mortgage { "mortgage" } else { "court order" };
        let ended = endings(n);
        if !ended.is_empty() {
            let gone = freed(n, land);
            let docs = ended.iter().flat_map(|r| sources(r)).chain(sources(n)).collect();
            let text = if gone == land {
                format!("The {what} over {} decimals has ended.", land.round2())
            } else {
                format!("The {what} over {} decimals has ended for {} of them.", land.round2(), gone.round2())
            };
            steps.push(step(text, docs, &owners));
            land = land - gone;
        } else if let Some((outer, left)) = n
            .inside
            .as_ref()
            .and_then(|i| holding.iter().find(|(o, _)| !std::ptr::eq(*o, n) && o.inside.is_none() && o.is_called(i)))
        {
            let twice = n.inside_decimals.unwrap_or(land).min(land).min(*left);
            if !twice.is_zero() {
                let docs = sources(n).into_iter().chain(sources(outer)).collect();
                let text = format!(
                    "{} of the {} decimals under a {what} lie inside land taken away for another reason.",
                    twice.round2(),
                    land.round2()
                );
                steps.push(step(text, docs, &owners));
                land = land - twice;
            }
        }
        // A burden someone else made counts only against land that person has passed on.
        let kept = if n.a.is_empty() || n.a == file.borrower {
            ZERO
        } else {
            owners.get(&n.a).copied().unwrap_or(ZERO)
        };
        let cut = (land - kept).max(ZERO).min(clear);
        if !cut.is_zero() {
            clear = clear - cut;
            steps.push(step(format!("Take away {} decimals under a {what}.", cut.round2()), sources(n), &owners));
        }
    }
    steps.push(step(
        format!("{} owns {} decimals, {} of them clear.", file.borrower, held.round2(), clear.round2()),
        vec![],
        &owners,
    ));
    World {
        clear,
        held,
        steps,
        owners,
        answers: HashMap::new(),
    }
}

fn step(text: String, docs: Vec<String>, owners: &Owners) -> Step {
    let docs: BTreeSet<String> = docs.into_iter().collect();
    Step {
        text,
        docs: docs.into_iter().collect(),
        owners: owners.iter().map(|(p, v)| (p.clone(), v.to_string())).collect(),
    }
}

fn sources(n: &Node) -> Vec<String> {
    n.facts.iter().filter(|f| !f.denies).map(|f| f.doc_id.clone()).collect()
}

/// Rules 4 to 6: each heir's fraction of the estate.
fn heirs(person: &str, on: &[&Node], dead: &HashSet<&str>) -> Vec<(String, Frac)> {
    let mut out = vec![];
    if !has_living_line(person, on, dead) {
        return out;
    }
    let mut rest = ONE;
    let married = on.iter().filter(|n| n.kind == FactKind::Spouse && (n.a == person || n.b == person));
    let living: Vec<(&str, bool)> = married
        .map(|n| {
            let name = if n.a == person { &n.b } else { &n.a };
            // `sex` describes `a`; the other partner is the opposite.
            let husband = if n.a == person { n.sex.as_deref() == Some("f") } else { n.sex.as_deref() == Some("m") };
            (name.as_str(), husband)
        })
        .filter(|(name, _)| !dead.contains(name))
        .collect();
    if let Some(&(_, husband)) = living.first() {
        let part = if husband { Frac::new(1, 4) } else { Frac::new(1, 8) };
        rest = ONE - part;
        out.extend(living.iter().map(|(name, _)| (name.to_string(), part / Frac::new(living.len() as i128, 1))));
    }
    split_among_children(person, rest, on, dead, &mut out);
    out
}

fn has_living_line(person: &str, on: &[&Node], dead: &HashSet<&str>) -> bool {
    on.iter()
        .any(|n| n.kind == FactKind::Child && n.b == person && (!dead.contains(n.a.as_str()) || has_living_line(&n.a, on, dead)))
}

fn split_among_children(parent: &str, estate: Frac, on: &[&Node], dead: &HashSet<&str>, out: &mut Vec<(String, Frac)>) {
    let children: Vec<&&Node> = on
        .iter()
        .filter(|n| n.kind == FactKind::Child && n.b == parent && (!dead.contains(n.a.as_str()) || has_living_line(&n.a, on, dead)))
        .collect();
    let units = |n: &Node| if n.sex.as_deref() == Some("f") { 1 } else { 2 };
    let total: i128 = children.iter().map(|n| units(n)).sum();
    for c in children {
        let part = estate * Frac::new(units(c), total);
        if dead.contains(c.a.as_str()) {
            split_among_children(&c.a, part, on, dead, out);
        } else {
            out.push((c.a.clone(), part));
        }
    }
}

// ---------------------------------------------------------------- explanation

fn explain(i: usize, nodes: &[Node], worlds: &[World], facts: &[&Fact], file: &LoanFile) -> Claim {
    let n = &nodes[i];
    let range = |answer: bool| {
        let clear: Vec<Frac> = worlds.iter().filter(|w| w.answers.get(&i) == Some(&answer)).map(|w| w.clear).collect();
        clear.iter().min().copied().zip(clear.iter().max().copied())
    };
    let moves = n.status == Status::Open && matches!((range(true), range(false)), (Some(x), Some(y)) if x != y);
    let evidence = evidence_facts(n, facts)
        .into_iter()
        .map(|f| {
            let supports = says_yes(n, f);
            let weight = if f.speaker_is_office {
                Weight::Office
            } else if !f.firsthand {
                Weight::Hearsay
            } else if n.gaining.contains(&f.id.as_str()) || n.status == Status::Open && gains(&f.speaker, supports, i, nodes, worlds, facts, file) {
                Weight::Gains
            } else {
                Weight::Witness
            };
            Evidence {
                doc_id: f.doc_id.clone(),
                fact_id: f.id.clone(),
                quote: f.quote.clone(),
                speaker: f.speaker.clone(),
                supports,
                weight,
            }
        })
        .collect();
    let part = match n.kind {
        FactKind::Release | FactKind::CourtOrderLifted => n.decimals.map(|d| format!("#{}", d.round2())).unwrap_or_default(),
        _ => String::new(),
    };
    let key = format!("{:?}:{}>{}#{}{part}", n.kind, n.a, n.b, ref_key(&n.deed_no));
    Claim {
        key,
        kind: n.kind,
        status: n.status,
        text: describe(n),
        reason: n.reason.clone(),
        evidence,
        moves,
    }
}

fn describe(n: &Node) -> String {
    let land = match (n.share, n.decimals) {
        (Some(s), _) if s == ONE => "their whole share".into(),
        (_, Some(d)) => format!("{} decimals", d.round2()),
        (None, None) if let Some(s) = n.plot_share => format!("{s} of the whole plot"),
        (Some(s), None) => format!("{s} of their share"),
        (None, None) => "land".into(),
    };
    let deed = n.deed_no.as_ref().map(|d| format!(" (deed {d})")).unwrap_or_default();
    let other = if n.b.is_empty() { "someone else" } else { &n.b };
    match n.kind {
        FactKind::Transfer => format!("{} passed {land} to {other}{deed}", n.a),
        FactKind::Child => format!("{} is a child of {}", n.a, n.b),
        FactKind::Spouse => format!("{} and {} were married", n.a, n.b),
        FactKind::Mortgage => format!("{land} mortgaged to {other}{deed}"),
        FactKind::Release if n.has_amount() && n.share != Some(ONE) => format!("{land} of the mortgage{deed} were released"),
        FactKind::Release => format!("The mortgage{deed} was released"),
        FactKind::CourtOrder => format!("A court has frozen {land}"),
        FactKind::CourtOrderLifted => format!("The court order{deed} was lifted"),
        FactKind::DeathOrder => format!("{} died before {}", n.a, n.b),
        _ => format!("{} has died", n.a),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// Clear land of a 100-decimal plot that belongs to the borrower, Rahima, unless `owners` says otherwise.
    fn clear(owners: &[Value], facts: &[Value]) -> (f64, f64) {
        let file: LoanFile = serde_json::from_value(json!({
            "file_id": "F", "borrower": "Rahima", "mouza": "M", "plot": "RS 50", "area_decimals": 100, "price_per_decimal": 10000,
            "requested": 900000, "decide_by_day": 3, "starting_record": "", "checks": []
        }))
        .unwrap();
        let read = |(i, v): (usize, &Value)| {
            let mut f = json!({"id": format!("P{i}.1"), "doc_id": format!("P{i}"), "file_id": "F", "quote": "", "speaker": "Office", "speaker_is_office": true, "firsthand": true});
            f.as_object_mut().unwrap().extend(v.as_object().unwrap().clone());
            serde_json::from_value(f).unwrap()
        };
        let all: Vec<Fact> = owners.iter().chain(facts).enumerate().map(read).collect();
        let r = calculate(&file, &all, &Policy::default()).unwrap();
        (r.low_decimals, r.high_decimals)
    }

    fn whole() -> Vec<Value> {
        vec![json!({"kind": "start_share", "a": "Rahima", "share": "all"})]
    }

    #[test]
    fn a_partial_release_frees_only_that_part() {
        let mortgage = json!({"kind": "mortgage", "a": "Rahima", "b": "Bank", "deed_no": "7/2015", "decimals": 40});
        let part = json!({"kind": "release", "a": "Rahima", "b": "Bank", "deed_no": "7/2015", "decimals": 15});
        assert_eq!(clear(&whole(), &[mortgage.clone(), part.clone()]), (75.0, 75.0));
        let claimed = json!({"kind": "release", "a": "Rahima", "deed_no": "7/2015", "speaker": "Rahima", "speaker_is_office": false});
        assert_eq!(clear(&whole(), &[mortgage.clone(), part.clone(), claimed]), (75.0, 100.0));
        let on_the_day = |mut f: serde_json::Value| {
            f["date"] = json!("2024-06-04");
            f
        };
        let vague = json!({"kind": "release", "a": "Rahima", "deed_no": "7/2015", "speaker": "Rahima", "speaker_is_office": false});
        assert_eq!(clear(&whole(), &[mortgage, on_the_day(part), on_the_day(vague)]), (75.0, 75.0));
    }

    #[test]
    fn a_later_notice_of_the_same_case_is_not_a_second_order() {
        let order = json!({"kind": "court_order", "a": "Rahima", "deed_no": "9/2020", "decimals": 30});
        let notice = json!({"kind": "court_order", "deed_no": "9/2020"});
        assert_eq!(clear(&whole(), &[order.clone(), notice.clone()]), (70.0, 70.0));
        assert_eq!(clear(&whole(), &[notice, order]), (70.0, 70.0));
    }

    #[test]
    fn land_inside_mortgaged_land_is_taken_away_once() {
        let mortgage = json!({"kind": "mortgage", "a": "Rahima", "b": "Bank", "loan_no": "N-15", "decimals": 40});
        let order = json!({"kind": "court_order", "deed_no": "9/2020", "decimals": 10, "inside": "N-15"});
        assert_eq!(clear(&whole(), &[mortgage.clone(), order.clone()]), (60.0, 60.0));
        let short = json!({"kind": "transfer", "a": "Rahima", "b": "Karim", "decimals": 30, "deed_no": "826", "speaker": "Karim", "speaker_is_office": false});
        let full = json!({"kind": "transfer", "a": "Rahima", "b": "Karim", "decimals": 30, "deed_no": "826/2019"});
        assert_eq!(clear(&whole(), &[full, short]), (70.0, 70.0));
        let partly = json!({"kind": "court_order", "deed_no": "9/2020", "decimals": 15, "inside": "N-15", "inside_decimals": 8});
        assert_eq!(clear(&whole(), &[mortgage.clone(), partly]), (53.0, 53.0));
        // Once the mortgage has ended, the order still holds its own land.
        let release = json!({"kind": "release", "a": "Rahima", "b": "Bank", "loan_no": "N-15"});
        assert_eq!(clear(&whole(), &[mortgage, order, release]), (90.0, 90.0));
    }

    #[test]
    fn words_about_one_lender_do_not_touch_another() {
        let first = json!({"kind": "mortgage", "a": "Rahima", "b": "East Bank", "deed_no": "7/2015", "decimals": 40});
        let second = json!({"kind": "mortgage", "a": "Rahima", "b": "West Bank", "deed_no": "8/2018", "decimals": 20});
        let claimed = json!({"kind": "release", "a": "Rahima", "b": "East Bank", "speaker": "Rahima", "speaker_is_office": false});
        assert_eq!(clear(&whole(), &[first, second, claimed]), (40.0, 80.0));
    }

    #[test]
    fn an_older_letter_does_not_rule_out_a_later_release() {
        let mortgage = json!({"kind": "mortgage", "a": "Rahima", "b": "Bank", "deed_no": "7/2015", "decimals": 40});
        let claimed = json!({"kind": "release", "a": "Rahima", "deed_no": "7/2015", "date": "2024-03-08", "speaker": "Rahima", "speaker_is_office": false});
        let letter = |day: &str| json!({"kind": "release", "a": "Rahima", "deed_no": "7/2015", "denies": true, "date": day});
        assert_eq!(clear(&whole(), &[mortgage.clone(), claimed.clone(), letter("2023-09-30")]), (60.0, 100.0));
        assert_eq!(clear(&whole(), &[mortgage.clone(), claimed, letter("2026-09-30")]), (60.0, 60.0));
        let undated = json!({"kind": "release", "a": "Rahima", "deed_no": "7/2015", "speaker": "Rahima", "speaker_is_office": false});
        assert_eq!(clear(&whole(), &[mortgage.clone(), undated.clone(), letter("2023-09-30")]), (60.0, 100.0));
        let current = json!({"kind": "release", "a": "Rahima", "deed_no": "7/2015", "denies": true});
        assert_eq!(clear(&whole(), &[mortgage, undated, current]), (60.0, 60.0));
    }

    #[test]
    fn shares_of_the_plot_and_the_rest_of_it() {
        let owners = [
            json!({"kind": "start_share", "a": "Rahima", "share": "4-0-0-0"}),
            json!({"kind": "start_share", "a": "Karim"}),
        ];
        let gift = json!({"kind": "transfer", "a": "Karim", "b": "Rahima", "deed_no": "1/2021", "plot_share": "4-0-0-0", "date": "2021"});
        assert_eq!(clear(&owners, &[]), (25.0, 25.0));
        assert_eq!(clear(&owners, &[gift]), (50.0, 50.0));
    }

    #[test]
    fn a_search_of_the_same_number_in_the_other_survey_settles_nothing() {
        let sale = json!({"kind": "transfer", "a": "Rahima", "b": "Karim", "decimals": 30, "date": "2010-05-01", "speaker": "Karim", "speaker_is_office": false});
        let search = |plot: &str| json!({"kind": "search", "plot": plot, "from_year": 2005, "to_year": 2015});
        assert_eq!(clear(&whole(), &[sale.clone(), search("SA 50")]), (70.0, 100.0));
        assert_eq!(clear(&whole(), &[sale, search("আরএস ৫০")]), (100.0, 100.0));
        // What became of SA 50 says nothing about RS 50.
        let sale = json!({"kind": "transfer", "a": "Rahima", "b": "Karim", "decimals": 30, "date": "2010-05-01", "speaker": "Karim", "speaker_is_office": false});
        let other = json!({"kind": "plot_alias", "plot": "SA 50 / RS 77"});
        assert_eq!(clear(&whole(), &[sale, search("SA 50"), other]), (70.0, 100.0));
    }
}
