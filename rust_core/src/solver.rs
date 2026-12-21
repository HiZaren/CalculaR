//! Symbolic & numerical equation solver (degrees 0–4 + general transcendental)
//! and exact/floating-point `2×2`, `3×3`, `4×4` linear systems solver.
//!
//! Zero external crate dependencies (`std` only).

use std::cmp::Ordering;
use std::f64::consts::PI;

use crate::ast::{Node, Slot, VarKind};
use crate::complex::{Complex, MathError};
use crate::eval::{compile_nodes, eval_expr, eval_expr_vars, parse_text_expr, EvalEnv, Expr};
use crate::format::{
    format_complex_inline, format_system_copy_latex, format_system_copy_typst, FormatMode,
    FormattedOutput, OutputNode, RoundingMode,
};
use crate::json::{JsonValue, JsonWriter};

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
        if x.abs() < 1e-14 {
            return Some(Self::ZERO);
        }
        let abs = x.abs();
        let rounded = x.round();
        if abs <= 1e12 && (x - rounded).abs() <= 1e-12 * abs.max(1.0) {
            return Some(Self::from_i128(rounded as i128));
        }
        if abs > 1e9 || abs < 1e-9 {
            return None;
        }

        let neg = x < 0.0;
        let tol = 1e-12 * abs.max(1.0);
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

fn lcm_i128(a: i128, b: i128) -> Option<i128> {
    if a == 0 || b == 0 {
        return Some(0);
    }
    let aa = a.checked_abs()?;
    let bb = b.checked_abs()?;
    let g = gcd_u128(aa as u128, bb as u128) as i128;
    (aa / g).checked_mul(bb)
}

fn isqrt_u128(n: u128) -> u128 {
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
    while (x + 1).checked_mul(x + 1).map(|sq| sq <= n).unwrap_or(false) {
        x += 1;
    }
    while x.checked_mul(x).map(|sq| sq > n).unwrap_or(true) {
        x -= 1;
    }
    x
}

