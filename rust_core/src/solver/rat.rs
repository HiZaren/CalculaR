//! Exact `i128` rational arithmetic (`Rat`), rational univariate polynomials
//! (`PolyRat`), integer square-factor extraction, and exact `SymbolicRoot`
//! formatting & compact JSON serialization.

use crate::format::{FormattedOutput, OutputNode};
use crate::json::{JsonValue, JsonWriter};

use super::SymbolicRoot;

// ---------------------------------------------------------------------------
// Exact i128 Rational Arithmetic (`Rat`)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rat {
    pub num: i128,
    pub den: i128, // invariant: den > 0, gcd(|num|, den) == 1
}

impl Rat {
    pub const ZERO: Rat = Rat { num: 0, den: 1 };
    pub const ONE: Rat = Rat { num: 1, den: 1 };

    pub fn from_i128(n: i128) -> Self {
        Self { num: n, den: 1 }
    }

    pub fn new(num: i128, den: i128) -> Option<Self> {
        if den == 0 {
            return None;
        }
        if num == 0 {
            return Some(Self::ZERO);
        }
        let (n, d) = if den < 0 {
            (num.checked_neg()?, den.checked_neg()?)
        } else {
            (num, den)
        };
        let g = gcd_u128(n.unsigned_abs(), d.unsigned_abs()) as i128;
        Some(Self {
            num: n / g,
            den: d / g,
        })
    }

    pub fn is_zero(self) -> bool {
        self.num == 0
    }

    pub fn to_f64(self) -> f64 {
        (self.num as f64) / (self.den as f64)
    }

    pub fn checked_neg(self) -> Option<Self> {
        Some(Self {
            num: self.num.checked_neg()?,
            den: self.den,
        })
    }

    pub fn checked_add(self, rhs: Self) -> Option<Self> {
        if self.num == 0 {
            return Some(rhs);
        }
        if rhs.num == 0 {
            return Some(self);
        }
        let g = gcd_u128(self.den as u128, rhs.den as u128) as i128;
        let a_den = self.den / g;
        let b_den = rhs.den / g;
        let num = self
            .num
            .checked_mul(b_den)?
            .checked_add(rhs.num.checked_mul(a_den)?)?;
        let den = a_den.checked_mul(rhs.den)?;
        Self::new(num, den)
    }

    pub fn checked_sub(self, rhs: Self) -> Option<Self> {
        self.checked_add(rhs.checked_neg()?)
    }

    pub fn checked_mul(self, rhs: Self) -> Option<Self> {
        if self.num == 0 || rhs.num == 0 {
            return Some(Self::ZERO);
        }
        let g1 = gcd_u128(self.num.unsigned_abs(), rhs.den as u128) as i128;
        let g2 = gcd_u128(rhs.num.unsigned_abs(), self.den as u128) as i128;
        let num = (self.num / g1).checked_mul(rhs.num / g2)?;
        let den = (self.den / g2).checked_mul(rhs.den / g1)?;
        Self::new(num, den)
    }

    pub fn checked_div(self, rhs: Self) -> Option<Self> {
        if rhs.num == 0 {
            return None;
        }
        let inv = Self::new(rhs.den, rhs.num)?;
        self.checked_mul(inv)
    }

    pub fn checked_pow(self, exp: i32) -> Option<Self> {
        if exp == 0 {
            return Some(Self::ONE);
        }
        let (mut base, mut e) = if exp < 0 {
            if self.num == 0 {
                return None;
            }
            (Self::new(self.den, self.num)?, exp.unsigned_abs())
        } else {
            (self, exp as u32)
        };
        let mut acc = Self::ONE;
        while e > 0 {
            if e & 1 == 1 {
                acc = acc.checked_mul(base)?;
            }
            e >>= 1;
            if e > 0 {
                base = base.checked_mul(base)?;
            }
        }
        Some(acc)
    }

