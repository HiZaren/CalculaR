//! Polynomial & rational-function extraction on compiled `Expr`, exact
//! degrees 0–4 polynomial solvers (rational roots, exact quadratic radicals,
//! biquadratic fast path, Cardano/trigonometric cubic, Durand-Kerner quartic),
//! and complex Newton-Raphson root polishing.

use std::cmp::Ordering;
use std::f64::consts::PI;

use crate::ast::VarKind;
use crate::complex::{Complex, MathError};
use crate::eval::{eval_expr, EvalEnv, Expr};

use super::rat::{extract_square_factor, gcd_u128, isqrt_u128, PolyRat, Rat};
use super::{assign_x_labels, EquationSolution, EquationStatus, SolvedRoot, SymbolicRoot};

// ---------------------------------------------------------------------------
// Rational-Function & Float-Polynomial Extraction on Compiled `Expr`
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub(super) struct RatFunc {
    pub(super) num: PolyRat,
    pub(super) den: PolyRat,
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
            let &d0 = self.den.coeffs.first()?;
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
pub(super) struct PolyF64 {
    pub(super) coeffs: Vec<f64>,
}

impl PolyF64 {
    fn zero() -> Self {
        Self { coeffs: Vec::new() }
    }

    fn constant(c: f64) -> Self {
        if c == 0.0 {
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
        if max_c == 0.0 {
            self.coeffs.clear();
            return;
        }
        let eps = 1e-12 * max_c;
        while self.coeffs.last().is_some_and(|&c| c.abs() <= eps) {
            self.coeffs.pop();
        }
    }

    pub(super) fn is_zero(&self) -> bool {
        self.coeffs.is_empty()
    }

    pub(super) fn degree(&self) -> usize {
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
pub(super) struct F64RatFunc {
    pub(super) num: PolyF64,
    pub(super) den: PolyF64,
}

pub(super) enum ExtractErr {
    NotPoly,
    Math(MathError),
}

pub(super) fn expr_has_free_x(expr: &Expr) -> bool {
    match expr {
        Expr::Var(VarKind::X) => true,
        Expr::Num(_) | Expr::Lit { .. } | Expr::Const(_) | Expr::Var(_) => false,
        Expr::Neg(a) | Expr::Sqrt(a) | Expr::Factorial(a) | Expr::Func(_, a) | Expr::Abs(a) => {
            expr_has_free_x(a)
        }
        Expr::Add(a, b)
        | Expr::Sub(a, b)
        | Expr::Mul(a, b)
        | Expr::Div(a, b)
        | Expr::Mod(a, b)
        | Expr::Ncr(a, b)
        | Expr::Npr(a, b)
        | Expr::Polar(a, b)
        | Expr::Pow(a, b)
        | Expr::NthRoot(a, b)
        | Expr::LogN(a, b) => expr_has_free_x(a) || expr_has_free_x(b),
        Expr::Deriv(_, at) => expr_has_free_x(at),
        Expr::Integ(_, lo, hi) | Expr::Sum(_, lo, hi) | Expr::Prod(_, lo, hi) => {
            expr_has_free_x(lo) || expr_has_free_x(hi)
        }
    }
}

/// Evaluates an `x`-free constant expression into an exact `Rat` if possible.
/// Propagates `Err(MathError::Calc)` / `Err(MathError::Timeout)` on domain errors or cancellation.
pub(super) fn eval_const_exact_rat(expr: &Expr, env: &EvalEnv<'_>) -> Result<Option<Rat>, MathError> {
    if env.is_cancelled() {
        return Err(MathError::Timeout);
    }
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
        Expr::Lit { val, exact } => {
            if !val.is_finite() {
                return Err(MathError::Calc);
            }
            Ok((*exact).or_else(|| Rat::from_f64_exact(*val)))
        }
        Expr::Const(c) => match c {
            crate::ast::ConstKind::Percent => Ok(Rat::new(1, 100)),
            _ => Ok(None),
        },
        Expr::Var(v) => {
            let c = env.vars.get(*v).clean_tiny();
            if c.im != 0.0 {
                return Ok(None);
            }
            Ok(Rat::from_f64_exact(c.re))
        }
        Expr::Neg(a) => Ok(eval_const_exact_rat(a, env)?.and_then(|r| r.checked_neg())),
        Expr::Abs(a) => {
            if let Some(ra) = eval_const_exact_rat(a, env)? {
                return Ok(ra.num.checked_abs().map(|num| Rat { num, den: ra.den }));
            }
            let v = eval_expr(expr, env, None)?.clean_tiny();
            if !v.is_finite() {
                return Err(MathError::Calc);
            }
            if v.im != 0.0 {
                return Ok(None);
            }
            Ok(Rat::from_f64_exact(v.re))
        }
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
        Expr::Mod(_, _)
        | Expr::Ncr(_, _)
        | Expr::Npr(_, _)
        | Expr::Polar(_, _)
        | Expr::Sqrt(_)
        | Expr::NthRoot(_, _)
        | Expr::LogN(_, _)
        | Expr::Func(_, _)
        | Expr::Factorial(_)
        | Expr::Deriv(_, _)
        | Expr::Integ(_, _, _)
        | Expr::Sum(_, _, _)
        | Expr::Prod(_, _, _) => {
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
    if max_c == 0.0 || !max_c.is_finite() {
        return;
    }
    let norm: Vec<f64> = coeffs.into_iter().map(|c| c / max_c).collect();
    excluded.push(norm);
}

fn push_excluded_rat_poly(excluded: &mut Vec<PolyRat>, poly: PolyRat) {
    if poly.degree() >= 1 {
        excluded.push(poly);
    }
}

pub(super) fn extract_rat_func(
    expr: &Expr,
    env: &EvalEnv<'_>,
    excluded: &mut Vec<PolyRat>,
) -> Result<RatFunc, ExtractErr> {
    if env.is_cancelled() {
        return Err(ExtractErr::Math(MathError::Timeout));
    }
    if !expr_has_free_x(expr) {
        let r = eval_const_exact_rat(expr, env)
            .map_err(ExtractErr::Math)?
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
                return Err(ExtractErr::Math(MathError::Calc));
            }
            push_excluded_rat_poly(excluded, rb.num.clone());
            let num = ra.num.mul(&rb.den).ok_or(ExtractErr::NotPoly)?;
            let den = ra.den.mul(&rb.num).ok_or(ExtractErr::NotPoly)?;
            RatFunc { num, den }.reduce().ok_or(ExtractErr::NotPoly)
        }
        Expr::Pow(base, exp) => {
            if expr_has_free_x(exp) {
                return Err(ExtractErr::NotPoly);
            }
            let e_val = eval_expr(exp, env, None)
                .map_err(ExtractErr::Math)?
                .clean_tiny();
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
                    return Err(ExtractErr::Math(MathError::Calc));
                }
                push_excluded_rat_poly(excluded, rb.num.clone());
                let k = n.unsigned_abs();
                let num = rb.den.pow(k).ok_or(ExtractErr::NotPoly)?;
                let den = rb.num.pow(k).ok_or(ExtractErr::NotPoly)?;
                RatFunc { num, den }.reduce().ok_or(ExtractErr::NotPoly)
            }
        }
        Expr::Num(_)
        | Expr::Lit { .. }
        | Expr::Const(_)
        | Expr::Var(_)
        | Expr::Mod(_, _)
        | Expr::Ncr(_, _)
        | Expr::Npr(_, _)
        | Expr::Polar(_, _)
        | Expr::Sqrt(_)
        | Expr::NthRoot(_, _)
        | Expr::LogN(_, _)
        | Expr::Abs(_)
        | Expr::Func(_, _)
        | Expr::Factorial(_)
        | Expr::Deriv(_, _)
        | Expr::Integ(_, _, _)
        | Expr::Sum(_, _, _)
        | Expr::Prod(_, _, _) => Err(ExtractErr::NotPoly),
    }
}

pub(super) fn extract_f64_func(
    expr: &Expr,
    env: &EvalEnv<'_>,
    excluded: &mut Vec<Vec<f64>>,
) -> Result<F64RatFunc, ExtractErr> {
    if env.is_cancelled() {
        return Err(ExtractErr::Math(MathError::Timeout));
    }
    if !expr_has_free_x(expr) {
        let v = eval_expr(expr, env, None)
            .map_err(ExtractErr::Math)?
            .clean_tiny();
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
                return Err(ExtractErr::Math(MathError::Calc));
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
            let e_val = eval_expr(exp, env, None)
                .map_err(ExtractErr::Math)?
                .clean_tiny();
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
                    return Err(ExtractErr::Math(MathError::Calc));
                }
                push_excluded_poly(excluded, rb.num.coeffs.clone());
                let k = n.unsigned_abs();
                let num = rb.den.pow(k).ok_or(ExtractErr::NotPoly)?;
                let den = rb.num.pow(k).ok_or(ExtractErr::NotPoly)?;
                Ok(F64RatFunc { num, den })
            }
        }
        Expr::Num(_)
        | Expr::Lit { .. }
        | Expr::Const(_)
        | Expr::Var(_)
        | Expr::Mod(_, _)
        | Expr::Ncr(_, _)
        | Expr::Npr(_, _)
        | Expr::Polar(_, _)
        | Expr::Sqrt(_)
        | Expr::NthRoot(_, _)
        | Expr::LogN(_, _)
        | Expr::Abs(_)
        | Expr::Func(_, _)
        | Expr::Factorial(_)
        | Expr::Deriv(_, _)
        | Expr::Integ(_, _, _)
        | Expr::Sum(_, _, _)
        | Expr::Prod(_, _, _) => Err(ExtractErr::NotPoly),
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

