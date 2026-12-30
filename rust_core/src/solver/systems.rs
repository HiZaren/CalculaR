//! Unordered linear (2–4 equations) & non-linear (2-variable) systems solver:
//! exact `Rat` and `f64` rectangular Gaussian elimination, bivariate quadratic
//! elimination (diagonal, bilinear, Sylvester resultant), linear substitution,
//! multi-start 2D damped Newton-Raphson with cancellation & evaluation budget,
//! and compact JSON serialization for history / session persistence.

use std::cell::Cell;

use crate::ast::{Node, Slot, VarKind};
use crate::complex::{Complex, MathError};
use crate::eval::{compile_nodes, eval_expr_vars, EvalEnv, Expr};
use crate::format::{format_system_copy_latex, format_system_copy_typst, RoundingMode};
use crate::json::{JsonValue, JsonWriter};

use super::numeric::expr_has_heavy_op;
use super::poly::{eval_const_exact_rat, solve_poly_f64, solve_poly_rat};
use super::rat::{affine_symbolic_root, sqrt_rat_symbolic, sym_as_rat, PolyRat, Rat};
use super::{
    solve_1d_expr, EquationStatus, SolvedRoot, SymbolicRoot, SystemSolutionSet, SystemSolveOutput,
};

const MAX_EVALS_2D: usize = 25_000;
const MAX_EVALS_2D_HEAVY: usize = 1_500;

impl SystemSolveOutput {
    pub fn err(msg: &str) -> Self {
        Self {
            status: "error".to_string(),
            message: msg.to_string(),
            is_nonlinear: false,
            sets: Vec::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn write_json(
        &self,
        w: &mut JsonWriter,
        equations: &[Slot],
        use_exact: bool,
        rounding: RoundingMode,
        decimal_sep: &str,
        allow_denom_radicals: bool,
        include_copy_exports: bool,
    ) {
        let (copy_latex, copy_typst) = if include_copy_exports {
            (
                format_system_copy_latex(equations, self, use_exact, rounding, allow_denom_radicals),
                format_system_copy_typst(equations, self, use_exact, rounding, allow_denom_radicals),
            )
        } else {
            (String::new(), String::new())
        };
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
                            root.write_json(w, rounding, decimal_sep, allow_denom_radicals);
                        }
                    });
                }
            });
        });
    }

    pub fn write_compact_json(&self, w: &mut JsonWriter) {
        w.obj(|w, first| {
            w.field_str("st", &self.status, first);
            w.field_str("msg", &self.message, first);
            w.field_bool("nl", self.is_nonlinear, first);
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
                            root.write_compact_json(w);
                        }
                    });
                }
            });
        });
    }

    pub fn from_compact_json(val: &JsonValue) -> Option<Self> {
        let status = val.get("st")?.as_str()?.to_string();
        let message = val
            .get("msg")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let is_nonlinear = val.get("nl").and_then(|v| v.as_bool()).unwrap_or(false);
        let mut sets = Vec::new();
        if let Some(arr) = val.get("sets").and_then(|v| v.as_array()) {
            for set_val in arr {
                if let Some(roots_arr) = set_val.as_array() {
                    let mut values = Vec::with_capacity(roots_arr.len());
                    for r_val in roots_arr {
                        if let Some(root) = SolvedRoot::from_compact_json(r_val) {
                            values.push(root);
                        }
                    }
                    sets.push(SystemSolutionSet { values });
                }
            }
        }
        Some(Self {
            status,
            message,
            is_nonlinear,
            sets,
        })
    }
}

const SYSTEM_UNKNOWNS: [VarKind; 4] = [VarKind::X, VarKind::Y, VarKind::Z, VarKind::W];

