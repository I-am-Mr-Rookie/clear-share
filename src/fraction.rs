//! Exact fractions. Land shares stay exact until the last rounding step (rule 7).

use std::cmp::Ordering;
use std::fmt;
use std::ops::{Add, Div, Mul, Sub};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frac {
    n: i128,
    d: i128,
}

pub const ZERO: Frac = Frac { n: 0, d: 1 };
pub const ONE: Frac = Frac { n: 1, d: 1 };

fn gcd(a: i128, b: i128) -> i128 {
    if b == 0 { a.abs() } else { gcd(b, a % b) }
}

impl Frac {
    pub fn new(n: i128, d: i128) -> Self {
        assert!(d != 0, "fraction with zero denominator");
        let g = gcd(n, d).max(1) * d.signum();
        Frac { n: n / g, d: d / g }
    }

    /// From a decimal number in a paper. Six places is finer than any land record.
    pub fn from_f64(v: f64) -> Self {
        Frac::new((v * 1_000_000.0).round() as i128, 1_000_000)
    }

    pub fn is_zero(self) -> bool {
        self.n == 0
    }

    /// Largest whole multiple of `unit` that is not above this value.
    pub fn floor_to(self, unit: i64) -> i64 {
        let unit = i128::from(unit);
        (self.n.div_euclid(self.d * unit) * unit) as i64
    }

    /// Two decimal places, half up.
    pub fn round2(self) -> f64 {
        (self.n * 200 + self.d).div_euclid(self.d * 2) as f64 / 100.0
    }
}

impl Add for Frac {
    type Output = Frac;
    fn add(self, o: Frac) -> Frac {
        Frac::new(self.n * o.d + o.n * self.d, self.d * o.d)
    }
}
impl Sub for Frac {
    type Output = Frac;
    fn sub(self, o: Frac) -> Frac {
        Frac::new(self.n * o.d - o.n * self.d, self.d * o.d)
    }
}
impl Mul for Frac {
    type Output = Frac;
    fn mul(self, o: Frac) -> Frac {
        Frac::new(self.n * o.n, self.d * o.d)
    }
}
impl Div for Frac {
    type Output = Frac;
    fn div(self, o: Frac) -> Frac {
        Frac::new(self.n * o.d, self.d * o.n)
    }
}
impl Ord for Frac {
    fn cmp(&self, o: &Self) -> Ordering {
        (self.n * o.d).cmp(&(o.n * self.d))
    }
}
impl PartialOrd for Frac {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl fmt::Display for Frac {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.d == 1 { write!(f, "{}", self.n) } else { write!(f, "{}/{}", self.n, self.d) }
    }
}
