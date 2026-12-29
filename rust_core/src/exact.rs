//! Exact symbolic evaluation engine (Casio ClassWiz style), exact polar formatting,
//! AST conversion for history insertion, compact JSON persistence, and 64-bit prime factorization.
//!
//! Zero external dependencies (`std` only). Falls back cleanly (`None`) whenever an expression
//! involves unsupported transcendents (logs, hyperbolics, calculus, physical constants), nested
//! radicals, mixed symbolic sums (e.g. `√2 + π`, `√2 + √3`), or oversized integers.

use crate::ast::{ConstKind, FuncKind, Node, OpKind, Slot, VarKind};
use crate::complex::{AngleMode, Complex};
use crate::eval::{EvalEnv, Expr};
use crate::format::{FormattedOutput, OutputNode};
use crate::json::{JsonValue, JsonWriter};
use crate::solver::{extract_square_factor, gcd_u128, isqrt_u128, lcm_i128, Rat, SymbolicRoot};

const MAX_DISPLAY_INT: u128 = 9_999_999_999; // < 10^10 (10 digits)
const MAX_FRAC_NUM: u128 = 999_999_999;
const MAX_FRAC_DEN: i128 = 1_000_000;
const MAX_FRAC_DIGITS: usize = 12;
const MAX_RAD_PART: u128 = 999_999;
const MAX_RAD_BASE: i128 = 1_000_000;
const MAX_FACT_ABS: u64 = 1_000_000_000_000_000; // 10^15

// ---------------------------------------------------------------------------
// Canonical Quadratic Rational: a + b*√r
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuadRat {
    pub a: Rat,
    pub b: Rat,
    pub r: i128, // invariant: r >= 1 square-free; b == 0 => r == 1; r == 1 => b == 0
}

impl QuadRat {
    pub const ZERO: QuadRat = QuadRat {
        a: Rat::ZERO,
        b: Rat::ZERO,
        r: 1,
    };
    pub const ONE: QuadRat = QuadRat {
        a: Rat::ONE,
        b: Rat::ZERO,
        r: 1,
    };

    pub fn from_rat(a: Rat) -> Self {
        Self {
            a,
            b: Rat::ZERO,
            r: 1,
        }
    }

    pub fn from_i128(n: i128) -> Self {
        Self::from_rat(Rat::from_i128(n))
    }

    pub fn new(a: Rat, b: Rat, r: i128) -> Option<Self> {
        if r <= 0 {
            return None;
        }
        if b.is_zero() {
            return Some(Self::from_rat(a));
        }
        if r == 1 {
            return Some(Self::from_rat(a.checked_add(b)?));
        }
        let (k, sqf) = extract_square_factor(r);
        let b2 = b.checked_mul(Rat::from_i128(k))?;
        if sqf == 1 {
            Some(Self::from_rat(a.checked_add(b2)?))
        } else {
            Some(Self { a, b: b2, r: sqf })
        }
    }

    pub fn is_zero(self) -> bool {
        self.a.is_zero() && self.b.is_zero()
    }

    pub fn is_rational(self) -> bool {
        self.b.is_zero()
    }

    pub fn to_f64(self) -> f64 {
        self.a.to_f64() + self.b.to_f64() * (self.r as f64).sqrt()
    }

    pub fn sign_f64(self) -> i32 {
        if self.is_zero() {
            return 0;
        }
        if self.b.is_zero() {
            return if self.a.num > 0 { 1 } else { -1 };
        }
        if self.a.is_zero() {
            return if self.b.num > 0 { 1 } else { -1 };
        }
        let a_pos = self.a.num > 0;
        let b_pos = self.b.num > 0;
        if a_pos == b_pos {
            return if a_pos { 1 } else { -1 };
        }
        // Compare a^2 vs b^2 * r using exact Rat
        if let (Some(a2), Some(b2r)) = (
            self.a.checked_mul(self.a),
            self.b
                .checked_mul(self.b)
                .and_then(|sq| sq.checked_mul(Rat::from_i128(self.r))),
        ) {
            if let Some(diff) = a2.checked_sub(b2r) {
                if diff.num == 0 {
                    return 0;
                }
                return if diff.num > 0 {
                    if a_pos { 1 } else { -1 }
                } else if b_pos {
                    1
                } else {
                    -1
                };
            }
        }
        let v = self.to_f64();
        if v > 0.0 { 1 } else if v < 0.0 { -1 } else { 0 }
    }

    pub fn sqrt_rat(x: Rat) -> Option<Self> {
        if x.num < 0 || x.den <= 0 {
            return None;
        }
        if x.num == 0 {
            return Some(Self::ZERO);
        }
        // Factor numerator & denominator separately to avoid unnecessary i128 overflow
        let (kp, rp) = extract_square_factor(x.num);
        let (kq, rq) = extract_square_factor(x.den);
        let den = kq.checked_mul(rq)?;
        let rad = rp.checked_mul(rq)?;
        let coeff = Rat::new(kp, den)?;
        Self::new(Rat::ZERO, coeff, rad)
    }

    pub fn checked_neg(self) -> Option<Self> {
        Some(Self {
            a: self.a.checked_neg()?,
            b: self.b.checked_neg()?,
            r: self.r,
        })
    }

    pub fn checked_add(self, rhs: Self) -> Option<Self> {
        if self.is_zero() {
            return Some(rhs);
        }
        if rhs.is_zero() {
            return Some(self);
        }
        if self.b.is_zero() {
            return Self::new(self.a.checked_add(rhs.a)?, rhs.b, rhs.r);
        }
        if rhs.b.is_zero() {
            return Self::new(self.a.checked_add(rhs.a)?, self.b, self.r);
        }
        if self.r != rhs.r {
            return None;
        }
        Self::new(self.a.checked_add(rhs.a)?, self.b.checked_add(rhs.b)?, self.r)
    }

    pub fn checked_sub(self, rhs: Self) -> Option<Self> {
        self.checked_add(rhs.checked_neg()?)
    }

    pub fn checked_mul(self, rhs: Self) -> Option<Self> {
        if self.is_zero() || rhs.is_zero() {
            return Some(Self::ZERO);
        }
        if self.b.is_zero() {
            return Self::new(self.a.checked_mul(rhs.a)?, self.a.checked_mul(rhs.b)?, rhs.r);
        }
        if rhs.b.is_zero() {
            return Self::new(self.a.checked_mul(rhs.a)?, self.b.checked_mul(rhs.a)?, self.r);
        }
        if self.r == rhs.r {
            let a_part = self
                .a
                .checked_mul(rhs.a)?
                .checked_add(self.b.checked_mul(rhs.b)?.checked_mul(Rat::from_i128(self.r))?)?;
            let b_part = self
                .a
                .checked_mul(rhs.b)?
                .checked_add(self.b.checked_mul(rhs.a)?)?;
            return Self::new(a_part, b_part, self.r);
        }
        // Allow product of two pure radicals: b1√r1 * b2√r2 = (b1*b2*k)√sqf
        if self.a.is_zero() && rhs.a.is_zero() {
            let g = gcd_u128(self.r as u128, rhs.r as u128) as i128;
            let r1 = self.r / g;
            let r2 = rhs.r / g;
            let sqf = r1.checked_mul(r2)?;
            let b_part = self.b.checked_mul(rhs.b)?.checked_mul(Rat::from_i128(g))?;
            return Self::new(Rat::ZERO, b_part, sqf);
        }
        None
    }

    pub fn checked_inv(self) -> Option<Self> {
        if self.is_zero() {
            return None;
        }
        if self.b.is_zero() {
            return Some(Self::from_rat(Rat::new(self.a.den, self.a.num)?));
        }
        // 1 / (a + b√r) = (a - b√r) / (a^2 - b^2 * r)
        let norm = self
            .a
            .checked_mul(self.a)?
            .checked_sub(self.b.checked_mul(self.b)?.checked_mul(Rat::from_i128(self.r))?)?;
        if norm.is_zero() {
            return None;
        }
        Self::new(self.a.checked_div(norm)?, self.b.checked_neg()?.checked_div(norm)?, self.r)
    }

    pub fn checked_div(self, rhs: Self) -> Option<Self> {
        if rhs.is_zero() {
            return None;
        }
        if self.is_zero() {
            return Some(Self::ZERO);
        }
        self.checked_mul(rhs.checked_inv()?)
    }

    pub fn sqrt_nonneg(self) -> Option<Self> {
        let s = self.sign_f64();
        if s < 0 {
            return None;
        }
        if s == 0 {
            return Some(Self::ZERO);
        }
        if self.b.is_zero() {
            return Self::sqrt_rat(self.a);
        }
        // Denest √(a + b√r) only when d = a^2 - b^2*r is a rational square s^2 (no nested radicals).
        if self.a.num <= 0 {
            return None;
        }
        let d = self
            .a
            .checked_mul(self.a)?
            .checked_sub(self.b.checked_mul(self.b)?.checked_mul(Rat::from_i128(self.r))?)?;
        let sq = rat_exact_sqrt(d)?;
        let two = Rat::from_i128(2);
        let x = self.a.checked_add(sq)?.checked_div(two)?;
        let y = self.a.checked_sub(sq)?.checked_div(two)?;
        let qx = Self::sqrt_rat(x)?;
        let qy = Self::sqrt_rat(y)?;
        if self.b.num > 0 {
            qx.checked_add(qy)
        } else {
            qx.checked_sub(qy)
        }
    }