fn collect_expr_unknowns(expr: &Expr, present: &mut [bool; 4]) {
    match expr {
        Expr::Num(_) | Expr::Lit { .. } | Expr::Const(_) => {}
        Expr::Var(v) => {
            for (i, &u) in SYSTEM_UNKNOWNS.iter().enumerate() {
                if *v == u {
                    present[i] = true;
                }
            }
        }
        Expr::Neg(a) | Expr::Sqrt(a) | Expr::Factorial(a) | Expr::Func(_, a) | Expr::Abs(a) => {
            collect_expr_unknowns(a, present);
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
        | Expr::LogN(a, b) => {
            collect_expr_unknowns(a, present);
            collect_expr_unknowns(b, present);
        }
        Expr::Deriv(body, at) => {
            // `x` is bound inside `body`; non-`x` unknowns (y, z, w) inside `body` remain free.
            let had_x = present[0];
            collect_expr_unknowns(body, present);
            present[0] = had_x;
            collect_expr_unknowns(at, present);
        }
        Expr::Integ(body, lo, hi) | Expr::Sum(body, lo, hi) | Expr::Prod(body, lo, hi) => {
            let had_x = present[0];
            collect_expr_unknowns(body, present);
            present[0] = had_x;
            collect_expr_unknowns(lo, present);
            collect_expr_unknowns(hi, present);
        }
    }
}

fn expr_has_any_unknown_in_binder_body(body: &Expr, unknowns: &[VarKind]) -> bool {
    let mut non_x = [VarKind::Y; 4];
    let mut len = 0usize;
    for &u in unknowns {
        if u != VarKind::X && len < non_x.len() {
            non_x[len] = u;
            len += 1;
        }
    }
    len > 0 && expr_has_any_unknown(body, &non_x[..len])
}

fn expr_has_any_unknown(expr: &Expr, unknowns: &[VarKind]) -> bool {
    match expr {
        Expr::Num(_) | Expr::Lit { .. } | Expr::Const(_) => false,
        Expr::Var(v) => unknowns.contains(v),
        Expr::Neg(a) | Expr::Sqrt(a) | Expr::Factorial(a) | Expr::Func(_, a) | Expr::Abs(a) => {
            expr_has_any_unknown(a, unknowns)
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
        | Expr::LogN(a, b) => {
            expr_has_any_unknown(a, unknowns) || expr_has_any_unknown(b, unknowns)
        }
        Expr::Deriv(body, at) => {
            expr_has_any_unknown_in_binder_body(body, unknowns) || expr_has_any_unknown(at, unknowns)
        }
        Expr::Integ(body, lo, hi) | Expr::Sum(body, lo, hi) | Expr::Prod(body, lo, hi) => {
            expr_has_any_unknown_in_binder_body(body, unknowns)
                || expr_has_any_unknown(lo, unknowns)
                || expr_has_any_unknown(hi, unknowns)
        }
    }
}

/// Returns `true` if `expr` contains a `Deriv`/`Integ`/`Sum`/`Prod` whose `body`
/// references any free unknown from `unknowns` (other than the bound `VarKind::X`),
/// meaning substituting `VarKind::X`-based expressions into `body` would cause capture.
fn expr_has_binder_free_unknown(expr: &Expr, unknowns: &[VarKind]) -> bool {
    match expr {
        Expr::Num(_) | Expr::Lit { .. } | Expr::Const(_) | Expr::Var(_) => false,
        Expr::Neg(a) | Expr::Sqrt(a) | Expr::Factorial(a) | Expr::Func(_, a) | Expr::Abs(a) => {
            expr_has_binder_free_unknown(a, unknowns)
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
        | Expr::LogN(a, b) => {
            expr_has_binder_free_unknown(a, unknowns) || expr_has_binder_free_unknown(b, unknowns)
        }
        Expr::Deriv(body, at) => {
            expr_has_any_unknown_in_binder_body(body, unknowns)
                || expr_has_binder_free_unknown(at, unknowns)
        }
        Expr::Integ(body, lo, hi) | Expr::Sum(body, lo, hi) | Expr::Prod(body, lo, hi) => {
            expr_has_any_unknown_in_binder_body(body, unknowns)
                || expr_has_binder_free_unknown(lo, unknowns)
                || expr_has_binder_free_unknown(hi, unknowns)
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
    if env.is_cancelled() {
        return Err(MathError::Timeout);
    }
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
        Expr::Num(_)
        | Expr::Lit { .. }
        | Expr::Const(_)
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
        | Expr::Prod(_, _, _) => Ok(None),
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
        self.coeffs.iter().all(|c| *c == 0.0)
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
    if env.is_cancelled() {
        return Err(MathError::Timeout);
    }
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
            if denom == 0.0 {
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
        Expr::Num(_)
        | Expr::Lit { .. }
        | Expr::Const(_)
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
        | Expr::Prod(_, _, _) => Ok(None),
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
        for cell in a[pivot_row].iter_mut().take(k + 1).skip(col) {
            *cell = cell.checked_div(pivot)?;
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
    // Row equilibration over matrix A (excluding RHS b) so small/large-scale equations
    // do not get swallowed by a global norm floor.
    for row in &mut a {
        let row_max = row[..k].iter().fold(0.0f64, |acc, &v| acc.max(v.abs()));
        if row_max > 0.0 && row_max.is_finite() {
            for cell in row.iter_mut() {
                *cell /= row_max;
            }
        }
    }
    let mut rhs_scale: Vec<f64> = a.iter().map(|row| row[k].abs()).collect();
    let eps = 1e-12;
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
        rhs_scale.swap(pivot_row, best_row);
        let pivot = a[pivot_row][col];
        for cell in a[pivot_row].iter_mut().take(k + 1).skip(col) {
            *cell /= pivot;
        }
        rhs_scale[pivot_row] /= pivot.abs();
        a[pivot_row][col] = 1.0;

        for r in 0..m {
            if r == pivot_row {
                continue;
            }
            let factor = a[r][col];
            if factor == 0.0 {
                continue;
            }
            for j in col..=k {
                a[r][j] -= factor * a[pivot_row][j];
            }
            rhs_scale[r] += factor.abs() * rhs_scale[pivot_row];
            a[r][col] = 0.0;
        }
        pivot_row += 1;
    }

    for (r, row) in a.iter().enumerate().skip(pivot_row) {
        let scale = rhs_scale[r].max(f64::MIN_POSITIVE);
        if !row[k].is_finite() || row[k].abs() > eps * scale {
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
        if v.abs() < 1e-13 * rhs_scale[i] {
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

/// Replaces free variables in `expr` according to `map`, preserving bound `VarKind::X`
/// inside `Deriv`/`Integ`/`Sum`/`Prod` bodies.
fn substitute_expr(expr: &Expr, map: &dyn Fn(VarKind) -> Option<Expr>) -> Expr {
    match expr {
        Expr::Num(c) => Expr::Num(*c),
        Expr::Lit { val, exact } => Expr::Lit { val: *val, exact: *exact },
        Expr::Const(c) => Expr::Const(*c),
        Expr::Var(v) => map(*v).unwrap_or(Expr::Var(*v)),
        Expr::Neg(a) => Expr::Neg(Box::new(substitute_expr(a, map))),
        Expr::Abs(a) => Expr::Abs(Box::new(substitute_expr(a, map))),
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
        Expr::Mod(a, b) => Expr::Mod(
            Box::new(substitute_expr(a, map)),
            Box::new(substitute_expr(b, map)),
        ),
        Expr::Polar(a, b) => Expr::Polar(
            Box::new(substitute_expr(a, map)),
            Box::new(substitute_expr(b, map)),
        ),
        Expr::Ncr(a, b) => Expr::Ncr(
            Box::new(substitute_expr(a, map)),
            Box::new(substitute_expr(b, map)),
        ),
        Expr::Npr(a, b) => Expr::Npr(
            Box::new(substitute_expr(a, map)),
            Box::new(substitute_expr(b, map)),
        ),
        Expr::Pow(a, b) => Expr::Pow(
            Box::new(substitute_expr(a, map)),
            Box::new(substitute_expr(b, map)),
        ),
        Expr::Sqrt(a) => Expr::Sqrt(Box::new(substitute_expr(a, map))),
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
        Expr::Deriv(body, at) => Expr::Deriv(
            Box::new(substitute_expr(body, &|v| {
                if v == VarKind::X {
                    None
                } else {
                    map(v)
                }
            })),
            Box::new(substitute_expr(at, map)),
        ),
        Expr::Integ(body, lo, hi) => Expr::Integ(
            Box::new(substitute_expr(body, &|v| {
                if v == VarKind::X {
                    None
                } else {
                    map(v)
                }
            })),
            Box::new(substitute_expr(lo, map)),
            Box::new(substitute_expr(hi, map)),
        ),
        Expr::Sum(body, lo, hi) => Expr::Sum(
            Box::new(substitute_expr(body, &|v| {
                if v == VarKind::X {
                    None
                } else {
                    map(v)
                }
            })),
            Box::new(substitute_expr(lo, map)),
            Box::new(substitute_expr(hi, map)),
        ),
        Expr::Prod(body, lo, hi) => Expr::Prod(
            Box::new(substitute_expr(body, &|v| {
                if v == VarKind::X {
                    None
                } else {
                    map(v)
                }
            })),
            Box::new(substitute_expr(lo, map)),
            Box::new(substitute_expr(hi, map)),
        ),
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
        let cu = self
            .c0
            .checked_mul(o.cu)?
            .checked_add(self.cu.checked_mul(o.c0)?)?;
        let cv = self
            .c0
            .checked_mul(o.cv)?
            .checked_add(self.cv.checked_mul(o.c0)?)?;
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

    fn abs_term_sum(&self, u: f64, v: f64) -> f64 {
        self.c0.to_f64().abs()
            + self.cu.to_f64().abs() * u.abs()
            + self.cv.to_f64().abs() * v.abs()
            + self.cuu.to_f64().abs() * u * u
            + self.cuv.to_f64().abs() * (u * v).abs()
            + self.cvv.to_f64().abs() * v * v
    }

    fn coeffs(&self) -> [Rat; 6] {
        [self.c0, self.cu, self.cv, self.cuu, self.cuv, self.cvv]
    }

    fn is_zero(&self) -> bool {
        self.coeffs().iter().all(|c| c.is_zero())
    }

    fn is_proportional_to(&self, other: &Self) -> bool {
        let a = self.coeffs();
        let b = other.coeffs();
        let Some(idx) = a.iter().position(|c| !c.is_zero()) else {
            return b.iter().all(|c| c.is_zero());
        };
        if b[idx].is_zero() {
            return false;
        }
        let Some(ratio) = a[idx].checked_div(b[idx]) else {
            return false;
        };
        for i in 0..6 {
            let Some(scaled) = b[i].checked_mul(ratio) else {
                return false;
            };
            if scaled != a[i] {
                return false;
            }
        }
        true
    }

    /// Coefficients as polynomial in `v`: `(A, B(u), C(u))`
    fn in_v_polys(&self) -> Option<(Rat, PolyRat, PolyRat)> {
        let mut bt = PolyRat {
            coeffs: vec![self.cv, self.cuv],
        };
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
    if env.is_cancelled() {
        return Err(MathError::Timeout);
    }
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
        | Expr::Prod(_, _, _) => Ok(None),
    }
}

enum Nonlinear2DOutcome {
    Pairs(Vec<(SolvedRoot, SolvedRoot)>),
    Infinite,
}

fn biv_quad_residual_ok(q: &BivQuad, u: f64, v: f64) -> bool {
    let res = q.eval_f64(u, v).abs();
    let scale = q.abs_term_sum(u, v).max(f64::MIN_POSITIVE);
    res.is_finite() && res <= 1e-6 * scale
}

fn solve_biv_quad_pair(
    q1: BivQuad,
    q2: BivQuad,
    u: VarKind,
    v: VarKind,
) -> Option<Nonlinear2DOutcome> {
    let lu = unknown_label(u).to_string();
    let lv = unknown_label(v).to_string();

    if (q1.total_deg() == 0 && !q1.c0.is_zero()) || (q2.total_deg() == 0 && !q2.c0.is_zero()) {
        return Some(Nonlinear2DOutcome::Pairs(Vec::new()));
    }

    if q1.is_zero() || q2.is_zero() || q1.is_proportional_to(&q2) {
        if q1.is_zero() && q2.is_zero() {
            return Some(Nonlinear2DOutcome::Infinite);
        }
        let conic = if !q1.is_zero() { q1 } else { q2 };
        let mut pts: Vec<(f64, f64)> = Vec::new();
        let samples = [-10.0, -3.0, -1.0, 0.0, 1.0, 2.0, 5.0];
        if conic.cvv.is_zero() && conic.cv.is_zero() && conic.cuv.is_zero() {
            let swapped = BivQuad {
                c0: conic.c0,
                cu: conic.cv,
                cv: conic.cu,
                cuu: conic.cvv,
                cuv: conic.cuv,
                cvv: conic.cuu,
            };
            for s in samples {
                let c = swapped.at_u_f64(s);
                let mut trimmed: Vec<f64> = c.to_vec();
                while trimmed.last().is_some_and(|&x| x == 0.0) {
                    trimmed.pop();
                }
                if trimmed.is_empty() {
                    return Some(Nonlinear2DOutcome::Infinite);
                }
                if trimmed.len() == 1 {
                    continue;
                }
                for r in solve_poly_f64(&trimmed, &[]).roots {
                    if !r.is_complex && r.value.im.abs() <= 1e-8 {
                        let p = (r.value.re, s);
                        if !pts.iter().any(|&(px, py)| (px - p.0).hypot(py - p.1) <= 1e-6) {
                            pts.push(p);
                        }
                    }
                }
                if pts.len() >= 2 {
                    return Some(Nonlinear2DOutcome::Infinite);
                }
            }
        } else {
            for s in samples {
                let c = conic.at_u_f64(s);
                let mut trimmed: Vec<f64> = c.to_vec();
                while trimmed.last().is_some_and(|&x| x == 0.0) {
                    trimmed.pop();
                }
                if trimmed.is_empty() {
                    return Some(Nonlinear2DOutcome::Infinite);
                }
                if trimmed.len() == 1 {
                    continue;
                }
                for r in solve_poly_f64(&trimmed, &[]).roots {
                    if !r.is_complex && r.value.im.abs() <= 1e-8 {
                        let p = (s, r.value.re);
                        if !pts.iter().any(|&(px, py)| (px - p.0).hypot(py - p.1) <= 1e-6) {
                            pts.push(p);
                        }
                    }
                }
                if pts.len() >= 2 {
                    return Some(Nonlinear2DOutcome::Infinite);
                }
            }
        }
        return None;
    }

    // Case 1: Both diagonal (c0 + cuu*u^2 + cvv*v^2 = 0)
    if q1.is_diagonal() && q2.is_diagonal() {
        let mat = [
            [q1.cuu, q1.cvv, q1.c0.checked_neg()?],
            [q2.cuu, q2.cvv, q2.c0.checked_neg()?],
        ];
        let det = mat[0][0]
            .checked_mul(mat[1][1])?
            .checked_sub(mat[0][1].checked_mul(mat[1][0])?)?;
        if det.is_zero() {
            if !(q1.cuu.is_zero() && q1.cvv.is_zero()) && !(q2.cuu.is_zero() && q2.cvv.is_zero()) {
                return Some(Nonlinear2DOutcome::Pairs(Vec::new()));
            }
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
            return Some(Nonlinear2DOutcome::Pairs(Vec::new())); // no real solutions
        }
        let u_signs: &[bool] = if u2.is_zero() { &[false] } else { &[false, true] };
        let v_signs: &[bool] = if v2.is_zero() { &[false] } else { &[false, true] };
        let mut pairs = Vec::new();
        for &su in u_signs {
            let ur_f = if su {
                -u2.to_f64().sqrt()
            } else {
                u2.to_f64().sqrt()
            };
            let usym = sqrt_rat_symbolic(u2, su);
            for &sv in v_signs {
                let vr_f = if sv {
                    -v2.to_f64().sqrt()
                } else {
                    v2.to_f64().sqrt()
                };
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
        return Some(Nonlinear2DOutcome::Pairs(pairs));
    }

    // Case 2: Bilinear substitution (cuu == 0, cvv == 0, cuv != 0)
    if q1.is_bilinear() || q2.is_bilinear() {
        let (bil, oth) = if q1.is_bilinear() { (q1, q2) } else { (q2, q1) };
        // v = -N(u) / D(u), N(u) = c0 + cu*u, D(u) = cv + cuv*u
        let mut num_vt = PolyRat {
            coeffs: vec![bil.c0.checked_neg()?, bil.cu.checked_neg()?],
        };
        num_vt.trim();
        let mut den_vt = PolyRat {
            coeffs: vec![bil.cv, bil.cuv],
        };
        den_vt.trim();

        let (oa, ob, oc) = oth.in_v_polys()?;
        // oth(u, -num/den) * den^2 = oa * num^2 + ob * num * den + oc * den^2
        let den2 = den_vt.mul(&den_vt)?;
        let term1 = PolyRat::constant(oa).mul(&num_vt.mul(&num_vt)?)?;
        let term2 = ob.mul(&num_vt)?.mul(&den_vt)?;
        let term3 = oc.mul(&den2)?;
        let res = term1.add(&term2)?.add(&term3)?;
        if res.is_zero() {
            return Some(Nonlinear2DOutcome::Infinite);
        }
        if res.degree() > 4 {
            return None;
        }
        let mut pairs = Vec::new();

        // C-02: handle degenerate root u0 where D(u0) == 0 && N(u0) == 0
        let u0 = bil.cv.checked_neg()?.checked_div(bil.cuv)?;
        let n_at_u0 = bil.c0.checked_add(bil.cu.checked_mul(u0)?)?;
        if n_at_u0.is_zero() {
            let p_v = oth.at_u_rat(u0)?;
            if p_v.is_zero() {
                return Some(Nonlinear2DOutcome::Infinite);
            }
            if p_v.degree() >= 1 {
                let v_sol = solve_poly_rat(&p_v, &[]);
                let u0_f = u0.to_f64();
                for vr in v_sol.roots {
                    if vr.is_complex || vr.value.im.abs() > 1e-8 {
                        continue;
                    }
                    let vf = vr.value.re;
                    if biv_quad_residual_ok(&q1, u0_f, vf) && biv_quad_residual_ok(&q2, u0_f, vf) {
                        pairs.push((
                            SolvedRoot {
                                label: lu.clone(),
                                value: Complex::real(u0_f),
                                symbolic: Some(SymbolicRoot::from_rat(u0)),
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
        }

        let u_sol = solve_poly_rat(&res, &[]);
        for ur in u_sol.roots {
            if ur.is_complex || ur.value.im.abs() > 1e-8 {
                continue;
            }
            let uf = ur.value.re;
            let df = bil.cv.to_f64() + bil.cuv.to_f64() * uf;
            let d_scale = bil.cv.to_f64().abs().max((bil.cuv.to_f64() * uf).abs());
            if df.abs() <= 1e-10 * d_scale.max(1e-30) {
                continue;
            }
            let nf = -(bil.c0.to_f64() + bil.cu.to_f64() * uf);
            let vf = nf / df;
            if !biv_quad_residual_ok(&q1, uf, vf) || !biv_quad_residual_ok(&q2, uf, vf) {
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
        return Some(Nonlinear2DOutcome::Pairs(pairs));
    }

    // Case 3: General Sylvester resultant eliminating v between
    // A1*v^2 + B1(u)*v + C1(u) and A2*v^2 + B2(u)*v + C2(u)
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
        let d_ac = PolyRat::constant(a1)
            .mul(&c2)?
            .sub(&PolyRat::constant(a2).mul(&c1)?)?;
        let d_ab = PolyRat::constant(a1)
            .mul(&b2)?
            .sub(&PolyRat::constant(a2).mul(&b1)?)?;
        let d_bc = b1.mul(&c2)?.sub(&b2.mul(&c1)?)?;
        d_ac.mul(&d_ac)?.sub(&d_ab.mul(&d_bc)?)?
    };

    if resultant.is_zero() {
        return Some(Nonlinear2DOutcome::Infinite);
    }
    if resultant.degree() > 4 {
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
            // C-03: guard both-zero (vertical line of solutions) and nonzero constants
            if p1.is_zero() && p2.is_zero() {
                return Some(Nonlinear2DOutcome::Infinite);
            }
            if (p1.degree() == 0 && !p1.is_zero()) || (p2.degree() == 0 && !p2.is_zero()) {
                continue;
            }
            let chosen = if !p1.is_zero() && (p2.is_zero() || p1.degree() <= p2.degree()) {
                p1
            } else if !p2.is_zero() {
                p2
            } else {
                continue;
            };
            solve_poly_rat(&chosen, &[]).roots
        } else {
            let c1v = q1.at_u_f64(uf);
            let c2v = q2.at_u_f64(uf);
            let s1 = c1v[0].abs().max(c1v[1].abs()).max(c1v[2].abs());
            let s2 = c2v[0].abs().max(c2v[1].abs()).max(c2v[2].abs());
            let e1 = 1e-11 * s1;
            let e2 = 1e-11 * s2;
            let deg1 = if s1 == 0.0 {
                None
            } else if c1v[2].abs() > e1 {
                Some(2)
            } else if c1v[1].abs() > e1 {
                Some(1)
            } else {
                Some(0)
            };
            let deg2 = if s2 == 0.0 {
                None
            } else if c2v[2].abs() > e2 {
                Some(2)
            } else if c2v[1].abs() > e2 {
                Some(1)
            } else {
                Some(0)
            };
            if deg1.is_none() && deg2.is_none() {
                return Some(Nonlinear2DOutcome::Infinite);
            }
            if deg1 == Some(0) || deg2 == Some(0) {
                continue;
            }
            let chosen: &[f64] = match (deg1, deg2) {
                (Some(1), _) => &c1v[..2],
                (_, Some(1)) => &c2v[..2],
                (Some(2), _) => &c1v[..3],
                (_, Some(2)) => &c2v[..3],
                _ => continue,
            };
            solve_poly_f64(chosen, &[]).roots
        };

        for vr in v_roots {
            if vr.is_complex || vr.value.im.abs() > 1e-8 {
                continue;
            }
            let vf = vr.value.re;
            if biv_quad_residual_ok(&q1, uf, vf) && biv_quad_residual_ok(&q2, uf, vf) {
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

    Some(Nonlinear2DOutcome::Pairs(pairs))
}

fn solve_2d_linear_sub(
    lin_eq: &Expr,
    oth_eq: &Expr,
    u: VarKind,
    v: VarKind,
    env: &EvalEnv<'_>,
) -> Result<Option<Nonlinear2DOutcome>, MathError> {
    let unknowns = [u, v];
    if expr_has_binder_free_unknown(oth_eq, &unknowns) {
        // Avoid capturing `VarKind::X` inside a `Deriv`/`Integ`/`Sum`/`Prod` body;
        // let the 2D numerical solver handle it with proper variable bindings.
        return Ok(None);
    }

    let lu = unknown_label(u).to_string();
    let lv = unknown_label(v).to_string();

    // Try exact Rat affine first
    if let Some(aff) = extract_affine_rat(lin_eq, &unknowns, env)? {
        let cu = aff.coeffs[0];
        let cv = aff.coeffs[1];
        let c0 = aff.c0;
        // Prefer solving for v if cv != 0, else for u if cu != 0
        let solved = if !cv.is_zero() {
            cu.checked_neg()
                .and_then(|x| x.checked_div(cv))
                .and_then(|a| c0.checked_neg().and_then(|y| y.checked_div(cv)).map(|b| (true, a, b)))
        } else if !cu.is_zero() {
            cv.checked_neg()
                .and_then(|x| x.checked_div(cu))
                .and_then(|a| c0.checked_neg().and_then(|y| y.checked_div(cu)).map(|b| (false, a, b)))
        } else {
            None
        };

        if let Some((solve_for_v, a_rat, b_rat)) = solved {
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
                Box::new(Expr::Mul(
                    Box::new(a_expr),
                    Box::new(Expr::Var(VarKind::X)),
                )),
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

            let sol = match solve_1d_expr(&eq_1d, env) {
                Ok(s) => s,
                Err(MathError::Timeout) => return Err(MathError::Timeout),
                Err(_) => return Ok(None),
            };
            if sol.status == EquationStatus::Identity {
                return Ok(Some(Nonlinear2DOutcome::Infinite));
            }
            let a_c = Complex::real(a_rat.to_f64());
            let b_c = Complex::real(b_rat.to_f64());

            let mut real_pairs = Vec::new();
            let mut cplx_pairs = Vec::new();
            for fr in sol.roots {
                let Ok(dv) = a_c.mul(fr.value).and_then(|p| p.add(b_c)) else {
                    return Ok(None);
                };
                let dv = dv.clean_tiny();
                let dsym = fr
                    .symbolic
                    .as_ref()
                    .and_then(|s| affine_symbolic_root(s, a_rat, b_rat));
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
            return Ok(Some(Nonlinear2DOutcome::Pairs(if !real_pairs.is_empty() {
                real_pairs
            } else {
                cplx_pairs
            })));
        }
    }

    // Fallback: f64 affine substitution (prefer larger coefficient magnitude for stability)
    if let Some(aff) = extract_affine_f64(lin_eq, &unknowns, env)? {
        let cu = aff.coeffs[0];
        let cv = aff.coeffs[1];
        let c0 = aff.c0;
        let max_coeff = cu.abs().max(cv.abs());
        if max_coeff == 0.0 || !max_coeff.is_finite() {
            return Ok(None);
        }
        let (solve_for_v, a, b) = if cv.abs() >= cu.abs() {
            (true, -cu / cv, -c0 / cv)
        } else {
            (false, -cv / cu, -c0 / cu)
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
        let sol = match solve_1d_expr(&eq_1d, env) {
            Ok(s) => s,
            Err(MathError::Timeout) => return Err(MathError::Timeout),
            Err(_) => return Ok(None),
        };
        if sol.status == EquationStatus::Identity {
            return Ok(Some(Nonlinear2DOutcome::Infinite));
        }
        let a_c = Complex::real(a);
        let b_c = Complex::real(b);
        let mut real_pairs = Vec::new();
        let mut cplx_pairs = Vec::new();
        for fr in sol.roots {
            let Ok(dv) = a_c.mul(fr.value).and_then(|p| p.add(b_c)) else {
                return Ok(None);
            };
            let dv = dv.clean_tiny();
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
        return Ok(Some(Nonlinear2DOutcome::Pairs(if !real_pairs.is_empty() {
            real_pairs
        } else {
            cplx_pairs
        })));
    }

    Ok(None)
}

fn solve_2d_numerical_newton(
    eq1: &Expr,
    eq2: &Expr,
    u: VarKind,
    v: VarKind,
    env: &EvalEnv<'_>,
) -> Result<Vec<(SolvedRoot, SolvedRoot)>, MathError> {
    if env.is_cancelled() {
        return Err(MathError::Timeout);
    }

    let is_heavy = expr_has_heavy_op(eq1) || expr_has_heavy_op(eq2);
    let real_env = env.with_cmplx(false);
    let eval_budget = if is_heavy {
        MAX_EVALS_2D_HEAVY
    } else {
        MAX_EVALS_2D
    };
    let eval_count = Cell::new(0usize);
    let user_cancelled = Cell::new(false);
    let budget_exhausted = Cell::new(false);

    let eval_f = |uv: f64, vv: f64| -> Option<(f64, f64)> {
        if user_cancelled.get() || budget_exhausted.get() {
            return None;
        }
        if real_env.is_cancelled() {
            user_cancelled.set(true);
            return None;
        }
        let count = eval_count.get() + 1;
        eval_count.set(count);
        if count > eval_budget {
            budget_exhausted.set(true);
            return None;
        }
        if !uv.is_finite() || !vv.is_finite() || uv.abs() > 1e7 || vv.abs() > 1e7 {
            return None;
        }
        let bindings = [(u, Complex::real(uv)), (v, Complex::real(vv))];
        let r1 = match eval_expr_vars(eq1, &real_env, &bindings) {
            Ok(c) => c.clean_tiny(),
            Err(MathError::Timeout) => {
                if real_env.is_cancelled() {
                    user_cancelled.set(true);
                }
                return None;
            }
            Err(_) => return None,
        };
        let r2 = match eval_expr_vars(eq2, &real_env, &bindings) {
            Ok(c) => c.clean_tiny(),
            Err(MathError::Timeout) => {
                if real_env.is_cancelled() {
                    user_cancelled.set(true);
                }
                return None;
            }
            Err(_) => return None,
        };
        if !r1.is_finite() || !r2.is_finite() || r1.im.abs() > 1e-8 || r2.im.abs() > 1e-8 {
            return None;
        }
        Some((r1.re, r2.re))
    };

    let mut seeds: Vec<(f64, f64)> = if is_heavy {
        let mut s = Vec::with_capacity(25);
        for &su in &[-4.0, -2.0, 0.0, 2.0, 4.0] {
            for &sv in &[-4.0, -2.0, 0.0, 2.0, 4.0] {
                s.push((su, sv));
            }
        }
        s
    } else {
        let mut s = Vec::with_capacity(86);
        s.push((0.1, 0.1));
        s.push((0.5, 0.5));
        s.push((-0.5, 0.5));
        s.push((0.5, -0.5));
        s.push((-0.5, -0.5));
        for i in 0..9 {
            let su = -8.0 + (i as f64) * 2.0;
            for j in 0..9 {
                let sv = -8.0 + (j as f64) * 2.0;
                s.push((su, sv));
            }
        }
        s
    };

    let mut found: Vec<(f64, f64)> = Vec::new();
    for (su, sv) in seeds.drain(..) {
        if user_cancelled.get() {
            return Err(MathError::Timeout);
        }
        if budget_exhausted.get() || found.len() >= 8 {
            break;
        }
        let (mut cu, mut cv) = (su, sv);
        let Some((mut f1, mut f2)) = eval_f(cu, cv) else {
            if user_cancelled.get() {
                return Err(MathError::Timeout);
            }
            if budget_exhausted.get() {
                break;
            }
            continue;
        };
        let mut norm = f1.hypot(f2);
        for _ in 0..40 {
            if user_cancelled.get() {
                return Err(MathError::Timeout);
            }
            if budget_exhausted.get() {
                break;
            }
            if norm < 1e-11 {
                break;
            }
            let hu = 1e-6 * cu.abs().max(1.0);
            let hv = 1e-6 * cv.abs().max(1.0);
            let (Some((f1up, f2up)), Some((f1um, f2um))) =
                (eval_f(cu + hu, cv), eval_f(cu - hu, cv))
            else {
                break;
            };
            let (Some((f1vp, f2vp)), Some((f1vm, f2vm))) =
                (eval_f(cu, cv + hv), eval_f(cu, cv - hv))
            else {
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
                } else if user_cancelled.get() {
                    return Err(MathError::Timeout);
                } else if budget_exhausted.get() {
                    break;
                }
                alpha *= 0.5;
            }
            if !improved {
                break;
            }
        }

        if user_cancelled.get() {
            return Err(MathError::Timeout);
        }
        if budget_exhausted.get() {
            break;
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
        // Two-scale pole / discontinuity check around candidate
        let scale = cu.abs().max(cv.abs()).max(1.0);
        let d1 = 1e-5 * scale;
        let d2 = 1e-6 * scale;
        let mut ok_neighbors = true;
        for (ou, ov) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let n1 = eval_f(cu + ou * d1, cv + ov * d1).map(|(a, b)| a.hypot(b));
            let n2 = eval_f(cu + ou * d2, cv + ov * d2).map(|(a, b)| a.hypot(b));
            if user_cancelled.get() {
                return Err(MathError::Timeout);
            }
            if budget_exhausted.get() {
                break;
            }
            match (n1, n2) {
                (Some(v1), Some(v2)) => {
                    if !v1.is_finite() || !v2.is_finite() || (v2 > 1e5 && v2 > 0.5 * v1.max(1.0)) {
                        ok_neighbors = false;
                        break;
                    }
                }
                (Some(v1), None) => {
                    if !v1.is_finite() || v1 > 1e5 {
                        ok_neighbors = false;
                        break;
                    }
                }
                (None, Some(v2)) => {
                    if !v2.is_finite() || v2 > 1e5 {
                        ok_neighbors = false;
                        break;
                    }
                }
                (None, None) => {}
            }
        }
        if user_cancelled.get() {
            return Err(MathError::Timeout);
        }
        if budget_exhausted.get() {
            break;
        }
        if !ok_neighbors {
            continue;
        }
        let mag_c = cu.hypot(cv);
        if !found
            .iter()
            .any(|&(eu, ev)| (eu - cu).hypot(ev - cv) <= 1e-6 * eu.hypot(ev).max(mag_c).max(1e-12))
        {
            found.push((cu, cv));
        }
    }

    let lu = unknown_label(u).to_string();
    let lv = unknown_label(v).to_string();
    Ok(found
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
        .collect())
}

fn infinite_nonlinear_output() -> SystemSolveOutput {
    SystemSolveOutput {
        status: "infinite".to_string(),
        message: "Infinitas soluciones (sistema indeterminado)".to_string(),
        is_nonlinear: true,
        sets: Vec::new(),
    }
}

fn finalize_2d_pairs(mut pairs: Vec<(SolvedRoot, SolvedRoot)>) -> SystemSolveOutput {
    // Scale-relative deduplication (preserving symbolic roots when present)
    let mut unique: Vec<(SolvedRoot, SolvedRoot)> = Vec::new();
    for (a, b) in pairs.drain(..) {
        let cand_mag = a.value.abs().max(b.value.abs());
        let dup_idx = unique.iter().position(|(ea, eb)| {
            let ex_mag = ea.value.abs().max(eb.value.abs());
            let tol = 1e-6 * cand_mag.max(ex_mag).max(1e-12);
            (ea.value.re - a.value.re).abs() <= tol
                && (ea.value.im - a.value.im).abs() <= tol
                && (eb.value.re - b.value.re).abs() <= tol
                && (eb.value.im - b.value.im).abs() <= tol
        });
        if let Some(idx) = dup_idx {
            let ex_has_sym = unique[idx].0.symbolic.is_some() && unique[idx].1.symbolic.is_some();
            let cand_has_sym = a.symbolic.is_some() && b.symbolic.is_some();
            if !ex_has_sym && cand_has_sym {
                unique[idx] = (a, b);
            }
        } else {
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

    // Strict weak ordering via total_cmp (M-11)
    unique.sort_by(|(a1, b1), (a2, b2)| {
        a1.value
            .re
            .total_cmp(&a2.value.re)
            .then_with(|| b1.value.re.total_cmp(&b2.value.re))
            .then_with(|| a1.value.im.total_cmp(&a2.value.im))
            .then_with(|| b1.value.im.total_cmp(&b2.value.im))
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
    if env.is_cancelled() {
        return SystemSolveOutput::err(MathError::Timeout.message_es());
    }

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
                return SystemSolveOutput::err(&format!(
                    "Error de sintaxis en la ecuación {}",
                    eq_num
                ));
            };
            let Ok(rhs) = compile_nodes(rhs_nodes, 0) else {
                return SystemSolveOutput::err(&format!(
                    "Error de sintaxis en la ecuación {}",
                    eq_num
                ));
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
            Err(MathError::Timeout) => {
                return SystemSolveOutput::err(MathError::Timeout.message_es());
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
    let mut cached_f64: Vec<Option<Option<AffineF64>>> = vec![None; diffs.len()];
    let mut f64_rows: Option<Vec<Vec<f64>>> = Some(Vec::with_capacity(diffs.len()));
    for (idx, d) in diffs.iter().enumerate() {
        match extract_affine_f64(d, &unknowns, env) {
            Ok(Some(aff)) => {
                let mut row = aff.coeffs.clone();
                row.push(-aff.c0);
                cached_f64[idx] = Some(Some(aff));
                if let Some(ref mut rows) = f64_rows {
                    rows.push(row);
                }
            }
            Ok(None) => {
                cached_f64[idx] = Some(None);
                f64_rows = None;
                break;
            }
            Err(MathError::Timeout) => {
                return SystemSolveOutput::err(MathError::Timeout.message_es());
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
        // Rare case: 2 equations in 1 unknown — guard binder capture when u != X,
        // and fall back to diffs[1] if diffs[0] is an identity.
        let u = unknowns[0];
        if u != VarKind::X
            && (expr_has_binder_free_unknown(&diffs[0], &[u])
                || expr_has_binder_free_unknown(&diffs[1], &[u]))
        {
            return SystemSolveOutput::err("No se pudo resolver el sistema");
        }
        let rename_to_x = |expr: &Expr| {
            if u == VarKind::X {
                expr.clone()
            } else {
                substitute_expr(expr, &|v| {
                    if v == u {
                        Some(Expr::Var(VarKind::X))
                    } else {
                        None
                    }
                })
            }
        };
        let e1 = rename_to_x(&diffs[0]);
        let sol1 = match solve_1d_expr(&e1, env) {
            Ok(s) => s,
            Err(MathError::Timeout) => {
                return SystemSolveOutput::err(MathError::Timeout.message_es());
            }
            Err(_) => return SystemSolveOutput::err("No se pudo resolver el sistema"),
        };
        let (sol, check_eq) = if sol1.status == EquationStatus::Identity {
            let e2 = rename_to_x(&diffs[1]);
            let sol2 = match solve_1d_expr(&e2, env) {
                Ok(s) => s,
                Err(MathError::Timeout) => {
                    return SystemSolveOutput::err(MathError::Timeout.message_es());
                }
                Err(_) => return SystemSolveOutput::err("No se pudo resolver el sistema"),
            };
            if sol2.status == EquationStatus::Identity {
                return infinite_nonlinear_output();
            }
            (sol2, &diffs[0])
        } else {
            (sol1, &diffs[1])
        };
        let mut sets = Vec::new();
        for mut r in sol.roots {
            let bindings = [(u, r.value)];
            match eval_expr_vars(check_eq, env, &bindings) {
                Ok(val2) if val2.abs() < 1e-6 * r.value.abs().max(1.0) => {
                    r.label = unknown_label(u).to_string();
                    sets.push(SystemSolutionSet { values: vec![r] });
                }
                Err(MathError::Timeout) => {
                    return SystemSolveOutput::err(MathError::Timeout.message_es());
                }
                _ => {}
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
        return SystemSolveOutput::err(
            "Sistemas no lineales admitidos: 2 ecuaciones y 2 incógnitas",
        );
    }

    let u = unknowns[0];
    let v = unknowns[1];

    // C1: Linear substitution if either equation is affine (reusing cached Path B results)
    let eq0_lin = match &cached_f64[0] {
        Some(opt) => opt.is_some(),
        None => match extract_affine_f64(&diffs[0], &unknowns, env) {
            Ok(opt) => opt.is_some(),
            Err(MathError::Timeout) => {
                return SystemSolveOutput::err(MathError::Timeout.message_es());
            }
            Err(_) => false,
        },
    };
    let eq1_lin = match &cached_f64[1] {
        Some(opt) => opt.is_some(),
        None => match extract_affine_f64(&diffs[1], &unknowns, env) {
            Ok(opt) => opt.is_some(),
            Err(MathError::Timeout) => {
                return SystemSolveOutput::err(MathError::Timeout.message_es());
            }
            Err(_) => false,
        },
    };
    if eq0_lin {
        match solve_2d_linear_sub(&diffs[0], &diffs[1], u, v, env) {
            Ok(Some(Nonlinear2DOutcome::Pairs(pairs))) => return finalize_2d_pairs(pairs),
            Ok(Some(Nonlinear2DOutcome::Infinite)) => return infinite_nonlinear_output(),
            Err(MathError::Timeout) => {
                return SystemSolveOutput::err(MathError::Timeout.message_es());
            }
            _ => {}
        }
    } else if eq1_lin {
        match solve_2d_linear_sub(&diffs[1], &diffs[0], u, v, env) {
            Ok(Some(Nonlinear2DOutcome::Pairs(pairs))) => return finalize_2d_pairs(pairs),
            Ok(Some(Nonlinear2DOutcome::Infinite)) => return infinite_nonlinear_output(),
            Err(MathError::Timeout) => {
                return SystemSolveOutput::err(MathError::Timeout.message_es());
            }
            _ => {}
        }
    }

    // C2: Bivariate degree <= 2 exact elimination (bilinear, diagonal, Sylvester resultant)
    match (
        extract_biv_quad(&diffs[0], u, v, env),
        extract_biv_quad(&diffs[1], u, v, env),
    ) {
        (Err(MathError::Timeout), _) | (_, Err(MathError::Timeout)) => {
            return SystemSolveOutput::err(MathError::Timeout.message_es());
        }
        (Ok(Some(q1)), Ok(Some(q2))) => match solve_biv_quad_pair(q1, q2, u, v) {
            Some(Nonlinear2DOutcome::Pairs(pairs)) => return finalize_2d_pairs(pairs),
            Some(Nonlinear2DOutcome::Infinite) => return infinite_nonlinear_output(),
            None => {}
        },
        _ => {}
    }

    // C3: Multi-start 2D damped Newton-Raphson fallback
    match solve_2d_numerical_newton(&diffs[0], &diffs[1], u, v, env) {
        Ok(pairs) => finalize_2d_pairs(pairs),
        Err(MathError::Timeout) => SystemSolveOutput::err(MathError::Timeout.message_es()),
        Err(err) => SystemSolveOutput::err(err.message_es()),
    }
}