    /// Converts a finite `f64` to an exact `Rat` when it is an exact integer or
    /// simple rational (denominator <= 10_000 within relative tolerance 1e-12).
    /// Irrationals like `π`, `e`, `√2` return `None`.
    pub fn from_f64_exact(x: f64) -> Option<Self> {
        if !x.is_finite() {
            return None;
        }
        if x == 0.0 {
            return Some(Self::ZERO);
        }
        let abs = x.abs();
        let rounded = x.round();
        if rounded != 0.0 && abs <= 1e12 && (x - rounded).abs() <= 1e-12 * abs {
            return Some(Self::from_i128(rounded as i128));
        }
        if !(1e-9..=1e9).contains(&abs) {
            return None;
        }

        let neg = x < 0.0;
        let tol = 1e-12 * abs;
        let mut rem_x = abs;
        let mut p_prev2: i128 = 0;
        let mut p_prev1: i128 = 1;
        let mut q_prev2: i128 = 1;
        let mut q_prev1: i128 = 0;

        for _ in 0..32 {
            let a = rem_x.floor();
            if a > 1e12 {
                break;
            }
            let ai = a as i128;
            let p = ai.checked_mul(p_prev1)?.checked_add(p_prev2)?;
            let q = ai.checked_mul(q_prev1)?.checked_add(q_prev2)?;
            if q > 10_000 {
                return None;
            }
            let approx = (p as f64) / (q as f64);
            if (approx - abs).abs() <= tol {
                let signed_p = if neg { -p } else { p };
                return Self::new(signed_p, q);
            }
            let frac = rem_x - a;
            if frac <= 1e-15 {
                break;
            }
            rem_x = 1.0 / frac;
            p_prev2 = p_prev1;
            p_prev1 = p;
            q_prev2 = q_prev1;
            q_prev1 = q;
        }
        None
    }
}

pub fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

pub(crate) fn lcm_i128(a: i128, b: i128) -> Option<i128> {
    if a == 0 || b == 0 {
        return Some(0);
    }
    let aa = a.checked_abs()?;
    let bb = b.checked_abs()?;
    let g = gcd_u128(aa as u128, bb as u128) as i128;
    (aa / g).checked_mul(bb)
}

pub(crate) fn isqrt_u128(n: u128) -> u128 {
    if n < 2 {
        return n;
    }
    let mut x = (n as f64).sqrt() as u128;
    if x == 0 {
        x = 1;
    }
    loop {
        let next = (x + n / x) / 2;
        if next >= x {
            break;
        }
        x = next;
    }
    while (x + 1).checked_mul(x + 1).is_some_and(|sq| sq <= n) {
        x += 1;
    }
    while x.checked_mul(x).is_none_or(|sq| sq > n) {
        x -= 1;
    }
    x
}

/// Factors positive `n = k^2 * r` with largest integer square factor `k` and square-free `r`.
pub(crate) fn extract_square_factor(n: i128) -> (i128, i128) {
    if n <= 0 {
        return (1, n);
    }
    let nu = n as u128;
    let s = isqrt_u128(nu);
    if s * s == nu {
        return (s as i128, 1);
    }

    let mut k: u128 = 1;
    let mut rem: u128 = nu;

    while rem.is_multiple_of(4) {
        rem /= 4;
        k *= 2;
    }
    while rem.is_multiple_of(9) {
        rem /= 9;
        k *= 3;
    }

    // 6k ± 1 wheel trial division up to p <= 100_000 (exact for all n <= 10^10)
    let mut p: u128 = 5;
    while p <= 100_000 {
        let sq = p * p;
        if sq > rem {
            break;
        }
        while rem.is_multiple_of(sq) {
            rem /= sq;
            k *= p;
        }
        let p2 = p + 2;
        let sq2 = p2 * p2;
        if sq2 > rem {
            break;
        }
        while rem.is_multiple_of(sq2) {
            rem /= sq2;
            k *= p2;
        }
        p += 6;
    }

    // Check if remaining factor itself is a large perfect square
    if rem > 1 {
        let sr = isqrt_u128(rem);
        if sr * sr == rem {
            k *= sr;
            rem = 1;
        }
    }

    (k as i128, rem as i128)
}

