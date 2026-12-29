//! Symbolic & numerical equation solver (degrees 0–4 + general transcendental)
//! and unordered linear / non-linear systems solver.
//!
//! Zero external crate dependencies (`std` only).

mod numeric;
mod poly;
mod rat;
mod systems;

use crate::ast::{Node, Slot};
use crate::complex::{Complex, MathError};
use crate::eval::{compile_nodes, EvalEnv, Expr};
use crate::format::{
    format_complex_inline, FormatMode, FormattedOutput, OutputNode, RoundingMode,
};
use crate::json::{JsonValue, JsonWriter};

pub(crate) use rat::{extract_square_factor, isqrt_u128, lcm_i128};
pub use rat::{gcd_u128, Rat};
pub use systems::solve_unordered_system;

use numeric::solve_general_numerical;
use poly::{extract_f64_func, extract_rat_func, solve_poly_f64, solve_poly_rat, ExtractErr};

// ---------------------------------------------------------------------------
// Shared Solution Types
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

#[derive(Clone, Debug)]
pub struct SolvedRoot {
    pub label: String,
    pub value: Complex,
    pub symbolic: Option<SymbolicRoot>,
    pub is_complex: bool,
}

impl SolvedRoot {
    pub fn format_exact(
        &self,
        rounding: RoundingMode,
        decimal_sep: &str,
        allow_denom_radicals: bool,
    ) -> FormattedOutput {
        if let Some(ref sym) = self.symbolic {
            if let Some(out) = sym.format_exact(allow_denom_radicals) {
                return out;
            }
        }
        format_complex_inline(self.value, FormatMode::Fraction, rounding, decimal_sep)
    }

    pub fn format_decimal(&self, rounding: RoundingMode, decimal_sep: &str) -> FormattedOutput {
        format_complex_inline(self.value, FormatMode::Decimal, rounding, decimal_sep)
    }

