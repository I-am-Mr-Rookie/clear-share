//! Dates as day numbers. A vague date ("1979") is a span from its first to its last possible day.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub from: i64,
    pub to: i64,
}

pub const ANY_TIME: Span = Span { from: i64::MIN, to: i64::MAX };

fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

/// Days since 1970-01-01 in the Gregorian calendar.
pub fn day(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let year_of_era = y - era * 400;
    let day_of_year = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year - 719_468
}

/// Bangla calendar to Gregorian. A missing day or month widens the span.
/// Month lengths follow the Bangladesh calendar, which changed in 1426 (2019).
pub fn bangla_span(year: i64, month: Option<i64>, d: Option<i64>) -> Span {
    let leap = is_leap(year + 594);
    let lengths: [i64; 12] = if year >= 1426 {
        [31, 31, 31, 31, 31, 31, 30, 30, 30, 30, if leap { 30 } else { 29 }, 30]
    } else {
        [31, 31, 31, 31, 31, 30, 30, 30, 30, 30, if leap { 31 } else { 30 }, 30]
    };
    let new_year = day(year + 593, 4, 14);
    let Some(m) = month.filter(|m| (1..=12).contains(m)) else {
        return Span {
            from: new_year,
            to: day(year + 594, 4, 13),
        };
    };
    let start = new_year + lengths[..m as usize - 1].iter().sum::<i64>();
    match d {
        Some(d) => Span {
            from: start + d - 1,
            to: start + d - 1,
        },
        None => Span {
            from: start,
            to: start + lengths[m as usize - 1] - 1,
        },
    }
}

/// Accepts 1979, 1979-03 or 1979-03-14.
pub fn gregorian_span(text: &str) -> Option<Span> {
    let parts: Vec<i64> = text.trim().split('-').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    match parts[..] {
        [y] => Some(Span {
            from: day(y, 1, 1),
            to: day(y, 12, 31),
        }),
        [y, m] if (1..=12).contains(&m) => {
            let next = if m == 12 { day(y + 1, 1, 1) } else { day(y, m + 1, 1) };
            Some(Span { from: day(y, m, 1), to: next - 1 })
        }
        [y, m, d] if (1..=12).contains(&m) && (1..=31).contains(&d) => {
            let t = day(y, m, d);
            Some(Span { from: t, to: t })
        }
        _ => None,
    }
}