/// Factors positive `n = k^2 * r` with largest integer square factor `k` and square-free `r`.
fn extract_square_factor(n: i128) -> (i128, i128) {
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

    while rem % 4 == 0 {
        rem /= 4;
        k *= 2;
    }
    while rem % 9 == 0 {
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
        while rem % sq == 0 {
            rem /= sq;
            k *= p;
        }
        let p2 = p + 2;
        let sq2 = p2 * p2;
        if sq2 > rem {
            break;
        }
        while rem % sq2 == 0 {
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
// Symbolic Roots & Solved Equation Representation
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SymbolicRoot {
    /// Exact rational `p / q` (`q > 0`, `gcd(|p|, q) == 1`).
    Rational { p: i128, q: i128 },
    /// Exact real quadratic radical `(p + k*√r) / q` (`q > 0`, `r > 1`, `k != 0`).
    QuadReal { p: i128, k: i128, r: i128, q: i128 },
    /// Exact complex quadratic radical `(p + k*√r*i) / q` (`q > 0`, `r >= 1`, `k != 0`).
    QuadComplex { p: i128, k: i128, r: i128, q: i128 },
}

impl SymbolicRoot {
    pub fn from_rat(r: Rat) -> Self {
        SymbolicRoot::Rational { p: r.num, q: r.den }
    }

    pub fn format_exact(&self) -> Option<FormattedOutput> {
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
            "q" => Some(SymbolicRoot::Rational {
                p: parse_i128("p")?,
                q: parse_i128("q")?,
            }),
            "qr" => Some(SymbolicRoot::QuadReal {
                p: parse_i128("p")?,
                k: parse_i128("m")?,
                r: parse_i128("r")?,
                q: parse_i128("q")?,
            }),
            "qc" => Some(SymbolicRoot::QuadComplex {
                p: parse_i128("p")?,
                k: parse_i128("m")?,
                r: parse_i128("r")?,
                q: parse_i128("q")?,
            }),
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
        (vec![OutputNode::Text(ks.clone()), sqrt_node], format!("{}√{}", ks, rs))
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

#[derive(Clone, Debug)]
pub struct SolvedRoot {
    pub label: String,
    pub value: Complex,
    pub symbolic: Option<SymbolicRoot>,
    pub is_complex: bool,
}

impl SolvedRoot {
    pub fn format_exact(&self, rounding: RoundingMode, decimal_sep: &str) -> FormattedOutput {
        if let Some(ref sym) = self.symbolic {
            if let Some(out) = sym.format_exact() {
                return out;
            }
        }
        format_complex_inline(self.value, FormatMode::Fraction, rounding, decimal_sep)
    }

    pub fn format_decimal(&self, rounding: RoundingMode, decimal_sep: &str) -> FormattedOutput {
        format_complex_inline(self.value, FormatMode::Decimal, rounding, decimal_sep)
    }

    pub fn write_json(&self, w: &mut JsonWriter, rounding: RoundingMode, decimal_sep: &str) {
        let exact = self.format_exact(rounding, decimal_sep);
        let decimal = self.format_decimal(rounding, decimal_sep);
        let exact_export = self.format_exact(rounding, ".");
        let decimal_export = self.format_decimal(rounding, ".");
        let exact_latex = exact_export.latex_text();
        let exact_typst = exact_export.typst_text();
        let dec_latex = decimal_export.latex_text();
        let dec_typst = decimal_export.typst_text();
        w.obj(|w, first| {
            w.field_str("label", &self.label, first);
            w.push_key("exactSlot", first);
            exact.write_slot_json(w);
            w.push_key("decimalSlot", first);
            decimal.write_slot_json(w);
            w.field_str("exactCopyText", &exact.copy_text, first);
            w.field_str("decimalCopyText", &decimal.copy_text, first);
            w.field_str("exactCopyLatex", &exact_latex, first);
            w.field_str("exactCopyTypst", &exact_typst, first);
            w.field_str("decimalCopyLatex", &dec_latex, first);
            w.field_str("decimalCopyTypst", &dec_typst, first);
            w.field_bool("isComplex", self.is_complex, first);
        });
    }
}

#[derive(Clone, Debug)]
pub struct EquationSolution {
    pub roots: Vec<SolvedRoot>,
    pub note: String,
}

/// Builds a clean compact single-line summary `FormattedOutput` for history cards / `outputCopyText`.
pub fn format_equation_summary(
    roots: &[SolvedRoot],
    note: &str,
    use_exact: bool,
    rounding: RoundingMode,
    decimal_sep: &str,
) -> FormattedOutput {
    if roots.is_empty() {
        let msg = if note.is_empty() { "Sin solución" } else { note };
        return FormattedOutput::from_nodes(
            vec![OutputNode::Text(msg.to_string())],
            msg.to_string(),
            false,
        );
    }

    let mut nodes = Vec::new();
    let mut copy = String::new();
    let mut any_frac = false;

    for (i, r) in roots.iter().enumerate() {
        if i > 0 {
            nodes.push(OutputNode::Text(", ".to_string()));
            copy.push_str(", ");
        }
        nodes.push(OutputNode::Var(r.label.clone()));
        nodes.push(OutputNode::Op("=".to_string()));
        let fmt = if use_exact {
            r.format_exact(rounding, decimal_sep)
        } else {
            r.format_decimal(rounding, decimal_sep)
        };
        any_frac |= fmt.is_fraction;
        nodes.extend(fmt.nodes);
        copy.push_str(&r.label);
        copy.push_str(" = ");
        copy.push_str(&fmt.copy_text);
    }

    FormattedOutput::from_nodes(nodes, copy, any_frac)
}

fn assign_x_labels(roots: &mut [SolvedRoot]) {
    const SUBS: [&str; 6] = ["x₁", "x₂", "x₃", "x₄", "x₅", "x₆"];
    if roots.len() == 1 {
        roots[0].label = "x".to_string();
    } else {
        for (i, r) in roots.iter_mut().enumerate() {
            r.label = if i < SUBS.len() {
                SUBS[i].to_string()
            } else {
                format!("x{}", i + 1)
            };
        }
    }
}

// ---------------------------------------------------------------------------
// Polynomials & Rational-Function Extraction on Compiled `Expr`
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct PolyRat {
    coeffs: Vec<Rat>, // coeffs[i] * x^i, trimmed so last != 0 (empty = zero poly)
}

impl PolyRat {
    fn zero() -> Self {
        Self { coeffs: Vec::new() }
    }

    fn constant(c: Rat) -> Self {
        if c.is_zero() {
            Self::zero()
        } else {
            Self { coeffs: vec![c] }
        }
    }

    fn var_x() -> Self {
        Self {
            coeffs: vec![Rat::ZERO, Rat::ONE],
        }
    }

    fn trim(&mut self) {
        while self.coeffs.last().map(|c| c.is_zero()).unwrap_or(false) {
            self.coeffs.pop();
        }
    }

    fn is_zero(&self) -> bool {
        self.coeffs.is_empty()
    }

    fn degree(&self) -> usize {
        self.coeffs.len().saturating_sub(1)
    }

    fn neg(&self) -> Option<Self> {
        let mut coeffs = Vec::with_capacity(self.coeffs.len());
        for &c in &self.coeffs {
            coeffs.push(c.checked_neg()?);
        }
        Some(Self { coeffs })
    }

    fn add(&self, rhs: &Self) -> Option<Self> {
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

    fn sub(&self, rhs: &Self) -> Option<Self> {
        let neg_rhs = rhs.neg()?;
        self.add(&neg_rhs)
    }

    fn mul(&self, rhs: &Self) -> Option<Self> {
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

    fn pow(&self, exp: u32) -> Option<Self> {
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

    fn make_monic(&self) -> Option<Self> {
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

    fn div_rem(&self, divisor: &Self) -> Option<(Self, Self)> {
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

    fn gcd(&self, other: &Self) -> Option<Self> {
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
            b = r;
        }
        a.make_monic()
    }

    fn to_f64_poly(&self) -> Vec<f64> {
        self.coeffs.iter().map(|c| c.to_f64()).collect()
    }

    /// Scales rational polynomial to primitive integer coefficients with positive leading coefficient.
    fn to_primitive_ints(&self) -> Option<Vec<i128>> {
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

#[derive(Clone, Debug)]
struct RatFunc {
    num: PolyRat,
    den: PolyRat,
}

impl RatFunc {
    fn reduce(self) -> Option<Self> {
        if self.num.is_zero() {
            return Some(Self {
                num: PolyRat::zero(),
                den: PolyRat::constant(Rat::ONE),
            });
        }
        if self.den.degree() == 0 {
            // Divide num by scalar den
            let d0 = self.den.coeffs[0];
            let mut coeffs = Vec::with_capacity(self.num.coeffs.len());
            for &c in &self.num.coeffs {
                coeffs.push(c.checked_div(d0)?);
            }
            return Some(Self {
                num: PolyRat { coeffs },
                den: PolyRat::constant(Rat::ONE),
            });
        }
        if let Some(g) = self.num.gcd(&self.den) {
            if g.degree() > 0 {
                let (n2, _) = self.num.div_rem(&g)?;
                let (d2, _) = self.den.div_rem(&g)?;
                return Some(Self { num: n2, den: d2 });
            }
        }
        Some(self)
    }
}

#[derive(Clone, Debug)]
struct PolyF64 {
    coeffs: Vec<f64>,
}

impl PolyF64 {
    fn zero() -> Self {
        Self { coeffs: Vec::new() }
    }

    fn constant(c: f64) -> Self {
        if c.abs() < 1e-14 {
            Self::zero()
        } else {
            Self { coeffs: vec![c] }
        }
    }

    fn var_x() -> Self {
        Self {
            coeffs: vec![0.0, 1.0],
        }
    }

    fn trim(&mut self) {
        let max_c = self.coeffs.iter().fold(0.0f64, |m, &c| m.max(c.abs()));
        let eps = 1e-12 * max_c.max(1.0);
        while self.coeffs.last().map(|&c| c.abs() <= eps).unwrap_or(false) {
            self.coeffs.pop();
        }
    }

    fn is_zero(&self) -> bool {
        self.coeffs.is_empty()
    }

    fn degree(&self) -> usize {
        self.coeffs.len().saturating_sub(1)
    }

    fn neg(&self) -> Self {
        Self {
            coeffs: self.coeffs.iter().map(|&c| -c).collect(),
        }
    }

    fn add(&self, rhs: &Self) -> Self {
        let len = self.coeffs.len().max(rhs.coeffs.len());
        let mut coeffs = Vec::with_capacity(len);
        for i in 0..len {
            let a = self.coeffs.get(i).copied().unwrap_or(0.0);
            let b = rhs.coeffs.get(i).copied().unwrap_or(0.0);
            coeffs.push(a + b);
        }
        let mut p = Self { coeffs };
        p.trim();
        p
    }

    fn sub(&self, rhs: &Self) -> Self {
        self.add(&rhs.neg())
    }

    fn mul(&self, rhs: &Self) -> Option<Self> {
        if self.is_zero() || rhs.is_zero() {
            return Some(Self::zero());
        }
        let deg = self.degree() + rhs.degree();
        if deg > 12 {
            return None;
        }
        let mut coeffs = vec![0.0; deg + 1];
        for (i, &a) in self.coeffs.iter().enumerate() {
            for (j, &b) in rhs.coeffs.iter().enumerate() {
                coeffs[i + j] += a * b;
            }
        }
        if !coeffs.iter().all(|c| c.is_finite()) {
            return None;
        }
        let mut p = Self { coeffs };
        p.trim();
        Some(p)
    }

    fn pow(&self, exp: u32) -> Option<Self> {
        if exp == 0 {
            return Some(Self::constant(1.0));
        }
        if self.is_zero() {
            return Some(Self::zero());
        }
        if self.degree() * (exp as usize) > 12 {
            return None;
        }
        let mut acc = Self::constant(1.0);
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
}

#[derive(Clone, Debug)]
struct F64RatFunc {
    num: PolyF64,
    den: PolyF64,
}

enum ExtractErr {
    NotPoly,
    Calc,
}

fn expr_has_free_x(expr: &Expr) -> bool {
    match expr {
        Expr::Var(VarKind::X) => true,
        Expr::Num(_) | Expr::Var(_) => false,
        Expr::Neg(a) | Expr::Factorial(a) | Expr::Func(_, a) => expr_has_free_x(a),
        Expr::Add(a, b)
        | Expr::Sub(a, b)
        | Expr::Mul(a, b)
        | Expr::Div(a, b)
        | Expr::Pow(a, b)
        | Expr::NthRoot(a, b)
        | Expr::LogN(a, b) => expr_has_free_x(a) || expr_has_free_x(b),
        Expr::Deriv(_, at) => expr_has_free_x(at),
        Expr::Integ(_, lo, hi) => expr_has_free_x(lo) || expr_has_free_x(hi),
    }
}

/// Evaluates an `x`-free constant expression into an exact `Rat` if possible.
/// Propagates `Err(MathError::Calc)` on division by zero or invalid domain.
fn eval_const_exact_rat(expr: &Expr, env: &EvalEnv<'_>) -> Result<Option<Rat>, MathError> {
    match expr {
        Expr::Num(c) => {
            if !c.is_finite() {
                return Err(MathError::Calc);
            }
            if c.im != 0.0 {
                return Ok(None);
            }
            Ok(Rat::from_f64_exact(c.re))
        }
        Expr::Var(v) => {
            let c = env.vars.get(*v).clean_tiny();
            if c.im != 0.0 {
                return Ok(None);
            }
            Ok(Rat::from_f64_exact(c.re))
        }
        Expr::Neg(a) => Ok(eval_const_exact_rat(a, env)?.and_then(|r| r.checked_neg())),
        Expr::Add(a, b) => {
            let ra = eval_const_exact_rat(a, env)?;
            let rb = eval_const_exact_rat(b, env)?;
            Ok(ra.and_then(|x| rb.and_then(|y| x.checked_add(y))))
        }
        Expr::Sub(a, b) => {
            let ra = eval_const_exact_rat(a, env)?;
            let rb = eval_const_exact_rat(b, env)?;
            Ok(ra.and_then(|x| rb.and_then(|y| x.checked_sub(y))))
        }
        Expr::Mul(a, b) => {
            let ra = eval_const_exact_rat(a, env)?;
            let rb = eval_const_exact_rat(b, env)?;
            Ok(ra.and_then(|x| rb.and_then(|y| x.checked_mul(y))))
        }
        Expr::Div(a, b) => {
            let ra = eval_const_exact_rat(a, env)?;
            let rb = eval_const_exact_rat(b, env)?;
            if let Some(y) = rb {
                if y.is_zero() {
                    return Err(MathError::Calc);
                }
                return Ok(ra.and_then(|x| x.checked_div(y)));
            }
            // Fall through to check denominator is not zero in f64
            let vb = eval_expr(b, env, None)?.clean_tiny();
            if vb.re == 0.0 && vb.im == 0.0 {
                return Err(MathError::Calc);
            }
            Ok(None)
        }
        Expr::Pow(a, b) => {
            let ra = eval_const_exact_rat(a, env)?;
            let rb = eval_const_exact_rat(b, env)?;
            if let (Some(base), Some(exp)) = (ra, rb) {
                if exp.den == 1 && exp.num.unsigned_abs() <= 12 {
                    if base.is_zero() && exp.num < 0 {
                        return Err(MathError::Calc);
                    }
                    return Ok(base.checked_pow(exp.num as i32));
                }
            }
            let v = eval_expr(expr, env, None)?.clean_tiny();
            if v.im != 0.0 {
                return Ok(None);
            }
            Ok(Rat::from_f64_exact(v.re))
        }
        _ => {
            let v = eval_expr(expr, env, None)?.clean_tiny();
            if !v.is_finite() {
                return Err(MathError::Calc);
            }
            if v.im != 0.0 {
                return Ok(None);
            }
            Ok(Rat::from_f64_exact(v.re))
        }
    }
}

fn push_excluded_poly(excluded: &mut Vec<Vec<f64>>, coeffs: Vec<f64>) {
    if coeffs.len() <= 1 {
        return; // constant denominator never vanishes for x
    }
    let max_c = coeffs.iter().fold(0.0f64, |m, &c| m.max(c.abs()));
    if max_c <= 1e-14 {
        return;
    }
    let norm: Vec<f64> = coeffs.into_iter().map(|c| c / max_c).collect();
    excluded.push(norm);
}

fn extract_rat_func(
    expr: &Expr,
    env: &EvalEnv<'_>,
    excluded: &mut Vec<Vec<f64>>,
) -> Result<RatFunc, ExtractErr> {
    if !expr_has_free_x(expr) {
        let r = eval_const_exact_rat(expr, env)
            .map_err(|_| ExtractErr::Calc)?
            .ok_or(ExtractErr::NotPoly)?;
        return Ok(RatFunc {
            num: PolyRat::constant(r),
            den: PolyRat::constant(Rat::ONE),
        });
    }

    match expr {
        Expr::Var(VarKind::X) => Ok(RatFunc {
            num: PolyRat::var_x(),
            den: PolyRat::constant(Rat::ONE),
        }),
        Expr::Neg(a) => {
            let rf = extract_rat_func(a, env, excluded)?;
            Ok(RatFunc {
                num: rf.num.neg().ok_or(ExtractErr::NotPoly)?,
                den: rf.den,
            })
        }
        Expr::Add(a, b) => {
            let ra = extract_rat_func(a, env, excluded)?;
            let rb = extract_rat_func(b, env, excluded)?;
            let num = ra
                .num
                .mul(&rb.den)
                .ok_or(ExtractErr::NotPoly)?
                .add(&rb.num.mul(&ra.den).ok_or(ExtractErr::NotPoly)?)
                .ok_or(ExtractErr::NotPoly)?;
            let den = ra.den.mul(&rb.den).ok_or(ExtractErr::NotPoly)?;
            RatFunc { num, den }.reduce().ok_or(ExtractErr::NotPoly)
        }
        Expr::Sub(a, b) => {
            let ra = extract_rat_func(a, env, excluded)?;
            let rb = extract_rat_func(b, env, excluded)?;
            let num = ra
                .num
                .mul(&rb.den)
                .ok_or(ExtractErr::NotPoly)?
                .sub(&rb.num.mul(&ra.den).ok_or(ExtractErr::NotPoly)?)
                .ok_or(ExtractErr::NotPoly)?;
            let den = ra.den.mul(&rb.den).ok_or(ExtractErr::NotPoly)?;
            RatFunc { num, den }.reduce().ok_or(ExtractErr::NotPoly)
        }
        Expr::Mul(a, b) => {
            let ra = extract_rat_func(a, env, excluded)?;
            let rb = extract_rat_func(b, env, excluded)?;
            let num = ra.num.mul(&rb.num).ok_or(ExtractErr::NotPoly)?;
            let den = ra.den.mul(&rb.den).ok_or(ExtractErr::NotPoly)?;
            RatFunc { num, den }.reduce().ok_or(ExtractErr::NotPoly)
        }
        Expr::Div(a, b) => {
            let ra = extract_rat_func(a, env, excluded)?;
            let rb = extract_rat_func(b, env, excluded)?;
            if rb.num.is_zero() {
                return Err(ExtractErr::Calc);
            }
            push_excluded_poly(excluded, rb.num.to_f64_poly());
            let num = ra.num.mul(&rb.den).ok_or(ExtractErr::NotPoly)?;
            let den = ra.den.mul(&rb.num).ok_or(ExtractErr::NotPoly)?;
            RatFunc { num, den }.reduce().ok_or(ExtractErr::NotPoly)
        }
        Expr::Pow(base, exp) => {
            if expr_has_free_x(exp) {
                return Err(ExtractErr::NotPoly);
            }
            let e_val = eval_expr(exp, env, None).map_err(|_| ExtractErr::Calc)?.clean_tiny();
            if e_val.im != 0.0 || !e_val.re.is_finite() {
                return Err(ExtractErr::NotPoly);
            }
            let rounded = e_val.re.round();
            if (e_val.re - rounded).abs() > 1e-12 || rounded.abs() > 4.0 {
                return Err(ExtractErr::NotPoly);
            }
            let n = rounded as i32;
            let rb = extract_rat_func(base, env, excluded)?;
            if n == 0 {
                return Ok(RatFunc {
                    num: PolyRat::constant(Rat::ONE),
                    den: PolyRat::constant(Rat::ONE),
                });
            }
            if n > 0 {
                let num = rb.num.pow(n as u32).ok_or(ExtractErr::NotPoly)?;
                let den = rb.den.pow(n as u32).ok_or(ExtractErr::NotPoly)?;
                RatFunc { num, den }.reduce().ok_or(ExtractErr::NotPoly)
            } else {
                if rb.num.is_zero() {
                    return Err(ExtractErr::Calc);
                }
                push_excluded_poly(excluded, rb.num.to_f64_poly());
                let k = n.unsigned_abs();
                let num = rb.den.pow(k).ok_or(ExtractErr::NotPoly)?;
                let den = rb.num.pow(k).ok_or(ExtractErr::NotPoly)?;
                RatFunc { num, den }.reduce().ok_or(ExtractErr::NotPoly)
            }
        }
        _ => Err(ExtractErr::NotPoly),
    }
}

fn extract_f64_func(
    expr: &Expr,
    env: &EvalEnv<'_>,
    excluded: &mut Vec<Vec<f64>>,
) -> Result<F64RatFunc, ExtractErr> {
    if !expr_has_free_x(expr) {
        let v = eval_expr(expr, env, None).map_err(|_| ExtractErr::Calc)?.clean_tiny();
        if !v.is_finite() || v.im != 0.0 {
            return Err(ExtractErr::NotPoly);
        }
        return Ok(F64RatFunc {
            num: PolyF64::constant(v.re),
            den: PolyF64::constant(1.0),
        });
    }

    match expr {
        Expr::Var(VarKind::X) => Ok(F64RatFunc {
            num: PolyF64::var_x(),
            den: PolyF64::constant(1.0),
        }),
        Expr::Neg(a) => {
            let rf = extract_f64_func(a, env, excluded)?;
            Ok(F64RatFunc {
                num: rf.num.neg(),
                den: rf.den,
            })
        }
        Expr::Add(a, b) => {
            let ra = extract_f64_func(a, env, excluded)?;
            let rb = extract_f64_func(b, env, excluded)?;
            let num = ra
                .num
                .mul(&rb.den)
                .ok_or(ExtractErr::NotPoly)?
                .add(&rb.num.mul(&ra.den).ok_or(ExtractErr::NotPoly)?);
            let den = ra.den.mul(&rb.den).ok_or(ExtractErr::NotPoly)?;
            Ok(F64RatFunc { num, den })
        }
        Expr::Sub(a, b) => {
            let ra = extract_f64_func(a, env, excluded)?;
            let rb = extract_f64_func(b, env, excluded)?;
            let num = ra
                .num
                .mul(&rb.den)
                .ok_or(ExtractErr::NotPoly)?
                .sub(&rb.num.mul(&ra.den).ok_or(ExtractErr::NotPoly)?);
            let den = ra.den.mul(&rb.den).ok_or(ExtractErr::NotPoly)?;
            Ok(F64RatFunc { num, den })
        }
        Expr::Mul(a, b) => {
            let ra = extract_f64_func(a, env, excluded)?;
            let rb = extract_f64_func(b, env, excluded)?;
            let num = ra.num.mul(&rb.num).ok_or(ExtractErr::NotPoly)?;
            let den = ra.den.mul(&rb.den).ok_or(ExtractErr::NotPoly)?;
            Ok(F64RatFunc { num, den })
        }
        Expr::Div(a, b) => {
            let ra = extract_f64_func(a, env, excluded)?;
            let rb = extract_f64_func(b, env, excluded)?;
            if rb.num.is_zero() {
                return Err(ExtractErr::Calc);
            }
            push_excluded_poly(excluded, rb.num.coeffs.clone());
            let num = ra.num.mul(&rb.den).ok_or(ExtractErr::NotPoly)?;
            let den = ra.den.mul(&rb.num).ok_or(ExtractErr::NotPoly)?;
            Ok(F64RatFunc { num, den })
        }
        Expr::Pow(base, exp) => {
            if expr_has_free_x(exp) {
                return Err(ExtractErr::NotPoly);
            }
            let e_val = eval_expr(exp, env, None).map_err(|_| ExtractErr::Calc)?.clean_tiny();
            if e_val.im != 0.0 || !e_val.re.is_finite() {
                return Err(ExtractErr::NotPoly);
            }
            let rounded = e_val.re.round();
            if (e_val.re - rounded).abs() > 1e-12 || rounded.abs() > 4.0 {
                return Err(ExtractErr::NotPoly);
            }
            let n = rounded as i32;
            let rb = extract_f64_func(base, env, excluded)?;
            if n == 0 {
                return Ok(F64RatFunc {
                    num: PolyF64::constant(1.0),
                    den: PolyF64::constant(1.0),
                });
            }
            if n > 0 {
                let num = rb.num.pow(n as u32).ok_or(ExtractErr::NotPoly)?;
                let den = rb.den.pow(n as u32).ok_or(ExtractErr::NotPoly)?;
                Ok(F64RatFunc { num, den })
            } else {
                if rb.num.is_zero() {
                    return Err(ExtractErr::Calc);
                }
                push_excluded_poly(excluded, rb.num.coeffs.clone());
                let k = n.unsigned_abs();
                let num = rb.den.pow(k).ok_or(ExtractErr::NotPoly)?;
                let den = rb.num.pow(k).ok_or(ExtractErr::NotPoly)?;
                Ok(F64RatFunc { num, den })
            }
        }
        _ => Err(ExtractErr::NotPoly),
    }
}

fn eval_poly_complex(coeffs: &[f64], z: Complex) -> Complex {
    let mut acc = Complex::ZERO;
    for &c in coeffs.iter().rev() {
        let m = Complex::new(acc.re * z.re - acc.im * z.im, acc.re * z.im + acc.im * z.re);
        acc = Complex::new(m.re + c, m.im);
    }
    acc
}

fn eval_poly_deriv_complex(coeffs: &[f64], z: Complex) -> Complex {
    if coeffs.len() <= 1 {
        return Complex::ZERO;
    }
    let mut acc = Complex::ZERO;
    for i in (1..coeffs.len()).rev() {
        let c = coeffs[i] * (i as f64);
        let m = Complex::new(acc.re * z.re - acc.im * z.im, acc.re * z.im + acc.im * z.re);
        acc = Complex::new(m.re + c, m.im);
    }
    acc
}

fn is_excluded_root(z: Complex, excluded: &[Vec<f64>]) -> bool {
    for q in excluded {
        if eval_poly_complex(q, z).abs() < 1e-8 {
            return true;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Main Equation Solver Entry Point
// ---------------------------------------------------------------------------

/// Solves a root `Slot` equation (`LHS = RHS`, or `expr = 0` when free `x` has no `=`).
pub fn solve_equation(root: &Slot, env: &EvalEnv<'_>) -> Result<EquationSolution, MathError> {
    if root.nodes.is_empty() || root.has_sto() {
        return Err(MathError::Syntax);
    }

    let eq_positions: Vec<usize> = root
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| if matches!(n, Node::Eq) { Some(i) } else { None })
        .collect();

    if eq_positions.len() > 1 {
        return Err(MathError::Syntax);
    }

    let diff_expr = if let Some(&eq_idx) = eq_positions.first() {
        let lhs_nodes = &root.nodes[..eq_idx];
        let rhs_nodes = &root.nodes[eq_idx + 1..];
        if lhs_nodes.is_empty() || rhs_nodes.is_empty() {
            return Err(MathError::Syntax);
        }
        let lhs = compile_nodes(lhs_nodes, 0)?;
        let rhs = compile_nodes(rhs_nodes, 0)?;
        Expr::Sub(Box::new(lhs), Box::new(rhs))
    } else {
        compile_nodes(&root.nodes, 0)?
    };

    solve_1d_expr(&diff_expr, env)
}

fn solve_1d_expr(diff_expr: &Expr, env: &EvalEnv<'_>) -> Result<EquationSolution, MathError> {
    // 1. Try Exact Rational Polynomial / Rational Function extraction (degrees 0..=4)
    let mut excluded_rat = Vec::new();
    match extract_rat_func(diff_expr, env, &mut excluded_rat) {
        Ok(rf) => {
            if rf.num.is_zero() {
                return Ok(EquationSolution {
                    roots: Vec::new(),
                    note: "Infinitas soluciones (identidad)".to_string(),
                });
            }
            if rf.num.degree() <= 4 {
                return Ok(solve_poly_rat(&rf.num, &excluded_rat));
            }
        }
        Err(ExtractErr::Calc) => return Err(MathError::Calc),
        Err(ExtractErr::NotPoly) => {}
    }

    // 2. Try f64 Polynomial / Rational Function extraction (degrees 0..=4, irrational coeffs)
    let mut excluded_f64 = Vec::new();
    match extract_f64_func(diff_expr, env, &mut excluded_f64) {
        Ok(rf) => {
            if rf.num.is_zero() {
                return Ok(EquationSolution {
                    roots: Vec::new(),
                    note: "Infinitas soluciones (identidad)".to_string(),
                });
            }
            if rf.num.degree() <= 4 {
                return Ok(solve_poly_f64(&rf.num.coeffs, &excluded_f64));
            }
        }
        Err(ExtractErr::Calc) => return Err(MathError::Calc),
        Err(ExtractErr::NotPoly) => {}
    }

    // 3. General Numerical Solver (transcendental / higher-degree / radical equations)
    Ok(solve_general_numerical(diff_expr, env))
}

// ---------------------------------------------------------------------------
// Analytical & Exact Polynomial Solvers (Degrees 0..=4)
// ---------------------------------------------------------------------------

fn solve_poly_rat(poly: &PolyRat, excluded: &[Vec<f64>]) -> EquationSolution {
    if poly.is_zero() {
        return EquationSolution {
            roots: Vec::new(),
            note: "Infinitas soluciones (identidad)".to_string(),
        };
    }

    let deg = poly.degree();
    let (mut roots, mut note) = match deg {
        0 => (Vec::new(), "Sin solución".to_string()),
        1 => {
            let b = poly.coeffs[0];
            let a = poly.coeffs[1];
            if let Some(r) = b.checked_neg().and_then(|nb| nb.checked_div(a)) {
                (
                    vec![SolvedRoot {
                        label: String::new(),
                        value: Complex::real(r.to_f64()),
                        symbolic: Some(SymbolicRoot::from_rat(r)),
                        is_complex: false,
                    }],
                    String::new(),
                )
            } else {
                return solve_poly_f64(&poly.to_f64_poly(), excluded);
            }
        }
        2 => match solve_quadratic_exact(poly) {
            Some(res) => res,
            None => return solve_poly_f64(&poly.to_f64_poly(), excluded),
        },
        3 => solve_cubic_rat(poly),
        4 => solve_quartic_rat(poly),
        _ => return solve_poly_f64(&poly.to_f64_poly(), excluded),
    };

    finalize_poly_roots(&mut roots, &mut note, excluded);
    EquationSolution { roots, note }
}

fn solve_quadratic_exact(poly: &PolyRat) -> Option<(Vec<SolvedRoot>, String)> {
    let ints = poly.to_primitive_ints()?;
    if ints.len() != 3 {
        return None;
    }
    let c = ints[0];
    let b = ints[1];
    let a = ints[2]; // a > 0

    let b2 = b.checked_mul(b)?;
    let ac4 = a.checked_mul(c)?.checked_mul(4)?;
    let disc = b2.checked_sub(ac4)?;
    let two_a = a.checked_mul(2)?;
    let neg_b = b.checked_neg()?;

    if disc == 0 {
        let r = Rat::new(neg_b, two_a)?;
        return Some((
            vec![SolvedRoot {
                label: String::new(),
                value: Complex::real(r.to_f64()),
                symbolic: Some(SymbolicRoot::from_rat(r)),
                is_complex: false,
            }],
            "Raíz doble".to_string(),
        ));
    }

    if disc > 0 {
        let (k, r) = extract_square_factor(disc);
        if r == 1 {
            let r1 = Rat::new(neg_b.checked_sub(k)?, two_a)?;
            let r2 = Rat::new(neg_b.checked_add(k)?, two_a)?;
            let roots = vec![
                SolvedRoot {
                    label: String::new(),
                    value: Complex::real(r1.to_f64()),
                    symbolic: Some(SymbolicRoot::from_rat(r1)),
                    is_complex: false,
                },
                SolvedRoot {
                    label: String::new(),
                    value: Complex::real(r2.to_f64()),
                    symbolic: Some(SymbolicRoot::from_rat(r2)),
                    is_complex: false,
                },
            ];
            return Some((roots, String::new()));
        } else {
            let g = gcd_u128(
                neg_b.unsigned_abs(),
                gcd_u128(k.unsigned_abs(), two_a.unsigned_abs()),
            ) as i128;
            let p = neg_b / g;
            let kr = k / g;
            let q = two_a / g;
            let sqrt_r = (r as f64).sqrt();
            let v1 = ((p as f64) - (kr as f64) * sqrt_r) / (q as f64);
            let v2 = ((p as f64) + (kr as f64) * sqrt_r) / (q as f64);
            let roots = vec![
                SolvedRoot {
                    label: String::new(),
                    value: Complex::real(v1),
                    symbolic: Some(SymbolicRoot::QuadReal { p, k: -kr, r, q }),
                    is_complex: false,
                },
                SolvedRoot {
                    label: String::new(),
                    value: Complex::real(v2),
                    symbolic: Some(SymbolicRoot::QuadReal { p, k: kr, r, q }),
                    is_complex: false,
                },
            ];
            return Some((roots, String::new()));
        }
    }

    // disc < 0: ALWAYS emit exact complex conjugate roots!
    let abs_d = disc.checked_neg()?;
    let (k, r) = extract_square_factor(abs_d);
    let g = gcd_u128(
        neg_b.unsigned_abs(),
        gcd_u128(k.unsigned_abs(), two_a.unsigned_abs()),
    ) as i128;
    let p = neg_b / g;
    let kr = k / g;
    let q = two_a / g;
    let re = (p as f64) / (q as f64);
    let im = ((kr as f64) * (r as f64).sqrt()) / (q as f64);
    let roots = vec![
        SolvedRoot {
            label: String::new(),
            value: Complex::new(re, im),
            symbolic: Some(SymbolicRoot::QuadComplex { p, k: kr, r, q }),
            is_complex: true,
        },
        SolvedRoot {
            label: String::new(),
            value: Complex::new(re, -im),
            symbolic: Some(SymbolicRoot::QuadComplex { p, k: -kr, r, q }),
            is_complex: true,
        },
    ];
    Some((roots, "Raíces complejas".to_string()))
}

fn find_one_rational_root(poly: &PolyRat) -> Option<Rat> {
    let ints = poly.to_primitive_ints()?;
    if ints.len() < 2 {
        return None;
    }
    if ints[0] == 0 {
        return Some(Rat::ZERO);
    }
    let a0 = ints[0].unsigned_abs();
    let an = (*ints.last()?).unsigned_abs();
    if a0 > 1_000_000 || an > 1_000_000 {
        return None;
    }

    let p_divs = small_divisors(a0, 128);
    let q_divs = small_divisors(an, 64);
    let deg = ints.len() - 1;

    for &p in &p_divs {
        for &q in &q_divs {
            if gcd_u128(p, q) != 1 {
                continue;
            }
            for &sign in &[1i128, -1i128] {
                let ps = sign * (p as i128);
                let qs = q as i128;
                // Evaluate P(ps/qs) * qs^deg == 0 exactly in i128
                let mut ok = true;
                let mut sum: i128 = 0;
                let mut p_pow: i128 = 1;
                let mut q_pows = vec![1i128; deg + 1];
                for i in 1..=deg {
                    match q_pows[i - 1].checked_mul(qs) {
                        Some(v) => q_pows[i] = v,
                        None => {
                            ok = false;
                            break;
                        }
                    }
                }
                if !ok {
                    continue;
                }
                for (i, &c) in ints.iter().enumerate() {
                    let term = c
                        .checked_mul(p_pow)
                        .and_then(|v| v.checked_mul(q_pows[deg - i]));
                    match term.and_then(|t| sum.checked_add(t)) {
                        Some(s) => sum = s,
                        None => {
                            ok = false;
                            break;
                        }
                    }
                    if i < deg {
                        match p_pow.checked_mul(ps) {
                            Some(v) => p_pow = v,
                            None => {
                                ok = false;
                                break;
                            }
                        }
                    }
                }
                if ok && sum == 0 {
                    return Rat::new(ps, qs);
                }
            }
        }
    }
    None
}

fn small_divisors(n: u128, max_count: usize) -> Vec<u128> {
    let mut low = Vec::new();
    let mut high = Vec::new();
    let limit = isqrt_u128(n);
    let mut d = 1u128;
    while d <= limit {
        if n % d == 0 {
            low.push(d);
            if d * d != n {
                high.push(n / d);
            }
            if low.len() + high.len() >= max_count {
                break;
            }
        }
        d += 1;
    }
    high.reverse();
    low.extend(high);
    low
}

/// Synthetic division of `poly` by `(x - r)` in exact `Rat`.
fn synthetic_divide_rat(poly: &PolyRat, r: Rat) -> Option<PolyRat> {
    let deg = poly.degree();
    if deg == 0 {
        return None;
    }
    let mut q = vec![Rat::ZERO; deg];
    let mut carry = poly.coeffs[deg];
    q[deg - 1] = carry;
    for i in (1..deg).rev() {
        carry = poly.coeffs[i].checked_add(carry.checked_mul(r)?)?;
        q[i - 1] = carry;
    }
    let mut res = PolyRat { coeffs: q };
    res.trim();
    Some(res)
}

fn solve_cubic_rat(poly: &PolyRat) -> (Vec<SolvedRoot>, String) {
    if let Some(r0) = find_one_rational_root(poly) {
        if let Some(quad) = synthetic_divide_rat(poly, r0) {
            if quad.degree() == 2 {
                if let Some((mut q_roots, _)) = solve_quadratic_exact(&quad) {
                    q_roots.push(SolvedRoot {
                        label: String::new(),
                        value: Complex::real(r0.to_f64()),
                        symbolic: Some(SymbolicRoot::from_rat(r0)),
                        is_complex: false,
                    });
                    return (q_roots, String::new());
                }
            }
        }
    }
    let (roots, note) = solve_cubic_f64_raw(&poly.to_f64_poly());
    (roots, note)
}

fn solve_quartic_rat(poly: &PolyRat) -> (Vec<SolvedRoot>, String) {
    // 1. Biquadratic fast-path: a4*x^4 + a2*x^2 + a0 = 0
    if poly.coeffs.len() == 5 && poly.coeffs[1].is_zero() && poly.coeffs[3].is_zero() {
        let u_poly = PolyRat {
            coeffs: vec![poly.coeffs[0], poly.coeffs[2], poly.coeffs[4]],
        };
        if let Some((u_roots, _)) = solve_quadratic_exact(&u_poly) {
            let mut roots = Vec::new();
            for ur in u_roots {
                if let Some(SymbolicRoot::Rational { p, q }) = ur.symbolic {
                    if p == 0 {
                        roots.push(SolvedRoot {
                            label: String::new(),
                            value: Complex::ZERO,
                            symbolic: Some(SymbolicRoot::Rational { p: 0, q: 1 }),
                            is_complex: false,
                        });
                    } else if p > 0 {
                        if let Some(pq) = p.checked_mul(q) {
                            let (k, r) = extract_square_factor(pq);
                            let g = gcd_u128(k.unsigned_abs(), q.unsigned_abs()) as i128;
                            let kr = k / g;
                            let qr = q / g;
                            let val = ((kr as f64) * (r as f64).sqrt()) / (qr as f64);
                            if r == 1 {
                                roots.push(SolvedRoot {
                                    label: String::new(),
                                    value: Complex::real(-val),
                                    symbolic: Some(SymbolicRoot::Rational { p: -kr, q: qr }),
                                    is_complex: false,
                                });
                                roots.push(SolvedRoot {
                                    label: String::new(),
                                    value: Complex::real(val),
                                    symbolic: Some(SymbolicRoot::Rational { p: kr, q: qr }),
                                    is_complex: false,
                                });
                            } else {
                                roots.push(SolvedRoot {
                                    label: String::new(),
                                    value: Complex::real(-val),
                                    symbolic: Some(SymbolicRoot::QuadReal { p: 0, k: -kr, r, q: qr }),
                                    is_complex: false,
                                });
                                roots.push(SolvedRoot {
                                    label: String::new(),
                                    value: Complex::real(val),
                                    symbolic: Some(SymbolicRoot::QuadReal { p: 0, k: kr, r, q: qr }),
                                    is_complex: false,
                                });
                            }
                            continue;
                        }
                    } else if let Some(abs_pq) = p.checked_neg().and_then(|ap| ap.checked_mul(q)) {
                        let (k, r) = extract_square_factor(abs_pq);
                        let g = gcd_u128(k.unsigned_abs(), q.unsigned_abs()) as i128;
                        let kr = k / g;
                        let qr = q / g;
                        let im = ((kr as f64) * (r as f64).sqrt()) / (qr as f64);
                        roots.push(SolvedRoot {
                            label: String::new(),
                            value: Complex::new(0.0, im),
                            symbolic: Some(SymbolicRoot::QuadComplex { p: 0, k: kr, r, q: qr }),
                            is_complex: true,
                        });
                        roots.push(SolvedRoot {
                            label: String::new(),
                            value: Complex::new(0.0, -im),
                            symbolic: Some(SymbolicRoot::QuadComplex { p: 0, k: -kr, r, q: qr }),
                            is_complex: true,
                        });
                        continue;
                    }
                }
                // Non-rational u -> numeric complex sqrt
                if let Ok(sr) = ur.value.sqrt() {
                    let s = sr.clean_tiny();
                    for cand in [s, s.neg()] {
                        let is_cx = cand.im.abs() > 1e-10;
                        roots.push(SolvedRoot {
                            label: String::new(),
                            value: if is_cx { cand } else { Complex::real(cand.re) },
                            symbolic: None,
                            is_complex: is_cx,
                        });
                    }
                }
            }
            return (roots, String::new());
        }
    }

    // 2. Rational root factoring down to cubic
    if let Some(r0) = find_one_rational_root(poly) {
        if let Some(cubic) = synthetic_divide_rat(poly, r0) {
            if cubic.degree() == 3 {
                let (mut c_roots, _) = solve_cubic_rat(&cubic);
                c_roots.push(SolvedRoot {
                    label: String::new(),
                    value: Complex::real(r0.to_f64()),
                    symbolic: Some(SymbolicRoot::from_rat(r0)),
                    is_complex: false,
                });
                return (c_roots, String::new());
            }
        }
    }

    // 3. Durand-Kerner + Newton-Raphson polish
    solve_durand_kerner(&poly.to_f64_poly())
}

fn solve_poly_f64(coeffs: &[f64], excluded: &[Vec<f64>]) -> EquationSolution {
    if coeffs.is_empty() {
        return EquationSolution {
            roots: Vec::new(),
            note: "Infinitas soluciones (identidad)".to_string(),
        };
    }
    let deg = coeffs.len() - 1;
    let (mut roots, mut note) = match deg {
        0 => (Vec::new(), "Sin solución".to_string()),
        1 => {
            let r = -coeffs[0] / coeffs[1];
            (
                vec![SolvedRoot {
                    label: String::new(),
                    value: Complex::real(r),
                    symbolic: None,
                    is_complex: false,
                }],
                String::new(),
            )
        }
        2 => solve_quadratic_f64_raw(coeffs),
        3 => solve_cubic_f64_raw(coeffs),
        4 => solve_durand_kerner(coeffs),
        _ => (Vec::new(), "Sin solución".to_string()),
    };

    finalize_poly_roots(&mut roots, &mut note, excluded);
    EquationSolution { roots, note }
}

fn solve_quadratic_f64_raw(coeffs: &[f64]) -> (Vec<SolvedRoot>, String) {
    let c = coeffs[0];
    let b = coeffs[1];
    let a = coeffs[2];
    let disc = b * b - 4.0 * a * c;
    let scale = (b * b).max((4.0 * a * c).abs()).max(1.0);

    if disc.abs() <= 1e-12 * scale {
        let r = -b / (2.0 * a);
        return (
            vec![SolvedRoot {
                label: String::new(),
                value: Complex::real(r),
                symbolic: None,
                is_complex: false,
            }],
            "Raíz doble".to_string(),
        );
    }

    if disc > 0.0 {
        let s = disc.sqrt();
        let (r1, r2) = if b == 0.0 {
            let v = s / (2.0 * a).abs();
            (-v, v)
        } else {
            let q = -0.5 * (b + b.signum() * s);
            (q / a, c / q)
        };
        return (
            vec![
                SolvedRoot {
                    label: String::new(),
                    value: Complex::real(r1),
                    symbolic: None,
                    is_complex: false,
                },
                SolvedRoot {
                    label: String::new(),
                    value: Complex::real(r2),
                    symbolic: None,
                    is_complex: false,
                },
            ],
            String::new(),
        );
    }

    let re = -b / (2.0 * a);
    let im = (-disc).sqrt() / (2.0 * a).abs();
    (
        vec![
            SolvedRoot {
                label: String::new(),
                value: Complex::new(re, im),
                symbolic: None,
                is_complex: true,
            },
            SolvedRoot {
                label: String::new(),
                value: Complex::new(re, -im),
                symbolic: None,
                is_complex: true,
            },
        ],
        "Raíces complejas".to_string(),
    )
}

fn solve_cubic_f64_raw(coeffs: &[f64]) -> (Vec<SolvedRoot>, String) {
    let a3 = coeffs[3];
    let b = coeffs[2] / a3;
    let c = coeffs[1] / a3;
    let d = coeffs[0] / a3;

    // Depressed cubic: t^3 + p*t + q = 0 with x = t - b/3
    let b3 = b / 3.0;
    let p = c - b * b / 3.0;
    let q = (2.0 * b * b * b) / 27.0 - (b * c) / 3.0 + d;

    let half_q = q * 0.5;
    let third_p = p / 3.0;
    let delta = half_q * half_q + third_p * third_p * third_p;
    let scale = (half_q * half_q)
        .max((third_p * third_p * third_p).abs())
        .max(1.0);

    let mut raw_z: Vec<Complex> = Vec::with_capacity(3);

    if delta > 1e-13 * scale {
        // 1 real root + 2 complex conjugates
        let s = delta.sqrt();
        let u = (-half_q + s).cbrt();
        let v = (-half_q - s).cbrt();
        let x1 = u + v - b3;
        raw_z.push(Complex::real(x1));
        // Deflate x^3 + b x^2 + c x + d by (x - x1)
        let qb = b + x1;
        let qc = c + x1 * qb;
        let qdisc = qb * qb - 4.0 * qc;
        let re = -qb * 0.5;
        if qdisc < 0.0 {
            let im = (-qdisc).sqrt() * 0.5;
            raw_z.push(Complex::new(re, im));
            raw_z.push(Complex::new(re, -im));
        } else {
            let sq = qdisc.sqrt() * 0.5;
            raw_z.push(Complex::real(re - sq));
            raw_z.push(Complex::real(re + sq));
        }
    } else if delta < -1e-13 * scale {
        // 3 distinct real roots via trigonometric form
        let r = (-third_p).max(0.0).sqrt();
        let denom = r * r * r;
        let cos_arg = if denom > 0.0 {
            (-half_q / denom).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let phi = cos_arg.acos();
        for k in 0..3 {
            let t = 2.0 * r * ((phi + 2.0 * PI * (k as f64)) / 3.0).cos();
            raw_z.push(Complex::real(t - b3));
        }
    } else {
        // Multiple real roots
        if p.abs() < 1e-14 && q.abs() < 1e-14 {
            raw_z.push(Complex::real(-b3));
        } else {
            let u = (-half_q).cbrt();
            raw_z.push(Complex::real(2.0 * u - b3));
            raw_z.push(Complex::real(-u - b3));
        }
    }

    polish_and_package_complex_roots(coeffs, raw_z)
}

fn solve_durand_kerner(coeffs: &[f64]) -> (Vec<SolvedRoot>, String) {
    let deg = coeffs.len().saturating_sub(1);
    if deg == 0 {
        return (Vec::new(), "Sin solución".to_string());
    }
    let lead = coeffs[deg];
    let monic: Vec<f64> = coeffs.iter().map(|&c| c / lead).collect();

    // Cauchy radius bound
    let max_c = monic[..deg]
        .iter()
        .fold(0.0f64, |m, &c| m.max(c.abs()));
    let radius = (1.0 + max_c).min(10.0).max(0.5);

    let mut roots: Vec<Complex> = (0..deg)
        .map(|k| {
            let angle = 0.1234567 + 2.0 * PI * (k as f64) / (deg as f64);
            let r = radius * (1.0 + 0.07 * (k as f64));
            Complex::new(r * angle.cos(), r * angle.sin())
        })
        .collect();

    for _ in 0..300 {
        let mut max_delta = 0.0f64;
        for i in 0..deg {
            let zi = roots[i];
            let p_val = eval_poly_complex(&monic, zi);
            let mut denom = Complex::ONE;
            for j in 0..deg {
                if i == j {
                    continue;
                }
                if let Ok(diff) = zi.sub(roots[j]) {
                    if let Ok(prod) = denom.mul(diff) {
                        denom = prod;
                    }
                }
            }
            if denom.abs() < 1e-30 {
                continue;
            }
            if let Ok(step) = p_val.div(denom) {
                if let Ok(next) = zi.sub(step) {
                    if next.is_finite() {
                        roots[i] = next;
                        max_delta = max_delta.max(step.abs());
                    }
                }
            }
        }
        if max_delta < 1e-14 {
            break;
        }
    }

    polish_and_package_complex_roots(&monic, roots)
}

fn polish_and_package_complex_roots(coeffs: &[f64], raw_roots: Vec<Complex>) -> (Vec<SolvedRoot>, String) {
    let poly_scale = coeffs.iter().fold(1.0f64, |m, &c| m.max(c.abs()));
    let mut packaged = Vec::with_capacity(raw_roots.len());

    for mut z in raw_roots {
        // Polish with complex Newton-Raphson up to 30 iterations
        for _ in 0..30 {
            let fz = eval_poly_complex(coeffs, z);
            if fz.abs() <= 1e-14 * poly_scale * z.abs().max(1.0) {
                break;
            }
            let dfz = eval_poly_deriv_complex(coeffs, z);
            if dfz.abs() < 1e-14 {
                break;
            }
            if let Ok(step) = fz.div(dfz) {
                if let Ok(next) = z.sub(step) {
                    if next.is_finite() {
                        z = next;
                        if step.abs() <= 1e-14 * z.abs().max(1.0) {
                            break;
                        }
                    } else {
                        break;
                    }
                }
            } else {
                break;
            }
        }

        // Snap near-real roots (including double real roots where |im| ~ O(sqrt(eps)))
        let mag = z.abs().max(1.0);
        if z.im.abs() <= 1e-6 * mag {
            let real_cand = Complex::real(z.re);
            if eval_poly_complex(coeffs, real_cand).abs() <= 1e-8 * poly_scale * mag.powi(3) {
                // Extra real Newton polish
                let mut rx = z.re;
                for _ in 0..15 {
                    let fr = eval_poly_complex(coeffs, Complex::real(rx)).re;
                    let dfr = eval_poly_deriv_complex(coeffs, Complex::real(rx)).re;
                    if dfr.abs() < 1e-14 {
                        break;
                    }
                    let next = rx - fr / dfr;
                    if next.is_finite() && eval_poly_complex(coeffs, Complex::real(next)).re.abs() <= fr.abs() {
                        rx = next;
                    } else {
                        break;
                    }
                }
                z = Complex::real(rx);
            }
        }

        z = z.clean_tiny();
        if z.re.abs() < 1e-12 && eval_poly_complex(coeffs, Complex::new(0.0, z.im)).abs() <= 1e-10 * poly_scale {
            z.re = 0.0;
        }
        // Snap clean integers for real roots (e.g. 2.00000000000001 -> 2.0)
        if z.im == 0.0 {
            let rounded = z.re.round();
            if (z.re - rounded).abs() < 1e-9
                && eval_poly_complex(coeffs, Complex::real(rounded)).abs() <= 1e-10 * poly_scale
            {
                z.re = rounded;
            }
        }

        let is_cx = z.im.abs() > 1e-10;
        packaged.push(SolvedRoot {
            label: String::new(),
            value: if is_cx { z } else { Complex::real(z.re) },
            symbolic: None,
            is_complex: is_cx,
        });
    }

    (packaged, String::new())
}

fn finalize_poly_roots(roots: &mut Vec<SolvedRoot>, note: &mut String, excluded: &[Vec<f64>]) {
    // 1. Filter extraneous roots where any cleared denominator vanishes
    roots.retain(|r| !is_excluded_root(r.value, excluded));

    // 2. Deduplicate roots (prefer keeping symbolic representation if one exists)
    let mut unique: Vec<SolvedRoot> = Vec::with_capacity(roots.len());
    for cand in roots.drain(..) {
        if let Some(existing) = unique
            .iter_mut()
            .find(|u| u.value.sub(cand.value).map(|d| d.abs() < 1e-5).unwrap_or(false))
        {
            if existing.symbolic.is_none() && cand.symbolic.is_some() {
                *existing = cand;
            }
        } else {
            unique.push(cand);
        }
    }
    *roots = unique;

    // 3. Order: real roots ascending first, then complex roots (re ascending, +im before -im)
    roots.sort_by(|a, b| match (a.is_complex, b.is_complex) {
        (false, true) => Ordering::Less,
        (true, false) => Ordering::Greater,
        (false, false) => a.value.re.total_cmp(&b.value.re),
        (true, true) => {
            if (a.value.re - b.value.re).abs() > 1e-7 {
                a.value.re.total_cmp(&b.value.re)
            } else {
                b.value.im.total_cmp(&a.value.im) // +i before -i
            }
        }
    });

    // 4. Finalize note & labels
    if roots.is_empty() {
        if note.is_empty() || *note == "Raíz doble" || *note == "Raíces complejas" {
            *note = "Sin solución".to_string();
        }
    } else {
        if roots.iter().any(|r| r.is_complex) {
            *note = "Raíces complejas".to_string();
        } else if *note == "Raíces complejas" {
            note.clear();
        }
        assign_x_labels(roots);
    }
}

// ---------------------------------------------------------------------------
// General Numerical Solver (Non-Polynomial Real Equations)
// ---------------------------------------------------------------------------

fn solve_general_numerical(diff_expr: &Expr, env: &EvalEnv<'_>) -> EquationSolution {
    let real_env = EvalEnv {
        vars: env.vars,
        angle_mode: env.angle_mode,
        cmplx_mode: false,
    };

    let eval_real = |x: f64| -> Option<f64> {
        if !x.is_finite() {
            return None;
        }
        let val = eval_expr(diff_expr, &real_env, Some(Complex::real(x))).ok()?.clean_tiny();
        if !val.is_finite() || val.im.abs() > 1e-11 {
            return None;
        }
        Some(val.re)
    };

    // Build multi-scale sample grid over [-1000, 1000]
    let mut xs: Vec<f64> = Vec::with_capacity(520);
    // Fine grid on [-2π, 2π] (step 0.1)
    let mut t = -6.3;
    while t <= 6.3001 {
        xs.push(t);
        t += 0.1;
    }
    // Dense grid on [-15, 15] (step 0.25)
    let mut t = -15.0;
    while t <= 15.0001 {
        xs.push(t);
        t += 0.25;
    }
    // Medium grid on [-400, -15) and (15, 400] (step 5.0 — 72 pts/period in Deg!)
    let mut t = 20.0;
    while t <= 400.0001 {
        xs.push(t);
        xs.push(-t);
        t += 5.0;
    }
    // Log-spaced grid on (400, 1000] and [-1000, -400)
    for k in 1..=32 {
        let frac = (k as f64) / 32.0;
        let v = 400.0 * (1000.0f64 / 400.0).powf(frac);
        xs.push(v);
        xs.push(-v);
    }
    xs.push(0.0);
    xs.sort_by(|a, b| a.total_cmp(b));
    xs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);

    let vals: Vec<Option<f64>> = xs.iter().map(|&x| eval_real(x)).collect();
    let mut candidates: Vec<f64> = Vec::new();

    for i in 0..xs.len() {
        if let Some(fi) = vals[i] {
            if fi.abs() < 1e-11 {
                candidates.push(xs[i]);
            }
        }
        if i + 1 >= xs.len() {
            continue;
        }
        let a = xs[i];
        let b = xs[i + 1];
        match (vals[i], vals[i + 1]) {
            (Some(fa), Some(fb)) => {
                if (fa < 0.0 && fb > 0.0) || (fa > 0.0 && fb < 0.0) {
                    if let Some(root) = brent_root(&eval_real, a, b, fa, fb) {
                        candidates.push(root);
                    }
                }
            }
            (None, Some(_)) | (Some(_), None) => {
                // Check domain boundary roots like √(x - 2) = 0
                if let Some(edge) = bisect_domain_edge(&eval_real, a, b, vals[i].is_some()) {
                    candidates.push(edge);
                }
            }
            (None, None) => {}
        }

        // Local near-zero minima for tangent / even-multiplicity roots (e.g. e^x - 1 - x = 0)
        if i > 0 && i + 1 < xs.len() {
            if let (Some(fp), Some(fc), Some(fnxt)) = (vals[i - 1], vals[i], vals[i + 1]) {
                if fc.abs() < fp.abs() && fc.abs() < fnxt.abs() && fc.abs() < 0.25 {
                    if let Some(root) = damped_newton(&eval_real, xs[i]) {
                        candidates.push(root);
                    }
                }
            }
        }
    }

    // Polish, verify |f(r)| < 1e-8 & continuity (rejecting asymptotes/poles!), and deduplicate
    let mut verified: Vec<f64> = Vec::new();
    for raw in candidates {
        let mut r = polish_real_root(&eval_real, raw);
        // Snap exact clean integers if verified
        let rounded = r.round();
        if (r - rounded).abs() < 1e-9 {
            if let Some(fr) = eval_real(rounded) {
                if fr.abs() < 1e-10 {
                    r = rounded;
                }
            }
        }
        if r.abs() < 1e-12 {
            if let Some(f0) = eval_real(0.0) {
                if f0.abs() < 1e-10 {
                    r = 0.0;
                }
            }
        }
        if !verify_real_root(&eval_real, r) {
            continue;
        }
        if !verified.iter().any(|&v| (v - r).abs() < 1e-6) {
            verified.push(r);
        }
    }

    if verified.is_empty() {
        return EquationSolution {
            roots: Vec::new(),
            note: "Sin solución real encontrada".to_string(),
        };
    }

    // Sort closest to 0 first so periodic equations highlight principal roots (e.g. 30°, 150°, ...)
    verified.sort_by(|a, b| {
        let da = a.abs();
        let db = b.abs();
        if (da - db).abs() > 1e-9 {
            da.total_cmp(&db)
        } else {
            b.total_cmp(a) // positive root before equal-magnitude negative root
        }
    });

    let truncated = verified.len() > 6;
    verified.truncate(6);

    let mut roots: Vec<SolvedRoot> = verified
        .into_iter()
        .map(|r| SolvedRoot {
            label: String::new(),
            value: Complex::real(r),
            symbolic: None,
            is_complex: false,
        })
        .collect();
    assign_x_labels(&mut roots);

    let note = if truncated {
        "Soluciones reales principales".to_string()
    } else {
        String::new()
    };

    EquationSolution { roots, note }
}

fn brent_root<F: Fn(f64) -> Option<f64>>(
    f: &F,
    mut a: f64,
    mut b: f64,
    mut fa: f64,
    mut fb: f64,
) -> Option<f64> {
    let mut c = a;
    let mut fc = fa;
    let mut d = b - a;
    let mut e = d;

    for _ in 0..80 {
        if (fb > 0.0 && fc > 0.0) || (fb < 0.0 && fc < 0.0) {
            c = a;
            fc = fa;
            d = b - a;
            e = d;
        }
        if fc.abs() < fb.abs() {
            a = b;
            b = c;
            c = a;
            fa = fb;
            fb = fc;
            fc = fa;
        }

        let tol = 2.0 * f64::EPSILON * b.abs() + 1e-13;
        let m = 0.5 * (c - b);
        if m.abs() <= tol || fb == 0.0 {
            return Some(b);
        }

        if e.abs() >= tol && fa.abs() > fb.abs() {
            let s = fb / fa;
            let (p, q) = if (a - c).abs() < 1e-15 {
                (2.0 * m * s, 1.0 - s)
            } else {
                let q1 = fa / fc;
                let r1 = fb / fc;
                let p = s * (2.0 * m * q1 * (q1 - r1) - (b - a) * (r1 - 1.0));
                let q = (q1 - 1.0) * (r1 - 1.0) * (s - 1.0);
                (p, q)
            };
            let (p, q) = if p > 0.0 { (p, -q) } else { (-p, q) };
            let min1 = 3.0 * m * q - (tol * q).abs();
            let min2 = (e * q).abs();
            if 2.0 * p < min1.min(min2) {
                e = d;
                d = p / q;
            } else {
                d = m;
                e = m;
            }
        } else {
            d = m;
            e = m;
        }

        a = b;
        fa = fb;
        let cand = if d.abs() > tol {
            b + d
        } else if m > 0.0 {
            b + tol
        } else {
            b - tol
        };

        match f(cand) {
            Some(f_cand) => {
                b = cand;
                fb = f_cand;
            }
            None => {
                // Guarded bisection fallback around domain hole
                let mid = 0.5 * (a + c);
                let fm = f(mid)?;
                b = mid;
                fb = fm;
            }
        }
    }
    Some(b)
}

fn bisect_domain_edge<F: Fn(f64) -> Option<f64>>(
    f: &F,
    a: f64,
    b: f64,
    a_valid: bool,
) -> Option<f64> {
    let (mut valid, mut invalid) = if a_valid { (a, b) } else { (b, a) };
    for _ in 0..55 {
        let mid = 0.5 * (valid + invalid);
        if f(mid).is_some() {
            valid = mid;
        } else {
            invalid = mid;
        }
    }
    let fv = f(valid)?;
    if fv.abs() < 1e-8 {
        Some(valid)
    } else {
        None
    }
}

fn damped_newton<F: Fn(f64) -> Option<f64>>(f: &F, start: f64) -> Option<f64> {
    let mut x = start;
    let mut fx = f(x)?;
    for _ in 0..25 {
        if fx.abs() < 1e-12 {
            return Some(x);
        }
        let h = 1e-6 * x.abs().max(1.0);
        let fp = f(x + h)?;
        let fm = f(x - h)?;
        let df = (fp - fm) / (2.0 * h);
        if !df.is_finite() || df.abs() < 1e-14 {
            break;
        }
        let step = fx / df;
        let mut alpha = 1.0;
        let mut improved = false;
        for _ in 0..8 {
            let nx = x - alpha * step;
            if let Some(nfx) = f(nx) {
                if nfx.abs() < fx.abs() {
                    x = nx;
                    fx = nfx;
                    improved = true;
                    break;
                }
            }
            alpha *= 0.5;
        }
        if !improved {
            break;
        }
    }
    if fx.abs() < 1e-8 {
        Some(x)
    } else {
        None
    }
}

fn polish_real_root<F: Fn(f64) -> Option<f64>>(f: &F, start: f64) -> f64 {
    let mut x = start;
    let mut fx = match f(x) {
        Some(v) => v,
        None => return x,
    };
    for _ in 0..10 {
        if fx.abs() < 1e-14 {
            break;
        }
        let h = 1e-7 * x.abs().max(1.0);
        let (Some(fp), Some(fm)) = (f(x + h), f(x - h)) else {
            break;
        };
        let df = (fp - fm) / (2.0 * h);
        if !df.is_finite() || df.abs() < 1e-14 {
            break;
        }
        let step = fx / df;
        let nx = x - step;
        if let Some(nfx) = f(nx) {
            if nfx.abs() < fx.abs() {
                x = nx;
                fx = nfx;
                if step.abs() <= 1e-13 * x.abs().max(1.0) {
                    break;
                }
                continue;
            }
        }
        break;
    }
    x
}

fn verify_real_root<F: Fn(f64) -> Option<f64>>(f: &F, r: f64) -> bool {
    let Some(fr) = f(r) else {
        return false;
    };
    if !fr.is_finite() || fr.abs() >= 1e-8 {
        return false;
    }
    // Reject vertical asymptotes / jump discontinuities (e.g. tan(x) at π/2, 1/x at 0)
    let delta = 1e-5 * r.abs().max(1.0);
    let left_bad = match f(r - delta) {
        Some(v) => !v.is_finite() || v.abs() > 1e5,
        None => false, // allow one-sided domain endpoints like √(x - 2) = 0
    };
    let right_bad = match f(r + delta) {
        Some(v) => !v.is_finite() || v.abs() > 1e5,
        None => false,
    };
    !(left_bad || right_bad)
}

// ---------------------------------------------------------------------------
// Exact & Floating-Point Linear Systems Solver (2×2, 3×3, 4×4)
// ---------------------------------------------------------------------------

pub fn solve_linear_system_json(
    size: usize,
    matrix: &[Vec<String>],
    env: &EvalEnv<'_>,
    rounding: RoundingMode,
    decimal_sep: &str,
) -> String {
    if !(2..=4).contains(&size) || matrix.len() != size || matrix.iter().any(|r| r.len() != size + 1)
    {
        return write_system_response("error", "Matriz inválida", &[], rounding, decimal_sep);
    }

    // Parse every cell expression first
    let mut exprs: Vec<Vec<Expr>> = Vec::with_capacity(size);
    for row in matrix {
        let mut erow = Vec::with_capacity(size + 1);
        for cell in row {
            match parse_text_expr(cell) {
                Ok(e) => erow.push(e),
                Err(MathError::Syntax) => {
                    return write_system_response(
                        "error",
                        "Error de sintaxis en los coeficientes",
                        &[],
                        rounding,
                        decimal_sep,
                    );
                }
                Err(MathError::Calc) => {
                    return write_system_response(
                        "error",
                        "Error de cálculo en los coeficientes",
                        &[],
                        rounding,
                        decimal_sep,
                    );
                }
            }
        }
        exprs.push(erow);
    }

    // 1. Try exact i128 rational Gaussian elimination
    let mut rat_mat: Option<Vec<Vec<Rat>>> = Some(Vec::with_capacity(size));
    'parse_rat: for erow in &exprs {
        let mut rrow = Vec::with_capacity(size + 1);
        for e in erow {
            match eval_const_exact_rat(e, env) {
                Ok(Some(r)) => rrow.push(r),
                Ok(None) => {
                    rat_mat = None;
                    break 'parse_rat;
                }
                Err(_) => {
                    return write_system_response(
                        "error",
                        "Error de cálculo en los coeficientes",
                        &[],
                        rounding,
                        decimal_sep,
                    );
                }
            }
        }
        if let Some(ref mut m) = rat_mat {
            m.push(rrow);
        }
    }

    if let Some(m) = rat_mat {
        if let Some((status, msg, sols)) = solve_system_exact_rat(size, m) {
            return write_system_response(status, msg, &sols, rounding, decimal_sep);
        }
    }

    // 2. Fallback: f64 partial-pivoting Gaussian elimination
    let mut f_mat: Vec<Vec<f64>> = Vec::with_capacity(size);
    for erow in &exprs {
        let mut frow = Vec::with_capacity(size + 1);
        for e in erow {
            match eval_expr(e, env, None) {
                Ok(c) => {
                    let cc = c.clean_tiny();
                    if !cc.is_finite() || cc.im != 0.0 {
                        return write_system_response(
                            "error",
                            "Error de cálculo en los coeficientes",
                            &[],
                            rounding,
                            decimal_sep,
                        );
                    }
                    frow.push(cc.re);
                }
                Err(_) => {
                    return write_system_response(
                        "error",
                        "Error de cálculo en los coeficientes",
                        &[],
                        rounding,
                        decimal_sep,
                    );
                }
            }
        }
        f_mat.push(frow);
    }

    let (status, msg, sols) = solve_system_f64(size, f_mat);
    write_system_response(status, msg, &sols, rounding, decimal_sep)
}

fn solve_system_exact_rat(
    n: usize,
    mut a: Vec<Vec<Rat>>,
) -> Option<(&'static str, &'static str, Vec<SolvedRoot>)> {
    const LABELS: [&str; 4] = ["x", "y", "z", "w"];
    let mut pivot_row = 0usize;

    for col in 0..n {
        let Some(found) = (pivot_row..n).find(|&r| !a[r][col].is_zero()) else {
            continue;
        };
        a.swap(pivot_row, found);

        let pivot = a[pivot_row][col];
        for j in col..=n {
            a[pivot_row][j] = a[pivot_row][j].checked_div(pivot)?;
        }

        for r in 0..n {
            if r == pivot_row || a[r][col].is_zero() {
                continue;
            }
            let factor = a[r][col];
            for j in col..=n {
                let delta = factor.checked_mul(a[pivot_row][j])?;
                a[r][j] = a[r][j].checked_sub(delta)?;
            }
        }
        pivot_row += 1;
    }

    for r in pivot_row..n {
        if !a[r][n].is_zero() {
            return Some((
                "inconsistent",
                "Sin solución (sistema incompatible)",
                Vec::new(),
            ));
        }
    }

    if pivot_row < n {
        return Some((
            "infinite",
            "Infinitas soluciones (sistema indeterminado)",
            Vec::new(),
        ));
    }

    let mut sols = Vec::with_capacity(n);
    for i in 0..n {
        let val = a[i][n];
        sols.push(SolvedRoot {
            label: LABELS[i].to_string(),
            value: Complex::real(val.to_f64()),
            symbolic: Some(SymbolicRoot::from_rat(val)),
            is_complex: false,
        });
    }
    Some(("unique", "", sols))
}

fn solve_system_f64(n: usize, mut a: Vec<Vec<f64>>) -> (&'static str, &'static str, Vec<SolvedRoot>) {
    const LABELS: [&str; 4] = ["x", "y", "z", "w"];

    let mut mat_norm = 0.0f64;
    for row in &a {
        for &v in row {
            mat_norm = mat_norm.max(v.abs());
        }
    }
    let eps = 1e-10 * mat_norm.max(1.0);

    let mut pivot_row = 0usize;
    for col in 0..n {
        let mut best_row = pivot_row;
        let mut best_val = 0.0f64;
        for r in pivot_row..n {
            let av = a[r][col].abs();
            if av > best_val {
                best_val = av;
                best_row = r;
            }
        }
        if best_val <= eps {
            continue;
        }
        a.swap(pivot_row, best_row);

        let pivot = a[pivot_row][col];
        for j in col..=n {
            a[pivot_row][j] /= pivot;
        }
        a[pivot_row][col] = 1.0;

        for r in 0..n {
            if r == pivot_row {
                continue;
            }
            let factor = a[r][col];
            if factor.abs() <= 1e-15 {
                continue;
            }
            for j in col..=n {
                a[r][j] -= factor * a[pivot_row][j];
            }
            a[r][col] = 0.0;
        }
        pivot_row += 1;
    }

    for r in pivot_row..n {
        if a[r][n].abs() > eps {
            return (
                "inconsistent",
                "Sin solución (sistema incompatible)",
                Vec::new(),
            );
        }
    }

    if pivot_row < n {
        return (
            "infinite",
            "Infinitas soluciones (sistema indeterminado)",
            Vec::new(),
        );
    }

    let mut sols = Vec::with_capacity(n);
    for i in 0..n {
        let mut v = a[i][n];
        if v.abs() < 1e-13 {
            v = 0.0;
        }
        if !v.is_finite() {
            return ("error", "Error de cálculo", Vec::new());
        }
        sols.push(SolvedRoot {
            label: LABELS[i].to_string(),
            value: Complex::real(v),
            symbolic: None,
            is_complex: false,
        });
    }
    ("unique", "", sols)
}

fn write_system_response(
    status: &str,
    message: &str,
    sols: &[SolvedRoot],
    rounding: RoundingMode,
    decimal_sep: &str,
) -> String {
    let mut w = JsonWriter::with_capacity(512);
    w.obj(|w, first| {
        w.field_str("status", status, first);
        w.field_str("message", message, first);
        w.push_key("solutions", first);
        w.arr(|w| {
            for (i, s) in sols.iter().enumerate() {
                if i > 0 {
                    w.push_char(',');
                }
                s.write_json(w, rounding, decimal_sep);
            }
        });
    });
    w.into_string()
}

// ---------------------------------------------------------------------------
// Unordered Linear (2–4 equations) & Non-Linear (2-variable) Systems Solver
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct SystemSolutionSet {
    pub values: Vec<SolvedRoot>,
}

#[derive(Clone, Debug)]
pub struct SystemSolveOutput {
    pub status: String, // "none" | "unique" | "multiple" | "inconsistent" | "infinite" | "error"
    pub message: String,
    pub is_nonlinear: bool,
    pub sets: Vec<SystemSolutionSet>,
}

impl SystemSolveOutput {
    pub fn err(msg: &str) -> Self {
        Self {
            status: "error".to_string(),
            message: msg.to_string(),
            is_nonlinear: false,
            sets: Vec::new(),
        }
    }

    pub fn write_json(
        &self,
        w: &mut JsonWriter,
        equations: &[Slot],
        use_exact: bool,
        rounding: RoundingMode,
        decimal_sep: &str,
    ) {
        let copy_latex = format_system_copy_latex(equations, self, use_exact, rounding);
        let copy_typst = format_system_copy_typst(equations, self, use_exact, rounding);
        w.obj(|w, first| {
            w.field_str("status", &self.status, first);
            w.field_str("message", &self.message, first);
            w.field_bool("isNonlinear", self.is_nonlinear, first);
            w.field_str("copyLatex", &copy_latex, first);
            w.field_str("copyTypst", &copy_typst, first);
            w.push_key("sets", first);
            w.arr(|w| {
                for (i, set) in self.sets.iter().enumerate() {
                    if i > 0 {
                        w.push_char(',');
                    }
                    w.arr(|w| {
                        for (j, root) in set.values.iter().enumerate() {
                            if j > 0 {
                                w.push_char(',');
                            }
                            root.write_json(w, rounding, decimal_sep);
                        }
                    });
                }
            });
        });
    }
}

const SYSTEM_UNKNOWNS: [VarKind; 4] = [VarKind::X, VarKind::Y, VarKind::Z, VarKind::W];

fn collect_expr_unknowns(expr: &Expr, present: &mut [bool; 4]) {
    match expr {
        Expr::Num(_) => {}
        Expr::Var(v) => {
            for (i, &u) in SYSTEM_UNKNOWNS.iter().enumerate() {
                if *v == u {
                    present[i] = true;
                }
            }
        }
        Expr::Neg(a) | Expr::Factorial(a) | Expr::Func(_, a) => collect_expr_unknowns(a, present),
        Expr::Add(a, b)
        | Expr::Sub(a, b)
        | Expr::Mul(a, b)
        | Expr::Div(a, b)
        | Expr::Pow(a, b)
        | Expr::NthRoot(a, b)
        | Expr::LogN(a, b)
        | Expr::Deriv(a, b) => {
            collect_expr_unknowns(a, present);
            collect_expr_unknowns(b, present);
        }
        Expr::Integ(a, b, c) => {
            collect_expr_unknowns(a, present);
            collect_expr_unknowns(b, present);
            collect_expr_unknowns(c, present);
        }
    }
}

fn expr_has_any_unknown(expr: &Expr, unknowns: &[VarKind]) -> bool {
    match expr {
        Expr::Num(_) => false,
        Expr::Var(v) => unknowns.contains(v),
        Expr::Neg(a) | Expr::Factorial(a) | Expr::Func(_, a) => expr_has_any_unknown(a, unknowns),
        Expr::Add(a, b)
        | Expr::Sub(a, b)
        | Expr::Mul(a, b)
        | Expr::Div(a, b)
        | Expr::Pow(a, b)
        | Expr::NthRoot(a, b)
        | Expr::LogN(a, b)
        | Expr::Deriv(a, b) => {
            expr_has_any_unknown(a, unknowns) || expr_has_any_unknown(b, unknowns)
        }
        Expr::Integ(a, b, c) => {
            expr_has_any_unknown(a, unknowns)
                || expr_has_any_unknown(b, unknowns)
                || expr_has_any_unknown(c, unknowns)
        }
    }
}

fn unknown_label(v: VarKind) -> &'static str {
    match v {
        VarKind::X => "x",
        VarKind::Y => "y",
        VarKind::Z => "z",
        VarKind::W => "w",
        _ => "x",
    }
}

#[derive(Clone, Debug)]
struct AffineRat {
    c0: Rat,
    coeffs: Vec<Rat>,
}

impl AffineRat {
    fn zero(n: usize) -> Self {
        Self {
            c0: Rat::ZERO,
            coeffs: vec![Rat::ZERO; n],
        }
    }

    fn constant(c: Rat, n: usize) -> Self {
        Self {
            c0: c,
            coeffs: vec![Rat::ZERO; n],
        }
    }

    fn is_constant(&self) -> bool {
        self.coeffs.iter().all(|c| c.is_zero())
    }

    fn neg(&self) -> Option<Self> {
        let mut coeffs = Vec::with_capacity(self.coeffs.len());
        for &c in &self.coeffs {
            coeffs.push(c.checked_neg()?);
        }
        Some(Self {
            c0: self.c0.checked_neg()?,
            coeffs,
        })
    }

    fn add(&self, rhs: &Self) -> Option<Self> {
        let mut coeffs = Vec::with_capacity(self.coeffs.len());
        for (&a, &b) in self.coeffs.iter().zip(rhs.coeffs.iter()) {
            coeffs.push(a.checked_add(b)?);
        }
        Some(Self {
            c0: self.c0.checked_add(rhs.c0)?,
            coeffs,
        })
    }

    fn sub(&self, rhs: &Self) -> Option<Self> {
        let nr = rhs.neg()?;
        self.add(&nr)
    }

    fn scale(&self, k: Rat) -> Option<Self> {
        if k.is_zero() {
            return Some(Self::zero(self.coeffs.len()));
        }
        let mut coeffs = Vec::with_capacity(self.coeffs.len());
        for &c in &self.coeffs {
            coeffs.push(c.checked_mul(k)?);
        }
        Some(Self {
            c0: self.c0.checked_mul(k)?,
            coeffs,
        })
    }
}

fn extract_affine_rat(
    expr: &Expr,
    unknowns: &[VarKind],
    env: &EvalEnv<'_>,
) -> Result<Option<AffineRat>, MathError> {
    let n = unknowns.len();
    if !expr_has_any_unknown(expr, unknowns) {
        return Ok(eval_const_exact_rat(expr, env)?.map(|r| AffineRat::constant(r, n)));
    }
    match expr {
        Expr::Var(v) => {
            if let Some(idx) = unknowns.iter().position(|u| u == v) {
                let mut a = AffineRat::zero(n);
                a.coeffs[idx] = Rat::ONE;
                Ok(Some(a))
            } else {
                Ok(eval_const_exact_rat(expr, env)?.map(|r| AffineRat::constant(r, n)))
            }
        }
        Expr::Neg(a) => Ok(extract_affine_rat(a, unknowns, env)?.and_then(|x| x.neg())),
        Expr::Add(a, b) => {
            let ea = extract_affine_rat(a, unknowns, env)?;
            let eb = extract_affine_rat(b, unknowns, env)?;
            Ok(match (ea, eb) {
                (Some(x), Some(y)) => x.add(&y),
                _ => None,
            })
        }
        Expr::Sub(a, b) => {
            let ea = extract_affine_rat(a, unknowns, env)?;
            let eb = extract_affine_rat(b, unknowns, env)?;
            Ok(match (ea, eb) {
                (Some(x), Some(y)) => x.sub(&y),
                _ => None,
            })
        }
        Expr::Mul(a, b) => {
            let ea = extract_affine_rat(a, unknowns, env)?;
            let eb = extract_affine_rat(b, unknowns, env)?;
            Ok(match (ea, eb) {
                (Some(x), Some(y)) if x.is_constant() => y.scale(x.c0),
                (Some(x), Some(y)) if y.is_constant() => x.scale(y.c0),
                _ => None,
            })
        }
        Expr::Div(a, b) => {
            if expr_has_any_unknown(b, unknowns) {
                return Ok(None);
            }
            let denom = eval_const_exact_rat(b, env)?;
            if let Some(d) = denom {
                if d.is_zero() {
                    return Err(MathError::Calc);
                }
                let ea = extract_affine_rat(a, unknowns, env)?;
                let inv = Rat::new(d.den, d.num);
                Ok(ea.and_then(|x| inv.and_then(|k| x.scale(k))))
            } else {
                let vb = eval_expr_vars(b, env, &[])?.clean_tiny();
                if vb.re == 0.0 && vb.im == 0.0 {
                    return Err(MathError::Calc);
                }
                Ok(None)
            }
        }
        Expr::Pow(a, b) => {
            if expr_has_any_unknown(b, unknowns) {
                return Ok(None);
            }
            let exp = eval_const_exact_rat(b, env)?;
            if let Some(e) = exp {
                if e.den == 1 && e.num == 0 {
                    return Ok(Some(AffineRat::constant(Rat::ONE, n)));
                }
                if e.den == 1 && e.num == 1 {
                    return extract_affine_rat(a, unknowns, env);
                }
            }
            Ok(None)
        }
        _ => Ok(None),
    }
}

#[derive(Clone, Debug)]
struct AffineF64 {
    c0: f64,
    coeffs: Vec<f64>,
}

impl AffineF64 {
    fn zero(n: usize) -> Self {
        Self {
            c0: 0.0,
            coeffs: vec![0.0; n],
        }
    }

    fn constant(c: f64, n: usize) -> Self {
        Self {
            c0: c,
            coeffs: vec![0.0; n],
        }
    }

    fn is_constant(&self) -> bool {
        self.coeffs.iter().all(|c| c.abs() <= 1e-15)
    }

    fn neg(&self) -> Self {
        Self {
            c0: -self.c0,
            coeffs: self.coeffs.iter().map(|c| -c).collect(),
        }
    }

    fn add(&self, rhs: &Self) -> Self {
        Self {
            c0: self.c0 + rhs.c0,
            coeffs: self
                .coeffs
                .iter()
                .zip(rhs.coeffs.iter())
                .map(|(&a, &b)| a + b)
                .collect(),
        }
    }

    fn sub(&self, rhs: &Self) -> Self {
        Self {
            c0: self.c0 - rhs.c0,
            coeffs: self
                .coeffs
                .iter()
                .zip(rhs.coeffs.iter())
                .map(|(&a, &b)| a - b)
                .collect(),
        }
    }

    fn scale(&self, k: f64) -> Self {
        Self {
            c0: self.c0 * k,
            coeffs: self.coeffs.iter().map(|c| c * k).collect(),
        }
    }
}

fn eval_const_real_f64(expr: &Expr, env: &EvalEnv<'_>) -> Result<Option<f64>, MathError> {
    let v = eval_expr_vars(expr, env, &[])?.clean_tiny();
    if !v.is_finite() {
        return Err(MathError::Calc);
    }
    if v.im != 0.0 {
        return Ok(None);
    }
    Ok(Some(v.re))
}

fn extract_affine_f64(
    expr: &Expr,
    unknowns: &[VarKind],
    env: &EvalEnv<'_>,
) -> Result<Option<AffineF64>, MathError> {
    let n = unknowns.len();
    if !expr_has_any_unknown(expr, unknowns) {
        return Ok(eval_const_real_f64(expr, env)?.map(|r| AffineF64::constant(r, n)));
    }
    match expr {
        Expr::Var(v) => {
            if let Some(idx) = unknowns.iter().position(|u| u == v) {
                let mut a = AffineF64::zero(n);
                a.coeffs[idx] = 1.0;
                Ok(Some(a))
            } else {
                Ok(eval_const_real_f64(expr, env)?.map(|r| AffineF64::constant(r, n)))
            }
        }
        Expr::Neg(a) => Ok(extract_affine_f64(a, unknowns, env)?.map(|x| x.neg())),
        Expr::Add(a, b) => {
            let ea = extract_affine_f64(a, unknowns, env)?;
            let eb = extract_affine_f64(b, unknowns, env)?;
            Ok(match (ea, eb) {
                (Some(x), Some(y)) => Some(x.add(&y)),
                _ => None,
            })
        }
        Expr::Sub(a, b) => {
            let ea = extract_affine_f64(a, unknowns, env)?;
            let eb = extract_affine_f64(b, unknowns, env)?;
            Ok(match (ea, eb) {
                (Some(x), Some(y)) => Some(x.sub(&y)),
                _ => None,
            })
        }
        Expr::Mul(a, b) => {
            let ea = extract_affine_f64(a, unknowns, env)?;
            let eb = extract_affine_f64(b, unknowns, env)?;
            Ok(match (ea, eb) {
                (Some(x), Some(y)) if x.is_constant() => Some(y.scale(x.c0)),
                (Some(x), Some(y)) if y.is_constant() => Some(x.scale(y.c0)),
                _ => None,
            })
        }
        Expr::Div(a, b) => {
            if expr_has_any_unknown(b, unknowns) {
                return Ok(None);
            }
            let Some(denom) = eval_const_real_f64(b, env)? else {
                return Ok(None);
            };
            if denom.abs() <= 1e-15 {
                return Err(MathError::Calc);
            }
            Ok(extract_affine_f64(a, unknowns, env)?.map(|x| x.scale(1.0 / denom)))
        }
        Expr::Pow(a, b) => {
            if expr_has_any_unknown(b, unknowns) {
                return Ok(None);
            }
            let Some(e) = eval_const_real_f64(b, env)? else {
                return Ok(None);
            };
            if (e - 0.0).abs() <= 1e-12 {
                return Ok(Some(AffineF64::constant(1.0, n)));
            }
            if (e - 1.0).abs() <= 1e-12 {
                return extract_affine_f64(a, unknowns, env);
            }
            Ok(None)
        }
        _ => Ok(None),
    }
}

fn solve_rect_system_exact_rat(
    mut a: Vec<Vec<Rat>>,
    unknowns: &[VarKind],
) -> Option<SystemSolveOutput> {
    let m = a.len();
    let k = unknowns.len();
    let mut pivot_row = 0usize;

    for col in 0..k {
        if pivot_row >= m {
            break;
        }
        let Some(found) = (pivot_row..m).find(|&r| !a[r][col].is_zero()) else {
            continue;
        };
        a.swap(pivot_row, found);
        let pivot = a[pivot_row][col];
        for j in col..=k {
            a[pivot_row][j] = a[pivot_row][j].checked_div(pivot)?;
        }
        for r in 0..m {
            if r == pivot_row || a[r][col].is_zero() {
                continue;
            }
            let factor = a[r][col];
            for j in col..=k {
                let delta = factor.checked_mul(a[pivot_row][j])?;
                a[r][j] = a[r][j].checked_sub(delta)?;
            }
        }
        pivot_row += 1;
    }

    for row in a.iter().skip(pivot_row) {
        if !row[k].is_zero() {
            return Some(SystemSolveOutput {
                status: "inconsistent".to_string(),
                message: "Sin solución (sistema incompatible)".to_string(),
                is_nonlinear: false,
                sets: Vec::new(),
            });
        }
    }
    if pivot_row < k {
        return Some(SystemSolveOutput {
            status: "infinite".to_string(),
            message: "Infinitas soluciones (sistema indeterminado)".to_string(),
            is_nonlinear: false,
            sets: Vec::new(),
        });
    }

    let mut values = Vec::with_capacity(k);
    for (i, &u) in unknowns.iter().enumerate() {
        let val = a[i][k];
        values.push(SolvedRoot {
            label: unknown_label(u).to_string(),
            value: Complex::real(val.to_f64()),
            symbolic: Some(SymbolicRoot::from_rat(val)),
            is_complex: false,
        });
    }
    Some(SystemSolveOutput {
        status: "unique".to_string(),
        message: String::new(),
        is_nonlinear: false,
        sets: vec![SystemSolutionSet { values }],
    })
}

fn solve_rect_system_f64(mut a: Vec<Vec<f64>>, unknowns: &[VarKind]) -> SystemSolveOutput {
    let m = a.len();
    let k = unknowns.len();
    let mut mat_norm = 0.0f64;
    for row in &a {
        for &v in row {
            mat_norm = mat_norm.max(v.abs());
        }
    }
    let eps = 1e-10 * mat_norm.max(1.0);
    let mut pivot_row = 0usize;

    for col in 0..k {
        if pivot_row >= m {
            break;
        }
        let mut best_row = pivot_row;
        let mut best_val = 0.0f64;
        for (r, row) in a.iter().enumerate().skip(pivot_row) {
            let av = row[col].abs();
            if av > best_val {
                best_val = av;
                best_row = r;
            }
        }
        if best_val <= eps {
            continue;
        }
        a.swap(pivot_row, best_row);
        let pivot = a[pivot_row][col];
        for j in col..=k {
            a[pivot_row][j] /= pivot;
        }
        a[pivot_row][col] = 1.0;

        for r in 0..m {
            if r == pivot_row {
                continue;
            }
            let factor = a[r][col];
            if factor.abs() <= 1e-15 {
                continue;
            }
            for j in col..=k {
                a[r][j] -= factor * a[pivot_row][j];
            }
            a[r][col] = 0.0;
        }
        pivot_row += 1;
    }

    for row in a.iter().skip(pivot_row) {
        if row[k].abs() > eps {
            return SystemSolveOutput {
                status: "inconsistent".to_string(),
                message: "Sin solución (sistema incompatible)".to_string(),
                is_nonlinear: false,
                sets: Vec::new(),
            };
        }
    }
    if pivot_row < k {
        return SystemSolveOutput {
            status: "infinite".to_string(),
            message: "Infinitas soluciones (sistema indeterminado)".to_string(),
            is_nonlinear: false,
            sets: Vec::new(),
        };
    }

    let mut values = Vec::with_capacity(k);
    for (i, &u) in unknowns.iter().enumerate() {
        let mut v = a[i][k];
        if v.abs() < 1e-13 {
            v = 0.0;
        }
        if !v.is_finite() {
            return SystemSolveOutput::err("Error de cálculo");
        }
        values.push(SolvedRoot {
            label: unknown_label(u).to_string(),
            value: Complex::real(v),
            symbolic: None,
            is_complex: false,
        });
    }
    SystemSolveOutput {
        status: "unique".to_string(),
        message: String::new(),
        is_nonlinear: false,
        sets: vec![SystemSolutionSet { values }],
    }
}

/// Replaces variables in `expr` according to `map`.
fn substitute_expr(expr: &Expr, map: &dyn Fn(VarKind) -> Option<Expr>) -> Expr {
    match expr {
        Expr::Num(c) => Expr::Num(*c),
        Expr::Var(v) => map(*v).unwrap_or_else(|| Expr::Var(*v)),
        Expr::Neg(a) => Expr::Neg(Box::new(substitute_expr(a, map))),
        Expr::Add(a, b) => Expr::Add(
            Box::new(substitute_expr(a, map)),
            Box::new(substitute_expr(b, map)),
        ),
        Expr::Sub(a, b) => Expr::Sub(
            Box::new(substitute_expr(a, map)),
            Box::new(substitute_expr(b, map)),
        ),
        Expr::Mul(a, b) => Expr::Mul(
            Box::new(substitute_expr(a, map)),
            Box::new(substitute_expr(b, map)),
        ),
        Expr::Div(a, b) => Expr::Div(
            Box::new(substitute_expr(a, map)),
            Box::new(substitute_expr(b, map)),
        ),
        Expr::Pow(a, b) => Expr::Pow(
            Box::new(substitute_expr(a, map)),
            Box::new(substitute_expr(b, map)),
        ),
        Expr::NthRoot(a, b) => Expr::NthRoot(
            Box::new(substitute_expr(a, map)),
            Box::new(substitute_expr(b, map)),
        ),
        Expr::LogN(a, b) => Expr::LogN(
            Box::new(substitute_expr(a, map)),
            Box::new(substitute_expr(b, map)),
        ),
        Expr::Factorial(a) => Expr::Factorial(Box::new(substitute_expr(a, map))),
        Expr::Func(f, a) => Expr::Func(*f, Box::new(substitute_expr(a, map))),
        Expr::Deriv(a, b) => Expr::Deriv(
            Box::new(substitute_expr(a, map)),
            Box::new(substitute_expr(b, map)),
        ),
        Expr::Integ(a, b, c) => Expr::Integ(
            Box::new(substitute_expr(a, map)),
            Box::new(substitute_expr(b, map)),
            Box::new(substitute_expr(c, map)),
        ),
    }
}

/// Applies exact affine transformation `a * root + b` to a `SymbolicRoot`.
fn affine_symbolic_root(sym: &SymbolicRoot, a: Rat, b: Rat) -> Option<SymbolicRoot> {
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
fn sym_as_rat(sym: &Option<SymbolicRoot>) -> Option<Rat> {
    match sym {
        Some(SymbolicRoot::Rational { p, q }) => Rat::new(*p, *q),
        _ => None,
    }
}

/// Computes exact `SymbolicRoot` for `sqrt(val)` when `val >= 0` is rational.
fn sqrt_rat_symbolic(val: Rat, neg: bool) -> Option<SymbolicRoot> {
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

/// Bivariate degree <= 2 polynomial over exact `Rat`:
/// `c0 + cu*u + cv*v + cuu*u^2 + cuv*u*v + cvv*v^2`
#[derive(Clone, Copy, Debug)]
struct BivQuad {
    c0: Rat,
    cu: Rat,
    cv: Rat,
    cuu: Rat,
    cuv: Rat,
    cvv: Rat,
}

impl BivQuad {
    fn constant(c: Rat) -> Self {
        Self {
            c0: c,
            cu: Rat::ZERO,
            cv: Rat::ZERO,
            cuu: Rat::ZERO,
            cuv: Rat::ZERO,
            cvv: Rat::ZERO,
        }
    }

    fn var_u() -> Self {
        Self {
            c0: Rat::ZERO,
            cu: Rat::ONE,
            cv: Rat::ZERO,
            cuu: Rat::ZERO,
            cuv: Rat::ZERO,
            cvv: Rat::ZERO,
        }
    }

    fn var_v() -> Self {
        Self {
            c0: Rat::ZERO,
            cu: Rat::ZERO,
            cv: Rat::ONE,
            cuu: Rat::ZERO,
            cuv: Rat::ZERO,
            cvv: Rat::ZERO,
        }
    }

    fn total_deg(&self) -> usize {
        if !self.cuu.is_zero() || !self.cuv.is_zero() || !self.cvv.is_zero() {
            2
        } else if !self.cu.is_zero() || !self.cv.is_zero() {
            1
        } else {
            0
        }
    }

    fn neg(&self) -> Option<Self> {
        Some(Self {
            c0: self.c0.checked_neg()?,
            cu: self.cu.checked_neg()?,
            cv: self.cv.checked_neg()?,
            cuu: self.cuu.checked_neg()?,
            cuv: self.cuv.checked_neg()?,
            cvv: self.cvv.checked_neg()?,
        })
    }

    fn add(&self, o: &Self) -> Option<Self> {
        Some(Self {
            c0: self.c0.checked_add(o.c0)?,
            cu: self.cu.checked_add(o.cu)?,
            cv: self.cv.checked_add(o.cv)?,
            cuu: self.cuu.checked_add(o.cuu)?,
            cuv: self.cuv.checked_add(o.cuv)?,
            cvv: self.cvv.checked_add(o.cvv)?,
        })
    }

    fn sub(&self, o: &Self) -> Option<Self> {
        self.add(&o.neg()?)
    }

    fn mul(&self, o: &Self) -> Option<Self> {
        if self.total_deg() + o.total_deg() > 2 {
            return None;
        }
        let c0 = self.c0.checked_mul(o.c0)?;
        let cu = self.c0.checked_mul(o.cu)?.checked_add(self.cu.checked_mul(o.c0)?)?;
        let cv = self.c0.checked_mul(o.cv)?.checked_add(self.cv.checked_mul(o.c0)?)?;
        let cuu = self
            .c0
            .checked_mul(o.cuu)?
            .checked_add(self.cu.checked_mul(o.cu)?)?
            .checked_add(self.cuu.checked_mul(o.c0)?)?;
        let cvv = self
            .c0
            .checked_mul(o.cvv)?
            .checked_add(self.cv.checked_mul(o.cv)?)?
            .checked_add(self.cvv.checked_mul(o.c0)?)?;
        let cuv = self
            .c0
            .checked_mul(o.cuv)?
            .checked_add(self.cu.checked_mul(o.cv)?)?
            .checked_add(self.cv.checked_mul(o.cu)?)?
            .checked_add(self.cuv.checked_mul(o.c0)?)?;
        Some(Self {
            c0,
            cu,
            cv,
            cuu,
            cuv,
            cvv,
        })
    }

    fn is_bilinear(&self) -> bool {
        self.cuu.is_zero() && self.cvv.is_zero() && !self.cuv.is_zero()
    }

    fn is_diagonal(&self) -> bool {
        self.cu.is_zero() && self.cv.is_zero() && self.cuv.is_zero()
    }

    fn eval_f64(&self, u: f64, v: f64) -> f64 {
        self.c0.to_f64()
            + self.cu.to_f64() * u
            + self.cv.to_f64() * v
            + self.cuu.to_f64() * u * u
            + self.cuv.to_f64() * u * v
            + self.cvv.to_f64() * v * v
    }

    /// Coefficients as polynomial in `v`: `(A, B(u), C(u))`
    fn in_v_polys(&self) -> Option<(Rat, PolyRat, PolyRat)> {
        let b = PolyRat {
            coeffs: vec![self.cv, self.cuv],
        };
        let mut bt = b;
        bt.trim();
        let mut ct = PolyRat {
            coeffs: vec![self.c0, self.cu, self.cuu],
        };
        ct.trim();
        Some((self.cvv, bt, ct))
    }

    /// Evaluates `q(u, v)` as a univariate `PolyRat` in `v` for a given rational `u`.
    fn at_u_rat(&self, u: Rat) -> Option<PolyRat> {
        let u2 = u.checked_mul(u)?;
        let c0 = self
            .c0
            .checked_add(self.cu.checked_mul(u)?)?
            .checked_add(self.cuu.checked_mul(u2)?)?;
        let c1 = self.cv.checked_add(self.cuv.checked_mul(u)?)?;
        let c2 = self.cvv;
        let mut p = PolyRat {
            coeffs: vec![c0, c1, c2],
        };
        p.trim();
        Some(p)
    }

    /// Evaluates `q(u, v)` as univariate `f64` coeffs `[c0, c1, c2]` in `v` for `u`.
    fn at_u_f64(&self, u: f64) -> [f64; 3] {
        let c0 = self.c0.to_f64() + self.cu.to_f64() * u + self.cuu.to_f64() * u * u;
        let c1 = self.cv.to_f64() + self.cuv.to_f64() * u;
        let c2 = self.cvv.to_f64();
        [c0, c1, c2]
    }
}

fn extract_biv_quad(
    expr: &Expr,
    u: VarKind,
    v: VarKind,
    env: &EvalEnv<'_>,
) -> Result<Option<BivQuad>, MathError> {
    let unknowns = [u, v];
    if !expr_has_any_unknown(expr, &unknowns) {
        return Ok(eval_const_exact_rat(expr, env)?.map(BivQuad::constant));
    }
    match expr {
        Expr::Var(var) if *var == u => Ok(Some(BivQuad::var_u())),
        Expr::Var(var) if *var == v => Ok(Some(BivQuad::var_v())),
        Expr::Neg(a) => Ok(extract_biv_quad(a, u, v, env)?.and_then(|x| x.neg())),
        Expr::Add(a, b) => {
            let ea = extract_biv_quad(a, u, v, env)?;
            let eb = extract_biv_quad(b, u, v, env)?;
            Ok(match (ea, eb) {
                (Some(x), Some(y)) => x.add(&y),
                _ => None,
            })
        }
        Expr::Sub(a, b) => {
            let ea = extract_biv_quad(a, u, v, env)?;
            let eb = extract_biv_quad(b, u, v, env)?;
            Ok(match (ea, eb) {
                (Some(x), Some(y)) => x.sub(&y),
                _ => None,
            })
        }
        Expr::Mul(a, b) => {
            let ea = extract_biv_quad(a, u, v, env)?;
            let eb = extract_biv_quad(b, u, v, env)?;
            Ok(match (ea, eb) {
                (Some(x), Some(y)) => x.mul(&y),
                _ => None,
            })
        }
        Expr::Div(a, b) => {
            if expr_has_any_unknown(b, &unknowns) {
                return Ok(None);
            }
            let Some(d) = eval_const_exact_rat(b, env)? else {
                return Ok(None);
            };
            if d.is_zero() {
                return Err(MathError::Calc);
            }
            let inv = BivQuad::constant(Rat::new(d.den, d.num).ok_or(MathError::Calc)?);
            Ok(extract_biv_quad(a, u, v, env)?.and_then(|x| x.mul(&inv)))
        }
        Expr::Pow(a, b) => {
            if expr_has_any_unknown(b, &unknowns) {
                return Ok(None);
            }
            let Some(e) = eval_const_exact_rat(b, env)? else {
                return Ok(None);
            };
            if e.den != 1 {
                return Ok(None);
            }
            match e.num {
                0 => Ok(Some(BivQuad::constant(Rat::ONE))),
                1 => extract_biv_quad(a, u, v, env),
                2 => Ok(extract_biv_quad(a, u, v, env)?.and_then(|x| x.mul(&x))),
                _ => Ok(None),
            }
        }
        _ => Ok(None),
    }
}

fn solve_biv_quad_pair(
    q1: BivQuad,
    q2: BivQuad,
    u: VarKind,
    v: VarKind,
) -> Option<Vec<(SolvedRoot, SolvedRoot)>> {
    let lu = unknown_label(u).to_string();
    let lv = unknown_label(v).to_string();

    // Case 1: Both diagonal (c0 + cuu*u^2 + cvv*v^2 = 0)
    if q1.is_diagonal() && q2.is_diagonal() {
        let m = vec![
            vec![q1.cuu, q1.cvv, q1.c0.checked_neg()?],
            vec![q2.cuu, q2.cvv, q2.c0.checked_neg()?],
        ];
        let mat = m;
        let det = mat[0][0]
            .checked_mul(mat[1][1])?
            .checked_sub(mat[0][1].checked_mul(mat[1][0])?)?;
        if det.is_zero() {
            return None;
        }
        let u2 = mat[0][2]
            .checked_mul(mat[1][1])?
            .checked_sub(mat[0][1].checked_mul(mat[1][2])?)?
            .checked_div(det)?;
        let v2 = mat[0][0]
            .checked_mul(mat[1][2])?
            .checked_sub(mat[0][2].checked_mul(mat[1][0])?)?
            .checked_div(det)?;

        if u2.num < 0 || v2.num < 0 {
            return Some(Vec::new()); // no real solutions
        }
        let u_signs: &[bool] = if u2.is_zero() { &[false] } else { &[false, true] };
        let v_signs: &[bool] = if v2.is_zero() { &[false] } else { &[false, true] };
        let mut pairs = Vec::new();
        for &su in u_signs {
            let ur_f = if su { -u2.to_f64().sqrt() } else { u2.to_f64().sqrt() };
            let usym = sqrt_rat_symbolic(u2, su);
            for &sv in v_signs {
                let vr_f = if sv { -v2.to_f64().sqrt() } else { v2.to_f64().sqrt() };
                let vsym = sqrt_rat_symbolic(v2, sv);
                pairs.push((
                    SolvedRoot {
                        label: lu.clone(),
                        value: Complex::real(ur_f),
                        symbolic: usym.clone(),
                        is_complex: false,
                    },
                    SolvedRoot {
                        label: lv.clone(),
                        value: Complex::real(vr_f),
                        symbolic: vsym,
                        is_complex: false,
                    },
                ));
            }
        }
        return Some(pairs);
    }

    // Case 2: Bilinear substitution (cuu == 0, cvv == 0, cuv != 0)
    if q1.is_bilinear() || q2.is_bilinear() {
        let (bil, oth) = if q1.is_bilinear() { (q1, q2) } else { (q2, q1) };
        // v = -N(u) / D(u), N(u) = c0 + cu*u, D(u) = cv + cuv*u
        let num_v = PolyRat {
            coeffs: vec![bil.c0.checked_neg()?, bil.cu.checked_neg()?],
        };
        let den_v = PolyRat {
            coeffs: vec![bil.cv, bil.cuv],
        };
        let mut num_vt = num_v;
        num_vt.trim();
        let mut den_vt = den_v;
        den_vt.trim();

        let (oa, ob, oc) = oth.in_v_polys()?;
        // oth(u, -num/den) * den^2 = oa * num^2 + ob * num * den + oc * den^2
        let den2 = den_vt.mul(&den_vt)?;
        let term1 = PolyRat::constant(oa).mul(&num_vt.mul(&num_vt)?)?;
        let term2 = ob.mul(&num_vt)?.mul(&den_vt)?;
        let term3 = oc.mul(&den2)?;
        let res = term1.add(&term2)?.add(&term3)?;
        if res.is_zero() || res.degree() > 4 {
            return None;
        }
        let u_sol = solve_poly_rat(&res, &[]);
        let mut pairs = Vec::new();
        for ur in u_sol.roots {
            if ur.is_complex || ur.value.im.abs() > 1e-8 {
                continue;
            }
            let uf = ur.value.re;
            let df = bil.cv.to_f64() + bil.cuv.to_f64() * uf;
            if df.abs() < 1e-10 {
                continue;
            }
            let nf = -(bil.c0.to_f64() + bil.cu.to_f64() * uf);
            let vf = nf / df;
            if q1.eval_f64(uf, vf).abs() > 1e-6 || q2.eval_f64(uf, vf).abs() > 1e-6 {
                continue;
            }
            let vsym = if let Some(u_rat) = sym_as_rat(&ur.symbolic) {
                let d_rat = bil.cv.checked_add(bil.cuv.checked_mul(u_rat)?)?;
                if d_rat.is_zero() {
                    None
                } else {
                    let n_rat = bil
                        .c0
                        .checked_add(bil.cu.checked_mul(u_rat)?)?
                        .checked_neg()?;
                    n_rat.checked_div(d_rat).map(SymbolicRoot::from_rat)
                }
            } else {
                None
            };
            pairs.push((
                SolvedRoot {
                    label: lu.clone(),
                    value: Complex::real(uf),
                    symbolic: ur.symbolic,
                    is_complex: false,
                },
                SolvedRoot {
                    label: lv.clone(),
                    value: Complex::real(vf),
                    symbolic: vsym,
                    is_complex: false,
                },
            ));
        }
        return Some(pairs);
    }

    // Case 3: General Sylvester resultant eliminating v between A1*v^2 + B1(u)*v + C1(u) and A2*v^2 + B2(u)*v + C2(u)
    let (a1, b1, c1) = q1.in_v_polys()?;
    let (a2, b2, c2) = q2.in_v_polys()?;
    let resultant = if a1.is_zero() && a2.is_zero() {
        b1.mul(&c2)?.sub(&b2.mul(&c1)?)?
    } else if a1.is_zero() {
        // a2*c1^2 - b2*b1*c1 + c2*b1^2
        let t1 = PolyRat::constant(a2).mul(&c1.mul(&c1)?)?;
        let t2 = b2.mul(&b1)?.mul(&c1)?;
        let t3 = c2.mul(&b1.mul(&b1)?)?;
        t1.sub(&t2)?.add(&t3)?
    } else if a2.is_zero() {
        let t1 = PolyRat::constant(a1).mul(&c2.mul(&c2)?)?;
        let t2 = b1.mul(&b2)?.mul(&c2)?;
        let t3 = c1.mul(&b2.mul(&b2)?)?;
        t1.sub(&t2)?.add(&t3)?
    } else {
        // (a1*c2 - a2*c1)^2 - (a1*b2 - a2*b1)*(b1*c2 - b2*c1)
        let d_ac = PolyRat::constant(a1).mul(&c2)?.sub(&PolyRat::constant(a2).mul(&c1)?)?;
        let d_ab = PolyRat::constant(a1).mul(&b2)?.sub(&PolyRat::constant(a2).mul(&b1)?)?;
        let d_bc = b1.mul(&c2)?.sub(&b2.mul(&c1)?)?;
        d_ac.mul(&d_ac)?.sub(&d_ab.mul(&d_bc)?)?
    };

    if resultant.is_zero() || resultant.degree() > 4 {
        return None;
    }

    let u_sol = solve_poly_rat(&resultant, &[]);
    let mut pairs = Vec::new();
    for ur in u_sol.roots {
        if ur.is_complex || ur.value.im.abs() > 1e-8 {
            continue;
        }
        let uf = ur.value.re;
        // Prefer exact v solve when u is rational
        let v_roots: Vec<SolvedRoot> = if let Some(u_rat) = sym_as_rat(&ur.symbolic) {
            let p1 = q1.at_u_rat(u_rat)?;
            let p2 = q2.at_u_rat(u_rat)?;
            let chosen = if !p1.is_zero() && p1.degree() <= p2.degree() && p1.degree() >= 1 {
                p1
            } else if !p2.is_zero() && p2.degree() >= 1 {
                p2
            } else {
                continue;
            };
            solve_poly_rat(&chosen, &[]).roots
        } else {
            let c1v = q1.at_u_f64(uf);
            let c2v = q2.at_u_f64(uf);
            let deg1 = if c1v[2].abs() > 1e-11 { 2 } else if c1v[1].abs() > 1e-11 { 1 } else { 0 };
            let deg2 = if c2v[2].abs() > 1e-11 { 2 } else if c2v[1].abs() > 1e-11 { 1 } else { 0 };
            let chosen: &[f64] = if deg1 == 1 {
                &c1v[..2]
            } else if deg2 == 1 {
                &c2v[..2]
            } else if deg1 == 2 {
                &c1v[..3]
            } else if deg2 == 2 {
                &c2v[..3]
            } else {
                continue;
            };
            solve_poly_f64(chosen, &[]).roots
        };

        for vr in v_roots {
            if vr.is_complex || vr.value.im.abs() > 1e-8 {
                continue;
            }
            let vf = vr.value.re;
            if q1.eval_f64(uf, vf).abs() <= 1e-6 && q2.eval_f64(uf, vf).abs() <= 1e-6 {
                pairs.push((
                    SolvedRoot {
                        label: lu.clone(),
                        value: Complex::real(uf),
                        symbolic: ur.symbolic.clone(),
                        is_complex: false,
                    },
                    SolvedRoot {
                        label: lv.clone(),
                        value: Complex::real(vf),
                        symbolic: vr.symbolic,
                        is_complex: false,
                    },
                ));
            }
        }
    }

    Some(pairs)
}

fn solve_2d_linear_sub(
    lin_eq: &Expr,
    oth_eq: &Expr,
    u: VarKind,
    v: VarKind,
    env: &EvalEnv<'_>,
) -> Option<Vec<(SolvedRoot, SolvedRoot)>> {
    let unknowns = [u, v];
    let lu = unknown_label(u).to_string();
    let lv = unknown_label(v).to_string();

    // Try exact Rat affine first
    if let Ok(Some(aff)) = extract_affine_rat(lin_eq, &unknowns, env) {
        let cu = aff.coeffs[0];
        let cv = aff.coeffs[1];
        let c0 = aff.c0;
        // Prefer solving for v if cv != 0, else for u if cu != 0
        let (solve_for_v, a_rat, b_rat) = if !cv.is_zero() {
            (true, cu.checked_neg()?.checked_div(cv)?, c0.checked_neg()?.checked_div(cv)?)
        } else if !cu.is_zero() {
            (false, cv.checked_neg()?.checked_div(cu)?, c0.checked_neg()?.checked_div(cu)?)
        } else {
            return None;
        };

        let (free_var, dep_var) = if solve_for_v { (u, v) } else { (v, u) };
        let a_expr = if a_rat.den == 1 {
            Expr::Num(Complex::real(a_rat.num as f64))
        } else {
            Expr::Div(
                Box::new(Expr::Num(Complex::real(a_rat.num as f64))),
                Box::new(Expr::Num(Complex::real(a_rat.den as f64))),
            )
        };
        let b_expr = if b_rat.den == 1 {
            Expr::Num(Complex::real(b_rat.num as f64))
        } else {
            Expr::Div(
                Box::new(Expr::Num(Complex::real(b_rat.num as f64))),
                Box::new(Expr::Num(Complex::real(b_rat.den as f64))),
            )
        };
        let dep_expr = Expr::Add(
            Box::new(Expr::Mul(Box::new(a_expr), Box::new(Expr::Var(VarKind::X)))),
            Box::new(b_expr),
        );

        let eq_1d = substitute_expr(oth_eq, &|var| {
            if var == free_var {
                Some(Expr::Var(VarKind::X))
            } else if var == dep_var {
                Some(dep_expr.clone())
            } else {
                None
            }
        });

        let sol = solve_1d_expr(&eq_1d, env).ok()?;
        let a_c = Complex::real(a_rat.to_f64());
        let b_c = Complex::real(b_rat.to_f64());

        let mut real_pairs = Vec::new();
        let mut cplx_pairs = Vec::new();
        for fr in sol.roots {
            let dv = a_c.mul(fr.value).ok()?.add(b_c).ok()?.clean_tiny();
            let dsym = fr.symbolic.as_ref().and_then(|s| affine_symbolic_root(s, a_rat, b_rat));
            let is_cx = fr.is_complex || dv.im.abs() > 1e-9;

            let (ur, vr) = if solve_for_v {
                (
                    SolvedRoot {
                        label: lu.clone(),
                        value: fr.value,
                        symbolic: fr.symbolic,
                        is_complex: is_cx,
                    },
                    SolvedRoot {
                        label: lv.clone(),
                        value: dv,
                        symbolic: dsym,
                        is_complex: is_cx,
                    },
                )
            } else {
                (
                    SolvedRoot {
                        label: lu.clone(),
                        value: dv,
                        symbolic: dsym,
                        is_complex: is_cx,
                    },
                    SolvedRoot {
                        label: lv.clone(),
                        value: fr.value,
                        symbolic: fr.symbolic,
                        is_complex: is_cx,
                    },
                )
            };

            if is_cx {
                cplx_pairs.push((ur, vr));
            } else {
                real_pairs.push((ur, vr));
            }
        }
        return if !real_pairs.is_empty() {
            Some(real_pairs)
        } else {
            Some(cplx_pairs)
        };
    }

    // Fallback: f64 affine substitution
    if let Ok(Some(aff)) = extract_affine_f64(lin_eq, &unknowns, env) {
        let cu = aff.coeffs[0];
        let cv = aff.coeffs[1];
        let c0 = aff.c0;
        let (solve_for_v, a, b) = if cv.abs() > 1e-12 {
            (true, -cu / cv, -c0 / cv)
        } else if cu.abs() > 1e-12 {
            (false, -cv / cu, -c0 / cu)
        } else {
            return None;
        };

        let (free_var, dep_var) = if solve_for_v { (u, v) } else { (v, u) };
        let dep_expr = Expr::Add(
            Box::new(Expr::Mul(
                Box::new(Expr::Num(Complex::real(a))),
                Box::new(Expr::Var(VarKind::X)),
            )),
            Box::new(Expr::Num(Complex::real(b))),
        );
        let eq_1d = substitute_expr(oth_eq, &|var| {
            if var == free_var {
                Some(Expr::Var(VarKind::X))
            } else if var == dep_var {
                Some(dep_expr.clone())
            } else {
                None
            }
        });
        let sol = solve_1d_expr(&eq_1d, env).ok()?;
        let a_c = Complex::real(a);
        let b_c = Complex::real(b);
        let mut real_pairs = Vec::new();
        let mut cplx_pairs = Vec::new();
        for fr in sol.roots {
            let dv = a_c.mul(fr.value).ok()?.add(b_c).ok()?.clean_tiny();
            let is_cx = fr.is_complex || dv.im.abs() > 1e-9;
            let (ur, vr) = if solve_for_v {
                (
                    SolvedRoot {
                        label: lu.clone(),
                        value: fr.value,
                        symbolic: None,
                        is_complex: is_cx,
                    },
                    SolvedRoot {
                        label: lv.clone(),
                        value: dv,
                        symbolic: None,
                        is_complex: is_cx,
                    },
                )
            } else {
                (
                    SolvedRoot {
                        label: lu.clone(),
                        value: dv,
                        symbolic: None,
                        is_complex: is_cx,
                    },
                    SolvedRoot {
                        label: lv.clone(),
                        value: fr.value,
                        symbolic: None,
                        is_complex: is_cx,
                    },
                )
            };
            if is_cx {
                cplx_pairs.push((ur, vr));
            } else {
                real_pairs.push((ur, vr));
            }
        }
        return if !real_pairs.is_empty() {
            Some(real_pairs)
        } else {
            Some(cplx_pairs)
        };
    }

    None
}

fn solve_2d_numerical_newton(
    eq1: &Expr,
    eq2: &Expr,
    u: VarKind,
    v: VarKind,
    env: &EvalEnv<'_>,
) -> Vec<(SolvedRoot, SolvedRoot)> {
    let eval_f = |uv: f64, vv: f64| -> Option<(f64, f64)> {
        if !uv.is_finite() || !vv.is_finite() || uv.abs() > 1e7 || vv.abs() > 1e7 {
            return None;
        }
        let bindings = [(u, Complex::real(uv)), (v, Complex::real(vv))];
        let r1 = eval_expr_vars(eq1, env, &bindings).ok()?.clean_tiny();
        let r2 = eval_expr_vars(eq2, env, &bindings).ok()?.clean_tiny();
        if !r1.is_finite() || !r2.is_finite() || r1.im.abs() > 1e-8 || r2.im.abs() > 1e-8 {
            return None;
        }
        Some((r1.re, r2.re))
    };

    let mut seeds: Vec<(f64, f64)> = Vec::with_capacity(86);
    seeds.push((0.1, 0.1));
    seeds.push((0.5, 0.5));
    seeds.push((-0.5, 0.5));
    seeds.push((0.5, -0.5));
    seeds.push((-0.5, -0.5));
    for i in 0..9 {
        let su = -8.0 + (i as f64) * 2.0;
        for j in 0..9 {
            let sv = -8.0 + (j as f64) * 2.0;
            seeds.push((su, sv));
        }
    }

    let mut found: Vec<(f64, f64)> = Vec::new();
    for (su, sv) in seeds {
        if found.len() >= 8 {
            break;
        }
        let (mut cu, mut cv) = (su, sv);
        let Some((mut f1, mut f2)) = eval_f(cu, cv) else {
            continue;
        };
        let mut norm = f1.hypot(f2);
        for _ in 0..40 {
            if norm < 1e-11 {
                break;
            }
            let hu = 1e-6 * cu.abs().max(1.0);
            let hv = 1e-6 * cv.abs().max(1.0);
            let (Some((f1up, f2up)), Some((f1um, f2um))) = (eval_f(cu + hu, cv), eval_f(cu - hu, cv)) else {
                break;
            };
            let (Some((f1vp, f2vp)), Some((f1vm, f2vm))) = (eval_f(cu, cv + hv), eval_f(cu, cv - hv)) else {
                break;
            };
            let j11 = (f1up - f1um) / (2.0 * hu);
            let j21 = (f2up - f2um) / (2.0 * hu);
            let j12 = (f1vp - f1vm) / (2.0 * hv);
            let j22 = (f2vp - f2vm) / (2.0 * hv);
            let det = j11 * j22 - j12 * j21;
            if !det.is_finite() || det.abs() < 1e-14 {
                break;
            }
            let du = (f1 * j22 - f2 * j12) / det;
            let dv = (j11 * f2 - j21 * f1) / det;
            if !du.is_finite() || !dv.is_finite() {
                break;
            }
            let mut alpha = 1.0;
            let mut improved = false;
            for _ in 0..10 {
                let nu = cu - alpha * du;
                let nv = cv - alpha * dv;
                if let Some((nf1, nf2)) = eval_f(nu, nv) {
                    let nn = nf1.hypot(nf2);
                    if nn < norm {
                        cu = nu;
                        cv = nv;
                        f1 = nf1;
                        f2 = nf2;
                        norm = nn;
                        improved = true;
                        break;
                    }
                }
                alpha *= 0.5;
            }
            if !improved {
                break;
            }
        }

        if norm >= 1e-7 {
            continue;
        }
        // Snap near-integers if verified
        let ru = cu.round();
        if (cu - ru).abs() < 1e-8 {
            if let Some((a, b)) = eval_f(ru, cv) {
                if a.hypot(b) < 1e-9 {
                    cu = ru;
                }
            }
        }
        let rv = cv.round();
        if (cv - rv).abs() < 1e-8 {
            if let Some((a, b)) = eval_f(cu, rv) {
                if a.hypot(b) < 1e-9 {
                    cv = rv;
                }
            }
        }
        if cu.abs() < 1e-12 {
            cu = 0.0;
        }
        if cv.abs() < 1e-12 {
            cv = 0.0;
        }
        // Check continuity around candidate to reject poles/asymptotes
        let d = 1e-5 * cu.abs().max(cv.abs()).max(1.0);
        let ok_neighbors = eval_f(cu + d, cv).map(|(a, b)| a.hypot(b) < 1e5).unwrap_or(true)
            && eval_f(cu - d, cv).map(|(a, b)| a.hypot(b) < 1e5).unwrap_or(true)
            && eval_f(cu, cv + d).map(|(a, b)| a.hypot(b) < 1e5).unwrap_or(true)
            && eval_f(cu, cv - d).map(|(a, b)| a.hypot(b) < 1e5).unwrap_or(true);
        if !ok_neighbors {
            continue;
        }
        if !found.iter().any(|&(eu, ev)| (eu - cu).hypot(ev - cv) < 1e-5) {
            found.push((cu, cv));
        }
    }

    let lu = unknown_label(u).to_string();
    let lv = unknown_label(v).to_string();
    found
        .into_iter()
        .map(|(uv, vv)| {
            (
                SolvedRoot {
                    label: lu.clone(),
                    value: Complex::real(uv),
                    symbolic: None,
                    is_complex: false,
                },
                SolvedRoot {
                    label: lv.clone(),
                    value: Complex::real(vv),
                    symbolic: None,
                    is_complex: false,
                },
            )
        })
        .collect()
}

fn finalize_2d_pairs(mut pairs: Vec<(SolvedRoot, SolvedRoot)>) -> SystemSolveOutput {
    // Deduplicate
    let mut unique: Vec<(SolvedRoot, SolvedRoot)> = Vec::new();
    for (a, b) in pairs.drain(..) {
        let dup = unique.iter().any(|(ea, eb)| {
            (ea.value.re - a.value.re).abs() < 1e-6
                && (ea.value.im - a.value.im).abs() < 1e-6
                && (eb.value.re - b.value.re).abs() < 1e-6
                && (eb.value.im - b.value.im).abs() < 1e-6
        });
        if !dup {
            unique.push((a, b));
        }
    }
    if unique.is_empty() {
        return SystemSolveOutput {
            status: "inconsistent".to_string(),
            message: "Sin solución real".to_string(),
            is_nonlinear: true,
            sets: Vec::new(),
        };
    }

    unique.sort_by(|(a1, b1), (a2, b2)| {
        let c1 = a1.value.re.total_cmp(&a2.value.re);
        if c1 != Ordering::Equal && (a1.value.re - a2.value.re).abs() > 1e-8 {
            return c1;
        }
        let c2 = b1.value.re.total_cmp(&b2.value.re);
        if c2 != Ordering::Equal && (b1.value.re - b2.value.re).abs() > 1e-8 {
            return c2;
        }
        a1.value.im.total_cmp(&a2.value.im)
    });
    unique.truncate(8);

    let any_complex = unique.iter().any(|(a, b)| a.is_complex || b.is_complex);
    let count = unique.len();
    let sets: Vec<SystemSolutionSet> = unique
        .into_iter()
        .map(|(a, b)| SystemSolutionSet { values: vec![a, b] })
        .collect();

    if count == 1 {
        SystemSolveOutput {
            status: "unique".to_string(),
            message: if any_complex {
                "Solución compleja".to_string()
            } else {
                "Sistema no lineal".to_string()
            },
            is_nonlinear: true,
            sets,
        }
    } else {
        SystemSolveOutput {
            status: "multiple".to_string(),
            message: if any_complex {
                format!("{} soluciones complejas", count)
            } else {
                format!("{} soluciones", count)
            },
            is_nonlinear: true,
            sets,
        }
    }
}

pub fn solve_unordered_system(equations: &[Slot], env: &EvalEnv<'_>) -> SystemSolveOutput {
    let mut diffs: Vec<Expr> = Vec::new();
    let mut present = [false; 4];

    for (raw_idx, slot) in equations.iter().enumerate() {
        if slot.is_empty() {
            continue;
        }
        let eq_num = raw_idx + 1;
        if slot.has_sto() {
            return SystemSolveOutput::err(&format!("Sintaxis inválida en la ecuación {}", eq_num));
        }
        let eq_positions: Vec<usize> = slot
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| if matches!(n, Node::Eq) { Some(i) } else { None })
            .collect();

        if eq_positions.len() > 1 {
            return SystemSolveOutput::err(&format!(
                "La ecuación {} tiene más de un signo =",
                eq_num
            ));
        }

        let diff = if let Some(&eq_idx) = eq_positions.first() {
            let lhs_nodes = &slot.nodes[..eq_idx];
            let rhs_nodes = &slot.nodes[eq_idx + 1..];
            if lhs_nodes.is_empty() || rhs_nodes.is_empty() {
                return SystemSolveOutput::err(&format!(
                    "Falta un lado del = en la ecuación {}",
                    eq_num
                ));
            }
            let Ok(lhs) = compile_nodes(lhs_nodes, 0) else {
                return SystemSolveOutput::err(&format!("Error de sintaxis en la ecuación {}", eq_num));
            };
            let Ok(rhs) = compile_nodes(rhs_nodes, 0) else {
                return SystemSolveOutput::err(&format!("Error de sintaxis en la ecuación {}", eq_num));
            };
            Expr::Sub(Box::new(lhs), Box::new(rhs))
        } else {
            match compile_nodes(&slot.nodes, 0) {
                Ok(e) => e,
                Err(_) => {
                    return SystemSolveOutput::err(&format!(
                        "Error de sintaxis en la ecuación {}",
                        eq_num
                    ));
                }
            }
        };
        collect_expr_unknowns(&diff, &mut present);
        diffs.push(diff);
    }

    if diffs.len() < 2 {
        return SystemSolveOutput::err("Introduce al menos 2 ecuaciones");
    }

    let unknowns: Vec<VarKind> = SYSTEM_UNKNOWNS
        .iter()
        .enumerate()
        .filter_map(|(i, &u)| if present[i] { Some(u) } else { None })
        .collect();

    if unknowns.is_empty() {
        return SystemSolveOutput::err("Introduce al menos una incógnita (x, y, z, w)");
    }

    // Path A: Exact Rational Linear System
    let mut rat_rows: Option<Vec<Vec<Rat>>> = Some(Vec::with_capacity(diffs.len()));
    for d in &diffs {
        match extract_affine_rat(d, &unknowns, env) {
            Ok(Some(aff)) => {
                let mut row = aff.coeffs;
                match aff.c0.checked_neg() {
                    Some(rhs) => row.push(rhs),
                    None => {
                        rat_rows = None;
                        break;
                    }
                }
                if let Some(ref mut rows) = rat_rows {
                    rows.push(row);
                }
            }
            Ok(None) => {
                rat_rows = None;
                break;
            }
            Err(_) => {
                return SystemSolveOutput::err("Error de cálculo en las ecuaciones");
            }
        }
    }
    if let Some(rows) = rat_rows {
        if let Some(res) = solve_rect_system_exact_rat(rows, &unknowns) {
            return res;
        }
    }

    // Path B: Float Linear System (handles irrational constants like π, √2)
    let mut f64_rows: Option<Vec<Vec<f64>>> = Some(Vec::with_capacity(diffs.len()));
    for d in &diffs {
        match extract_affine_f64(d, &unknowns, env) {
            Ok(Some(aff)) => {
                let mut row = aff.coeffs;
                row.push(-aff.c0);
                if let Some(ref mut rows) = f64_rows {
                    rows.push(row);
                }
            }
            Ok(None) => {
                f64_rows = None;
                break;
            }
            Err(_) => {
                return SystemSolveOutput::err("Error de cálculo en las ecuaciones");
            }
        }
    }
    if let Some(rows) = f64_rows {
        return solve_rect_system_f64(rows, &unknowns);
    }

    // Path C: Non-Linear 2-Variable Systems (exactly 2 equations and 2 unknowns)
    if unknowns.len() > 2 {
        return SystemSolveOutput::err("Sistemas no lineales admitidos hasta 2 incógnitas");
    }
    if unknowns.len() == 1 && diffs.len() == 2 {
        // Rare case: 2 equations in 1 unknown — solve first and verify second
        let u = unknowns[0];
        let e1 = substitute_expr(&diffs[0], &|v| if v == u { Some(Expr::Var(VarKind::X)) } else { None });
        let Ok(sol) = solve_1d_expr(&e1, env) else {
            return SystemSolveOutput::err("No se pudo resolver el sistema");
        };
        let mut sets = Vec::new();
        for mut r in sol.roots {
            let bindings = [(u, r.value)];
            if let Ok(val2) = eval_expr_vars(&diffs[1], env, &bindings) {
                if val2.abs() < 1e-6 {
                    r.label = unknown_label(u).to_string();
                    sets.push(SystemSolutionSet { values: vec![r] });
                }
            }
        }
        return if sets.is_empty() {
            SystemSolveOutput {
                status: "inconsistent".to_string(),
                message: "Sin solución".to_string(),
                is_nonlinear: true,
                sets,
            }
        } else {
            let n = sets.len();
            SystemSolveOutput {
                status: if n == 1 { "unique" } else { "multiple" }.to_string(),
                message: if n == 1 {
                    "Sistema no lineal".to_string()
                } else {
                    format!("{} soluciones", n)
                },
                is_nonlinear: true,
                sets,
            }
        };
    }

    if unknowns.len() != 2 || diffs.len() != 2 {
        return SystemSolveOutput::err("Sistemas no lineales admitidos: 2 ecuaciones y 2 incógnitas");
    }

    let u = unknowns[0];
    let v = unknowns[1];

    // C1: Linear substitution if either equation is affine
    let eq0_lin = extract_affine_f64(&diffs[0], &unknowns, env).ok().flatten().is_some();
    let eq1_lin = extract_affine_f64(&diffs[1], &unknowns, env).ok().flatten().is_some();
    if eq0_lin {
        if let Some(pairs) = solve_2d_linear_sub(&diffs[0], &diffs[1], u, v, env) {
            return finalize_2d_pairs(pairs);
        }
    } else if eq1_lin {
        if let Some(pairs) = solve_2d_linear_sub(&diffs[1], &diffs[0], u, v, env) {
            return finalize_2d_pairs(pairs);
        }
    }

    // C2: Bivariate degree <= 2 exact elimination (bilinear, diagonal, Sylvester resultant)
    if let (Ok(Some(q1)), Ok(Some(q2))) = (
        extract_biv_quad(&diffs[0], u, v, env),
        extract_biv_quad(&diffs[1], u, v, env),
    ) {
        if let Some(pairs) = solve_biv_quad_pair(q1, q2, u, v) {
            return finalize_2d_pairs(pairs);
        }
    }

    // C3: Multi-start 2D damped Newton-Raphson fallback
    let pairs = solve_2d_numerical_newton(&diffs[0], &diffs[1], u, v, env);
    finalize_2d_pairs(pairs)
}