// ---------------------------------------------------------------------------
// Univariate Polynomial over Exact `Rat` (`PolyRat`)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub(super) struct PolyRat {
    pub(super) coeffs: Vec<Rat>, // coeffs[i] * x^i, trimmed so last != 0 (empty = zero poly)
}

impl PolyRat {
    pub(super) fn zero() -> Self {
        Self { coeffs: Vec::new() }
    }

    pub(super) fn constant(c: Rat) -> Self {
        if c.is_zero() {
            Self::zero()
        } else {
            Self { coeffs: vec![c] }
        }
    }

    pub(super) fn var_x() -> Self {
        Self {
            coeffs: vec![Rat::ZERO, Rat::ONE],
        }
    }

    pub(super) fn trim(&mut self) {
        while self.coeffs.last().is_some_and(|c| c.is_zero()) {
            self.coeffs.pop();
        }
    }

    pub(super) fn is_zero(&self) -> bool {
        self.coeffs.is_empty()
    }

    pub(super) fn degree(&self) -> usize {
        self.coeffs.len().saturating_sub(1)
    }

    pub(super) fn neg(&self) -> Option<Self> {
        let mut coeffs = Vec::with_capacity(self.coeffs.len());
        for &c in &self.coeffs {
            coeffs.push(c.checked_neg()?);
        }
        Some(Self { coeffs })
    }

    pub(super) fn add(&self, rhs: &Self) -> Option<Self> {
        let len = self.coeffs.len().max(rhs.coeffs.len());
        let mut coeffs = Vec::with_capacity(len);
        for i in 0..len {
            let a = self.coeffs.get(i).copied().unwrap_or(Rat::ZERO);
            let b = rhs.coeffs.get(i).copied().unwrap_or(Rat::ZERO);
            coeffs.push(a.checked_add(b)?);
        }
        let mut p = Self { coeffs };
        p.trim();
        Some(p)
    }

    pub(super) fn sub(&self, rhs: &Self) -> Option<Self> {
        let neg_rhs = rhs.neg()?;
        self.add(&neg_rhs)
    }

    pub(super) fn mul(&self, rhs: &Self) -> Option<Self> {
        if self.is_zero() || rhs.is_zero() {
            return Some(Self::zero());
        }
        let deg = self.degree() + rhs.degree();
        if deg > 12 {
            return None;
        }
        let mut coeffs = vec![Rat::ZERO; deg + 1];
        for (i, &a) in self.coeffs.iter().enumerate() {
            if a.is_zero() {
                continue;
            }
            for (j, &b) in rhs.coeffs.iter().enumerate() {
                if b.is_zero() {
                    continue;
                }
                let prod = a.checked_mul(b)?;
                coeffs[i + j] = coeffs[i + j].checked_add(prod)?;
            }
        }
        let mut p = Self { coeffs };
        p.trim();
        Some(p)
    }

    pub(super) fn pow(&self, exp: u32) -> Option<Self> {
        if exp == 0 {
            return Some(Self::constant(Rat::ONE));
        }
        if self.is_zero() {
            return Some(Self::zero());
        }
        if self.degree() * (exp as usize) > 12 {
            return None;
        }
        let mut acc = Self::constant(Rat::ONE);
        let mut base = self.clone();
        let mut e = exp;
        while e > 0 {
            if e & 1 == 1 {
                acc = acc.mul(&base)?;
            }
            e >>= 1;
            if e > 0 {
                base = base.mul(&base)?;
            }
        }
        Some(acc)
    }