    pub fn checked_pow_int(self, exp: i32) -> Option<Self> {
        if exp == 0 {
            return Some(Self::ONE);
        }
        if self.b.is_zero() && exp.unsigned_abs() <= 60 {
            return Some(Self::from_rat(self.a.checked_pow(exp)?));
        }
        if exp.unsigned_abs() > 20 {
            return None;
        }
        let (mut base, mut e) = if exp < 0 {
            (self.checked_inv()?, exp.unsigned_abs())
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

    pub fn is_displayable(self) -> bool {
        if self.b.is_zero() {
            return rat_is_displayable(self.a);
        }
        if self.r <= 1 || self.r > MAX_RAD_BASE {
            return false;
        }
        if let Some((p, k, q)) = self.to_common_triple() {
            p.unsigned_abs() <= MAX_RAD_PART
                && k.unsigned_abs() <= MAX_RAD_PART
                && (q as u128) <= (MAX_RAD_PART)
                && q > 0
        } else {
            false
        }
    }

    fn to_common_triple(self) -> Option<(i128, i128, i128)> {
        let q = lcm_i128(self.a.den, self.b.den)?;
        let p = self.a.num.checked_mul(q / self.a.den)?;
        let k = self.b.num.checked_mul(q / self.b.den)?;
        Some((p, k, q))
    }

    pub fn to_abs(self) -> Option<Self> {
        if self.sign_f64() < 0 {
            self.checked_neg()
        } else {
            Some(self)
        }
    }
}

fn rat_exact_sqrt(r: Rat) -> Option<Rat> {
    if r.num < 0 || r.den <= 0 {
        return None;
    }
    if r.num == 0 {
        return Some(Rat::ZERO);
    }
    let sn = isqrt_u128(r.num as u128);
    if sn * sn != (r.num as u128) {
        return None;
    }
    let sd = isqrt_u128(r.den as u128);
    if sd * sd != (r.den as u128) {
        return None;
    }
    Rat::new(sn as i128, sd as i128)
}

fn nth_root_rat(x: Rat, n: u32) -> Option<Rat> {
    if !(3..=10).contains(&n) || x.den <= 0 {
        return None;
    }
    if x.num == 0 {
        return Some(Rat::ZERO);
    }
    let neg = x.num < 0;
    if neg && n.is_multiple_of(2) {
        return None;
    }
    let rn = exact_nth_root_u128(x.num.unsigned_abs(), n)?;
    let rd = exact_nth_root_u128(x.den as u128, n)?;
    let num = if neg { -(rn as i128) } else { rn as i128 };
    Rat::new(num, rd as i128)
}

fn exact_nth_root_u128(val: u128, n: u32) -> Option<u128> {
    if val <= 1 {
        return Some(val);
    }
    let est = (val as f64).powf(1.0 / (n as f64)).round() as u128;
    let start = est.saturating_sub(2).max(1);
    let end = est.saturating_add(2);
    for cand in start..=end {
        if let Some(p) = checked_pow_u128(cand, n) {
            if p == val {
                return Some(cand);
            }
            if p > val {
                break;
            }
        }
    }
    None
}

fn checked_pow_u128(mut base: u128, mut exp: u32) -> Option<u128> {
    let mut acc: u128 = 1;
    while exp > 0 {
        if exp & 1 == 1 {
            acc = acc.checked_mul(base)?;
        }
        exp >>= 1;
        if exp > 0 {
            base = base.checked_mul(base)?;
        }
    }
    Some(acc)
}

fn count_digits_u128(mut n: u128) -> usize {
    if n == 0 {
        return 1;
    }
    let mut c = 0;
    while n > 0 {
        c += 1;
        n /= 10;
    }
    c
}

fn rat_is_displayable(r: Rat) -> bool {
    if r.den <= 0 {
        return false;
    }
    if r.den == 1 {
        r.num.unsigned_abs() <= MAX_DISPLAY_INT
    } else {
        let an = r.num.unsigned_abs();
        an <= MAX_FRAC_NUM
            && r.den <= MAX_FRAC_DEN
            && count_digits_u128(an) + count_digits_u128(r.den as u128) <= MAX_FRAC_DIGITS
    }
}

// ---------------------------------------------------------------------------
// Canonical Exact Complex over QuadRat
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExactComplex {
    pub re: QuadRat,
    pub im: QuadRat,
}

impl ExactComplex {
    pub const ZERO: ExactComplex = ExactComplex {
        re: QuadRat::ZERO,
        im: QuadRat::ZERO,
    };
    pub const ONE: ExactComplex = ExactComplex {
        re: QuadRat::ONE,
        im: QuadRat::ZERO,
    };
    pub const I: ExactComplex = ExactComplex {
        re: QuadRat::ZERO,
        im: QuadRat::ONE,
    };

    pub fn from_rat(r: Rat) -> Self {
        Self {
            re: QuadRat::from_rat(r),
            im: QuadRat::ZERO,
        }
    }

    pub fn from_quad(q: QuadRat) -> Self {
        Self {
            re: q,
            im: QuadRat::ZERO,
        }
    }

    pub fn is_zero(self) -> bool {
        self.re.is_zero() && self.im.is_zero()
    }

    pub fn is_real(self) -> bool {
        self.im.is_zero()
    }

    pub fn is_rational(self) -> bool {
        self.re.is_rational() && self.im.is_rational()
    }

    pub fn to_complex(self) -> Complex {
        Complex::new(self.re.to_f64(), self.im.to_f64())
    }

    pub fn conj(self) -> Option<Self> {
        Some(Self {
            re: self.re,
            im: self.im.checked_neg()?,
        })
    }

    pub fn checked_neg(self) -> Option<Self> {
        Some(Self {
            re: self.re.checked_neg()?,
            im: self.im.checked_neg()?,
        })
    }

    pub fn checked_add(self, rhs: Self) -> Option<Self> {
        Some(Self {
            re: self.re.checked_add(rhs.re)?,
            im: self.im.checked_add(rhs.im)?,
        })
    }

    pub fn checked_sub(self, rhs: Self) -> Option<Self> {
        Some(Self {
            re: self.re.checked_sub(rhs.re)?,
            im: self.im.checked_sub(rhs.im)?,
        })
    }

    pub fn checked_mul(self, rhs: Self) -> Option<Self> {
        if self.is_zero() || rhs.is_zero() {
            return Some(Self::ZERO);
        }
        let re = self
            .re
            .checked_mul(rhs.re)?
            .checked_sub(self.im.checked_mul(rhs.im)?)?;
        let im = self
            .re
            .checked_mul(rhs.im)?
            .checked_add(self.im.checked_mul(rhs.re)?)?;
        Some(Self { re, im })
    }

    pub fn checked_inv(self) -> Option<Self> {
        if self.is_zero() {
            return None;
        }
        if self.im.is_zero() {
            return Some(Self::from_quad(self.re.checked_inv()?));
        }
        if self.re.is_zero() {
            return Some(Self {
                re: QuadRat::ZERO,
                im: self.im.checked_inv()?.checked_neg()?,
            });
        }
        let norm_sq = self
            .re
            .checked_mul(self.re)?
            .checked_add(self.im.checked_mul(self.im)?)?;
        let inv_norm = norm_sq.checked_inv()?;
        Some(Self {
            re: self.re.checked_mul(inv_norm)?,
            im: self.im.checked_neg()?.checked_mul(inv_norm)?,
        })
    }

    pub fn checked_div(self, rhs: Self) -> Option<Self> {
        if rhs.is_zero() {
            return None;
        }
        if self.is_zero() {
            return Some(Self::ZERO);
        }
        self.checked_mul(rhs.checked_inv()?)
    }

    pub fn abs_exact(self) -> Option<QuadRat> {
        if self.im.is_zero() {
            return self.re.to_abs();
        }
        if self.re.is_zero() {
            return self.im.to_abs();
        }
        let norm_sq = self
            .re
            .checked_mul(self.re)?
            .checked_add(self.im.checked_mul(self.im)?)?;
        norm_sq.sqrt_nonneg()
    }

    pub fn checked_pow_int(self, exp: i32) -> Option<Self> {
        if exp == 0 {
            return Some(Self::ONE);
        }
        if self.im.is_zero() {
            return Some(Self::from_quad(self.re.checked_pow_int(exp)?));
        }
        if exp.unsigned_abs() > 20 {
            return None;
        }
        let (mut base, mut e) = if exp < 0 {
            (self.checked_inv()?, exp.unsigned_abs())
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

    pub fn sqrt_exact(self, cmplx_mode: bool) -> Option<Self> {
        if self.im.is_zero() {
            let s = self.re.sign_f64();
            if s >= 0 {
                return Some(Self::from_quad(self.re.sqrt_nonneg()?));
            }
            if cmplx_mode {
                let mag = self.re.checked_neg()?.sqrt_nonneg()?;
                return Some(Self {
                    re: QuadRat::ZERO,
                    im: mag,
                });
            }
            return None;
        }
        if !cmplx_mode || !self.is_rational() {
            return None;
        }
        let re_r = self.re.a;
        let im_r = self.im.a;
        let norm_sq = re_r.checked_mul(re_r)?.checked_add(im_r.checked_mul(im_r)?)?;
        let m = rat_exact_sqrt(norm_sq)?;
        let two = Rat::from_i128(2);
        let u = QuadRat::sqrt_rat(m.checked_add(re_r)?.checked_div(two)?)?;
        let mut v = QuadRat::sqrt_rat(m.checked_sub(re_r)?.checked_div(two)?)?;
        if im_r.num < 0 {
            v = v.checked_neg()?;
        }
        Some(Self { re: u, im: v })
    }

    pub fn is_displayable(self) -> bool {
        self.re.is_displayable() && self.im.is_displayable()
    }
}

// ---------------------------------------------------------------------------
// Top-level Exact Symbolic Value
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExactVal {
    Quad(ExactComplex),
    PiMul { re: Rat, im: Rat }, // invariant: !(re == 0 && im == 0)
}

impl ExactVal {
    pub fn zero() -> Self {
        ExactVal::Quad(ExactComplex::ZERO)
    }

    pub fn one() -> Self {
        ExactVal::Quad(ExactComplex::ONE)
    }

    pub fn imag_i() -> Self {
        ExactVal::Quad(ExactComplex::I)
    }

    pub fn from_rat(r: Rat) -> Self {
        ExactVal::Quad(ExactComplex::from_rat(r))
    }

    pub fn from_quad(q: QuadRat) -> Self {
        ExactVal::Quad(ExactComplex::from_quad(q))
    }

    pub fn pi() -> Self {
        ExactVal::PiMul {
            re: Rat::ONE,
            im: Rat::ZERO,
        }
    }

    pub fn pi_mul(re: Rat, im: Rat) -> Self {
        if re.is_zero() && im.is_zero() {
            Self::zero()
        } else {
            ExactVal::PiMul { re, im }
        }
    }

    pub fn is_zero(&self) -> bool {
        matches!(self, ExactVal::Quad(z) if z.is_zero())
    }

    pub fn is_real(&self) -> bool {
        match self {
            ExactVal::Quad(z) => z.im.is_zero(),
            ExactVal::PiMul { im, .. } => im.is_zero(),
        }
    }

    pub fn is_pure_real_rat(&self) -> Option<Rat> {
        match self {
            ExactVal::Quad(z) if z.im.is_zero() && z.re.b.is_zero() => Some(z.re.a),
            _ => None,
        }
    }

    pub fn is_pure_real_quad(&self) -> Option<QuadRat> {
        match self {
            ExactVal::Quad(z) if z.im.is_zero() => Some(z.re),
            _ => None,
        }
    }

    pub fn to_complex(&self) -> Complex {
        match self {
            ExactVal::Quad(z) => z.to_complex(),
            ExactVal::PiMul { re, im } => Complex::new(
                re.to_f64() * std::f64::consts::PI,
                im.to_f64() * std::f64::consts::PI,
            ),
        }
    }

    pub fn is_displayable(&self) -> bool {
        match self {
            ExactVal::Quad(z) => z.is_displayable(),
            ExactVal::PiMul { re, im } => rat_is_displayable(*re) && rat_is_displayable(*im),
        }
    }

    pub fn checked_neg(&self) -> Option<Self> {
        match self {
            ExactVal::Quad(z) => Some(ExactVal::Quad(z.checked_neg()?)),
            ExactVal::PiMul { re, im } => Some(Self::pi_mul(re.checked_neg()?, im.checked_neg()?)),
        }
    }

    pub fn checked_add(&self, rhs: &Self) -> Option<Self> {
        if self.is_zero() {
            return Some(rhs.clone());
        }
        if rhs.is_zero() {
            return Some(self.clone());
        }
        match (self, rhs) {
            (ExactVal::Quad(a), ExactVal::Quad(b)) => Some(ExactVal::Quad(a.checked_add(*b)?)),
            (
                ExactVal::PiMul { re: r1, im: i1 },
                ExactVal::PiMul { re: r2, im: i2 },
            ) => Some(Self::pi_mul(r1.checked_add(*r2)?, i1.checked_add(*i2)?)),
            _ => None, // No mixed sums like √2 + π or 1 + π
        }
    }

    pub fn checked_sub(&self, rhs: &Self) -> Option<Self> {
        self.checked_add(&rhs.checked_neg()?)
    }

    pub fn checked_mul(&self, rhs: &Self) -> Option<Self> {
        if self.is_zero() || rhs.is_zero() {
            return Some(Self::zero());
        }
        match (self, rhs) {
            (ExactVal::Quad(a), ExactVal::Quad(b)) => Some(ExactVal::Quad(a.checked_mul(*b)?)),
            (ExactVal::PiMul { re, im }, ExactVal::Quad(z))
            | (ExactVal::Quad(z), ExactVal::PiMul { re, im })
                if z.is_rational() =>
            {
                let cr = z.re.a;
                let ci = z.im.a;
                let out_re = re.checked_mul(cr)?.checked_sub(im.checked_mul(ci)?)?;
                let out_im = re.checked_mul(ci)?.checked_add(im.checked_mul(cr)?)?;
                Some(Self::pi_mul(out_re, out_im))
            }
            _ => None, // No π^2 or √2*π
        }
    }

    pub fn checked_div(&self, rhs: &Self) -> Option<Self> {
        if rhs.is_zero() {
            return None;
        }
        if self.is_zero() {
            return Some(Self::zero());
        }
        match (self, rhs) {
            (ExactVal::Quad(a), ExactVal::Quad(b)) => Some(ExactVal::Quad(a.checked_div(*b)?)),
            (ExactVal::PiMul { re, im }, ExactVal::Quad(z)) if z.is_rational() => {
                let inv = z.checked_inv()?;
                let out_re = re
                    .checked_mul(inv.re.a)?
                    .checked_sub(im.checked_mul(inv.im.a)?)?;
                let out_im = re
                    .checked_mul(inv.im.a)?
                    .checked_add(im.checked_mul(inv.re.a)?)?;
                Some(Self::pi_mul(out_re, out_im))
            }
            (
                ExactVal::PiMul { re: r1, im: i1 },
                ExactVal::PiMul { re: r2, im: i2 },
            ) => {
                let num = ExactComplex {
                    re: QuadRat::from_rat(*r1),
                    im: QuadRat::from_rat(*i1),
                };
                let den = ExactComplex {
                    re: QuadRat::from_rat(*r2),
                    im: QuadRat::from_rat(*i2),
                };
                Some(ExactVal::Quad(num.checked_div(den)?))
            }
            _ => None,
        }
    }

    pub fn from_symbolic_root(sym: &SymbolicRoot) -> Option<Self> {
        match *sym {
            SymbolicRoot::Rational { p, q } => Some(Self::from_rat(Rat::new(p, q)?)),
            SymbolicRoot::QuadReal { p, k, r, q } => {
                let q_val = QuadRat::new(Rat::new(p, q)?, Rat::new(k, q)?, r)?;
                Some(Self::from_quad(q_val))
            }
            SymbolicRoot::QuadComplex { p, k, r, q } => {
                let re = QuadRat::from_rat(Rat::new(p, q)?);
                let im = QuadRat::new(Rat::ZERO, Rat::new(k, q)?, r)?;
                Some(ExactVal::Quad(ExactComplex { re, im }))
            }
        }
    }

    pub fn write_compact_json(&self, w: &mut JsonWriter) {
        w.obj(|w, first| match self {
            ExactVal::Quad(z) => {
                w.field_str("t", "q", first);
                write_quad_compact(w, "re", z.re, first);
                write_quad_compact(w, "im", z.im, first);
            }
            ExactVal::PiMul { re, im } => {
                w.field_str("t", "pi", first);
                write_rat_compact(w, "re", *re, first);
                write_rat_compact(w, "im", *im, first);
            }
        });
    }

    pub fn from_compact_json(val: &JsonValue) -> Option<Self> {
        let t = val.get("t")?.as_str()?;
        match t {
            "q" => {
                let re = read_quad_compact(val.get("re")?)?;
                let im = read_quad_compact(val.get("im")?)?;
                Some(ExactVal::Quad(ExactComplex { re, im }))
            }
            "pi" => {
                let re = read_rat_compact(val.get("re")?)?;
                let im = read_rat_compact(val.get("im")?)?;
                Some(Self::pi_mul(re, im))
            }
            _ => None,
        }
    }
}

fn write_rat_compact(w: &mut JsonWriter, key: &str, r: Rat, first: &mut bool) {
    w.push_key(key, first);
    w.arr(|w| {
        w.push_str(&r.num.to_string());
        w.push_char(',');
        w.push_str(&r.den.to_string());
    });
}

fn read_rat_compact(val: &JsonValue) -> Option<Rat> {
    let arr = val.as_array()?;
    if arr.len() != 2 {
        return None;
    }
    let num = arr[0].as_str()?.parse::<i128>().ok()?;
    let den = arr[1].as_str()?.parse::<i128>().ok()?;
    Rat::new(num, den)
}

fn write_quad_compact(w: &mut JsonWriter, key: &str, q: QuadRat, first: &mut bool) {
    w.push_key(key, first);
    w.arr(|w| {
        w.push_str(&q.a.num.to_string());
        w.push_char(',');
        w.push_str(&q.a.den.to_string());
        w.push_char(',');
        w.push_str(&q.b.num.to_string());
        w.push_char(',');
        w.push_str(&q.b.den.to_string());
        w.push_char(',');
        w.push_str(&q.r.to_string());
    });
}

fn read_quad_compact(val: &JsonValue) -> Option<QuadRat> {
    let arr = val.as_array()?;
    if arr.len() != 5 {
        return None;
    }
    let a = Rat::new(
        arr[0].as_str()?.parse::<i128>().ok()?,
        arr[1].as_str()?.parse::<i128>().ok()?,
    )?;
    let b = Rat::new(
        arr[2].as_str()?.parse::<i128>().ok()?,
        arr[3].as_str()?.parse::<i128>().ok()?,
    )?;
    let r = arr[4].as_str()?.parse::<i128>().ok()?;
    QuadRat::new(a, b, r)
}

// ---------------------------------------------------------------------------
// Notable Trigonometry & Angle Helpers
// ---------------------------------------------------------------------------

fn angle_to_turns(val: &ExactVal, mode: AngleMode) -> Option<Rat> {
    let raw = match mode {
        AngleMode::Deg => val.is_pure_real_rat()?.checked_div(Rat::from_i128(360))?,
        AngleMode::Gra => val.is_pure_real_rat()?.checked_div(Rat::from_i128(400))?,
        AngleMode::Rad => match val {
            ExactVal::Quad(z) if z.is_zero() => Rat::ZERO,
            ExactVal::PiMul { re, im } if im.is_zero() => re.checked_div(Rat::from_i128(2))?,
            _ => return None,
        },
    };
    let rem = raw.num.rem_euclid(raw.den);
    Rat::new(rem, raw.den)
}

fn turns_to_angle_val(turns: Rat, mode: AngleMode) -> Option<ExactVal> {
    match mode {
        AngleMode::Deg => Some(ExactVal::from_rat(turns.checked_mul(Rat::from_i128(360))?)),
        AngleMode::Gra => Some(ExactVal::from_rat(turns.checked_mul(Rat::from_i128(400))?)),
        AngleMode::Rad => Some(ExactVal::pi_mul(turns.checked_mul(Rat::from_i128(2))?, Rat::ZERO)),
    }
}

/// Returns exact `(sin, cos)` for multiples of `30°` (`1/12` turn) and `45°` (`1/8` turn).
fn sin_cos_from_turns(turns: Rat) -> Option<(QuadRat, QuadRat)> {
    if turns.den <= 0 || 24 % turns.den != 0 {
        return None;
    }
    let rem = turns.num.rem_euclid(turns.den);
    let k = (rem * (24 / turns.den)) as i32;
    let half = Rat::new(1, 2)?;
    let s2 = QuadRat::new(Rat::ZERO, half, 2)?;
    let s3 = QuadRat::new(Rat::ZERO, half, 3)?;
    let q_half = QuadRat::from_rat(half);
    let (s, c) = match k {
        0 => (QuadRat::ZERO, QuadRat::ONE),
        2 => (q_half, s3),
        3 => (s2, s2),
        4 => (s3, q_half),
        6 => (QuadRat::ONE, QuadRat::ZERO),
        8 => (s3, q_half.checked_neg()?),
        9 => (s2, s2.checked_neg()?),
        10 => (q_half, s3.checked_neg()?),
        12 => (QuadRat::ZERO, QuadRat::ONE.checked_neg()?),
        14 => (q_half.checked_neg()?, s3.checked_neg()?),
        15 => (s2.checked_neg()?, s2.checked_neg()?),
        16 => (s3.checked_neg()?, q_half.checked_neg()?),
        18 => (QuadRat::ONE.checked_neg()?, QuadRat::ZERO),
        20 => (s3.checked_neg()?, q_half),
        21 => (s2.checked_neg()?, s2),
        22 => (q_half.checked_neg()?, s3),
        _ => return None,
    };
    Some((s, c))
}

/// Returns exact `tan` for multiples of `15°`, `30°`, and `45°` (poles return `None`).
fn tan_from_turns(turns: Rat) -> Option<QuadRat> {
    if turns.den <= 0 || 24 % turns.den != 0 {
        return None;
    }
    let rem = turns.num.rem_euclid(turns.den);
    let k = (rem * (24 / turns.den)).rem_euclid(12) as i32;
    match k {
        0 => Some(QuadRat::ZERO),
        1 => QuadRat::new(Rat::from_i128(2), Rat::from_i128(-1), 3), // 2 - √3
        2 => QuadRat::new(Rat::ZERO, Rat::new(1, 3)?, 3),            // √3/3
        3 => Some(QuadRat::ONE),
        4 => QuadRat::new(Rat::ZERO, Rat::ONE, 3),                   // √3
        5 => QuadRat::new(Rat::from_i128(2), Rat::ONE, 3),           // 2 + √3
        6 => None,                                                   // pole (90°/270°)
        7 => QuadRat::new(Rat::from_i128(-2), Rat::from_i128(-1), 3),
        8 => QuadRat::new(Rat::ZERO, Rat::from_i128(-1), 3),
        9 => Some(QuadRat::ONE.checked_neg()?),
        10 => QuadRat::new(Rat::ZERO, Rat::new(-1, 3)?, 3),
        11 => QuadRat::new(Rat::from_i128(-2), Rat::ONE, 3),
        _ => None,
    }
}

fn asin_turns_from_quad(q: QuadRat) -> Option<Rat> {
    let neg = q.sign_f64() < 0;
    let abs_q = q.to_abs()?;
    let half = Rat::new(1, 2)?;
    let s2 = QuadRat::new(Rat::ZERO, half, 2)?;
    let s3 = QuadRat::new(Rat::ZERO, half, 3)?;
    let mag = if abs_q.is_zero() {
        Rat::ZERO
    } else if abs_q == QuadRat::from_rat(half) {
        Rat::new(1, 12)?
    } else if abs_q == s2 {
        Rat::new(1, 8)?
    } else if abs_q == s3 {
        Rat::new(1, 6)?
    } else if abs_q == QuadRat::ONE {
        Rat::new(1, 4)?
    } else {
        return None;
    };
    if neg { mag.checked_neg() } else { Some(mag) }
}

fn acos_turns_from_quad(q: QuadRat) -> Option<Rat> {
    let a = asin_turns_from_quad(q)?;
    Rat::new(1, 4)?.checked_sub(a)
}

fn atan_turns_from_quad(q: QuadRat) -> Option<Rat> {
    let neg = q.sign_f64() < 0;
    let abs_q = q.to_abs()?;
    let t15 = QuadRat::new(Rat::from_i128(2), Rat::from_i128(-1), 3)?;
    let t30 = QuadRat::new(Rat::ZERO, Rat::new(1, 3)?, 3)?;
    let t60 = QuadRat::new(Rat::ZERO, Rat::ONE, 3)?;
    let t75 = QuadRat::new(Rat::from_i128(2), Rat::ONE, 3)?;
    let mag = if abs_q.is_zero() {
        Rat::ZERO
    } else if abs_q == t15 {
        Rat::new(1, 24)?
    } else if abs_q == t30 {
        Rat::new(1, 12)?
    } else if abs_q == QuadRat::ONE {
        Rat::new(1, 8)?
    } else if abs_q == t60 {
        Rat::new(1, 6)?
    } else if abs_q == t75 {
        Rat::new(5, 24)?
    } else {
        return None;
    };
    if neg { mag.checked_neg() } else { Some(mag) }
}

fn arg_turns_exact(val: &ExactVal) -> Option<Rat> {
    let (re, im) = match val {
        ExactVal::Quad(z) => (z.re, z.im),
        ExactVal::PiMul { re, im } => (QuadRat::from_rat(*re), QuadRat::from_rat(*im)),
    };
    let rs = re.sign_f64();
    let is = im.sign_f64();
    if rs == 0 && is == 0 {
        return Some(Rat::ZERO);
    }
    if is == 0 {
        return if rs > 0 { Some(Rat::ZERO) } else { Rat::new(1, 2) };
    }
    if rs == 0 {
        return if is > 0 { Rat::new(1, 4) } else { Rat::new(-1, 4) };
    }
    let ratio = im.to_abs()?.checked_div(re.to_abs()?)?;
    let base = atan_turns_from_quad(ratio)?; // in (0, 1/4)
    let half = Rat::new(1, 2)?;
    let mag = if rs > 0 {
        base
    } else {
        half.checked_sub(base)?
    };
    if is < 0 { mag.checked_neg() } else { Some(mag) }
}

// ---------------------------------------------------------------------------
// Exact AST Evaluator
// ---------------------------------------------------------------------------

pub fn eval_exact_root(root: &Slot, env: &EvalEnv<'_>) -> Option<ExactVal> {
    if root.nodes.is_empty() {
        return None;
    }
    let slice = match root.nodes.last() {
        Some(Node::Sto(_)) => &root.nodes[..root.nodes.len() - 1],
        _ => root.nodes.as_slice(),
    };
    if slice.is_empty() {
        return None;
    }
    let expr = crate::eval::compile_nodes(slice, 0).ok()?;
    let val = eval_exact_expr(&expr, env, &[], 0)?;
    if !val.is_displayable() {
        return None;
    }
    if !env.cmplx_mode && !val.is_real() {
        return None;
    }
    Some(val)
}

fn eval_exact_expr(
    expr: &Expr,
    env: &EvalEnv<'_>,
    bindings: &[(VarKind, ExactVal)],
    depth: usize,
) -> Option<ExactVal> {
    if depth > 48 || env.is_cancelled() {
        return None;
    }
    match expr {
        Expr::Lit { exact, .. } => exact.map(ExactVal::from_rat),
        Expr::Num(c) => {
            let clean = c.clean_tiny();
            if clean.im != 0.0 || !clean.re.is_finite() {
                return None;
            }
            let rounded = clean.re.round();
            if clean.re.abs() <= 1e12 && (clean.re - rounded).abs() <= 1e-13 {
                Some(ExactVal::from_rat(Rat::from_i128(rounded as i128)))
            } else {
                None
            }
        }
        Expr::Const(c) => match c {
            ConstKind::Pi => Some(ExactVal::pi()),
            ConstKind::Percent => Some(ExactVal::from_rat(Rat::new(1, 100)?)),
            ConstKind::EulerE | ConstKind::Physical(_) => None,
        },
        Expr::Var(v) => {
            for (bv, val) in bindings {
                if bv == v {
                    return Some(val.clone());
                }
            }
            env.vars.get_exact(*v)
        }
        Expr::Neg(a) => eval_exact_expr(a, env, bindings, depth + 1)?.checked_neg(),
        Expr::Add(a, b) => {
            let ea = eval_exact_expr(a, env, bindings, depth + 1)?;
            let eb = eval_exact_expr(b, env, bindings, depth + 1)?;
            ea.checked_add(&eb)
        }
        Expr::Sub(a, b) => {
            let ea = eval_exact_expr(a, env, bindings, depth + 1)?;
            let eb = eval_exact_expr(b, env, bindings, depth + 1)?;
            ea.checked_sub(&eb)
        }
        Expr::Mul(a, b) => {
            let ea = eval_exact_expr(a, env, bindings, depth + 1)?;
            let eb = eval_exact_expr(b, env, bindings, depth + 1)?;
            ea.checked_mul(&eb)
        }
        Expr::Div(a, b) => {
            let ea = eval_exact_expr(a, env, bindings, depth + 1)?;
            let eb = eval_exact_expr(b, env, bindings, depth + 1)?;
            ea.checked_div(&eb)
        }
        Expr::Mod(a, b) => {
            let ea = eval_exact_expr(a, env, bindings, depth + 1)?.is_pure_real_rat()?;
            let eb = eval_exact_expr(b, env, bindings, depth + 1)?.is_pure_real_rat()?;
            if eb.is_zero() {
                return None;
            }
            let q = ea.checked_div(eb)?;
            let floor_q = q.num.div_euclid(q.den);
            let rem = ea.checked_sub(eb.checked_mul(Rat::from_i128(floor_q))?)?;
            Some(ExactVal::from_rat(rem))
        }
        Expr::Ncr(a, b) => {
            let n = eval_nonneg_int(a, env, bindings, depth + 1)?;
            let r = eval_nonneg_int(b, env, bindings, depth + 1)?;
            if r > n {
                return None;
            }
            let k = r.min(n - r);
            if k > 200 {
                return None;
            }
            let mut acc: u128 = 1;
            for i in 1..=k {
                let num = (n - k + i) as u128;
                let den = i as u128;
                let g = gcd_u128(acc, den);
                let den_r = den / g;
                let num_r = num / den_r;
                acc = (acc / g).checked_mul(num_r)?;
            }
            Some(ExactVal::from_rat(Rat::from_i128(i128::try_from(acc).ok()?)))
        }
        Expr::Npr(a, b) => {
            let n = eval_nonneg_int(a, env, bindings, depth + 1)?;
            let r = eval_nonneg_int(b, env, bindings, depth + 1)?;
            if r > n || r > 20 {
                return None;
            }
            let mut acc: u128 = 1;
            for i in 0..r {
                acc = acc.checked_mul((n - i) as u128)?;
            }
            Some(ExactVal::from_rat(Rat::from_i128(i128::try_from(acc).ok()?)))
        }
        Expr::Factorial(a) => {
            let n = eval_nonneg_int(a, env, bindings, depth + 1)?;
            if n > 20 {
                return None;
            }
            let mut acc: i128 = 1;
            for i in 2..=n {
                acc = acc.checked_mul(i as i128)?;
            }
            Some(ExactVal::from_rat(Rat::from_i128(acc)))
        }
        Expr::Polar(r_expr, theta_expr) => {
            let r = eval_exact_expr(r_expr, env, bindings, depth + 1)?.is_pure_real_quad()?;
            let theta = eval_exact_expr(theta_expr, env, bindings, depth + 1)?;
            let turns = angle_to_turns(&theta, env.angle_mode)?;
            let (sin_t, cos_t) = sin_cos_from_turns(turns)?;
            Some(ExactVal::Quad(ExactComplex {
                re: r.checked_mul(cos_t)?,
                im: r.checked_mul(sin_t)?,
            }))
        }
        Expr::Pow(base, exp) => {
            // Euler's identity: e^(q * π * i) in CMPLX mode for notable angles
            if matches!(base.as_ref(), Expr::Const(ConstKind::EulerE)) {
                let ev = eval_exact_expr(exp, env, bindings, depth + 1)?;
                if ev.is_zero() {
                    return Some(ExactVal::one());
                }
                if env.cmplx_mode {
                    if let ExactVal::PiMul { re, im } = ev {
                        if re.is_zero() && !im.is_zero() {
                            let turns = im.checked_div(Rat::from_i128(2))?;
                            let (sin_t, cos_t) = sin_cos_from_turns(turns)?;
                            return Some(ExactVal::Quad(ExactComplex {
                                re: cos_t,
                                im: sin_t,
                            }));
                        }
                    }
                }
                return None;
            }
            let bv = eval_exact_expr(base, env, bindings, depth + 1)?;
            let ev = eval_exact_expr(exp, env, bindings, depth + 1)?.is_pure_real_rat()?;
            if ev.den == 1 {
                let n = i32::try_from(ev.num).ok()?;
                return match bv {
                    ExactVal::Quad(z) => Some(ExactVal::Quad(z.checked_pow_int(n)?)),
                    ExactVal::PiMul { .. } => match n {
                        0 => Some(ExactVal::one()),
                        1 => Some(bv),
                        _ => None,
                    },
                };
            }
            let m = i32::try_from(ev.num).ok()?;
            let n = u32::try_from(ev.den).ok()?;
            if n == 2 {
                let ExactVal::Quad(z) = bv else {
                    return None;
                };
                let rt = z.sqrt_exact(env.cmplx_mode)?;
                return Some(ExactVal::Quad(rt.checked_pow_int(m)?));
            }
            if (3..=10).contains(&n) {
                let r = bv.is_pure_real_rat()?;
                let rt = nth_root_rat(r, n)?;
                return Some(ExactVal::from_rat(rt.checked_pow(m)?));
            }
            None
        }
        Expr::Sqrt(body_expr) => {
            let body = eval_exact_expr(body_expr, env, bindings, depth + 1)?;
            let ExactVal::Quad(z) = body else {
                return None;
            };
            Some(ExactVal::Quad(z.sqrt_exact(env.cmplx_mode)?))
        }
        Expr::NthRoot(idx_expr, body_expr) => {
            let idx = eval_exact_expr(idx_expr, env, bindings, depth + 1)?.is_pure_real_rat()?;
            if idx.den != 1 {
                return None;
            }
            let n = u32::try_from(idx.num).ok()?;
            let body = eval_exact_expr(body_expr, env, bindings, depth + 1)?;
            if n == 1 {
                return Some(body);
            }
            if n == 2 {
                let ExactVal::Quad(z) = body else {
                    return None;
                };
                return Some(ExactVal::Quad(z.sqrt_exact(env.cmplx_mode)?));
            }
            if (3..=10).contains(&n) {
                let r = body.is_pure_real_rat()?;
                return Some(ExactVal::from_rat(nth_root_rat(r, n)?));
            }
            None
        }
        Expr::Abs(inner) => {
            let ev = eval_exact_expr(inner, env, bindings, depth + 1)?;
            match ev {
                ExactVal::Quad(z) => Some(ExactVal::from_quad(z.abs_exact()?)),
                ExactVal::PiMul { re, im } if im.is_zero() => {
                    Some(ExactVal::pi_mul(Rat::new(re.num.checked_abs()?, re.den)?, Rat::ZERO))
                }
                ExactVal::PiMul { re, im } if re.is_zero() => {
                    Some(ExactVal::pi_mul(Rat::new(im.num.checked_abs()?, im.den)?, Rat::ZERO))
                }
                ExactVal::PiMul { re, im } => {
                    let norm_sq = re.checked_mul(re)?.checked_add(im.checked_mul(im)?)?;
                    let mag = rat_exact_sqrt(norm_sq)?;
                    Some(ExactVal::pi_mul(mag, Rat::ZERO))
                }
            }
        }
        Expr::Func(f, arg) => {
            let av = eval_exact_expr(arg, env, bindings, depth + 1)?;
            match f {
                FuncKind::Sin => {
                    let turns = angle_to_turns(&av, env.angle_mode)?;
                    let (s, _) = sin_cos_from_turns(turns)?;
                    Some(ExactVal::from_quad(s))
                }
                FuncKind::Cos => {
                    let turns = angle_to_turns(&av, env.angle_mode)?;
                    let (_, c) = sin_cos_from_turns(turns)?;
                    Some(ExactVal::from_quad(c))
                }
                FuncKind::Tan => {
                    let turns = angle_to_turns(&av, env.angle_mode)?;
                    Some(ExactVal::from_quad(tan_from_turns(turns)?))
                }
                FuncKind::Asin => {
                    let q = av.is_pure_real_quad()?;
                    turns_to_angle_val(asin_turns_from_quad(q)?, env.angle_mode)
                }
                FuncKind::Acos => {
                    let q = av.is_pure_real_quad()?;
                    turns_to_angle_val(acos_turns_from_quad(q)?, env.angle_mode)
                }
                FuncKind::Atan => {
                    let q = av.is_pure_real_quad()?;
                    turns_to_angle_val(atan_turns_from_quad(q)?, env.angle_mode)
                }
                FuncKind::Arg => turns_to_angle_val(arg_turns_exact(&av)?, env.angle_mode),
                FuncKind::Conj => match av {
                    ExactVal::Quad(z) => Some(ExactVal::Quad(z.conj()?)),
                    ExactVal::PiMul { re, im } => Some(ExactVal::pi_mul(re, im.checked_neg()?)),
                },
                FuncKind::RealPart => match av {
                    ExactVal::Quad(z) => Some(ExactVal::from_quad(z.re)),
                    ExactVal::PiMul { re, .. } => Some(ExactVal::pi_mul(re, Rat::ZERO)),
                },
                FuncKind::ImagPart => match av {
                    ExactVal::Quad(z) => Some(ExactVal::from_quad(z.im)),
                    ExactVal::PiMul { im, .. } => Some(ExactVal::pi_mul(im, Rat::ZERO)),
                },
                FuncKind::Log
                | FuncKind::Ln
                | FuncKind::Sinh
                | FuncKind::Cosh
                | FuncKind::Tanh
                | FuncKind::Asinh
                | FuncKind::Acosh
                | FuncKind::Atanh => None,
            }
        }
        Expr::Sum(body, lo_expr, hi_expr) | Expr::Prod(body, lo_expr, hi_expr) => {
            let is_sum = matches!(expr, Expr::Sum(_, _, _));
            let lo = eval_i64_int(lo_expr, env, bindings, depth + 1)?;
            let hi = eval_i64_int(hi_expr, env, bindings, depth + 1)?;
            if hi < lo {
                return Some(if is_sum { ExactVal::zero() } else { ExactVal::one() });
            }
            if hi.checked_sub(lo).is_none_or(|d| d >= 200) {
                return None;
            }
            let mut acc = if is_sum { ExactVal::zero() } else { ExactVal::one() };
            let mut local_bindings: Vec<(VarKind, ExactVal)> =
                Vec::with_capacity(bindings.len() + 1);
            for k in lo..=hi {
                if env.is_cancelled() {
                    return None;
                }
                local_bindings.clear();
                for (bv, val) in bindings {
                    if *bv != VarKind::X {
                        local_bindings.push((*bv, val.clone()));
                    }
                }
                local_bindings.push((VarKind::X, ExactVal::from_rat(Rat::from_i128(k as i128))));
                let term = eval_exact_expr(body, env, &local_bindings, depth + 1)?;
                acc = if is_sum {
                    acc.checked_add(&term)?
                } else {
                    acc.checked_mul(&term)?
                };
            }
            Some(acc)
        }
        Expr::LogN(_, _) | Expr::Deriv(_, _) | Expr::Integ(_, _, _) => None,
    }
}

fn eval_i64_int(
    expr: &Expr,
    env: &EvalEnv<'_>,
    bindings: &[(VarKind, ExactVal)],
    depth: usize,
) -> Option<i64> {
    let r = eval_exact_expr(expr, env, bindings, depth)?.is_pure_real_rat()?;
    if r.den != 1 {
        return None;
    }
    i64::try_from(r.num).ok()
}

fn eval_nonneg_int(
    expr: &Expr,
    env: &EvalEnv<'_>,
    bindings: &[(VarKind, ExactVal)],
    depth: usize,
) -> Option<u64> {
    let n = eval_i64_int(expr, env, bindings, depth)?;
    if n < 0 { None } else { Some(n as u64) }
}

// ---------------------------------------------------------------------------
// Exact 2D Formatting (Rectangular & Polar)
// ---------------------------------------------------------------------------

fn build_sqrt_nodes(abs_k: u128, r: i128) -> (Vec<OutputNode>, String) {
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

/// Formats a positive `QuadRat` (magnitude) into `(nodes, copy_text, is_symbolic_frac)`.
fn format_quad_abs(q: QuadRat, allow_denom_radicals: bool) -> Option<(Vec<OutputNode>, String, bool)> {
    if !q.is_displayable() {
        return None;
    }
    if q.is_zero() {
        return Some((vec![OutputNode::Text("0".to_string())], "0".to_string(), false));
    }
    if q.b.is_zero() {
        let abs_p = q.a.num.unsigned_abs().to_string();
        if q.a.den == 1 {
            return Some((vec![OutputNode::Text(abs_p.clone())], abs_p, false));
        }
        let qs = q.a.den.to_string();
        let copy = format!("{}/{}", abs_p, qs);
        let nodes = vec![OutputNode::Frac {
            num: vec![OutputNode::Text(abs_p)],
            den: vec![OutputNode::Text(qs)],
        }];
        return Some((nodes, copy, true));
    }

    let (p, k, den) = q.to_common_triple()?;
    if p == 0 {
        if den > 1 && q.r > 1 && allow_denom_radicals && den.unsigned_abs().is_multiple_of(q.r.unsigned_abs()) {
            let d_prime = den / q.r;
            let abs_k = k.unsigned_abs().to_string();
            let (den_nodes, den_copy) = build_sqrt_nodes(d_prime as u128, q.r);
            let copy = if d_prime == 1 {
                format!("{}/{}", abs_k, den_copy)
            } else {
                format!("{}/({})", abs_k, den_copy)
            };
            let nodes = vec![OutputNode::Frac {
                num: vec![OutputNode::Text(abs_k)],
                den: den_nodes,
            }];
            return Some((nodes, copy, true));
        }
        let (rad_nodes, rad_copy) = build_sqrt_nodes(k.unsigned_abs(), q.r);
        if den == 1 {
            return Some((rad_nodes, rad_copy, true));
        }
        let qs = den.to_string();
        let copy = format!("{}/{}", rad_copy, qs);
        let nodes = vec![OutputNode::Frac {
            num: rad_nodes,
            den: vec![OutputNode::Text(qs)],
        }];
        return Some((nodes, copy, true));
    }

    let (mut num_nodes, mut num_copy) = (Vec::new(), String::new());
    let ps = p.unsigned_abs().to_string();
    if p < 0 {
        num_nodes.push(OutputNode::Op("−".to_string()));
        num_copy.push('-');
    }
    num_nodes.push(OutputNode::Text(ps.clone()));
    num_copy.push_str(&ps);

    if k > 0 {
        num_nodes.push(OutputNode::Op("+".to_string()));
        num_copy.push('+');
    } else {
        num_nodes.push(OutputNode::Op("−".to_string()));
        num_copy.push('-');
    }
    let (rad_nodes, rad_copy) = build_sqrt_nodes(k.unsigned_abs(), q.r);
    num_nodes.extend(rad_nodes);
    num_copy.push_str(&rad_copy);

    if den == 1 {
        Some((num_nodes, num_copy, true))
    } else {
        let qs = den.to_string();
        let copy = format!("({})/{}", num_copy, qs);
        let nodes = vec![OutputNode::Frac {
            num: num_nodes,
            den: vec![OutputNode::Text(qs)],
        }];
        Some((nodes, copy, true))
    }
}

fn format_signed_quad(q: QuadRat, allow_denom_radicals: bool) -> Option<(Vec<OutputNode>, String, bool)> {
    if q.is_zero() {
        return Some((vec![OutputNode::Text("0".to_string())], "0".to_string(), false));
    }
    if q.b.is_zero() {
        let neg = q.a.num < 0;
        let abs_q = QuadRat::from_rat(Rat::new(q.a.num.unsigned_abs() as i128, q.a.den)?);
        let (mut nodes, copy, sym) = format_quad_abs(abs_q, allow_denom_radicals)?;
        if neg {
            nodes.insert(0, OutputNode::Op("−".to_string()));
            return Some((nodes, format!("-{}", copy), sym));
        }
        return Some((nodes, copy, sym));
    }
    let (p, k, den) = q.to_common_triple()?;
    if p == 0 {
        let neg = k < 0;
        if den > 1 && q.r > 1 && allow_denom_radicals && den.unsigned_abs().is_multiple_of(q.r.unsigned_abs()) {
            let d_prime = den / q.r;
            let abs_k = k.unsigned_abs().to_string();
            let (den_nodes, den_copy) = build_sqrt_nodes(d_prime as u128, q.r);
            let mut out_nodes = Vec::new();
            let sign = if neg {
                out_nodes.push(OutputNode::Op("−".to_string()));
                "-"
            } else {
                ""
            };
            let full_copy = if d_prime == 1 {
                format!("{}{}/{}", sign, abs_k, den_copy)
            } else {
                format!("{}{}/({})", sign, abs_k, den_copy)
            };
            out_nodes.push(OutputNode::Frac {
                num: vec![OutputNode::Text(abs_k)],
                den: den_nodes,
            });
            return Some((out_nodes, full_copy, true));
        }
        let (mut nodes, copy) = build_sqrt_nodes(k.unsigned_abs(), q.r);
        if den == 1 {
            if neg {
                nodes.insert(0, OutputNode::Op("−".to_string()));
                return Some((nodes, format!("-{}", copy), true));
            }
            return Some((nodes, copy, true));
        }
        let qs = den.to_string();
        let f_nodes = vec![OutputNode::Frac {
            num: nodes,
            den: vec![OutputNode::Text(qs.clone())],
        }];
        let mut out_nodes = Vec::new();
        let full_copy = if neg {
            out_nodes.push(OutputNode::Op("−".to_string()));
            format!("-{}/{}", copy, qs)
        } else {
            format!("{}/{}", copy, qs)
        };
        out_nodes.extend(f_nodes);
        return Some((out_nodes, full_copy, true));
    }

    // Factor out overall minus when p < 0 and k < 0 for cleaner display
    if p < 0 && k < 0 && den > 1 {
        let pos = q.checked_neg()?;
        let (mut nodes, copy, _) = format_quad_abs(pos, allow_denom_radicals)?;
        nodes.insert(0, OutputNode::Op("−".to_string()));
        return Some((nodes, format!("-{}", copy), true));
    }
    format_quad_abs(q, allow_denom_radicals)
}

fn format_imag_part_abs(im: QuadRat, allow_denom_radicals: bool) -> Option<(Vec<OutputNode>, String, bool)> {
    let abs_im = im.to_abs()?;
    if abs_im == QuadRat::ONE {
        return Some((vec![OutputNode::Var("i".to_string())], "i".to_string(), false));
    }
    if abs_im.b.is_zero() {
        let abs_p = abs_im.a.num.unsigned_abs().to_string();
        if abs_im.a.den == 1 {
            return Some((
                vec![OutputNode::Text(abs_p.clone()), OutputNode::Var("i".to_string())],
                format!("{}i", abs_p),
                false,
            ));
        }
        let qs = abs_im.a.den.to_string();
        return Some((
            vec![
                OutputNode::Frac {
                    num: vec![OutputNode::Text(abs_p.clone())],
                    den: vec![OutputNode::Text(qs.clone())],
                },
                OutputNode::Var("i".to_string()),
            ],
            format!("{}/{}i", abs_p, qs),
            true,
        ));
    }

    let (p, k, den) = abs_im.to_common_triple()?;
    if p == 0 {
        if den > 1 && abs_im.r > 1 && allow_denom_radicals && den.unsigned_abs().is_multiple_of(abs_im.r.unsigned_abs()) {
            let d_prime = den / abs_im.r;
            let abs_k = k.unsigned_abs().to_string();
            let (den_nodes, den_copy) = build_sqrt_nodes(d_prime as u128, abs_im.r);
            let copy = if d_prime == 1 {
                format!("{}/{}i", abs_k, den_copy)
            } else {
                format!("{}/({})i", abs_k, den_copy)
            };
            return Some((
                vec![
                    OutputNode::Frac {
                        num: vec![OutputNode::Text(abs_k)],
                        den: den_nodes,
                    },
                    OutputNode::Var("i".to_string()),
                ],
                copy,
                true,
            ));
        }
        let (mut rad_nodes, rad_copy) = build_sqrt_nodes(k.unsigned_abs(), abs_im.r);
        if den == 1 {
            rad_nodes.push(OutputNode::Var("i".to_string()));
            return Some((rad_nodes, format!("{}i", rad_copy), true));
        }
        let qs = den.to_string();
        return Some((
            vec![
                OutputNode::Frac {
                    num: rad_nodes,
                    den: vec![OutputNode::Text(qs.clone())],
                },
                OutputNode::Var("i".to_string()),
            ],
            format!("{}/{}i", rad_copy, qs),
            true,
        ));
    }

    let (nodes, copy, _) = format_quad_abs(abs_im, allow_denom_radicals)?;
    if den == 1 {
        let mut out = vec![OutputNode::Text("(".to_string())];
        out.extend(nodes);
        out.push(OutputNode::Text(")".to_string()));
        out.push(OutputNode::Var("i".to_string()));
        Some((out, format!("({})i", copy), true))
    } else {
        let mut out = nodes;
        out.push(OutputNode::Var("i".to_string()));
        Some((out, format!("{}i", copy), true))
    }
}

fn format_pi_coeff_abs(r: Rat, with_i: bool) -> Option<(Vec<OutputNode>, String)> {
    let abs_p = r.num.unsigned_abs();
    let pi_node = OutputNode::Const {
        text: "π".to_string(),
        italic: true,
    };
    let mut num_nodes = Vec::new();
    let mut num_copy = String::new();
    if abs_p != 1 {
        let ps = abs_p.to_string();
        num_nodes.push(OutputNode::Text(ps.clone()));
        num_copy.push_str(&ps);
    }
    num_nodes.push(pi_node);
    num_copy.push('π');

    if r.den == 1 {
        if with_i {
            num_nodes.push(OutputNode::Var("i".to_string()));
            num_copy.push('i');
        }
        Some((num_nodes, num_copy))
    } else {
        let qs = r.den.to_string();
        let mut nodes = vec![OutputNode::Frac {
            num: num_nodes,
            den: vec![OutputNode::Text(qs.clone())],
        }];
        let mut copy = format!("{}/{}", num_copy, qs);
        if with_i {
            nodes.push(OutputNode::Var("i".to_string()));
            copy.push('i');
        }
        Some((nodes, copy))
    }
}

pub fn format_exact_val(
    val: &ExactVal,
    _allow_newline: bool,
    allow_denom_radicals: bool,
) -> Option<FormattedOutput> {
    if !val.is_displayable() {
        return None;
    }
    match val {
        ExactVal::Quad(z) => {
            if z.im.is_zero() {
                let (nodes, copy, sym) = format_signed_quad(z.re, allow_denom_radicals)?;
                return Some(FormattedOutput::from_nodes(nodes, copy, sym));
            }
            if z.re.is_zero() {
                let neg = z.im.sign_f64() < 0;
                let (mut nodes, copy, sym) = format_imag_part_abs(z.im, allow_denom_radicals)?;
                if neg {
                    nodes.insert(0, OutputNode::Op("−".to_string()));
                    return Some(FormattedOutput::from_nodes(nodes, format!("-{}", copy), sym));
                }
                return Some(FormattedOutput::from_nodes(nodes, copy, sym));
            }
            let (mut nodes, mut copy, sym_re) = format_signed_quad(z.re, allow_denom_radicals)?;
            let im_neg = z.im.sign_f64() < 0;
            let (im_nodes, im_copy, sym_im) = format_imag_part_abs(z.im, allow_denom_radicals)?;
            if im_neg {
                nodes.push(OutputNode::Op("−".to_string()));
                copy.push('-');
            } else {
                nodes.push(OutputNode::Op("+".to_string()));
                copy.push('+');
            }
            nodes.extend(im_nodes);
            copy.push_str(&im_copy);
            Some(FormattedOutput::from_nodes(nodes, copy, sym_re || sym_im))
        }
        ExactVal::PiMul { re, im } => {
            if re.is_zero() && im.is_zero() {
                return Some(FormattedOutput::from_nodes(
                    vec![OutputNode::Text("0".to_string())],
                    "0".to_string(),
                    false,
                ));
            }
            let mut nodes = Vec::new();
            let mut copy = String::new();
            if !re.is_zero() {
                let (rn, rc) = format_pi_coeff_abs(*re, false)?;
                if re.num < 0 {
                    nodes.push(OutputNode::Op("−".to_string()));
                    copy.push('-');
                }
                nodes.extend(rn);
                copy.push_str(&rc);
            }
            if !im.is_zero() {
                let (inodes, ic) = format_pi_coeff_abs(*im, true)?;
                if !re.is_zero() {
                    if im.num < 0 {
                        nodes.push(OutputNode::Op("−".to_string()));
                        copy.push('-');
                    } else {
                        nodes.push(OutputNode::Op("+".to_string()));
                        copy.push('+');
                    }
                } else if im.num < 0 {
                    nodes.push(OutputNode::Op("−".to_string()));
                    copy.push('-');
                }
                nodes.extend(inodes);
                copy.push_str(&ic);
            }
            Some(FormattedOutput::from_nodes(nodes, copy, true))
        }
    }
}

pub fn format_polar_exact(
    val: &ExactVal,
    angle_mode: AngleMode,
    allow_denom_radicals: bool,
) -> Option<FormattedOutput> {
    if val.is_zero() {
        return None;
    }
    let r_val = match val {
        ExactVal::Quad(z) => ExactVal::from_quad(z.abs_exact()?),
        ExactVal::PiMul { re, im } if im.is_zero() => {
            ExactVal::pi_mul(Rat::new(re.num.checked_abs()?, re.den)?, Rat::ZERO)
        }
        ExactVal::PiMul { re, im } if re.is_zero() => {
            ExactVal::pi_mul(Rat::new(im.num.checked_abs()?, im.den)?, Rat::ZERO)
        }
        ExactVal::PiMul { re, im } => {
            let norm_sq = re.checked_mul(*re)?.checked_add(im.checked_mul(*im)?)?;
            ExactVal::pi_mul(rat_exact_sqrt(norm_sq)?, Rat::ZERO)
        }
    };
    let turns = arg_turns_exact(val)?;
    let theta_val = turns_to_angle_val(turns, angle_mode)?;
    if !r_val.is_displayable() || !theta_val.is_displayable() {
        return None;
    }

    let r_fmt = format_exact_val(&r_val, false, allow_denom_radicals)?;
    let t_fmt = format_exact_val(&theta_val, false, allow_denom_radicals)?;
    let unit_str = match angle_mode {
        AngleMode::Deg => "°",
        AngleMode::Rad => " rad",
        AngleMode::Gra => " gra",
    };

    let mut nodes = Vec::with_capacity(r_fmt.nodes.len() + t_fmt.nodes.len() + 4);
    let r_copy = if exact_val_needs_parens(&r_val) {
        nodes.push(OutputNode::Text("(".to_string()));
        nodes.extend(r_fmt.nodes);
        nodes.push(OutputNode::Text(")".to_string()));
        format!("({})", r_fmt.copy_text)
    } else {
        nodes.extend(r_fmt.nodes);
        r_fmt.copy_text
    };
    nodes.push(OutputNode::Op("∠".to_string()));
    nodes.extend(t_fmt.nodes);
    nodes.push(OutputNode::Text(unit_str.to_string()));

    let copy_text = format!("{}∠{}{}", r_copy, t_fmt.copy_text, unit_str);
    Some(FormattedOutput::from_nodes(
        nodes,
        copy_text,
        r_fmt.is_fraction || t_fmt.is_fraction,
    ))
}

// ---------------------------------------------------------------------------
// Conversion from ExactVal (or Decimal) to Editable AST Nodes (Insert History)
// ---------------------------------------------------------------------------

fn push_uint_nodes(out: &mut Vec<Node>, n: u128) {
    for ch in n.to_string().chars() {
        out.push(Node::Digit(ch));
    }
}

fn push_rat_nodes(out: &mut Vec<Node>, r: Rat) {
    if r.num < 0 {
        out.push(Node::Op(OpKind::Minus));
    }
    if r.den == 1 {
        push_uint_nodes(out, r.num.unsigned_abs());
    } else {
        let mut num_nodes = Vec::new();
        push_uint_nodes(&mut num_nodes, r.num.unsigned_abs());
        let mut den_nodes = Vec::new();
        push_uint_nodes(&mut den_nodes, r.den as u128);
        out.push(Node::Frac {
            num: Slot::from_nodes(num_nodes),
            den: Slot::from_nodes(den_nodes),
        });
    }
}

fn push_quad_nodes(out: &mut Vec<Node>, q: QuadRat, allow_denom_radicals: bool) {
    if q.is_zero() {
        out.push(Node::Digit('0'));
        return;
    }
    if q.b.is_zero() {
        push_rat_nodes(out, q.a);
        return;
    }
    let Some((p, k, den)) = q.to_common_triple() else {
        return;
    };
    if p == 0 && den > 1 && q.r > 1 && allow_denom_radicals && den.unsigned_abs().is_multiple_of(q.r.unsigned_abs()) {
        if k < 0 {
            out.push(Node::Op(OpKind::Minus));
        }
        let d_prime = den / q.r;
        let mut num_nodes = Vec::new();
        push_uint_nodes(&mut num_nodes, k.unsigned_abs());
        let mut den_nodes = Vec::new();
        if d_prime > 1 {
            push_uint_nodes(&mut den_nodes, d_prime as u128);
        }
        let mut body = Vec::new();
        push_uint_nodes(&mut body, q.r as u128);
        den_nodes.push(Node::Sqrt {
            body: Slot::from_nodes(body),
        });
        out.push(Node::Frac {
            num: Slot::from_nodes(num_nodes),
            den: Slot::from_nodes(den_nodes),
        });
        return;
    }
    let mut num_nodes = Vec::new();
    if p != 0 {
        if p < 0 {
            num_nodes.push(Node::Op(OpKind::Minus));
        }
        push_uint_nodes(&mut num_nodes, p.unsigned_abs());
        num_nodes.push(Node::Op(if k > 0 { OpKind::Plus } else { OpKind::Minus }));
    } else if k < 0 {
        num_nodes.push(Node::Op(OpKind::Minus));
    }
    if k.unsigned_abs() != 1 {
        push_uint_nodes(&mut num_nodes, k.unsigned_abs());
    }
    let mut body = Vec::new();
    push_uint_nodes(&mut body, q.r as u128);
    num_nodes.push(Node::Sqrt {
        body: Slot::from_nodes(body),
    });

    if den == 1 {
        out.extend(num_nodes);
    } else {
        let mut den_nodes = Vec::new();
        push_uint_nodes(&mut den_nodes, den as u128);
        out.push(Node::Frac {
            num: Slot::from_nodes(num_nodes),
            den: Slot::from_nodes(den_nodes),
        });
    }
}

pub fn exact_val_needs_parens(val: &ExactVal) -> bool {
    match val {
        ExactVal::Quad(z) => {
            let has_both = !z.re.is_zero() && !z.im.is_zero();
            let neg_single = (z.im.is_zero() && z.re.sign_f64() < 0)
                || (z.re.is_zero() && z.im.sign_f64() < 0);
            let compound_re = !z.re.b.is_zero() && !z.re.a.is_zero() && z.re.to_common_triple().is_some_and(|(_, _, d)| d == 1);
            let compound_im = !z.im.b.is_zero() && !z.im.a.is_zero() && z.im.to_common_triple().is_some_and(|(_, _, d)| d == 1);
            has_both || neg_single || compound_re || compound_im
        }
        ExactVal::PiMul { re, im } => (!re.is_zero() && !im.is_zero()) || (im.is_zero() && re.num < 0) || (re.is_zero() && im.num < 0),
    }
}

pub fn exact_val_to_ast_nodes(val: &ExactVal, allow_denom_radicals: bool) -> Vec<Node> {
    let mut out = Vec::new();
    match val {
        ExactVal::Quad(z) => {
            if z.im.is_zero() {
                push_quad_nodes(&mut out, z.re, allow_denom_radicals);
                return out;
            }
            if !z.re.is_zero() {
                push_quad_nodes(&mut out, z.re, allow_denom_radicals);
                out.push(Node::Op(if z.im.sign_f64() < 0 {
                    OpKind::Minus
                } else {
                    OpKind::Plus
                }));
            } else if z.im.sign_f64() < 0 {
                out.push(Node::Op(OpKind::Minus));
            }
            if let Some(abs_im) = z.im.to_abs() {
                if abs_im == QuadRat::ONE {
                    out.push(Node::Var(VarKind::ImagI));
                } else {
                    let wrap = !abs_im.a.is_zero()
                        && !abs_im.b.is_zero()
                        && abs_im.to_common_triple().is_some_and(|(_, _, d)| d == 1);
                    if wrap {
                        out.push(Node::LParen);
                    }
                    push_quad_nodes(&mut out, abs_im, allow_denom_radicals);
                    if wrap {
                        out.push(Node::RParen);
                    }
                    out.push(Node::Var(VarKind::ImagI));
                }
            }
        }
        ExactVal::PiMul { re, im } => {
            if !re.is_zero() {
                push_pi_term_nodes(&mut out, *re, false);
            }
            if !im.is_zero() {
                if !re.is_zero() {
                    out.push(Node::Op(if im.num < 0 {
                        OpKind::Minus
                    } else {
                        OpKind::Plus
                    }));
                } else if im.num < 0 {
                    out.push(Node::Op(OpKind::Minus));
                }
                if let Some(abs_im) = Rat::new(im.num.unsigned_abs() as i128, im.den) {
                    push_pi_term_nodes(&mut out, abs_im, true);
                }
            }
        }
    }
    out
}

fn push_pi_term_nodes(out: &mut Vec<Node>, r: Rat, with_i: bool) {
    if r.num < 0 {
        out.push(Node::Op(OpKind::Minus));
    }
    let abs_p = r.num.unsigned_abs();
    let mut num = Vec::new();
    if abs_p != 1 {
        push_uint_nodes(&mut num, abs_p);
    }
    num.push(Node::Const(ConstKind::Pi));
    if r.den == 1 {
        out.extend(num);
    } else {
        let mut den = Vec::new();
        push_uint_nodes(&mut den, r.den as u128);
        out.push(Node::Frac {
            num: Slot::from_nodes(num),
            den: Slot::from_nodes(den),
        });
    }
    if with_i {
        out.push(Node::Var(VarKind::ImagI));
    }
}

pub fn plain_number_to_ast_nodes(text: &str) -> (Vec<Node>, bool) {
    let mut out = Vec::new();
    let mut needs_parens = false;
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '-' | '−' => {
                out.push(Node::Op(OpKind::Minus));
                needs_parens = true;
                i += 1;
            }
            '+' => {
                out.push(Node::Op(OpKind::Plus));
                needs_parens = true;
                i += 1;
            }
            '.' | ',' => {
                out.push(Node::DecimalPoint);
                i += 1;
            }
            'i' => {
                out.push(Node::Var(VarKind::ImagI));
                i += 1;
            }
            '×' => {
                // Handle ×10^exp
                if i + 3 < chars.len() && chars[i + 1] == '1' && chars[i + 2] == '0' && chars[i + 3] == '^' {
                    i += 4;
                    let mut exp_nodes = Vec::new();
                    if i < chars.len() && (chars[i] == '-' || chars[i] == '−') {
                        exp_nodes.push(Node::Op(OpKind::Minus));
                        i += 1;
                    }
                    while i < chars.len() && chars[i].is_ascii_digit() {
                        exp_nodes.push(Node::Digit(chars[i]));
                        i += 1;
                    }
                    out.push(Node::Pow10 {
                        exp: Slot::from_nodes(exp_nodes),
                    });
                } else {
                    out.push(Node::Op(OpKind::Mul));
                    i += 1;
                }
            }
            '/' => {
                out.push(Node::Op(OpKind::Div));
                needs_parens = true;
                i += 1;
            }
            c if c.is_ascii_digit() => {
                out.push(Node::Digit(c));
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }
    (out, needs_parens)
}

// ---------------------------------------------------------------------------
// 64-bit Prime Factorization (Trial Division + Miller-Rabin + Brent Rho)
// ---------------------------------------------------------------------------

pub fn factorizable_i64(val: Complex) -> Option<i64> {
    let clean = val.clean_tiny();
    if clean.im != 0.0 || !clean.re.is_finite() {
        return None;
    }
    let rounded = clean.re.round();
    if rounded.abs() > 1e11 {
        if clean.re.fract() != 0.0 {
            return None;
        }
    } else if (clean.re - rounded).abs() > (1e-12 * rounded.abs().max(1.0)).min(1e-6) {
        return None;
    }
    let abs = rounded.abs();
    if abs < 2.0 || abs > (MAX_FACT_ABS as f64) {
        return None;
    }
    Some(rounded as i64)
}

/// Returns `(sorted_prime_factors_with_exponents, is_prime)` for `|n| >= 2`.
pub fn factorize_i64(n: i64) -> Option<(Vec<(u64, u32)>, bool)> {
    let abs = n.unsigned_abs();
    if !(2..=MAX_FACT_ABS).contains(&abs) {
        return None;
    }
    let mut rem = abs;
    let mut raw: Vec<u64> = Vec::new();

    for p in [2u64, 3u64] {
        while rem.is_multiple_of(p) {
            raw.push(p);
            rem /= p;
        }
    }

    let mut d = 5u64;
    while d <= 100_000 && d.saturating_mul(d) <= rem {
        while rem.is_multiple_of(d) {
            raw.push(d);
            rem /= d;
        }
        let d2 = d + 2;
        while rem.is_multiple_of(d2) {
            raw.push(d2);
            rem /= d2;
        }
        d += 6;
    }

    if rem > 1 {
        pollard_collect(rem, &mut raw);
    }

    raw.sort_unstable();
    let mut grouped: Vec<(u64, u32)> = Vec::new();
    for p in raw {
        if let Some(last) = grouped.last_mut() {
            if last.0 == p {
                last.1 += 1;
                continue;
            }
        }
        grouped.push((p, 1));
    }
    let is_prime = grouped.len() == 1 && grouped[0].1 == 1;
    Some((grouped, is_prime))
}

fn mod_mul(a: u64, b: u64, m: u64) -> u64 {
    (((a as u128) * (b as u128)) % (m as u128)) as u64
}

fn mod_pow(mut base: u64, mut exp: u64, m: u64) -> u64 {
    let mut res = 1u64;
    base %= m;
    while exp > 0 {
        if exp & 1 == 1 {
            res = mod_mul(res, base, m);
        }
        base = mod_mul(base, base, m);
        exp >>= 1;
    }
    res
}

fn is_prime_u64(n: u64) -> bool {
    if n < 2 {
        return false;
    }
    for p in [2u64, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37] {
        if n == p {
            return true;
        }
        if n.is_multiple_of(p) {
            return false;
        }
    }
    let mut d = n - 1;
    let mut s = 0u32;
    while d.is_multiple_of(2) {
        d /= 2;
        s += 1;
    }
    for a in [2u64, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37] {
        let mut x = mod_pow(a % n, d, n);
        if x == 1 || x == n - 1 {
            continue;
        }
        let mut composite = true;
        for _ in 1..s {
            x = mod_mul(x, x, n);
            if x == n - 1 {
                composite = false;
                break;
            }
        }
        if composite {
            return false;
        }
    }
    true
}

fn pollard_brent(n: u64) -> u64 {
    if n.is_multiple_of(2) {
        return 2;
    }
    let mut c = 1u64;
    loop {
        let mut y = 2u64;
        let m = 128u64;
        let mut g = 1u64;
        let mut r = 1u64;
        let mut q = 1u64;
        let mut x = 0u64;
        let mut ys = 0u64;

        while g == 1 {
            x = y;
            for _ in 0..r {
                y = (mod_mul(y, y, n) + c) % n;
            }
            let mut k = 0u64;
            while k < r && g == 1 {
                ys = y;
                let lim = m.min(r - k);
                for _ in 0..lim {
                    y = (mod_mul(y, y, n) + c) % n;
                    let diff = x.abs_diff(y);
                    q = mod_mul(q, diff, n);
                }
                g = gcd_u128(q as u128, n as u128) as u64;
                k += lim;
            }
            r = r.saturating_mul(2);
        }
        if g == n {
            loop {
                ys = (mod_mul(ys, ys, n) + c) % n;
                g = gcd_u128(x.abs_diff(ys) as u128, n as u128) as u64;
                if g > 1 {
                    break;
                }
            }
        }
        if g != n {
            return g;
        }
        c += 1;
        if c > 1000 {
            return n;
        }
    }
}

fn pollard_collect(n: u64, out: &mut Vec<u64>) {
    if n <= 1 {
        return;
    }
    if is_prime_u64(n) {
        out.push(n);
        return;
    }
    let d = pollard_brent(n);
    if d == n {
        out.push(n);
        return;
    }
    pollard_collect(d, out);
    pollard_collect(n / d, out);
}

pub fn format_prime_factors(n: i64) -> Option<(FormattedOutput, bool)> {
    let (factors, is_prime) = factorize_i64(n)?;
    let mut nodes = Vec::new();
    let mut copy = String::new();
    if n < 0 {
        nodes.push(OutputNode::Op("−".to_string()));
        copy.push('-');
    }
    for (i, &(p, exp)) in factors.iter().enumerate() {
        if i > 0 {
            nodes.push(OutputNode::Op("×".to_string()));
            copy.push('×');
        }
        let ps = p.to_string();
        if exp == 1 {
            nodes.push(OutputNode::Text(ps.clone()));
            copy.push_str(&ps);
        } else {
            let es = exp.to_string();
            nodes.push(OutputNode::Pow {
                base: vec![OutputNode::Text(ps.clone())],
                exp: vec![OutputNode::Text(es.clone())],
            });
            copy.push_str(&ps);
            copy.push('^');
            copy.push_str(&es);
        }
    }
    Some((FormattedOutput::from_nodes(nodes, copy, true), is_prime))
}