    pub fn write_json(
        &self,
        w: &mut JsonWriter,
        rounding: RoundingMode,
        decimal_sep: &str,
        allow_denom_radicals: bool,
    ) {
        let exact = self.format_exact(rounding, decimal_sep, allow_denom_radicals);
        let decimal = self.format_decimal(rounding, decimal_sep);
        let exact_export_opt = if decimal_sep == "." || self.symbolic.is_some() {
            None
        } else {
            Some(self.format_exact(rounding, ".", allow_denom_radicals))
        };
        let decimal_export_opt = if decimal_sep == "." {
            None
        } else {
            Some(self.format_decimal(rounding, "."))
        };
        let exact_export = exact_export_opt.as_ref().unwrap_or(&exact);
        let decimal_export = decimal_export_opt.as_ref().unwrap_or(&decimal);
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

    pub fn write_compact_json(&self, w: &mut JsonWriter) {
        w.obj(|w, first| {
            w.field_str("l", &self.label, first);
            w.field_f64("re", self.value.re, first);
            w.field_f64("im", self.value.im, first);
            w.field_bool("cx", self.is_complex, first);
            if let Some(ref sym) = self.symbolic {
                w.push_key("sym", first);
                sym.write_compact_json(w);
            }
        });
    }

    pub fn from_compact_json(val: &JsonValue) -> Option<Self> {
        let label = val
            .get("l")
            .and_then(|v| v.as_str())
            .unwrap_or("x")
            .to_string();
        let re = val.get("re").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let im = val.get("im").and_then(|v| v.as_f64()).unwrap_or(0.0);
        if !re.is_finite() || !im.is_finite() {
            return None;
        }
        let is_complex = val.get("cx").and_then(|v| v.as_bool()).unwrap_or(im != 0.0);
        let symbolic = val.get("sym").and_then(SymbolicRoot::from_compact_json);
        Some(Self {
            label,
            value: Complex::new(re, im),
            symbolic,
            is_complex,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquationStatus {
    Solved,
    NoSolution,
    Identity,
    ComplexOnly,
}

impl EquationStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            EquationStatus::Solved => "solved",
            EquationStatus::NoSolution => "no_solution",
            EquationStatus::Identity => "identity",
            EquationStatus::ComplexOnly => "complex_only",
        }
    }
}

#[derive(Clone, Debug)]
pub struct EquationSolution {
    pub roots: Vec<SolvedRoot>,
    pub note: String,
    pub status: EquationStatus,
}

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

// ---------------------------------------------------------------------------
// Summary Formatting & Labels
// ---------------------------------------------------------------------------

/// Builds a clean compact single-line summary `FormattedOutput` for history cards / `outputCopyText`.
pub fn format_equation_summary(
    roots: &[SolvedRoot],
    note: &str,
    use_exact: bool,
    rounding: RoundingMode,
    decimal_sep: &str,
    allow_denom_radicals: bool,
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
            r.format_exact(rounding, decimal_sep, allow_denom_radicals)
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

pub(super) fn assign_x_labels(roots: &mut [SolvedRoot]) {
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
// Main 1D Equation Solver Entry Points
// ---------------------------------------------------------------------------

/// Solves a root `Slot` equation (`LHS = RHS`, or `expr = 0` when free `x` has no `=`).
pub fn solve_equation(root: &Slot, env: &EvalEnv<'_>) -> Result<EquationSolution, MathError> {
    if env.is_cancelled() {
        return Err(MathError::Timeout);
    }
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

pub fn solve_1d_expr(diff_expr: &Expr, env: &EvalEnv<'_>) -> Result<EquationSolution, MathError> {
    if env.is_cancelled() {
        return Err(MathError::Timeout);
    }

    // 1. Try Exact Rational Polynomial / Rational Function extraction (degrees 0..=4)
    let mut excluded_rat = Vec::new();
    match extract_rat_func(diff_expr, env, &mut excluded_rat) {
        Ok(rf) => {
            if rf.num.is_zero() {
                return Ok(EquationSolution {
                    roots: Vec::new(),
                    note: "Infinitas soluciones (identidad)".to_string(),
                    status: EquationStatus::Identity,
                });
            }
            if rf.num.degree() <= 4 {
                return Ok(solve_poly_rat(&rf.num, &excluded_rat));
            }
        }
        Err(ExtractErr::Math(err)) => return Err(err),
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
                    status: EquationStatus::Identity,
                });
            }
            if rf.num.degree() <= 4 {
                return Ok(solve_poly_f64(&rf.num.coeffs, &excluded_f64));
            }
        }
        Err(ExtractErr::Math(err)) => return Err(err),
        Err(ExtractErr::NotPoly) => {}
    }

    // 3. General Numerical Solver (transcendental / higher-degree / radical equations)
    solve_general_numerical(diff_expr, env)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU64;

    use crate::ast::{Node, OpKind, Slot, VarKind};
    use crate::complex::{AngleMode, Complex, MathError};
    use crate::eval::{EvalEnv, Expr, UserVars};
    use crate::json::{parse_json, JsonWriter};

    use super::{
        solve_1d_expr, solve_equation, solve_unordered_system, SolvedRoot, SymbolicRoot,
        SystemSolutionSet, SystemSolveOutput,
    };

    fn make_env<'a>(vars: &'a UserVars, cancel_epoch: Option<(&'a AtomicU64, u64)>) -> EvalEnv<'a> {
        EvalEnv {
            vars,
            angle_mode: AngleMode::Rad,
            cmplx_mode: false,
            cancel_epoch,
        }
    }

    fn slot_from_str_simple(nodes: Vec<Node>) -> Slot {
        Slot { nodes }
    }

    #[test]
    fn test_system_solve_output_compact_json_roundtrip() {
        let original = SystemSolveOutput {
            status: "multiple".to_string(),
            message: "2 soluciones".to_string(),
            is_nonlinear: true,
            sets: vec![
                SystemSolutionSet {
                    values: vec![
                        SolvedRoot {
                            label: "x".to_string(),
                            value: Complex::real(1.5),
                            symbolic: Some(SymbolicRoot::Rational { p: 3, q: 2 }),
                            is_complex: false,
                        },
                        SolvedRoot {
                            label: "y".to_string(),
                            value: Complex::real((1.0 + 5.0f64.sqrt()) / 2.0),
                            symbolic: Some(SymbolicRoot::QuadReal {
                                p: 1,
                                k: 1,
                                r: 5,
                                q: 2,
                            }),
                            is_complex: false,
                        },
                    ],
                },
                SystemSolutionSet {
                    values: vec![
                        SolvedRoot {
                            label: "x".to_string(),
                            value: Complex::new(1.0, 2.0),
                            symbolic: Some(SymbolicRoot::QuadComplex {
                                p: 1,
                                k: 2,
                                r: 1,
                                q: 1,
                            }),
                            is_complex: true,
                        },
                        SolvedRoot {
                            label: "y".to_string(),
                            value: Complex::real(-3.25),
                            symbolic: None,
                            is_complex: false,
                        },
                    ],
                },
            ],
        };

        let mut w = JsonWriter::new();
        original.write_compact_json(&mut w);
        let json_str = w.into_string();
        let val = parse_json(&json_str).expect("valid compact JSON");
        let restored = SystemSolveOutput::from_compact_json(&val).expect("restored output");

        assert_eq!(restored.status, original.status);
        assert_eq!(restored.message, original.message);
        assert_eq!(restored.is_nonlinear, original.is_nonlinear);
        assert_eq!(restored.sets.len(), 2);
        assert_eq!(restored.sets[0].values[0].label, "x");
        assert_eq!(
            restored.sets[0].values[0].symbolic,
            Some(SymbolicRoot::Rational { p: 3, q: 2 })
        );
        assert_eq!(
            restored.sets[0].values[1].symbolic,
            Some(SymbolicRoot::QuadReal {
                p: 1,
                k: 1,
                r: 5,
                q: 2,
            })
        );
        assert!(restored.sets[1].values[0].is_complex);
        assert_eq!(
            restored.sets[1].values[0].symbolic,
            Some(SymbolicRoot::QuadComplex {
                p: 1,
                k: 2,
                r: 1,
                q: 1,
            })
        );
        assert!((restored.sets[1].values[1].value.re - (-3.25)).abs() < 1e-12);
        assert!(restored.sets[1].values[1].symbolic.is_none());
    }

    #[test]
    fn test_new_expr_variants_in_1d_solver() {
        let vars = UserVars::default();
        let env = make_env(&vars, None);

        // x + Σ_{x=1}^5 x - 20 = 0  =>  x + 15 - 20 = 0  =>  exact x = 5
        // Verifies VarKind::X inside Sum body is bound (not free)!
        let sum_eq = Expr::Sub(
            Box::new(Expr::Add(
                Box::new(Expr::Var(VarKind::X)),
                Box::new(Expr::Sum(
                    Box::new(Expr::Var(VarKind::X)),
                    Box::new(Expr::Num(Complex::real(1.0))),
                    Box::new(Expr::Num(Complex::real(5.0))),
                )),
            )),
            Box::new(Expr::Num(Complex::real(20.0))),
        );
        let sol = solve_1d_expr(&sum_eq, &env).expect("sum equation");
        assert_eq!(sol.roots.len(), 1);
        assert_eq!(
            sol.roots[0].symbolic,
            Some(SymbolicRoot::Rational { p: 5, q: 1 })
        );

        // x + Π_{x=1}^4 x - 30 = 0  =>  x + 24 - 30 = 0  =>  exact x = 6
        let prod_eq = Expr::Sub(
            Box::new(Expr::Add(
                Box::new(Expr::Var(VarKind::X)),
                Box::new(Expr::Prod(
                    Box::new(Expr::Var(VarKind::X)),
                    Box::new(Expr::Num(Complex::real(1.0))),
                    Box::new(Expr::Num(Complex::real(4.0))),
                )),
            )),
            Box::new(Expr::Num(Complex::real(30.0))),
        );
        let sol = solve_1d_expr(&prod_eq, &env).expect("prod equation");
        assert_eq!(sol.roots.len(), 1);
        assert_eq!(
            sol.roots[0].symbolic,
            Some(SymbolicRoot::Rational { p: 6, q: 1 })
        );

        // x + (5 nCr 2) + (5 nPr 2) + (17 mod 5) + |-3/2| - 40 = 0
        // => x + 10 + 20 + 2 + 3/2 - 40 = 0  =>  x = 13/2
        let combo_eq = Expr::Sub(
            Box::new(Expr::Add(
                Box::new(Expr::Add(
                    Box::new(Expr::Add(
                        Box::new(Expr::Add(
                            Box::new(Expr::Var(VarKind::X)),
                            Box::new(Expr::Ncr(
                                Box::new(Expr::Num(Complex::real(5.0))),
                                Box::new(Expr::Num(Complex::real(2.0))),
                            )),
                        )),
                        Box::new(Expr::Npr(
                            Box::new(Expr::Num(Complex::real(5.0))),
                            Box::new(Expr::Num(Complex::real(2.0))),
                        )),
                    )),
                    Box::new(Expr::Mod(
                        Box::new(Expr::Num(Complex::real(17.0))),
                        Box::new(Expr::Num(Complex::real(5.0))),
                    )),
                )),
                Box::new(Expr::Abs(Box::new(Expr::Div(
                    Box::new(Expr::Num(Complex::real(-3.0))),
                    Box::new(Expr::Num(Complex::real(2.0))),
                )))),
            )),
            Box::new(Expr::Num(Complex::real(40.0))),
        );
        let sol = solve_1d_expr(&combo_eq, &env).expect("combo equation");
        assert_eq!(sol.roots.len(), 1);
        assert_eq!(
            sol.roots[0].symbolic,
            Some(SymbolicRoot::Rational { p: 13, q: 2 })
        );

        // |x - 2| - 3 = 0  =>  numerical roots -1 and 5
        let abs_eq = Expr::Sub(
            Box::new(Expr::Abs(Box::new(Expr::Sub(
                Box::new(Expr::Var(VarKind::X)),
                Box::new(Expr::Num(Complex::real(2.0))),
            )))),
            Box::new(Expr::Num(Complex::real(3.0))),
        );
        let sol = solve_1d_expr(&abs_eq, &env).expect("abs equation");
        assert_eq!(sol.roots.len(), 2);
        let mut xs: Vec<f64> = sol.roots.iter().map(|r| r.value.re).collect();
        xs.sort_by(|a, b| a.total_cmp(b));
        assert!((xs[0] - (-1.0)).abs() < 1e-7);
        assert!((xs[1] - 5.0).abs() < 1e-7);
    }

    #[test]
    fn test_new_expr_variants_in_systems_and_binder_capture_safety() {
        let vars = UserVars::default();
        let env = make_env(&vars, None);

        // Linear system with constant Sum & nCr:
        // Eq 1: x + y = Σ_{x=1}^4 x  (= 10)
        // Eq 2: x - y = 5 nCr 2 - 8  (= 2)
        // => exact x = 6, y = 4
        let eq1 = slot_from_str_simple(vec![
            Node::Var(VarKind::X),
            Node::Op(OpKind::Plus),
            Node::Var(VarKind::Y),
            Node::Eq,
            Node::Sum {
                expr: slot_from_str_simple(vec![Node::Var(VarKind::X)]),
                lower: slot_from_str_simple(vec![Node::Digit('1')]),
                upper: slot_from_str_simple(vec![Node::Digit('4')]),
            },
        ]);
        let eq2 = slot_from_str_simple(vec![
            Node::Var(VarKind::X),
            Node::Op(OpKind::Minus),
            Node::Var(VarKind::Y),
            Node::Eq,
            Node::Digit('5'),
            Node::Op(OpKind::Ncr),
            Node::Digit('2'),
            Node::Op(OpKind::Minus),
            Node::Digit('8'),
        ]);
        let res = solve_unordered_system(&[eq1, eq2], &env);
        assert_eq!(res.status, "unique");
        assert!(!res.is_nonlinear);
        assert_eq!(res.sets.len(), 1);
        assert_eq!(
            res.sets[0].values[0].symbolic,
            Some(SymbolicRoot::Rational { p: 6, q: 1 })
        );
        assert_eq!(
            res.sets[0].values[1].symbolic,
            Some(SymbolicRoot::Rational { p: 4, q: 1 })
        );

        // Non-linear system with free `y` inside Integ body (must not suffer `x` variable capture!):
        // Eq 1: x + y = 3
        // Eq 2: ∫_0^1 (x + y) dx = 2  =>  0.5 + y = 2  =>  y = 1.5, x = 1.5
        let integ_eq1 = slot_from_str_simple(vec![
            Node::Var(VarKind::X),
            Node::Op(OpKind::Plus),
            Node::Var(VarKind::Y),
            Node::Eq,
            Node::Digit('3'),
        ]);
        let integ_eq2 = slot_from_str_simple(vec![
            Node::Integ {
                expr: slot_from_str_simple(vec![
                    Node::Var(VarKind::X),
                    Node::Op(OpKind::Plus),
                    Node::Var(VarKind::Y),
                ]),
                lower: slot_from_str_simple(vec![Node::Digit('0')]),
                upper: slot_from_str_simple(vec![Node::Digit('1')]),
            },
            Node::Eq,
            Node::Digit('2'),
        ]);
        let res2 = solve_unordered_system(&[integ_eq1, integ_eq2], &env);
        assert_eq!(res2.status, "unique");
        assert_eq!(res2.sets.len(), 1);
        assert!((res2.sets[0].values[0].value.re - 1.5).abs() < 1e-5);
        assert!((res2.sets[0].values[1].value.re - 1.5).abs() < 1e-5);
    }

    #[test]
    fn test_cancellation_aborts_1d_and_2d_solvers() {
        let vars = UserVars::default();
        let cancel = AtomicU64::new(1);
        let env = make_env(&vars, Some((&cancel, 0)));

        // 1D solve_equation aborts immediately with MathError::Timeout
        let eq_slot = slot_from_str_simple(vec![
            Node::Var(VarKind::X),
            Node::Op(OpKind::Minus),
            Node::Digit('1'),
            Node::Eq,
            Node::Digit('0'),
        ]);
        assert_eq!(solve_equation(&eq_slot, &env).unwrap_err(), MathError::Timeout);

        // 1D numerical solve aborts immediately with MathError::Timeout
        let trans = Expr::Sub(
            Box::new(Expr::Abs(Box::new(Expr::Var(VarKind::X)))),
            Box::new(Expr::Num(Complex::real(2.0))),
        );
        assert_eq!(solve_1d_expr(&trans, &env).unwrap_err(), MathError::Timeout);

        // 2D system solver aborts cleanly with Timeout message
        let eq1 = slot_from_str_simple(vec![
            Node::Var(VarKind::X),
            Node::Op(OpKind::Plus),
            Node::Var(VarKind::Y),
            Node::Eq,
            Node::Digit('3'),
        ]);
        let eq2 = slot_from_str_simple(vec![
            Node::Var(VarKind::X),
            Node::Op(OpKind::Minus),
            Node::Var(VarKind::Y),
            Node::Eq,
            Node::Digit('1'),
        ]);
        let sys_res = solve_unordered_system(&[eq1, eq2], &env);
        assert_eq!(sys_res.status, "error");
        assert_eq!(sys_res.message, MathError::Timeout.message_es());
    }

    #[test]
    fn test_heavy_calculus_equations_and_budget_safety() {
        use crate::ast::FuncKind;

        let vars = UserVars::default();
        let env = make_env(&vars, None);

        // ∫_0^x 2x dx - 4 = 0  =>  x^2 = 4  =>  x = ±2
        let integ_eq = Expr::Sub(
            Box::new(Expr::Integ(
                Box::new(Expr::Mul(
                    Box::new(Expr::Num(Complex::real(2.0))),
                    Box::new(Expr::Var(VarKind::X)),
                )),
                Box::new(Expr::Num(Complex::real(0.0))),
                Box::new(Expr::Var(VarKind::X)),
            )),
            Box::new(Expr::Num(Complex::real(4.0))),
        );
        let sol = solve_1d_expr(&integ_eq, &env).expect("integral equation");
        assert_eq!(sol.roots.len(), 2);
        let mut xs: Vec<f64> = sol.roots.iter().map(|r| r.value.re).collect();
        xs.sort_by(|a, b| a.total_cmp(b));
        assert!((xs[0] - (-2.0)).abs() < 1e-6);
        assert!((xs[1] - 2.0).abs() < 1e-6);

        // ∫_0^x sin(x) dx - 0.5 = 0  =>  1 - cos(x) = 0.5  =>  principal roots ±π/3
        let sin_integ = Expr::Sub(
            Box::new(Expr::Integ(
                Box::new(Expr::Func(FuncKind::Sin, Box::new(Expr::Var(VarKind::X)))),
                Box::new(Expr::Num(Complex::real(0.0))),
                Box::new(Expr::Var(VarKind::X)),
            )),
            Box::new(Expr::Num(Complex::real(0.5))),
        );
        let sol2 = solve_1d_expr(&sin_integ, &env).expect("periodic integral equation");
        assert!(!sol2.roots.is_empty());
        let expected = std::f64::consts::FRAC_PI_3;
        assert!(sol2
            .roots
            .iter()
            .any(|r| (r.value.re - expected).abs() < 1e-5));

        // Pathological sum upper bound (x^4 exceeds 100_000 on grid) aborts cleanly with Timeout
        let pathological = Expr::Sub(
            Box::new(Expr::Sum(
                Box::new(Expr::Var(VarKind::X)),
                Box::new(Expr::Num(Complex::real(1.0))),
                Box::new(Expr::Pow(
                    Box::new(Expr::Var(VarKind::X)),
                    Box::new(Expr::Num(Complex::real(4.0))),
                )),
            )),
            Box::new(Expr::Num(Complex::real(10.0))),
        );
        assert_eq!(
            solve_1d_expr(&pathological, &env).unwrap_err(),
            MathError::Timeout
        );
    }
}