    pub(super) fn make_monic(&self) -> Option<Self> {
        if self.is_zero() {
            return Some(Self::zero());
        }
        let lead = *self.coeffs.last()?;
        let mut coeffs = Vec::with_capacity(self.coeffs.len());
        for &c in &self.coeffs {
            coeffs.push(c.checked_div(lead)?);
        }
        Some(Self { coeffs })
    }

    pub(super) fn div_rem(&self, divisor: &Self) -> Option<(Self, Self)> {
        if divisor.is_zero() {
            return None;
        }
        let mut rem = self.clone();
        if rem.is_zero() || rem.degree() < divisor.degree() {
            return Some((Self::zero(), rem));
        }
        let d_deg = divisor.degree();
        let d_lead = *divisor.coeffs.last()?;
        let q_len = rem.degree() - d_deg + 1;
        let mut q = vec![Rat::ZERO; q_len];

        while !rem.is_zero() && rem.degree() >= d_deg {
            let shift = rem.degree() - d_deg;
            let factor = (*rem.coeffs.last()?).checked_div(d_lead)?;
            q[shift] = factor;
            for (i, &dc) in divisor.coeffs.iter().enumerate() {
                let sub = factor.checked_mul(dc)?;
                rem.coeffs[i + shift] = rem.coeffs[i + shift].checked_sub(sub)?;
            }
            rem.trim();
        }
        let mut quot = Self { coeffs: q };
        quot.trim();
        Some((quot, rem))
    }

    pub(super) fn gcd(&self, other: &Self) -> Option<Self> {
        let mut a = self.clone();
        let mut b = other.clone();
        let mut guard = 0;
        while !b.is_zero() {
            guard += 1;
            if guard > 20 {
                return None;
            }
            let (_, r) = a.div_rem(&b)?;
            a = b;
            b = if r.is_zero() { r } else { r.make_monic()? };
        }
        a.make_monic()
    }

    pub(super) fn to_f64_poly(&self) -> Vec<f64> {
        self.coeffs.iter().map(|c| c.to_f64()).collect()
    }

    /// Scales rational polynomial to primitive integer coefficients with positive leading coefficient.
    pub(super) fn to_primitive_ints(&self) -> Option<Vec<i128>> {
        if self.is_zero() {
            return Some(Vec::new());
        }
        let mut lcm_den: i128 = 1;
        for c in &self.coeffs {
            lcm_den = lcm_i128(lcm_den, c.den)?;
        }
        let mut ints = Vec::with_capacity(self.coeffs.len());
        for c in &self.coeffs {
            let mult = lcm_den / c.den;
            ints.push(c.num.checked_mul(mult)?);
        }
        if *ints.last()? < 0 {
            for v in &mut ints {
                *v = v.checked_neg()?;
            }
        }
        let mut g: u128 = 0;
        for &v in &ints {
            g = gcd_u128(g, v.unsigned_abs());
        }
        if g > 1 {
            let gi = g as i128;
            for v in &mut ints {
                *v /= gi;
            }
        }
        Some(ints)
    }
}

// ---------------------------------------------------------------------------
// Symbolic Root Formatting, Compact JSON & Exact Transformations
// ---------------------------------------------------------------------------

impl SymbolicRoot {
    pub fn from_rat(r: Rat) -> Self {
        SymbolicRoot::Rational { p: r.num, q: r.den }
    }