fn eval_poly_abs_bound(coeffs: &[f64], z: Complex) -> f64 {
    let mag = z.abs();
    let mut acc = 0.0f64;
    for &c in coeffs.iter().rev() {
        acc = acc * mag + c.abs();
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

fn eval_poly_rat_at_rat(poly: &PolyRat, x: Rat) -> Option<Rat> {
    let mut acc = Rat::ZERO;
    for &c in poly.coeffs.iter().rev() {
        acc = acc.checked_mul(x)?.checked_add(c)?;
    }
    Some(acc)
}

fn eval_poly_rat_at_quad(
    poly: &PolyRat,
    p: i128,
    k: i128,
    r: i128,
    q: i128,
    is_complex: bool,
) -> Option<bool> {
    let u_re = Rat::new(p, q)?;
    let u_im = Rat::new(k, q)?;
    let d = Rat::new(if is_complex { r.checked_neg()? } else { r }, 1)?;
    let mut acc_re = Rat::ZERO;
    let mut acc_im = Rat::ZERO;
    for &c in poly.coeffs.iter().rev() {
        let next_re = acc_re
            .checked_mul(u_re)?
            .checked_add(acc_im.checked_mul(u_im)?.checked_mul(d)?)?
            .checked_add(c)?;
        let next_im = acc_re
            .checked_mul(u_im)?
            .checked_add(acc_im.checked_mul(u_re)?)?;
        acc_re = next_re;
        acc_im = next_im;
    }
    Some(acc_re.is_zero() && acc_im.is_zero())
}

fn is_excluded_root_f64(z: Complex, excluded: &[Vec<f64>]) -> bool {
    for q in excluded {
        let val = eval_poly_complex(q, z).abs();
        let bound = eval_poly_abs_bound(q, z);
        if val <= 1e-9 * bound {
            return true;
        }
    }
    false
}

fn is_excluded_root_rat(root: &SolvedRoot, excluded: &[PolyRat]) -> bool {
    for q in excluded {
        if let Some(ref sym) = root.symbolic {
            let exact_zero = match *sym {
                SymbolicRoot::Rational { p, q: rq } => {
                    Rat::new(p, rq).and_then(|x| eval_poly_rat_at_rat(q, x).map(|v| v.is_zero()))
                }
                SymbolicRoot::QuadReal { p, k, r, q: rq } => {
                    eval_poly_rat_at_quad(q, p, k, r, rq, false)
                }
                SymbolicRoot::QuadComplex { p, k, r, q: rq } => {
                    eval_poly_rat_at_quad(q, p, k, r, rq, true)
                }
            };
            if let Some(is_zero) = exact_zero {
                if is_zero {
                    return true;
                }
                continue;
            }
        }
        let qf = q.to_f64_poly();
        let val = eval_poly_complex(&qf, root.value).abs();
        let bound = eval_poly_abs_bound(&qf, root.value);
        if val <= 1e-9 * bound {
            return true;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Analytical & Exact Polynomial Solvers (Degrees 0..=4)
// ---------------------------------------------------------------------------

pub(super) fn solve_poly_rat(poly: &PolyRat, excluded: &[PolyRat]) -> EquationSolution {
    if poly.is_zero() {
        return EquationSolution {
            roots: Vec::new(),
            note: "Infinitas soluciones (identidad)".to_string(),
            status: EquationStatus::Identity,
        };
    }

    let excluded_f64 = || -> Vec<Vec<f64>> { excluded.iter().map(|p| p.to_f64_poly()).collect() };

    let deg = poly.degree();
    let (mut roots, mut note) = match deg {
        0 => {
            return EquationSolution {
                roots: Vec::new(),
                note: "Sin solución".to_string(),
                status: EquationStatus::NoSolution,
            };
        }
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
                return solve_poly_f64(&poly.to_f64_poly(), &excluded_f64());
            }
        }
        2 => match solve_quadratic_exact(poly) {
            Some(res) => res,
            None => return solve_poly_f64(&poly.to_f64_poly(), &excluded_f64()),
        },
        3 => solve_cubic_rat(poly),
        4 => solve_quartic_rat(poly),
        _ => return solve_poly_f64(&poly.to_f64_poly(), &excluded_f64()),
    };

    roots.retain(|r| !is_excluded_root_rat(r, excluded));
    let status = finalize_poly_roots(&mut roots, &mut note);
    EquationSolution {
        roots,
        note,
        status,
    }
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
            // Citardauq/Vieta formula avoids catastrophic cancellation when b^2 >> 4ac
            let (v1, v2) = if p > 0 {
                let v_large = ((p as f64) + (kr as f64) * sqrt_r) / (q as f64);
                let v_small = ((c as f64) / (a as f64)) / v_large;
                (v_small, v_large)
            } else if p < 0 {
                let v_large = ((p as f64) - (kr as f64) * sqrt_r) / (q as f64);
                let v_small = ((c as f64) / (a as f64)) / v_large;
                (v_large, v_small)
            } else {
                let v = ((kr as f64) * sqrt_r) / (q as f64);
                (-v, v)
            };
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
        if n.is_multiple_of(d) {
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
    solve_cubic_f64_raw(&poly.to_f64_poly())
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
                                    symbolic: Some(SymbolicRoot::QuadReal {
                                        p: 0,
                                        k: -kr,
                                        r,
                                        q: qr,
                                    }),
                                    is_complex: false,
                                });
                                roots.push(SolvedRoot {
                                    label: String::new(),
                                    value: Complex::real(val),
                                    symbolic: Some(SymbolicRoot::QuadReal {
                                        p: 0,
                                        k: kr,
                                        r,
                                        q: qr,
                                    }),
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
                            symbolic: Some(SymbolicRoot::QuadComplex {
                                p: 0,
                                k: kr,
                                r,
                                q: qr,
                            }),
                            is_complex: true,
                        });
                        roots.push(SolvedRoot {
                            label: String::new(),
                            value: Complex::new(0.0, -im),
                            symbolic: Some(SymbolicRoot::QuadComplex {
                                p: 0,
                                k: -kr,
                                r,
                                q: qr,
                            }),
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

pub(super) fn solve_poly_f64(coeffs: &[f64], excluded: &[Vec<f64>]) -> EquationSolution {
    if coeffs.is_empty() {
        return EquationSolution {
            roots: Vec::new(),
            note: "Infinitas soluciones (identidad)".to_string(),
            status: EquationStatus::Identity,
        };
    }
    let deg = coeffs.len() - 1;
    let (mut roots, mut note) = match deg {
        0 => {
            return EquationSolution {
                roots: Vec::new(),
                note: "Sin solución".to_string(),
                status: EquationStatus::NoSolution,
            };
        }
        1 => {
            let r = -coeffs[0] / coeffs[1];
            if !r.is_finite() {
                return EquationSolution {
                    roots: Vec::new(),
                    note: "Sin solución".to_string(),
                    status: EquationStatus::NoSolution,
                };
            }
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
        _ => {
            return EquationSolution {
                roots: Vec::new(),
                note: "Sin solución".to_string(),
                status: EquationStatus::NoSolution,
            };
        }
    };

    roots.retain(|r| !is_excluded_root_f64(r.value, excluded));
    let status = finalize_poly_roots(&mut roots, &mut note);
    EquationSolution {
        roots,
        note,
        status,
    }
}

fn solve_quadratic_f64_raw(coeffs: &[f64]) -> (Vec<SolvedRoot>, String) {
    let max_c = coeffs[0].abs().max(coeffs[1].abs()).max(coeffs[2].abs());
    if max_c == 0.0 || !max_c.is_finite() {
        return (Vec::new(), "Sin solución".to_string());
    }
    let c = coeffs[0] / max_c;
    let b = coeffs[1] / max_c;
    let a = coeffs[2] / max_c;
    if a == 0.0 {
        if b == 0.0 {
            return (Vec::new(), "Sin solución".to_string());
        }
        return (
            vec![SolvedRoot {
                label: String::new(),
                value: Complex::real(-c / b),
                symbolic: None,
                is_complex: false,
            }],
            String::new(),
        );
    }
    let disc = b * b - 4.0 * a * c;
    let scale = (b * b).max((4.0 * a * c).abs());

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
    if a3 == 0.0 || !a3.is_finite() {
        return (Vec::new(), "Sin solución".to_string());
    }
    let b = coeffs[2] / a3;
    let c = coeffs[1] / a3;
    let d = coeffs[0] / a3;
    let monic = [d, c, b, 1.0];

    // Depressed cubic: t^3 + p*t + q = 0 with x = t - b/3
    let b3 = b / 3.0;
    let p = c - b * b / 3.0;
    let q = (2.0 * b * b * b) / 27.0 - (b * c) / 3.0 + d;

    let half_q = q * 0.5;
    let third_p = p / 3.0;
    let delta = half_q * half_q + third_p * third_p * third_p;
    let scale = (half_q * half_q).max((third_p * third_p * third_p).abs());

    let mut raw_z: Vec<Complex> = Vec::with_capacity(3);

    if scale > 0.0 && delta > 1e-13 * scale {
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
    } else if scale > 0.0 && delta < -1e-13 * scale {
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
        let pq_scale = p.abs().max(q.abs());
        if pq_scale == 0.0 || (p.abs() <= 1e-14 * pq_scale && q.abs() <= 1e-14 * pq_scale) {
            raw_z.push(Complex::real(-b3));
        } else {
            let u = (-half_q).cbrt();
            raw_z.push(Complex::real(2.0 * u - b3));
            raw_z.push(Complex::real(-u - b3));
        }
    }

    polish_and_package_complex_roots(&monic, raw_z)
}

fn solve_durand_kerner(coeffs: &[f64]) -> (Vec<SolvedRoot>, String) {
    let deg = coeffs.len().saturating_sub(1);
    if deg == 0 {
        return (Vec::new(), "Sin solución".to_string());
    }
    let lead = coeffs[deg];
    if lead == 0.0 || !lead.is_finite() {
        return (Vec::new(), "Sin solución".to_string());
    }
    let monic: Vec<f64> = coeffs.iter().map(|&c| c / lead).collect();
    if monic.iter().any(|c| !c.is_finite()) {
        return (Vec::new(), "Sin solución".to_string());
    }

    // Fujiwara radius bound: all roots satisfy |x| <= 2 * max |a_k / a_n|^(1/(deg-k))
    let mut max_term = 0.0f64;
    for (k, &ck) in monic[..deg].iter().enumerate() {
        let p = deg - k;
        let term = ck.abs().powf(1.0 / (p as f64));
        if term.is_finite() && term > max_term {
            max_term = term;
        }
    }
    let radius = if max_term > 0.0 && max_term.is_finite() {
        2.0 * max_term
    } else {
        1.0
    };

    // Rescale x = radius * y so all roots of scaled(y) lie inside |y| <= 1
    let mut scaled = vec![0.0f64; deg + 1];
    scaled[deg] = 1.0;
    for (k, &ck) in monic[..deg].iter().enumerate() {
        let factor = radius.powi(k as i32 - deg as i32);
        let v = ck * factor;
        if !v.is_finite() {
            return (Vec::new(), "Sin solución".to_string());
        }
        scaled[k] = v;
    }

    let mut roots_y: Vec<Complex> = (0..deg)
        .map(|k| {
            let angle = 0.1234567 + 2.0 * PI * (k as f64) / (deg as f64);
            let r = 1.05 * (1.0 + 0.07 * (k as f64));
            Complex::new(r * angle.cos(), r * angle.sin())
        })
        .collect();

    for _ in 0..300 {
        let mut max_delta = 0.0f64;
        for i in 0..deg {
            let zi = roots_y[i];
            let p_val = eval_poly_complex(&scaled, zi);
            let mut denom = Complex::ONE;
            for (j, &zj) in roots_y.iter().enumerate().take(deg) {
                if i == j {
                    continue;
                }
                if let Ok(diff) = zi.sub(zj) {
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
                        roots_y[i] = next;
                        max_delta = max_delta.max(step.abs());
                    }
                }
            }
        }
        if max_delta < 1e-14 {
            break;
        }
    }

    let roots: Vec<Complex> = roots_y
        .into_iter()
        .map(|y| Complex::new(y.re * radius, y.im * radius))
        .filter(|z| z.is_finite())
        .collect();

    let (mut packaged, note) = polish_and_package_complex_roots(&monic, roots);
    packaged.retain(|r| {
        if !r.value.is_finite() {
            return false;
        }
        let res = eval_poly_complex(&monic, r.value).abs();
        let bound = eval_poly_abs_bound(&monic, r.value);
        res <= 1e-4 * bound.max(f64::MIN_POSITIVE)
    });
    (packaged, note)
}

fn polish_and_package_complex_roots(
    coeffs: &[f64],
    raw_roots: Vec<Complex>,
) -> (Vec<SolvedRoot>, String) {
    let poly_scale = coeffs.iter().fold(0.0f64, |m, &c| m.max(c.abs()));
    if poly_scale == 0.0 || !poly_scale.is_finite() {
        return (Vec::new(), "Sin solución".to_string());
    }
    let mut packaged = Vec::with_capacity(raw_roots.len());

    for mut z in raw_roots {
        // Polish with complex Newton-Raphson up to 30 iterations
        for _ in 0..30 {
            let fz = eval_poly_complex(coeffs, z);
            if fz.abs() <= 1e-14 * poly_scale * z.abs().max(1.0) {
                break;
            }
            let dfz = eval_poly_deriv_complex(coeffs, z);
            if dfz.abs() < 1e-14 * poly_scale {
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
            let real_bound = eval_poly_abs_bound(coeffs, real_cand);
            if eval_poly_complex(coeffs, real_cand).abs() <= 1e-8 * real_bound.max(f64::MIN_POSITIVE)
            {
                // Extra real Newton polish
                let mut rx = z.re;
                for _ in 0..15 {
                    let fr = eval_poly_complex(coeffs, Complex::real(rx)).re;
                    let dfr = eval_poly_deriv_complex(coeffs, Complex::real(rx)).re;
                    if dfr.abs() < 1e-14 * poly_scale {
                        break;
                    }
                    let next = rx - fr / dfr;
                    if next.is_finite()
                        && eval_poly_complex(coeffs, Complex::real(next)).re.abs() <= fr.abs()
                    {
                        rx = next;
                    } else {
                        break;
                    }
                }
                z = Complex::real(rx);
            }
        }

        z = z.clean_tiny();
        if z.re.abs() < 1e-12
            && eval_poly_complex(coeffs, Complex::new(0.0, z.im)).abs() <= 1e-10 * poly_scale
        {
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

        let is_cx = z.im.abs() > 1e-10 * z.abs().max(1.0);
        packaged.push(SolvedRoot {
            label: String::new(),
            value: if is_cx { z } else { Complex::real(z.re) },
            symbolic: None,
            is_complex: is_cx,
        });
    }

    (packaged, String::new())
}

fn finalize_poly_roots(roots: &mut Vec<SolvedRoot>, note: &mut String) -> EquationStatus {
    // 1. Deduplicate roots: prefer exact SymbolicRoot equality when both carry one,
    //    otherwise use scale-relative numeric tolerance (no fixed 1e-5 cutoff).
    let mut unique: Vec<SolvedRoot> = Vec::with_capacity(roots.len());
    for cand in roots.drain(..) {
        let dup_idx = unique.iter().position(|u| {
            if let (Some(ref su), Some(ref sc)) = (&u.symbolic, &cand.symbolic) {
                return su == sc;
            }
            let mag = u.value.abs().max(cand.value.abs());
            u.value
                .sub(cand.value)
                .is_ok_and(|d| d.abs() <= 1e-6 * mag)
        });
        if let Some(idx) = dup_idx {
            if unique[idx].symbolic.is_none() && cand.symbolic.is_some() {
                unique[idx] = cand;
            }
        } else {
            unique.push(cand);
        }
    }
    *roots = unique;

    // 2. Order with strict weak ordering (`total_cmp`): real roots ascending first,
    //    then complex roots (re ascending, +im before -im).
    roots.sort_by(|a, b| match (a.is_complex, b.is_complex) {
        (false, true) => Ordering::Less,
        (true, false) => Ordering::Greater,
        (false, false) => a.value.re.total_cmp(&b.value.re),
        (true, true) => a
            .value
            .re
            .total_cmp(&b.value.re)
            .then_with(|| b.value.im.total_cmp(&a.value.im)),
    });

    // 3. Finalize note, labels, and typed status
    if roots.is_empty() {
        if note.is_empty() || *note == "Raíz doble" || *note == "Raíces complejas" {
            *note = "Sin solución".to_string();
        }
        return EquationStatus::NoSolution;
    }

    let any_complex = roots.iter().any(|r| r.is_complex);
    let all_complex = roots.iter().all(|r| r.is_complex);
    if any_complex {
        *note = "Raíces complejas".to_string();
    } else if *note == "Raíces complejas" {
        note.clear();
    }
    assign_x_labels(roots);
    if all_complex {
        EquationStatus::ComplexOnly
    } else {
        EquationStatus::Solved
    }
}
