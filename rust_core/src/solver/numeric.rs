//! General 1D numerical root solver for non-polynomial / transcendental /
//! radical / piecewise equations using multi-scale bracketing, Brent's method,
//! domain-edge bisection, damped Newton-Raphson, polishing, discontinuity
//! rejection, and cooperative cancellation + evaluation budgeting.

use std::cell::Cell;

use crate::complex::{Complex, MathError};
use crate::eval::{eval_expr, EvalEnv, Expr};

use super::{assign_x_labels, EquationSolution, EquationStatus, SolvedRoot};

const MAX_EVALS_1D: usize = 30_000;
const MAX_EVALS_1D_HEAVY: usize = 2_000;

/// Returns `true` if `expr` contains expensive calculus/series operators
/// (`Deriv`, `Integ`, `Sum`, `Prod`) whose per-point cost requires a tighter
/// evaluation budget in numerical root-finders.
pub(super) fn expr_has_heavy_op(expr: &Expr) -> bool {
    match expr {
        Expr::Num(_) | Expr::Lit { .. } | Expr::Const(_) | Expr::Var(_) => false,
        Expr::Neg(a) | Expr::Sqrt(a) | Expr::Factorial(a) | Expr::Func(_, a) | Expr::Abs(a) => {
            expr_has_heavy_op(a)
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
        | Expr::LogN(a, b) => expr_has_heavy_op(a) || expr_has_heavy_op(b),
        Expr::Deriv(_, _) | Expr::Integ(_, _, _) | Expr::Sum(_, _, _) | Expr::Prod(_, _, _) => true,
    }
}

pub(super) fn solve_general_numerical(
    diff_expr: &Expr,
    env: &EvalEnv<'_>,
) -> Result<EquationSolution, MathError> {
    if env.is_cancelled() {
        return Err(MathError::Timeout);
    }

    let is_heavy = expr_has_heavy_op(diff_expr);
    let real_env = env.with_cmplx(false);
    let eval_budget = if is_heavy {
        MAX_EVALS_1D_HEAVY
    } else {
        MAX_EVALS_1D
    };
    let eval_count = Cell::new(0usize);
    let aborted = Cell::new(false);

    let eval_real = |x: f64| -> Option<f64> {
        if aborted.get() {
            return None;
        }
        if real_env.is_cancelled() {
            aborted.set(true);
            return None;
        }
        let count = eval_count.get() + 1;
        eval_count.set(count);
        if count > eval_budget {
            aborted.set(true);
            return None;
        }
        if !x.is_finite() {
            return None;
        }
        match eval_expr(diff_expr, &real_env, Some(Complex::real(x))) {
            Ok(raw) => {
                let val = raw.clean_tiny();
                if !val.is_finite() || val.im.abs() > 1e-11 {
                    return None;
                }
                Some(val.re)
            }
            Err(MathError::Timeout) => {
                aborted.set(true);
                None
            }
            Err(_) => None,
        }
    };

    // Build multi-scale sample grid: full [-1000, 1000] for normal equations,
    // compact [-30, 30] for expensive calculus/series equations to prevent hangs.
    let mut xs: Vec<f64> = Vec::with_capacity(if is_heavy { 140 } else { 520 });
    if is_heavy {
        let mut t = -6.4;
        while t <= 6.4001 {
            xs.push(t);
            t += 0.2;
        }
        let mut t = -15.0;
        while t <= 15.0001 {
            xs.push(t);
            t += 0.5;
        }
        let mut t = 17.0;
        while t <= 30.0001 {
            xs.push(t);
            xs.push(-t);
            t += 2.0;
        }
    } else {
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
    }
    xs.push(0.0);
    xs.sort_by(|a, b| a.total_cmp(b));
    xs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);

    let mut vals: Vec<Option<f64>> = Vec::with_capacity(xs.len());
    for &x in &xs {
        vals.push(eval_real(x));
        if aborted.get() {
            return Err(MathError::Timeout);
        }
    }

    // Identity detection (A-16): if >= 80% valid samples vanish (with >= 10 valid points),
    // verify against 3 irrational interior points before classifying as an identity.
    let mut valid_count = 0usize;
    let mut zero_count = 0usize;
    for v in &vals {
        if let Some(fi) = *v {
            valid_count += 1;
            if fi.abs() <= 1e-11 {
                zero_count += 1;
            }
        }
    }
    if valid_count >= 10 && zero_count * 5 >= valid_count * 4 {
        let probes = [0.314_159_265_35, -1.732_050_807_56, 2.645_751_311_06];
        let mut valid_probes = 0usize;
        let mut all_probes_zero = true;
        for px in probes {
            if let Some(pv) = eval_real(px) {
                valid_probes += 1;
                if pv.abs() > 1e-10 {
                    all_probes_zero = false;
                    break;
                }
            }
            if aborted.get() {
                return Err(MathError::Timeout);
            }
        }
        if all_probes_zero && valid_probes >= 2 {
            return Ok(EquationSolution {
                roots: Vec::new(),
                note: "Infinitas soluciones (identidad)".to_string(),
                status: EquationStatus::Identity,
            });
        }
    }

    // For heavy expressions, inspect intervals closest to 0 first and cap candidate count
    let mut indices: Vec<usize> = (0..xs.len()).collect();
    if is_heavy {
        indices.sort_by(|&i, &j| xs[i].abs().total_cmp(&xs[j].abs()));
    }

    let mut candidates: Vec<f64> = Vec::new();
    for i in indices {
        if aborted.get() {
            return Err(MathError::Timeout);
        }
        if is_heavy && candidates.len() >= 10 {
            break;
        }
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
                // Check domain boundary roots like √(x - 2) = 0 and sign changes near the edge
                if let Some(edge) = bisect_domain_edge(&eval_real, a, b, vals[i].is_some()) {
                    candidates.push(edge);
                }
            }
            (None, None) => {}
        }

        if aborted.get() {
            return Err(MathError::Timeout);
        }

        // Local near-zero minima for tangent / even-multiplicity roots (e.g. e^x - 1 - x = 0),
        // handling tangent ties with a relative scale threshold instead of fixed 0.25.
        if i > 0 && i + 1 < xs.len() {
            if let (Some(fp), Some(fc), Some(fnxt)) = (vals[i - 1], vals[i], vals[i + 1]) {
                let ap = fp.abs();
                let ac = fc.abs();
                let an = fnxt.abs();
                let local_scale = ap.max(an);
                if ac <= ap && ac <= an && (ac < ap || ac < an) && ac < 0.5 * local_scale {
                    if let Some(root) = damped_newton(&eval_real, xs[i]) {
                        candidates.push(root);
                    }
                }
            }
        }
    }

    if aborted.get() {
        return Err(MathError::Timeout);
    }

    // Polish, verify |f(r)| < 1e-8 & continuity (rejecting asymptotes/poles!), and deduplicate
    let mut verified: Vec<f64> = Vec::new();
    for raw in candidates {
        if aborted.get() {
            return Err(MathError::Timeout);
        }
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
        if aborted.get() {
            return Err(MathError::Timeout);
        }
        if !verify_real_root(&eval_real, r) {
            continue;
        }
        if !verified
            .iter()
            .any(|&v| (v - r).abs() <= 1e-8 * r.abs().max(v.abs()).max(1e-12))
        {
            verified.push(r);
        }
    }

    if aborted.get() {
        return Err(MathError::Timeout);
    }

    if verified.is_empty() {
        return Ok(EquationSolution {
            roots: Vec::new(),
            note: "Sin solución real encontrada".to_string(),
            status: EquationStatus::NoSolution,
        });
    }

    // Sort closest to 0 first so periodic equations highlight principal roots (e.g. 30°, 150°, ...)
    verified.sort_by(|a, b| {
        a.abs()
            .total_cmp(&b.abs())
            .then_with(|| b.total_cmp(a))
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

    Ok(EquationSolution {
        roots,
        note,
        status: EquationStatus::Solved,
    })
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
    let (outer, mut invalid) = if a_valid { (a, b) } else { (b, a) };
    let mut valid = outer;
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
        return Some(valid);
    }
    // Sign change between domain boundary and valid endpoint (e.g. √(x-2) - 0.05 = 0)
    let fo = f(outer)?;
    if (fv < 0.0 && fo > 0.0) || (fv > 0.0 && fo < 0.0) {
        return brent_root(f, valid, outer, fv, fo);
    }
    None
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
    // Two-scale pole / discontinuity test (delta vs delta/10):
    // genuine steep roots shrink as we approach r, while poles diverge or jump.
    let d1 = 1e-5 * r.abs().max(1.0);
    let d2 = 1e-6 * r.abs().max(1.0);
    for side in [-1.0f64, 1.0f64] {
        let s1 = f(r + side * d1);
        let s2 = f(r + side * d2);
        match (s1, s2) {
            (Some(v1), Some(v2)) => {
                if !v1.is_finite() || !v2.is_finite() {
                    return false;
                }
                if v2.abs() > 1e5 && v2.abs() > 0.5 * v1.abs().max(1.0) {
                    return false;
                }
            }
            (Some(v1), None) => {
                if !v1.is_finite() || v1.abs() > 1e5 {
                    return false;
                }
            }
            (None, Some(v2)) => {
                if !v2.is_finite() || v2.abs() > 1e5 {
                    return false;
                }
            }
            (None, None) => {}
        }
    }
    true
}