    pub fn format_exact(&self, allow_denom_radicals: bool) -> Option<FormattedOutput> {
        const MAX_DISPLAY_INT: i128 = 999_999_999_999; // 12 digits cap for clean UI display

        match *self {
            SymbolicRoot::Rational { p, q } => {
                if p.unsigned_abs() > (MAX_DISPLAY_INT as u128) || q > MAX_DISPLAY_INT || q <= 0 {
                    return None;
                }
                if q == 1 {
                    let mut nodes = Vec::new();
                    let copy = p.to_string();
                    if p < 0 {
                        nodes.push(OutputNode::Op("−".to_string()));
                        nodes.push(OutputNode::Text(p.unsigned_abs().to_string()));
                    } else {
                        nodes.push(OutputNode::Text(p.to_string()));
                    }
                    Some(FormattedOutput::from_nodes(nodes, copy, false))
                } else {
                    let mut nodes = Vec::new();
                    let abs_p = p.unsigned_abs().to_string();
                    let qs = q.to_string();
                    let copy = if p < 0 {
                        nodes.push(OutputNode::Op("−".to_string()));
                        format!("-{}/{}", abs_p, qs)
                    } else {
                        format!("{}/{}", abs_p, qs)
                    };
                    nodes.push(OutputNode::Frac {
                        num: vec![OutputNode::Text(abs_p)],
                        den: vec![OutputNode::Text(qs)],
                    });
                    Some(FormattedOutput::from_nodes(nodes, copy, true))
                }
            }
            SymbolicRoot::QuadReal { p, k, r, q } => {
                if p.unsigned_abs() > (MAX_DISPLAY_INT as u128)
                    || k.unsigned_abs() > (MAX_DISPLAY_INT as u128)
                    || r > MAX_DISPLAY_INT
                    || q > MAX_DISPLAY_INT
                    || q <= 0
                    || r <= 1
                    || k == 0
                {
                    return None;
                }

                let abs_k = k.unsigned_abs();
                if p == 0 && q > 1 && allow_denom_radicals && q.unsigned_abs().is_multiple_of(r.unsigned_abs()) {
                    let d_prime = q / r;
                    let (den_nodes, den_copy) = build_sqrt_term(d_prime as u128, r);
                    let mut nodes = Vec::new();
                    let sign = if k < 0 {
                        nodes.push(OutputNode::Op("−".to_string()));
                        "-"
                    } else {
                        ""
                    };
                    let ks = abs_k.to_string();
                    let copy = if d_prime == 1 {
                        format!("{}{}/{}", sign, ks, den_copy)
                    } else {
                        format!("{}{}/({})", sign, ks, den_copy)
                    };
                    nodes.push(OutputNode::Frac {
                        num: vec![OutputNode::Text(ks)],
                        den: den_nodes,
                    });
                    return Some(FormattedOutput::from_nodes(nodes, copy, true));
                }

                let (rad_nodes, rad_copy) = build_sqrt_term(abs_k, r);

                if p == 0 {
                    if q == 1 {
                        let mut nodes = Vec::new();
                        let copy = if k < 0 {
                            nodes.push(OutputNode::Op("−".to_string()));
                            format!("-{}", rad_copy)
                        } else {
                            rad_copy
                        };
                        nodes.extend(rad_nodes);
                        Some(FormattedOutput::from_nodes(nodes, copy, true))
                    } else {
                        let mut nodes = Vec::new();
                        let qs = q.to_string();
                        let copy = if k < 0 {
                            nodes.push(OutputNode::Op("−".to_string()));
                            format!("-{}/{}", rad_copy, qs)
                        } else {
                            format!("{}/{}", rad_copy, qs)
                        };
                        nodes.push(OutputNode::Frac {
                            num: rad_nodes,
                            den: vec![OutputNode::Text(qs)],
                        });
                        Some(FormattedOutput::from_nodes(nodes, copy, true))
                    }
                } else {
                    let mut num_nodes = Vec::new();
                    let mut num_copy = String::new();
                    if p < 0 {
                        num_nodes.push(OutputNode::Op("−".to_string()));
                        let ps = p.unsigned_abs().to_string();
                        num_nodes.push(OutputNode::Text(ps.clone()));
                        num_copy.push('-');
                        num_copy.push_str(&ps);
                    } else {
                        let ps = p.to_string();
                        num_nodes.push(OutputNode::Text(ps.clone()));
                        num_copy.push_str(&ps);
                    }
                    if k > 0 {
                        num_nodes.push(OutputNode::Op("+".to_string()));
                        num_copy.push('+');
                    } else {
                        num_nodes.push(OutputNode::Op("−".to_string()));
                        num_copy.push('-');
                    }
                    num_nodes.extend(rad_nodes);
                    num_copy.push_str(&rad_copy);

                    if q == 1 {
                        Some(FormattedOutput::from_nodes(num_nodes, num_copy, true))
                    } else {
                        let qs = q.to_string();
                        let copy = format!("({})/{}", num_copy, qs);
                        let nodes = vec![OutputNode::Frac {
                            num: num_nodes,
                            den: vec![OutputNode::Text(qs)],
                        }];
                        Some(FormattedOutput::from_nodes(nodes, copy, true))
                    }
                }
            }
            SymbolicRoot::QuadComplex { p, k, r, q } => {
                if p.unsigned_abs() > (MAX_DISPLAY_INT as u128)
                    || k.unsigned_abs() > (MAX_DISPLAY_INT as u128)
                    || r > MAX_DISPLAY_INT
                    || q > MAX_DISPLAY_INT
                    || q <= 0
                    || r < 1
                    || k == 0
                {
                    return None;
                }

                let abs_k = k.unsigned_abs();
                if p == 0 && q > 1 && r > 1 && allow_denom_radicals && q.unsigned_abs().is_multiple_of(r.unsigned_abs()) {
                    let d_prime = q / r;
                    let (den_nodes, den_copy) = build_sqrt_term(d_prime as u128, r);
                    let mut nodes = Vec::new();
                    let sign = if k < 0 {
                        nodes.push(OutputNode::Op("−".to_string()));
                        "-"
                    } else {
                        ""
                    };
                    let ks = abs_k.to_string();
                    let copy = if d_prime == 1 {
                        format!("{}{}/{}i", sign, ks, den_copy)
                    } else {
                        format!("{}{}/({})i", sign, ks, den_copy)
                    };
                    nodes.push(OutputNode::Frac {
                        num: vec![OutputNode::Text(ks)],
                        den: den_nodes,
                    });
                    nodes.push(OutputNode::Var("i".to_string()));
                    return Some(FormattedOutput::from_nodes(nodes, copy, true));
                }

                let (imag_nodes, imag_copy) = build_imag_term(abs_k, r);

                if p == 0 {
                    if q == 1 {
                        let mut nodes = Vec::new();
                        let copy = if k < 0 {
                            nodes.push(OutputNode::Op("−".to_string()));
                            format!("-{}", imag_copy)
                        } else {
                            imag_copy
                        };
                        nodes.extend(imag_nodes);
                        Some(FormattedOutput::from_nodes(nodes, copy, r > 1))
                    } else {
                        let mut nodes = Vec::new();
                        let qs = q.to_string();
                        let copy = if k < 0 {
                            nodes.push(OutputNode::Op("−".to_string()));
                            format!("-{}/{}", imag_copy, qs)
                        } else {
                            format!("{}/{}", imag_copy, qs)
                        };
                        nodes.push(OutputNode::Frac {
                            num: imag_nodes,
                            den: vec![OutputNode::Text(qs)],
                        });
                        Some(FormattedOutput::from_nodes(nodes, copy, true))
                    }
                } else {
                    let mut num_nodes = Vec::new();
                    let mut num_copy = String::new();
                    if p < 0 {
                        num_nodes.push(OutputNode::Op("−".to_string()));
                        let ps = p.unsigned_abs().to_string();
                        num_nodes.push(OutputNode::Text(ps.clone()));
                        num_copy.push('-');
                        num_copy.push_str(&ps);
                    } else {
                        let ps = p.to_string();
                        num_nodes.push(OutputNode::Text(ps.clone()));
                        num_copy.push_str(&ps);
                    }
                    if k > 0 {
                        num_nodes.push(OutputNode::Op("+".to_string()));
                        num_copy.push('+');
                    } else {
                        num_nodes.push(OutputNode::Op("−".to_string()));
                        num_copy.push('-');
                    }
                    num_nodes.extend(imag_nodes);
                    num_copy.push_str(&imag_copy);

                    if q == 1 {
                        Some(FormattedOutput::from_nodes(num_nodes, num_copy, r > 1))
                    } else {
                        let qs = q.to_string();
                        let copy = format!("({})/{}", num_copy, qs);
                        let nodes = vec![OutputNode::Frac {
                            num: num_nodes,
                            den: vec![OutputNode::Text(qs)],
                        }];
                        Some(FormattedOutput::from_nodes(nodes, copy, true))
                    }
                }
            }
        }
    }

    pub fn write_compact_json(&self, w: &mut JsonWriter) {
        w.obj(|w, first| match *self {
            SymbolicRoot::Rational { p, q } => {
                w.field_str("k", "q", first);
                w.field_str("p", &p.to_string(), first);
                w.field_str("q", &q.to_string(), first);
            }
            SymbolicRoot::QuadReal { p, k, r, q } => {
                w.field_str("k", "qr", first);
                w.field_str("p", &p.to_string(), first);
                w.field_str("m", &k.to_string(), first);
                w.field_str("r", &r.to_string(), first);
                w.field_str("q", &q.to_string(), first);
            }
            SymbolicRoot::QuadComplex { p, k, r, q } => {
                w.field_str("k", "qc", first);
                w.field_str("p", &p.to_string(), first);
                w.field_str("m", &k.to_string(), first);
                w.field_str("r", &r.to_string(), first);
                w.field_str("q", &q.to_string(), first);
            }
        });
    }

    pub fn from_compact_json(val: &JsonValue) -> Option<Self> {
        let k = val.get("k")?.as_str()?;
        let parse_i128 = |key: &str| -> Option<i128> {
            val.get(key)?.as_str()?.parse::<i128>().ok()
        };
        match k {
            "q" => {
                let p = parse_i128("p")?;
                let q = parse_i128("q")?;
                if q <= 0 {
                    return None;
                }
                Some(SymbolicRoot::Rational { p, q })
            }
            "qr" => {
                let p = parse_i128("p")?;
                let k = parse_i128("m")?;
                let r = parse_i128("r")?;
                let q = parse_i128("q")?;
                if q <= 0 || k == 0 || r <= 1 {
                    return None;
                }
                Some(SymbolicRoot::QuadReal { p, k, r, q })
            }
            "qc" => {
                let p = parse_i128("p")?;
                let k = parse_i128("m")?;
                let r = parse_i128("r")?;
                let q = parse_i128("q")?;
                if q <= 0 || k == 0 || r < 1 {
                    return None;
                }
                Some(SymbolicRoot::QuadComplex { p, k, r, q })
            }
            _ => None,
        }
    }
}

fn build_sqrt_term(abs_k: u128, r: i128) -> (Vec<OutputNode>, String) {
    let rs = r.to_string();
    let sqrt_node = OutputNode::Sqrt {
        body: vec![OutputNode::Text(rs.clone())],
    };
    if abs_k == 1 {
        (vec![sqrt_node], format!("√{}", rs))
    } else {
        let ks = abs_k.to_string();
        (
            vec![OutputNode::Text(ks.clone()), sqrt_node],
            format!("{}√{}", ks, rs),
        )
    }
}

fn build_imag_term(abs_k: u128, r: i128) -> (Vec<OutputNode>, String) {
    if r == 1 {
        if abs_k == 1 {
            (vec![OutputNode::Var("i".to_string())], "i".to_string())
        } else {
            let ks = abs_k.to_string();
            (
                vec![OutputNode::Text(ks.clone()), OutputNode::Var("i".to_string())],
                format!("{}i", ks),
            )
        }
    } else {
        let (mut nodes, copy) = build_sqrt_term(abs_k, r);
        nodes.push(OutputNode::Var("i".to_string()));
        (nodes, format!("{}i", copy))
    }
}

/// Applies exact affine transformation `a * root + b` to a `SymbolicRoot`.
pub(super) fn affine_symbolic_root(sym: &SymbolicRoot, a: Rat, b: Rat) -> Option<SymbolicRoot> {
    match *sym {
        SymbolicRoot::Rational { p, q } => {
            let r = Rat::new(p, q)?;
            let out = r.checked_mul(a)?.checked_add(b)?;
            Some(SymbolicRoot::from_rat(out))
        }
        SymbolicRoot::QuadReal { p, k, r, q } => {
            // a * (p + k√r)/q + b = ((a.num*p*b.den + b.num*q*a.den) + (a.num*k*b.den)√r) / (q*a.den*b.den)
            let p_rat = Rat::new(p, q)?.checked_mul(a)?.checked_add(b)?;
            let k_rat = Rat::new(k, q)?.checked_mul(a)?;
            if k_rat.is_zero() {
                return Some(SymbolicRoot::from_rat(p_rat));
            }
            let com_den = lcm_i128(p_rat.den, k_rat.den)?;
            let np = p_rat.num.checked_mul(com_den / p_rat.den)?;
            let nk = k_rat.num.checked_mul(com_den / k_rat.den)?;
            let g = gcd_u128(
                gcd_u128(np.unsigned_abs(), nk.unsigned_abs()),
                com_den.unsigned_abs(),
            ) as i128;
            Some(SymbolicRoot::QuadReal {
                p: np / g,
                k: nk / g,
                r,
                q: com_den / g,
            })
        }
        SymbolicRoot::QuadComplex { p, k, r, q } => {
            let p_rat = Rat::new(p, q)?.checked_mul(a)?.checked_add(b)?;
            let k_rat = Rat::new(k, q)?.checked_mul(a)?;
            if k_rat.is_zero() {
                return Some(SymbolicRoot::from_rat(p_rat));
            }
            let com_den = lcm_i128(p_rat.den, k_rat.den)?;
            let np = p_rat.num.checked_mul(com_den / p_rat.den)?;
            let nk = k_rat.num.checked_mul(com_den / k_rat.den)?;
            let g = gcd_u128(
                gcd_u128(np.unsigned_abs(), nk.unsigned_abs()),
                com_den.unsigned_abs(),
            ) as i128;
            Some(SymbolicRoot::QuadComplex {
                p: np / g,
                k: nk / g,
                r,
                q: com_den / g,
            })
        }
    }
}

/// Evaluates an exact `SymbolicRoot` for a `Rational` root only.
pub(super) fn sym_as_rat(sym: &Option<SymbolicRoot>) -> Option<Rat> {
    match sym {
        Some(SymbolicRoot::Rational { p, q }) => Rat::new(*p, *q),
        _ => None,
    }
}

/// Computes exact `SymbolicRoot` for `sqrt(val)` when `val >= 0` is rational.
pub(super) fn sqrt_rat_symbolic(val: Rat, neg: bool) -> Option<SymbolicRoot> {
    if val.num < 0 || val.den <= 0 {
        return None;
    }
    if val.is_zero() {
        return Some(SymbolicRoot::from_rat(Rat::ZERO));
    }
    // sqrt(num / den) = sqrt(num * den) / den
    let prod = val.num.checked_mul(val.den)?;
    let (k, r) = extract_square_factor(prod);
    let q = val.den;
    let g = gcd_u128(k.unsigned_abs(), q.unsigned_abs()) as i128;
    let kg = if neg { -(k / g) } else { k / g };
    let qg = q / g;
    if r == 1 {
        Some(SymbolicRoot::Rational { p: kg, q: qg })
    } else {
        Some(SymbolicRoot::QuadReal {
            p: 0,
            k: kg,
            r,
            q: qg,
        })
    }
}
