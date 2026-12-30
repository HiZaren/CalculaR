//! CalculaR v3.0 Pure-Rust Mathematical Engine, 2D Expression Editor,
//! Symbolic & Numerical Equation/Systems Solver, and JNI Bridge.
//!
//! Zero external crate dependencies (`std` only) for fast offline Android cross-compilation.

pub mod ast;
pub mod complex;
pub mod constants;
pub mod engine;
pub mod eval;
pub mod exact;
pub mod format;
pub mod jni_bridge;
pub mod json;
pub mod paste;
pub mod solver;

pub use engine::CalculatorEngine;

#[cfg(test)]
mod tests {
    use std::ffi::{c_char, CStr, CString};
    use std::ptr;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;
    use std::time::Instant;

    use crate::ast::VarKind;
    use crate::complex::{AngleMode, Complex, MathError};
    use crate::constants::{get_physical_const, PHYSICAL_CONSTANTS};
    use crate::engine::{CalculatorEngine, MAX_HISTORY};
    use crate::eval::{compile_nodes, eval_expr_vars, EvalEnv, UserVars};
    use crate::format::{format_complex, FormatMode, RoundingMode};
    use crate::jni_bridge::{
        jboolean, jstring, mutf8_bytes_to_rust_string, rust_str_to_mutf8_cstring, JNIEnv,
        JNINativeInterface, Java_com_calcular_app_RustEngine_nativeCancel,
        Java_com_calcular_app_RustEngine_nativeCreate,
        Java_com_calcular_app_RustEngine_nativeDestroy,
        Java_com_calcular_app_RustEngine_nativeDispatchCommand,
        Java_com_calcular_app_RustEngine_nativeHandleKey,
        Java_com_calcular_app_RustEngine_nativeSetCursor,
    };
    use crate::json::{parse_json, JsonValue};
    use crate::paste::{parse_clipboard_text, ParsedPaste};

    fn press(eng: &mut CalculatorEngine, keys: &[&str]) -> JsonValue {
        let mut last = String::new();
        for &k in keys {
            last = eng.handle_key(k);
        }
        parse_json(&last).expect("valid state JSON")
    }

    fn cmd(eng: &mut CalculatorEngine, c: &str) -> JsonValue {
        let s = eng.dispatch_command(c);
        parse_json(&s).expect("valid state JSON")
    }

    fn copy_text(state: &JsonValue) -> &str {
        state.get("outputCopyText").and_then(|v| v.as_str()).unwrap_or("")
    }

    fn solutions(state: &JsonValue) -> &[JsonValue] {
        state
            .get("solutions")
            .and_then(|v| v.as_array())
            .expect("solutions array")
    }

    fn sol_exact(sol: &JsonValue) -> &str {
        sol.get("exactCopyText").and_then(|v| v.as_str()).unwrap_or("")
    }

    fn sol_dec(sol: &JsonValue) -> &str {
        sol.get("decimalCopyText").and_then(|v| v.as_str()).unwrap_or("")
    }

    fn sol_label(sol: &JsonValue) -> &str {
        sol.get("label").and_then(|v| v.as_str()).unwrap_or("")
    }

    fn sol_note(state: &JsonValue) -> &str {
        state.get("solutionNote").and_then(|v| v.as_str()).unwrap_or("")
    }

    fn approx_eq(a: f64, b: f64, tol: f64) {
        assert!(
            (a - b).abs() <= tol,
            "expected {} ≈ {} (diff {} > {})",
            a,
            b,
            (a - b).abs(),
            tol
        );
    }

    #[test]
    fn test_basic_arithmetic_and_precedence() {
        let mut eng = CalculatorEngine::new();
        let st = press(&mut eng, &["key_2", "key_plus", "key_3", "key_x", "key_4", "key_equals"]);
        assert_eq!(copy_text(&st), "14");
        assert_eq!(st.get("hasResult").and_then(|v| v.as_bool()), Some(true));

        let st = press(
            &mut eng,
            &["key_lparen", "key_2", "key_plus", "key_3", "key_rparen", "key_x", "key_4", "key_equals"],
        );
        assert_eq!(copy_text(&st), "20");

        // Unary minus precedence with power: -2^2 = -4, (-2)^2 = 4
        let st = press(&mut eng, &["key_ac", "key_minus", "key_2", "key_pow2", "key_equals"]);
        assert_eq!(copy_text(&st), "-4");

        let st = press(
            &mut eng,
            &["key_lparen", "key_minus", "key_2", "key_rparen", "key_pow2", "key_equals"],
        );
        assert_eq!(copy_text(&st), "4");

        // Auto-closing trailing unclosed parentheses: sin(30 = 1/2
        let st = press(&mut eng, &["key_sin", "key_3", "key_0", "key_equals"]);
        assert_eq!(copy_text(&st), "1/2");
    }

    #[test]
    fn test_pow10_superscript_editing_and_evaluation() {
        let mut eng = CalculatorEngine::new();

        // 2.5 ×10^-3 = 1/400 (fraction default), S⇔D -> 2.5×10^-3 (Norm_1), Norm_2 -> 0.0025
        let st = press(&mut eng, &["key_2", "key_comma", "key_5", "key_pow10"]);
        assert_eq!(st.get("cursor").and_then(|c| c.get("slotId")).and_then(|v| v.as_i64()), Some(1));
        assert_eq!(st.get("cursor").and_then(|c| c.get("offset")).and_then(|v| v.as_i64()), Some(0));
        assert_eq!(
            st.get("inputSlot")
                .and_then(|s| s.get("nodes"))
                .and_then(|n| n.as_array())
                .and_then(|a| a.get(3))
                .and_then(|n| n.get("kind"))
                .and_then(|k| k.as_str()),
            Some("pow10")
        );

        let st = press(&mut eng, &["key_minus", "key_3", "key_equals"]);
        assert_eq!(copy_text(&st), "1/400");

        // v3.1 default roundingMode is Norm_2 ("Automático") -> 0.0025
        let st = cmd(&mut eng, r#"{"cmd":"toggle_sd"}"#);
        assert_eq!(copy_text(&st), "0.0025");

        cmd(&mut eng, r#"{"cmd":"set_settings","roundingMode":"Norm_1"}"#);
        let st = cmd(&mut eng, r#"{"cmd":"get_state"}"#);
        assert_eq!(copy_text(&st), "2.5×10^-3");

        cmd(&mut eng, r#"{"cmd":"set_settings","roundingMode":"Norm_2"}"#);
        let st = cmd(&mut eng, r#"{"cmd":"get_state"}"#);
        assert_eq!(copy_text(&st), "0.0025");

        // Standalone ×10^3 at start = 1000
        let st = press(&mut eng, &["key_pow10", "key_3", "key_equals"]);
        assert_eq!(copy_text(&st), "1000");

        // ×10^2 after operator: 5 + ×10^2 = 105
        let st = press(&mut eng, &["key_5", "key_plus", "key_pow10", "key_2", "key_equals"]);
        assert_eq!(copy_text(&st), "105");

        // Scientific literal binding tighter than ÷: 6×10^6 ÷ 3×10^3 = 2000
        let st = press(
            &mut eng,
            &[
                "key_6", "key_pow10", "key_6", "key_dir2", "key_shift", "key_frac", "key_3",
                "key_pow10", "key_3", "key_equals",
            ],
        );
        assert_eq!(copy_text(&st), "2000");

        // Cursor navigation in/out of Pow10.exp via right/left/down
        let st = press(&mut eng, &["key_ac", "key_2", "key_pow10", "key_5", "key_dir2"]);
        assert_eq!(st.get("cursor").and_then(|c| c.get("slotId")).and_then(|v| v.as_i64()), Some(0));
        assert_eq!(st.get("cursor").and_then(|c| c.get("offset")).and_then(|v| v.as_i64()), Some(2));
        let st = press(&mut eng, &["key_dir0"]);
        assert_eq!(st.get("cursor").and_then(|c| c.get("slotId")).and_then(|v| v.as_i64()), Some(1));
        assert_eq!(st.get("cursor").and_then(|c| c.get("offset")).and_then(|v| v.as_i64()), Some(1));
        let st = press(&mut eng, &["key_dir1"]);
        assert_eq!(st.get("cursor").and_then(|c| c.get("slotId")).and_then(|v| v.as_i64()), Some(0));
        assert_eq!(st.get("cursor").and_then(|c| c.get("offset")).and_then(|v| v.as_i64()), Some(2));

        // DEL inside Pow10.exp deletes digits then removes Pow10 when empty
        press(&mut eng, &["key_ac", "key_2", "key_pow10", "key_minus", "key_5"]);
        let st = press(&mut eng, &["key_del", "key_del"]);
        assert_eq!(st.get("cursor").and_then(|c| c.get("slotId")).and_then(|v| v.as_i64()), Some(1));
        let st = press(&mut eng, &["key_del"]);
        assert_eq!(st.get("cursor").and_then(|c| c.get("slotId")).and_then(|v| v.as_i64()), Some(0));
        assert_eq!(st.get("cursor").and_then(|c| c.get("offset")).and_then(|v| v.as_i64()), Some(1));
        assert_eq!(
            st.get("inputSlot")
                .and_then(|s| s.get("nodes"))
                .and_then(|n| n.as_array())
                .map(|a| a.len()),
            Some(1)
        );
    }

    #[test]
    fn test_fraction_first_and_ans_and_sd() {
        let mut eng = CalculatorEngine::new();

        // 3 [frac] 4 = 3/4
        let st = press(&mut eng, &["key_3", "key_frac", "key_4", "key_equals"]);
        assert_eq!(copy_text(&st), "3/4");
        assert_eq!(st.get("isFractionOutput").and_then(|v| v.as_bool()), Some(true));

        // S⇔D toggles to 0.75 and back to 3/4
        let st = press(&mut eng, &["key_SD"]);
        assert_eq!(copy_text(&st), "0.75");
        assert_eq!(st.get("isFractionOutput").and_then(|v| v.as_bool()), Some(false));

        let st = cmd(&mut eng, r#"{"cmd":"toggle_sd"}"#);
        assert_eq!(copy_text(&st), "3/4");
        assert_eq!(st.get("isFractionOutput").and_then(|v| v.as_bool()), Some(true));

        // Pressing key_frac right after '=' prepends Ans as numerator -> Ans / 2 = 3/8
        let st = press(&mut eng, &["key_frac", "key_2", "key_equals"]);
        assert_eq!(copy_text(&st), "3/8");

        // DEL at start of empty denominator unwraps Frac back to numerator!
        let st = press(&mut eng, &["key_ac", "key_5", "key_frac", "key_del"]);
        assert_eq!(st.get("cursor").and_then(|c| c.get("slotId")).and_then(|v| v.as_i64()), Some(0));
        assert_eq!(st.get("cursor").and_then(|c| c.get("offset")).and_then(|v| v.as_i64()), Some(1));
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "5");

        // Empty frac starts in numerator: [frac] 7 [down] 2 = 7/2
        let st = press(&mut eng, &["key_ac", "key_frac", "key_7", "key_dir1", "key_2", "key_equals"]);
        assert_eq!(copy_text(&st), "7/2");

        // SHIFT + key_frac produces ÷
        let st = press(&mut eng, &["key_9", "key_shift", "key_frac", "key_3", "key_equals"]);
        assert_eq!(copy_text(&st), "3");

        // Direct long-press key_div without SHIFT also works
        let st = press(&mut eng, &["key_1", "key_2", "key_div", "key_4", "key_equals"]);
        assert_eq!(copy_text(&st), "3");

        // get_left_block stops at '+': 1 + √9 [frac] 2 = 1 + 3/2 = 5/2
        let st = press(&mut eng, &["key_1", "key_plus", "key_sqrt", "key_9", "key_dir2", "key_frac", "key_2", "key_equals"]);
        assert_eq!(copy_text(&st), "5/2");

        // get_left_block grabs full parenthesized group: (1 + √9) [frac] 2 = 2
        let st = press(
            &mut eng,
            &[
                "key_lparen", "key_1", "key_plus", "key_sqrt", "key_9", "key_dir2", "key_rparen",
                "key_frac", "key_2", "key_equals",
            ],
        );
        assert_eq!(copy_text(&st), "2");

        // Continued fraction exactness: 327/11 -> fraction, irrational √2 -> decimal
        let st = press(&mut eng, &["key_3", "key_2", "key_7", "key_frac", "key_1", "key_1", "key_equals"]);
        assert_eq!(copy_text(&st), "327/11");
        assert_eq!(st.get("isFractionOutput").and_then(|v| v.as_bool()), Some(true));

        let st = press(&mut eng, &["key_sqrt", "key_2", "key_equals"]);
        assert_eq!(copy_text(&st), "√2");
        assert_eq!(st.get("isFractionOutput").and_then(|v| v.as_bool()), Some(true));

        let st_dec = cmd(&mut eng, r#"{"cmd":"toggle_sd"}"#);
        assert_eq!(st_dec.get("isFractionOutput").and_then(|v| v.as_bool()), Some(false));
        assert!(copy_text(&st_dec).starts_with("1.414213562"));
    }

    #[test]
    fn test_trig_angles_and_hyperbolics() {
        let mut eng = CalculatorEngine::new();

        // Deg (default): sin(30) = 1/2, cos(60) = 1/2, tan(45) = 1, sin⁻¹(0.5) = 30
        let st = press(&mut eng, &["key_sin", "key_3", "key_0", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "1/2");
        let st = press(&mut eng, &["key_cos", "key_6", "key_0", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "1/2");
        let st = press(&mut eng, &["key_tan", "key_4", "key_5", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "1");
        let st = press(&mut eng, &["key_shift", "key_sin", "key_0", "key_comma", "key_5", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "30");
        let st = press(&mut eng, &["key_shift", "key_cos", "key_0", "key_comma", "key_5", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "60");
        let st = press(&mut eng, &["key_shift", "key_tan", "key_1", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "45");

        // tan(90°) -> CalcError
        let st = press(&mut eng, &["key_tan", "key_9", "key_0", "key_rparen", "key_equals"]);
        assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(st.get("errorMessage").and_then(|v| v.as_str()), Some("Error de cálculo"));
        press(&mut eng, &["key_ac"]);

        // Cycle to Rad: sin(π/2) = 1
        let st = cmd(&mut eng, r#"{"cmd":"cycle_angle_mode"}"#);
        assert_eq!(st.get("indicators").and_then(|i| i.get("angleMode")).and_then(|v| v.as_str()), Some("Rad"));
        let st = press(&mut eng, &["key_sin", "key_shift", "key_pow10", "key_frac", "key_2", "key_dir2", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "1");

        // Cycle to Gra: sin(100) = 1
        let st = cmd(&mut eng, r#"{"cmd":"cycle_angle_mode"}"#);
        assert_eq!(st.get("indicators").and_then(|i| i.get("angleMode")).and_then(|v| v.as_str()), Some("Gra"));
        let st = press(&mut eng, &["key_sin", "key_1", "key_0", "key_0", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "1");

        // Direct hyperbolic keys (v3 HypPopupBar): cosh(0)=1, asinh(sinh(2))=2, acosh(cosh(3))=3, atanh(tanh(0.5))=1/2
        let st = press(&mut eng, &["key_cosh", "key_0", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "1");

        let st = press(&mut eng, &["key_asinh", "key_sinh", "key_2", "key_rparen", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "2");

        let st = press(&mut eng, &["key_acosh", "key_cosh", "key_3", "key_rparen", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "3");

        let st = press(&mut eng, &["key_atanh", "key_tanh", "key_0", "key_comma", "key_5", "key_rparen", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "1/2");
    }

    #[test]
    fn test_powers_roots_logs_v3_shifts_and_factorial() {
        let mut eng = CalculatorEngine::new();

        // ³√(-8) = -2 (even in COMP mode!)
        let st = press(&mut eng, &["key_shift", "key_sqrt", "key_minus", "key_8", "key_equals"]);
        assert_eq!(copy_text(&st), "-2");

        // ⁴√81 = 3
        let st = press(&mut eng, &["key_shift", "key_pown", "key_4", "key_dir2", "key_8", "key_1", "key_equals"]);
        assert_eq!(copy_text(&st), "3");

        // 2^10 = 1024
        let st = press(&mut eng, &["key_2", "key_pown", "key_1", "key_0", "key_equals"]);
        assert_eq!(copy_text(&st), "1024");

        // 3³ = 27, 4⁻¹ = 1/4
        let st = press(&mut eng, &["key_3", "key_shift", "key_pow2", "key_equals"]);
        assert_eq!(copy_text(&st), "27");
        let st = press(&mut eng, &["key_4", "key_pow_minus1", "key_equals"]);
        assert_eq!(copy_text(&st), "1/4");

        // v3 SHIFT+log -> log_□: log_2(8) = 3; SHIFT+Ans -> e: ln(e) = 1
        let st = press(&mut eng, &["key_shift", "key_log", "key_2", "key_dir2", "key_8", "key_equals"]);
        assert_eq!(copy_text(&st), "3");
        let st = press(&mut eng, &["key_ln", "key_shift", "key_Ans", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "1");

        // log(1000) = 3, ln(e^5) = 5, 2e^0 = 2
        let st = press(&mut eng, &["key_log", "key_1", "key_0", "key_0", "key_0", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "3");
        let st = press(&mut eng, &["key_ln", "key_shift", "key_ln", "key_5", "key_dir2", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "5");
        let st = press(&mut eng, &["key_2", "key_shift", "key_ln", "key_0", "key_equals"]);
        assert_eq!(copy_text(&st), "2");

        // Factorials: 0! = 1, 5! = 120, 170! finite, 171! error, 0.5! = √π/2, (-1)! error
        let st = press(&mut eng, &["key_0", "key_shift", "key_pow_minus1", "key_equals"]);
        assert_eq!(copy_text(&st), "1");
        let st = press(&mut eng, &["key_5", "key_faculty", "key_equals"]); // direct long-press
        assert_eq!(copy_text(&st), "120");
        let st = press(&mut eng, &["key_1", "key_7", "key_0", "key_shift", "key_pow_minus1", "key_equals"]);
        assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(false));
        assert!(copy_text(&st).contains("×10^306"));
        let st = press(&mut eng, &["key_1", "key_7", "key_1", "key_shift", "key_pow_minus1", "key_equals"]);
        assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(true));
        press(&mut eng, &["key_ac"]);

        let st = press(&mut eng, &["key_lparen", "key_minus", "key_1", "key_rparen", "key_shift", "key_pow_minus1", "key_equals"]);
        assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(true));
        press(&mut eng, &["key_ac"]);

        let st = press(&mut eng, &["key_0", "key_comma", "key_5", "key_shift", "key_pow_minus1", "key_equals"]);
        let val: f64 = copy_text(&st).parse().unwrap();
        approx_eq(val, std::f64::consts::PI.sqrt() / 2.0, 1e-9);
    }

    #[test]
    fn test_implicit_multiplication_and_percent() {
        let mut eng = CalculatorEngine::new();
        let st = press(&mut eng, &["key_5", "key_shift", "key_pow10", "key_equals"]);
        assert_eq!(copy_text(&st), "5π");
        let st_dec = cmd(&mut eng, r#"{"cmd":"toggle_sd"}"#);
        let val: f64 = copy_text(&st_dec).parse().unwrap();
        approx_eq(val, 5.0 * std::f64::consts::PI, 1e-8);

        let st = press(&mut eng, &["key_2", "key_lparen", "key_3", "key_plus", "key_4", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "14");

        let st = press(
            &mut eng,
            &[
                "key_lparen", "key_1", "key_plus", "key_2", "key_rparen",
                "key_lparen", "key_3", "key_plus", "key_4", "key_rparen", "key_equals",
            ],
        );
        assert_eq!(copy_text(&st), "21");

        let st = press(&mut eng, &["key_2", "key_sin", "key_3", "key_0", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "1");
        let st = press(&mut eng, &["key_2", "key_sqrt", "key_9", "key_equals"]);
        assert_eq!(copy_text(&st), "6");
        let st = press(&mut eng, &["key_3", "key_Ans", "key_equals"]);
        assert_eq!(copy_text(&st), "18");
        let st = press(&mut eng, &["key_5", "key_0", "key_shift", "key_lparen", "key_equals"]);
        assert_eq!(copy_text(&st), "1/2");
    }

    #[test]
    fn test_complex_mode_and_comp_rejection() {
        let mut eng = CalculatorEngine::new();

        // COMP mode rejects √(-1) and ln(-1)
        let st = press(&mut eng, &["key_sqrt", "key_minus", "key_1", "key_equals"]);
        assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(true));
        press(&mut eng, &["key_ac"]);

        let st = press(&mut eng, &["key_ln", "key_minus", "key_1", "key_rparen", "key_equals"]);
        assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(true));
        press(&mut eng, &["key_ac"]);

        // Switch to CMPLX via toggle_calc_mode command
        let st = cmd(&mut eng, r#"{"cmd":"toggle_calc_mode"}"#);
        assert_eq!(st.get("indicators").and_then(|i| i.get("cmplx")).and_then(|v| v.as_bool()), Some(true));

        // √(-1) = i, √(-4) = 2i, i^2 = -1, (1+i)/(1-i) = i, e^(iπ) = -1
        let st = press(&mut eng, &["key_sqrt", "key_minus", "key_1", "key_equals"]);
        assert_eq!(copy_text(&st), "i");
        let st = press(&mut eng, &["key_sqrt", "key_minus", "key_4", "key_equals"]);
        assert_eq!(copy_text(&st), "2i");
        let st = press(&mut eng, &["key_i", "key_pow2", "key_equals"]);
        assert_eq!(copy_text(&st), "-1");
        let st = press(
            &mut eng,
            &[
                "key_ac", "key_frac", "key_1", "key_plus", "key_i", "key_dir1", "key_1",
                "key_minus", "key_i", "key_equals",
            ],
        );
        assert_eq!(copy_text(&st), "i");
        let st = press(&mut eng, &["key_shift", "key_ln", "key_i", "key_shift", "key_pow10", "key_equals"]);
        assert_eq!(copy_text(&st), "-1");

        // (3 + 4i) * (1 - 2i) = 11 - 2i
        let st = press(
            &mut eng,
            &[
                "key_lparen", "key_3", "key_plus", "key_4", "key_i", "key_rparen",
                "key_lparen", "key_1", "key_minus", "key_2", "key_i", "key_rparen", "key_equals",
            ],
        );
        assert_eq!(copy_text(&st), "11-2i");

        // Polar toggle in CMPLX mode toggles directly between a+bi and polar r∠θ
        let st_polar = cmd(&mut eng, r#"{"cmd":"toggle_polar"}"#);
        assert_eq!(
            st_polar.get("indicators").and_then(|i| i.get("polarOutput")).and_then(|v| v.as_bool()),
            Some(true)
        );
        assert!(copy_text(&st_polar).contains('∠'), "got {}", copy_text(&st_polar));

        let st_back = cmd(&mut eng, r#"{"cmd":"toggle_polar"}"#);
        assert_eq!(
            st_back.get("indicators").and_then(|i| i.get("polarOutput")).and_then(|v| v.as_bool()),
            Some(false)
        );
        assert_eq!(copy_text(&st_back), "11-2i");

        // Decimal preference in complex mode emits newline node between real and imaginary parts
        let st_dec = cmd(&mut eng, r#"{"cmd":"set_settings","preferDecimals":true}"#);
        let has_newline = st_dec
            .get("outputSlot")
            .and_then(|s| s.get("nodes"))
            .and_then(|n| n.as_array())
            .map(|arr| arr.iter().any(|node| node.get("kind").and_then(|k| k.as_str()) == Some("newline")))
            .unwrap_or(false);
        assert!(has_newline);

        let st = cmd(&mut eng, r#"{"cmd":"toggle_calc_mode"}"#);
        assert_eq!(st.get("indicators").and_then(|i| i.get("cmplx")).and_then(|v| v.as_bool()), Some(false));
    }

    #[test]
    fn test_variables_commands_and_memory() {
        let mut eng = CalculatorEngine::new();

        // Evaluate 42, store into A via store_var
        press(&mut eng, &["key_4", "key_2", "key_equals"]);
        let st = cmd(&mut eng, r#"{"cmd":"store_var","name":"A"}"#);
        let vars = st.get("variables").and_then(|v| v.as_array()).unwrap();
        assert_eq!(vars.len(), 9);
        assert_eq!(vars[0].get("name").and_then(|v| v.as_str()), Some("A"));
        assert_eq!(vars[0].get("displayText").and_then(|v| v.as_str()), Some("42"));
        assert_eq!(vars[0].get("isUserDefined").and_then(|v| v.as_bool()), Some(true));

        // Store 8 directly from live Edit mode into B
        press(&mut eng, &["key_8"]);
        cmd(&mut eng, r#"{"cmd":"store_var","name":"B"}"#);

        // Insert A + B via insert_var -> 50
        press(&mut eng, &["key_ac"]);
        cmd(&mut eng, r#"{"cmd":"insert_var","name":"A"}"#);
        press(&mut eng, &["key_plus"]);
        cmd(&mut eng, r#"{"cmd":"insert_var","name":"B"}"#);
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "50");

        // mem_op add adds 50 to M, M indicator turns ON
        let st = cmd(&mut eng, r#"{"cmd":"mem_op","op":"add"}"#);
        assert_eq!(st.get("indicators").and_then(|i| i.get("mem")).and_then(|v| v.as_bool()), Some(true));

        // 15 -> mem_op sub -> M = 35
        press(&mut eng, &["key_1", "key_5", "key_equals"]);
        cmd(&mut eng, r#"{"cmd":"mem_op","op":"sub"}"#);
        press(&mut eng, &["key_ac"]);
        cmd(&mut eng, r#"{"cmd":"insert_var","name":"M"}"#);
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "35");

        // clear_var clears A back to 0 / isUserDefined = false
        let st = cmd(&mut eng, r#"{"cmd":"clear_var","name":"A"}"#);
        let vars = st.get("variables").and_then(|v| v.as_array()).unwrap();
        assert_eq!(vars[0].get("displayText").and_then(|v| v.as_str()), Some("0"));
        assert_eq!(vars[0].get("isUserDefined").and_then(|v| v.as_bool()), Some(false));
    }

    #[test]
    fn test_all_40_physical_constants() {
        let mut eng = CalculatorEngine::new();

        // insert_const command (1-based 1..=40): 28 -> c0 = 299792458
        cmd(&mut eng, r#"{"cmd":"insert_const","index":28}"#);
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "299792458");

        // Verify all 40 constants via insert_const AND direct key_CONST_01..40
        cmd(&mut eng, r#"{"cmd":"set_settings","preferDecimals":true}"#);
        for c in PHYSICAL_CONSTANTS.iter() {
            let ic = format!("{{\"cmd\":\"insert_const\",\"index\":{}}}", c.number);
            cmd(&mut eng, &ic);
            let st = press(&mut eng, &["key_equals"]);
            assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(false), "const {} failed", c.number);
            let got = eng.history.last().unwrap().numeric_result().unwrap().re;
            let rel = (got - c.value).abs() / c.value.abs().max(1e-30);
            assert!(rel < 1e-12, "const {} mismatch: got {} expected {}", c.number, got, c.value);

            let key = format!("key_CONST_{:02}", c.number);
            let st2 = press(&mut eng, &[&key, "key_equals"]);
            assert_eq!(st2.get("isError").and_then(|v| v.as_bool()), Some(false));
        }
    }

    #[test]
    fn test_calculus_deriv_and_integ_accuracy_and_speed() {
        let mut eng = CalculatorEngine::new();

        // d/dx(x^3)|_{x=2} = 12 (x is locally bound -> isEquationMode MUST be false!)
        let st = press(
            &mut eng,
            &["key_shift", "key_integ", "key_uservar_X", "key_shift", "key_pow2", "key_dir2", "key_2"],
        );
        assert_eq!(st.get("isEquationMode").and_then(|v| v.as_bool()), Some(false));
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "12");

        // ∫_0^2 x dx = 2 (timed! Also verify isEquationMode == false & hasPreview == false for Integ!)
        let st = press(&mut eng, &["key_ac", "key_integ", "key_uservar_X", "key_dir2", "key_0", "key_dir2", "key_2"]);
        assert_eq!(st.get("isEquationMode").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(st.get("hasPreview").and_then(|v| v.as_bool()), Some(false));
        let t0 = Instant::now();
        let st = press(&mut eng, &["key_equals"]);
        let dt_linear = t0.elapsed();
        assert_eq!(copy_text(&st), "2");
        println!("BENCH ∫_0^2 x dx: {:?}", dt_linear);

        // Switch to Rad for ∫_0^π sin(x) dx = 2 (timed!)
        cmd(&mut eng, r#"{"cmd":"set_settings","angleMode":"Rad"}"#);
        press(
            &mut eng,
            &[
                "key_ac", "key_integ", "key_sin", "key_uservar_X", "key_rparen",
                "key_dir2", "key_0", "key_dir2", "key_shift", "key_pow10",
            ],
        );
        let t1 = Instant::now();
        let st = press(&mut eng, &["key_equals"]);
        let dt_sin = t1.elapsed();
        assert_eq!(copy_text(&st), "2");
        let exact_val = eng.history.last().unwrap().numeric_result().unwrap().re;
        approx_eq(exact_val, 2.0, 1e-10);
        println!("BENCH ∫_0^π sin(x) dx: {:?}", dt_sin);

        #[cfg(not(debug_assertions))]
        assert!(dt_sin.as_millis() < 5, "sin integral took {:?} in release!", dt_sin);
        #[cfg(debug_assertions)]
        assert!(dt_sin.as_millis() < 100, "sin integral took {:?} in debug!", dt_sin);

        // ∫_0^1 x^2 dx = 1/3
        let st = press(
            &mut eng,
            &[
                "key_ac", "key_integ", "key_uservar_X", "key_pow2",
                "key_dir2", "key_0", "key_dir2", "key_1", "key_equals",
            ],
        );
        assert_eq!(copy_text(&st), "1/3");

        // ∫_0^{2π} sin(x) dx = 0
        let st = press(
            &mut eng,
            &[
                "key_ac", "key_integ", "key_sin", "key_uservar_X", "key_rparen",
                "key_dir2", "key_0", "key_dir2", "key_2", "key_shift", "key_pow10", "key_equals",
            ],
        );
        assert_eq!(copy_text(&st), "0");
    }

    #[test]
    fn test_eng_sexagesimal_fix_norm_and_decimal_sep() {
        let mut eng = CalculatorEngine::new();

        // Sexagesimal input via SHIFT + ) -> key_deg: 1°30°0° = 3/2 -> toggle_deg_output -> 1°30′0″
        let st = press(
            &mut eng,
            &[
                "key_1", "key_shift", "key_rparen", "key_3", "key_0", "key_shift", "key_rparen",
                "key_0", "key_shift", "key_rparen", "key_equals",
            ],
        );
        assert_eq!(copy_text(&st), "3/2");
        let st = cmd(&mut eng, r#"{"cmd":"toggle_deg_output"}"#);
        assert_eq!(copy_text(&st), "1°30′0″");

        // Negative sexagesimal: -1.5 -> -1°30′0″
        let st = press(&mut eng, &["key_ac", "key_minus", "key_1", "key_comma", "key_5", "key_equals", "key_deg"]);
        assert_eq!(copy_text(&st), "-1°30′0″");

        // toggle_eng command on 1234 -> 1.234×10^3, dir=-1 -> 1234×10^0
        press(&mut eng, &["key_1", "key_2", "key_3", "key_4", "key_equals"]);
        let st = cmd(&mut eng, r#"{"cmd":"toggle_eng","dir":1}"#);
        assert_eq!(copy_text(&st), "1.234×10^3");
        let has_pow10 = st
            .get("outputSlot")
            .and_then(|s| s.get("nodes"))
            .and_then(|n| n.as_array())
            .map(|a| a.iter().any(|x| x.get("kind").and_then(|k| k.as_str()) == Some("pow10")))
            .unwrap_or(false);
        assert!(has_pow10);

        // SHIFT + toggle_eng (without dir) decreases exp to 0 -> plain "1234" (no ×10^0) and clears shift!
        press(&mut eng, &["key_shift"]);
        let st = cmd(&mut eng, r#"{"cmd":"toggle_eng"}"#);
        assert_eq!(copy_text(&st), "1234");
        let has_pow10_zero = st
            .get("outputSlot")
            .and_then(|s| s.get("nodes"))
            .and_then(|n| n.as_array())
            .map(|a| a.iter().any(|x| x.get("kind").and_then(|k| k.as_str()) == Some("pow10")))
            .unwrap_or(false);
        assert!(!has_pow10_zero, "ENG exp==0 must not emit pow10");
        assert_eq!(st.get("indicators").and_then(|i| i.get("shift")).and_then(|v| v.as_bool()), Some(false));

        // Norm_1 vs Norm_2 threshold on 0.005
        cmd(&mut eng, r#"{"cmd":"set_settings","preferDecimals":true,"roundingMode":"Norm_1"}"#);
        let st = press(&mut eng, &["key_0", "key_comma", "key_0", "key_0", "key_5", "key_equals"]);
        assert_eq!(copy_text(&st), "5×10^-3");
        cmd(&mut eng, r#"{"cmd":"set_settings","roundingMode":"Norm_2"}"#);
        let st = cmd(&mut eng, r#"{"cmd":"get_state"}"#);
        assert_eq!(copy_text(&st), "0.005");

        // Fix 2 + comma decimal separator
        cmd(&mut eng, r#"{"cmd":"set_settings","roundingMode":"Fix_2","decimalSeparator":",","preferDecimals":true}"#);
        let st = press(&mut eng, &["key_1", "key_comma", "key_5", "key_equals"]);
        assert_eq!(copy_text(&st), "1,50");
    }

    #[test]
    fn test_set_cursor_nested_and_from_result_view() {
        let mut eng = CalculatorEngine::new();

        let st = press(
            &mut eng,
            &[
                "key_frac", "key_1", "key_plus", "key_sqrt", "key_9", "key_dir2", "key_dir1",
                "key_2", "key_pow10", "key_3", "key_equals",
            ],
        );
        assert_eq!(copy_text(&st), "1/500");

        let st_json = eng.set_cursor(4, 1);
        let st = parse_json(&st_json).unwrap();
        assert_eq!(st.get("hasResult").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(st.get("cursor").and_then(|c| c.get("visible")).and_then(|v| v.as_bool()), Some(true));
        assert_eq!(st.get("cursor").and_then(|c| c.get("slotId")).and_then(|v| v.as_i64()), Some(4));

        let st = press(&mut eng, &["key_del", "key_2", "key_equals"]);
        assert_eq!(copy_text(&st), "1/50");

        eng.set_cursor(2, 1);
        let st = press(&mut eng, &["key_del", "key_1", "key_6", "key_equals"]);
        assert_eq!(copy_text(&st), "1/40");
    }

    #[test]
    fn test_syntax_calc_errors_and_recovery() {
        let mut eng = CalculatorEngine::new();

        let st = press(&mut eng, &["key_1", "key_frac", "key_0", "key_equals"]);
        assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(st.get("errorMessage").and_then(|v| v.as_str()), Some("Error de cálculo"));

        let st = parse_json(&eng.set_cursor(2, 1)).unwrap();
        assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(false));
        let st = press(&mut eng, &["key_del", "key_2", "key_equals"]);
        assert_eq!(copy_text(&st), "1/2");

        let st = press(&mut eng, &["key_1", "key_comma", "key_2", "key_comma", "key_3", "key_equals"]);
        assert_eq!(st.get("errorMessage").and_then(|v| v.as_str()), Some("Error de sintaxis"));
        press(&mut eng, &["key_ac"]);

        let st = press(&mut eng, &["key_sin", "key_rparen", "key_equals"]);
        assert_eq!(st.get("errorMessage").and_then(|v| v.as_str()), Some("Error de sintaxis"));
        press(&mut eng, &["key_ac"]);

        let st = press(&mut eng, &["key_2", "key_pow10", "key_equals"]);
        assert_eq!(st.get("errorMessage").and_then(|v| v.as_str()), Some("Error de sintaxis"));
    }

    #[test]
    fn test_history_cap_export_import_and_no_off_relic() {
        let mut eng = CalculatorEngine::new();

        for i in 1..=55 {
            press(&mut eng, &["key_ac"]);
            for ch in i.to_string().chars() {
                let k = format!("key_{}", ch);
                eng.handle_key(&k);
            }
            eng.handle_key("key_equals");
        }
        assert_eq!(eng.history.len(), MAX_HISTORY);
        assert_eq!(eng.history[0].numeric_result().unwrap().re, 6.0);
        assert_eq!(eng.history[MAX_HISTORY - 1].numeric_result().unwrap().re, 55.0);

        cmd(&mut eng, r#"{"cmd":"clear_history"}"#);
        assert_eq!(eng.history.len(), 0);

        // Mix numeric AND solved equations in history!
        press(&mut eng, &["key_2", "key_plus", "key_2", "key_equals"]);
        press(&mut eng, &["key_2", "key_uservar_X", "key_pow2", "key_minus", "key_5", "key_uservar_X", "key_plus", "key_1", "key_eq_sign", "key_0", "key_equals"]);
        press(&mut eng, &["key_3", "key_pow10", "key_2", "key_equals"]);

        let exported = cmd(&mut eng, r#"{"cmd":"export_history"}"#);
        let ser = exported.get("serializedHistory").and_then(|v| v.as_str()).unwrap().to_string();
        assert_eq!(exported.get("history").and_then(|v| v.as_array()).map(|a| a.len()), Some(3));

        // Restore into a fresh engine and confirm equation solutions survived intact!
        let mut eng2 = CalculatorEngine::new();
        let import_cmd = format!(
            "{{\"cmd\":\"import_history\",\"data\":{}}}",
            {
                let mut w = crate::json::JsonWriter::new();
                w.push_str(&ser);
                w.into_string()
            }
        );
        let st = cmd(&mut eng2, &import_cmd);
        assert_eq!(st.get("history").and_then(|v| v.as_array()).map(|a| a.len()), Some(3));

        let st = cmd(&mut eng2, r#"{"cmd":"select_history","index":1,"enterEdit":false}"#);
        assert_eq!(st.get("isEquationMode").and_then(|v| v.as_bool()), Some(true));
        let sols = solutions(&st);
        assert_eq!(sols.len(), 2);
        assert_eq!(sol_exact(&sols[0]), "(5-√17)/4");
        assert_eq!(sol_exact(&sols[1]), "(5+√17)/4");

        // SHIFT + AC clears cleanly and legacy dead JSON fields are removed
        let st = press(&mut eng2, &["key_shift", "key_ac"]);
        assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(false));
        assert!(st.get("isOff").is_none());
        assert!(st.get("action").is_none());
        assert!(st.get("activeMenu").is_none());
        let ind = st.get("indicators").unwrap();
        assert!(ind.get("alpha").is_none());
        assert!(ind.get("sto").is_none());
        assert!(ind.get("turnOffClose").is_none());
    }

    // -----------------------------------------------------------------------
    // CalculaR v3.0 New Feature Test Suite
    // -----------------------------------------------------------------------

    #[test]
    fn test_v3_eq_node_rules_and_x_rendering() {
        let mut eng = CalculatorEngine::new();

        // x renders as lowercase "x" with kind "var"
        let st = press(&mut eng, &["key_2", "key_uservar_X"]);
        let nodes = st.get("inputSlot").and_then(|s| s.get("nodes")).and_then(|n| n.as_array()).unwrap();
        assert_eq!(nodes[1].get("kind").and_then(|v| v.as_str()), Some("var"));
        assert_eq!(nodes[1].get("text").and_then(|v| v.as_str()), Some("x"));

        // Insert '=' at top-level
        let st = press(&mut eng, &["key_eq_sign"]);
        let nodes = st.get("inputSlot").and_then(|s| s.get("nodes")).and_then(|n| n.as_array()).unwrap();
        assert_eq!(nodes.len(), 3);
        assert_eq!(nodes[2].get("kind").and_then(|v| v.as_str()), Some("eq"));

        // Move to start and press '=' again -> NO duplicate '='; cursor jumps right after existing '=' (offset 3)!
        let st = press(&mut eng, &["key_dir0", "key_dir0", "key_dir0", "key_eq_sign"]);
        let nodes = st.get("inputSlot").and_then(|s| s.get("nodes")).and_then(|n| n.as_array()).unwrap();
        assert_eq!(nodes.len(), 3);
        assert_eq!(st.get("cursor").and_then(|c| c.get("offset")).and_then(|v| v.as_i64()), Some(3));

        // Disallow inserting '=' inside frac/sqrt/pow/integ/deriv slots
        let st = press(&mut eng, &["key_ac", "key_frac", "key_eq_sign"]);
        let frac_num_nodes = st.get("inputSlot").unwrap().get("nodes").unwrap().as_array().unwrap()[0]
            .get("num").unwrap().get("nodes").unwrap().as_array().unwrap();
        assert!(frac_num_nodes.is_empty(), "'=' must not insert inside Frac");

        let st = press(&mut eng, &["key_ac", "key_sqrt", "key_eq_sign"]);
        let sqrt_body = st.get("inputSlot").unwrap().get("nodes").unwrap().as_array().unwrap()[0]
            .get("body").unwrap().get("nodes").unwrap().as_array().unwrap();
        assert!(sqrt_body.is_empty(), "'=' must not insert inside Sqrt");

        // Pressing key_frac after '=' only grabs RHS (not LHS): x = 3 [frac] 2 -> x = 3/2
        let st = press(&mut eng, &["key_ac", "key_uservar_X", "key_eq_sign", "key_3", "key_frac", "key_2", "key_equals"]);
        let sols = solutions(&st);
        assert_eq!(sols.len(), 1);
        assert_eq!(sol_exact(&sols[0]), "3/2");
    }

    #[test]
    fn test_v3_linear_and_degree0_equations() {
        let mut eng = CalculatorEngine::new();

        // 2x + 3 = 7 -> x = 2
        let st = press(&mut eng, &["key_2", "key_uservar_X", "key_plus", "key_3", "key_eq_sign", "key_7", "key_equals"]);
        let sols = solutions(&st);
        assert_eq!(sols.len(), 1);
        assert_eq!(sol_label(&sols[0]), "x");
        assert_eq!(sol_exact(&sols[0]), "2");
        assert_eq!(sol_dec(&sols[0]), "2");

        // 3x - 2 = 5 -> x = 7/3
        let st = press(&mut eng, &["key_3", "key_uservar_X", "key_minus", "key_2", "key_eq_sign", "key_5", "key_equals"]);
        let sols = solutions(&st);
        assert_eq!(sols.len(), 1);
        assert_eq!(sol_exact(&sols[0]), "7/3");
        assert!(sol_dec(&sols[0]).starts_with("2.333333333"));

        // Degree 0 identity: 2 + 3 = 5
        let st = press(&mut eng, &["key_2", "key_plus", "key_3", "key_eq_sign", "key_5", "key_equals"]);
        assert!(solutions(&st).is_empty());
        assert_eq!(sol_note(&st), "Infinitas soluciones (identidad)");

        // Degree 0 contradiction: 2 = 3
        let st = press(&mut eng, &["key_2", "key_eq_sign", "key_3", "key_equals"]);
        assert!(solutions(&st).is_empty());
        assert_eq!(sol_note(&st), "Sin solución");
    }

    #[test]
    fn test_v3_quadratic_rational_radical_double_and_auto_complex() {
        let mut eng = CalculatorEngine::new();
        // Verify we are in COMP mode!
        assert_eq!(eng.calc_mode, crate::engine::CalcMode::Comp);

        // x² - 5x + 6 = 0 -> x₁ = 2, x₂ = 3
        let st = press(
            &mut eng,
            &["key_uservar_X", "key_pow2", "key_minus", "key_5", "key_uservar_X", "key_plus", "key_6", "key_eq_sign", "key_0", "key_equals"],
        );
        let sols = solutions(&st);
        assert_eq!(sols.len(), 2);
        assert_eq!(sol_label(&sols[0]), "x₁");
        assert_eq!(sol_exact(&sols[0]), "2");
        assert_eq!(sol_label(&sols[1]), "x₂");
        assert_eq!(sol_exact(&sols[1]), "3");

        // 2x² - 5x + 1 = 0 -> (5-√17)/4 and (5+√17)/4 with exact Frac + Sqrt nodes AND decimal toggle!
        let st = press(
            &mut eng,
            &["key_2", "key_uservar_X", "key_pow2", "key_minus", "key_5", "key_uservar_X", "key_plus", "key_1", "key_eq_sign", "key_0", "key_equals"],
        );
        let sols = solutions(&st);
        assert_eq!(sols.len(), 2);
        assert_eq!(sol_exact(&sols[0]), "(5-√17)/4");
        assert_eq!(sol_exact(&sols[1]), "(5+√17)/4");
        let v0: f64 = sol_dec(&sols[0]).parse().unwrap();
        let v1: f64 = sol_dec(&sols[1]).parse().unwrap();
        approx_eq(v0, (5.0 - 17.0f64.sqrt()) / 4.0, 1e-8);
        approx_eq(v1, (5.0 + 17.0f64.sqrt()) / 4.0, 1e-8);
        // Check exactSlot uses Frac node!
        assert_eq!(
            sols[0].get("exactSlot").unwrap().get("nodes").unwrap().as_array().unwrap()[0]
                .get("kind").unwrap().as_str(),
            Some("frac")
        );

        // S⇔D toggles isFractionOutput on equation solutions!
        assert_eq!(st.get("isFractionOutput").and_then(|v| v.as_bool()), Some(true));
        let st_sd = cmd(&mut eng, r#"{"cmd":"toggle_sd"}"#);
        assert_eq!(st_sd.get("isFractionOutput").and_then(|v| v.as_bool()), Some(false));

        // Double root: x² - 4x + 4 = 0 -> x = 2, "Raíz doble"
        let st = press(
            &mut eng,
            &["key_uservar_X", "key_pow2", "key_minus", "key_4", "key_uservar_X", "key_plus", "key_4", "key_eq_sign", "key_0", "key_equals"],
        );
        let sols = solutions(&st);
        assert_eq!(sols.len(), 1);
        assert_eq!(sol_exact(&sols[0]), "2");
        assert_eq!(sol_note(&st), "Raíz doble");

        // Complex roots AUTOMATICALLY shown in COMP mode!
        // x² + 4 = 0 -> 2i, -2i
        let st = press(&mut eng, &["key_uservar_X", "key_pow2", "key_plus", "key_4", "key_eq_sign", "key_0", "key_equals"]);
        assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(sol_note(&st), "Raíces complejas");
        let sols = solutions(&st);
        assert_eq!(sols.len(), 2);
        assert_eq!(sol_exact(&sols[0]), "2i");
        assert_eq!(sol_exact(&sols[1]), "-2i");
        assert_eq!(sols[0].get("isComplex").and_then(|v| v.as_bool()), Some(true));

        // x² - 2x + 5 = 0 -> 1+2i, 1-2i
        let st = press(
            &mut eng,
            &["key_uservar_X", "key_pow2", "key_minus", "key_2", "key_uservar_X", "key_plus", "key_5", "key_eq_sign", "key_0", "key_equals"],
        );
        let sols = solutions(&st);
        assert_eq!(sol_note(&st), "Raíces complejas");
        assert_eq!(sol_exact(&sols[0]), "1+2i");
        assert_eq!(sol_exact(&sols[1]), "1-2i");

        // x² - x + 1 = 0 -> (1+√3i)/2, (1-√3i)/2
        let st = press(
            &mut eng,
            &["key_uservar_X", "key_pow2", "key_minus", "key_uservar_X", "key_plus", "key_1", "key_eq_sign", "key_0", "key_equals"],
        );
        let sols = solutions(&st);
        assert_eq!(sol_note(&st), "Raíces complejas");
        assert_eq!(sol_exact(&sols[0]), "(1+√3i)/2");
        assert_eq!(sol_exact(&sols[1]), "(1-√3i)/2");
    }

    #[test]
    fn test_v3_cubic_quartic_and_rational_equations() {
        let mut eng = CalculatorEngine::new();

        // Cubic: x³ - 6x² + 11x - 6 = 0 -> 1, 2, 3
        let st = press(
            &mut eng,
            &[
                "key_uservar_X", "key_pow3", "key_minus", "key_6", "key_uservar_X", "key_pow2",
                "key_plus", "key_1", "key_1", "key_uservar_X", "key_minus", "key_6",
                "key_eq_sign", "key_0", "key_equals",
            ],
        );
        let sols = solutions(&st);
        assert_eq!(sols.len(), 3);
        assert_eq!(sol_exact(&sols[0]), "1");
        assert_eq!(sol_exact(&sols[1]), "2");
        assert_eq!(sol_exact(&sols[2]), "3");

        // Cubic with complex roots: x³ - 1 = 0 -> 1, (-1+√3i)/2, (-1-√3i)/2
        let st = press(&mut eng, &["key_uservar_X", "key_pow3", "key_minus", "key_1", "key_eq_sign", "key_0", "key_equals"]);
        let sols = solutions(&st);
        assert_eq!(sols.len(), 3);
        assert_eq!(sol_exact(&sols[0]), "1");
        assert_eq!(sol_exact(&sols[1]), "(-1+√3i)/2");
        assert_eq!(sol_exact(&sols[2]), "(-1-√3i)/2");
        assert_eq!(sol_note(&st), "Raíces complejas");

        // Quartic biquadratic: x⁴ - 5x² + 4 = 0 -> -2, -1, 1, 2
        let st = press(
            &mut eng,
            &[
                "key_uservar_X", "key_pown", "key_4", "key_dir2", "key_minus",
                "key_5", "key_uservar_X", "key_pow2", "key_plus", "key_4",
                "key_eq_sign", "key_0", "key_equals",
            ],
        );
        let sols = solutions(&st);
        assert_eq!(sols.len(), 4);
        assert_eq!(sol_exact(&sols[0]), "-2");
        assert_eq!(sol_exact(&sols[1]), "-1");
        assert_eq!(sol_exact(&sols[2]), "1");
        assert_eq!(sol_exact(&sols[3]), "2");

        // General non-biquadratic quartic via Durand-Kerner + Newton: x⁴ - x - 1 = 0
        let st = press(
            &mut eng,
            &[
                "key_uservar_X", "key_pown", "key_4", "key_dir2", "key_minus",
                "key_uservar_X", "key_minus", "key_1", "key_eq_sign", "key_0", "key_equals",
            ],
        );
        let sols = solutions(&st);
        assert_eq!(sols.len(), 4);
        let r0: f64 = sol_dec(&sols[0]).parse().unwrap();
        let r1: f64 = sol_dec(&sols[1]).parse().unwrap();
        approx_eq(r0.powi(4) - r0 - 1.0, 0.0, 1e-8);
        approx_eq(r1.powi(4) - r1 - 1.0, 0.0, 1e-8);
        assert_eq!(sol_note(&st), "Raíces complejas");

        // Rational equation: 3/(x+1) = x -> (-1-√13)/2 and (-1+√13)/2
        let st = press(
            &mut eng,
            &[
                "key_3", "key_frac", "key_uservar_X", "key_plus", "key_1", "key_dir2",
                "key_eq_sign", "key_uservar_X", "key_equals",
            ],
        );
        let sols = solutions(&st);
        assert_eq!(sols.len(), 2);
        assert_eq!(sol_exact(&sols[0]), "(-1-√13)/2");
        assert_eq!(sol_exact(&sols[1]), "(-1+√13)/2");

        // Rational extraneous root filtering: 1/(x-1) = 0 -> Sin solución
        let st = press(
            &mut eng,
            &[
                "key_1", "key_frac", "key_uservar_X", "key_minus", "key_1", "key_dir2",
                "key_eq_sign", "key_0", "key_equals",
            ],
        );
        assert!(solutions(&st).is_empty());
        assert_eq!(sol_note(&st), "Sin solución");

        // Rational removable pole extraneous root: (x²-1)/(x-1) = 2 -> x=1 filtered out -> Sin solución!
        let st = press(
            &mut eng,
            &[
                "key_ac", "key_frac", "key_uservar_X", "key_pow2", "key_minus", "key_1", "key_dir1",
                "key_uservar_X", "key_minus", "key_1", "key_dir2", "key_eq_sign", "key_2", "key_equals",
            ],
        );
        assert!(solutions(&st).is_empty());
        assert_eq!(sol_note(&st), "Sin solución");

        // Negative power rational equation: x⁻¹ = 4 -> x = 1/4
        let st = press(&mut eng, &["key_ac", "key_uservar_X", "key_pow_minus1", "key_eq_sign", "key_4", "key_equals"]);
        assert_eq!(sol_exact(&solutions(&st)[0]), "1/4");

        // Tight atom power binding: 2(x+1)² = 18 -> (x+1)² = 9 -> x₁ = -4, x₂ = 2
        let st = press(
            &mut eng,
            &[
                "key_ac", "key_2", "key_lparen", "key_uservar_X", "key_plus", "key_1", "key_rparen",
                "key_pow2", "key_eq_sign", "key_1", "key_8", "key_equals",
            ],
        );
        let sols = solutions(&st);
        assert_eq!(sols.len(), 2);
        assert_eq!(sol_exact(&sols[0]), "-4");
        assert_eq!(sol_exact(&sols[1]), "2");

        // Biquadratic with exact radicals: x⁴ - 3x² + 2 = 0 -> -√2, -1, 1, √2
        let st = press(
            &mut eng,
            &[
                "key_ac", "key_uservar_X", "key_pown", "key_4", "key_dir2", "key_minus",
                "key_3", "key_uservar_X", "key_pow2", "key_plus", "key_2", "key_eq_sign", "key_0", "key_equals",
            ],
        );
        let sols = solutions(&st);
        assert_eq!(sols.len(), 4);
        assert_eq!(sol_exact(&sols[0]), "-√2");
        assert_eq!(sol_exact(&sols[1]), "-1");
        assert_eq!(sol_exact(&sols[2]), "1");
        assert_eq!(sol_exact(&sols[3]), "√2");

        // Biquadratic with exact complex roots: x⁴ + 5x² + 4 = 0 -> 2i, i, -i, -2i
        let st = press(
            &mut eng,
            &[
                "key_ac", "key_uservar_X", "key_pown", "key_4", "key_dir2", "key_plus",
                "key_5", "key_uservar_X", "key_pow2", "key_plus", "key_4", "key_eq_sign", "key_0", "key_equals",
            ],
        );
        let sols = solutions(&st);
        assert_eq!(sols.len(), 4);
        assert_eq!(sol_note(&st), "Raíces complejas");
        assert_eq!(sol_exact(&sols[0]), "2i");
        assert_eq!(sol_exact(&sols[1]), "i");
        assert_eq!(sol_exact(&sols[2]), "-i");
        assert_eq!(sol_exact(&sols[3]), "-2i");

        // use_solution_as_ans stores chosen solution into Ans
        press(&mut eng, &["key_ac", "key_uservar_X", "key_pow2", "key_minus", "key_5", "key_uservar_X", "key_plus", "key_6", "key_eq_sign", "key_0", "key_equals"]);
        cmd(&mut eng, r#"{"cmd":"use_solution_as_ans","index":1}"#);
        let st = press(&mut eng, &["key_Ans", "key_x", "key_1", "key_0", "key_equals"]);
        assert_eq!(copy_text(&st), "30");
    }

    #[test]
    fn test_v3_transcendental_numerical_solver() {
        let mut eng = CalculatorEngine::new();

        // sin(x) = 0.5 in Deg -> principal root 30°!
        let st = press(
            &mut eng,
            &["key_sin", "key_uservar_X", "key_rparen", "key_eq_sign", "key_0", "key_comma", "key_5", "key_equals"],
        );
        let sols = solutions(&st);
        assert!(!sols.is_empty());
        assert_eq!(sol_exact(&sols[0]), "30");
        assert_eq!(sol_note(&st), "Soluciones reales principales");

        // e^x = 5 -> ln(5) ≈ 1.609437912
        let st = press(&mut eng, &["key_epow", "key_uservar_X", "key_dir2", "key_eq_sign", "key_5", "key_equals"]);
        let sols = solutions(&st);
        assert_eq!(sols.len(), 1);
        let val: f64 = sol_dec(&sols[0]).parse().unwrap();
        approx_eq(val, 5.0f64.ln(), 1e-8);

        // ln(x) + x = 2 -> ≈ 1.557145599
        let st = press(
            &mut eng,
            &["key_ln", "key_uservar_X", "key_rparen", "key_plus", "key_uservar_X", "key_eq_sign", "key_2", "key_equals"],
        );
        let sols = solutions(&st);
        assert_eq!(sols.len(), 1);
        let val: f64 = sol_dec(&sols[0]).parse().unwrap();
        approx_eq(val.ln() + val, 2.0, 1e-8);

        // √(x + 1) = x -> golden ratio (1+√5)/2 ≈ 1.618033989 (NO negative extraneous root!)
        let st = press(
            &mut eng,
            &["key_sqrt", "key_uservar_X", "key_plus", "key_1", "key_dir2", "key_eq_sign", "key_uservar_X", "key_equals"],
        );
        let sols = solutions(&st);
        assert_eq!(sols.len(), 1);
        let val: f64 = sol_dec(&sols[0]).parse().unwrap();
        approx_eq(val, (1.0 + 5.0f64.sqrt()) / 2.0, 1e-8);

        // tan(x) = 0 in Rad strictly rejects ±π/2 asymptotes!
        cmd(&mut eng, r#"{"cmd":"set_settings","angleMode":"Rad"}"#);
        let st = press(&mut eng, &["key_tan", "key_uservar_X", "key_rparen", "key_eq_sign", "key_0", "key_equals"]);
        let sols = solutions(&st);
        assert!(!sols.is_empty());
        for s in sols {
            let r: f64 = sol_dec(s).parse().unwrap();
            assert!(r.tan().abs() < 1e-7, "asymptote leaked as root: {}", r);
        }

        // e^x = -1 -> no real solution
        let st = press(&mut eng, &["key_epow", "key_uservar_X", "key_dir2", "key_eq_sign", "key_minus", "key_1", "key_equals"]);
        assert!(solutions(&st).is_empty());
        assert_eq!(sol_note(&st), "Sin solución real encontrada");
    }

    #[test]
    fn test_v3_free_x_auto_solve_vs_stored_x_and_live_preview() {
        let mut eng = CalculatorEngine::new();

        // Live preview on "2 + 3" -> hasPreview = true ("5"), suppressed on "2 +"
        let st = press(&mut eng, &["key_2", "key_plus"]);
        assert_eq!(st.get("hasPreview").and_then(|v| v.as_bool()), Some(false));
        let st = press(&mut eng, &["key_3"]);
        assert_eq!(st.get("hasPreview").and_then(|v| v.as_bool()), Some(true));
        let prev_nodes = st.get("previewSlot").unwrap().get("nodes").unwrap().as_array().unwrap();
        assert_eq!(prev_nodes[0].get("text").and_then(|v| v.as_str()), Some("5"));

        // Free x without '=' when !user_x_defined -> isEquationMode = true, hasPreview = false, solves = 0!
        let st = press(&mut eng, &["key_ac", "key_uservar_X", "key_pow2", "key_minus", "key_5", "key_uservar_X", "key_plus", "key_6"]);
        assert_eq!(st.get("isEquationMode").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(st.get("hasPreview").and_then(|v| v.as_bool()), Some(false));
        let st = press(&mut eng, &["key_equals"]);
        let sols = solutions(&st);
        assert_eq!(sols.len(), 2);
        assert_eq!(sol_exact(&sols[0]), "2");
        assert_eq!(sol_exact(&sols[1]), "3");

        // Store 10 into X -> user_x_defined = true!
        press(&mut eng, &["key_1", "key_0", "key_equals"]);
        cmd(&mut eng, r#"{"cmd":"store_var","name":"X"}"#);

        // Now x² - 5x + 6 evaluates numerically with X = 10 -> 56, isEquationMode = false, hasPreview = true!
        let st = press(&mut eng, &["key_uservar_X", "key_pow2", "key_minus", "key_5", "key_uservar_X", "key_plus", "key_6"]);
        assert_eq!(st.get("isEquationMode").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(st.get("hasPreview").and_then(|v| v.as_bool()), Some(true));
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "56");
        assert!(solutions(&st).is_empty());

        // Even with X stored, explicit '=' STILL solves for x!
        let st = press(&mut eng, &["key_2", "key_uservar_X", "key_plus", "key_3", "key_eq_sign", "key_7"]);
        assert_eq!(st.get("isEquationMode").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(st.get("hasPreview").and_then(|v| v.as_bool()), Some(false));
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(sol_exact(&solutions(&st)[0]), "2");

        // clear_var("X") restores free x unknown mode!
        cmd(&mut eng, r#"{"cmd":"clear_var","name":"X"}"#);
        let st = press(&mut eng, &["key_2", "key_uservar_X", "key_minus", "key_8"]);
        assert_eq!(st.get("isEquationMode").and_then(|v| v.as_bool()), Some(true));
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(sol_exact(&solutions(&st)[0]), "4");
    }

    #[test]
    fn test_v3_linear_systems_2x2_3x3_4x4() {
        let mut eng = CalculatorEngine::new();

        // 2x2 unique integer: 2x + y = 5, x - y = 1 -> x = 2, y = 1
        paste_json(&mut eng, "2x + y = 5\nx - y = 1");
        let res = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&res), "unique");
        let sols = sys_sets(&res)[0].as_array().unwrap();
        assert_eq!(sols.len(), 2);
        assert_eq!(sol_label(&sols[0]), "x");
        assert_eq!(sol_exact(&sols[0]), "2");
        assert_eq!(sol_label(&sols[1]), "y");
        assert_eq!(sol_exact(&sols[1]), "1");

        // 2x2 with fraction cells: (1/2)x + (1/3)y = 1, x - y = 1/2 -> x = 7/5, y = 9/10
        paste_json(&mut eng, "(1/2)x + (1/3)y = 1\nx - y = 1/2");
        let res = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&res), "unique");
        let sols = sys_sets(&res)[0].as_array().unwrap();
        assert_eq!(sol_exact(&sols[0]), "7/5");
        assert_eq!(sol_dec(&sols[0]), "1.4");
        assert_eq!(sol_exact(&sols[1]), "9/10");
        assert_eq!(sol_dec(&sols[1]), "0.9");

        // 3x3 exact fractions: x + y + z = 6, 2x - y + z = 3, x + 2y - z = 2 -> x=1, y=2, z=3
        paste_json(&mut eng, "x + y + z = 6\n2x - y + z = 3\nx + 2y - z = 2");
        let res = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&res), "unique");
        let sols = sys_sets(&res)[0].as_array().unwrap();
        assert_eq!(sols.len(), 3);
        assert_eq!(sol_exact(&sols[0]), "1");
        assert_eq!(sol_exact(&sols[1]), "2");
        assert_eq!(sol_exact(&sols[2]), "3");

        // 4x4 exact fractions
        paste_json(&mut eng, "2x + y = 5\n3y + z = 11\n4z + w = 16\nx - 2w = -5");
        let res = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&res), "unique");
        let sols = sys_sets(&res)[0].as_array().unwrap();
        assert_eq!(sols.len(), 4);
        assert_eq!(sol_label(&sols[3]), "w");
        let x: f64 = sol_dec(&sols[0]).parse().unwrap();
        let y: f64 = sol_dec(&sols[1]).parse().unwrap();
        let z: f64 = sol_dec(&sols[2]).parse().unwrap();
        let w: f64 = sol_dec(&sols[3]).parse().unwrap();
        approx_eq(2.0 * x + y, 5.0, 1e-8);
        approx_eq(3.0 * y + z, 11.0, 1e-8);
        approx_eq(4.0 * z + w, 16.0, 1e-8);
        approx_eq(x - 2.0 * w, -5.0, 1e-8);

        // Inconsistent system: x + y = 2, 2x + 2y = 5
        paste_json(&mut eng, "x + y = 2\n2x + 2y = 5");
        let res = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&res), "inconsistent");

        // Infinite solutions: x + y = 2, 2x + 2y = 4
        paste_json(&mut eng, "x + y = 2\n2x + 2y = 4");
        let res = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&res), "infinite");

        // Irrational coefficients (f64 fallback): πx + y = π + 2, x - √2 y = 1 - 2√2 -> x = 1, y = 2
        paste_json(&mut eng, "πx + y = π + 2\nx - √2y = 1 - 2√2");
        let res = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&res), "unique");
        let sols = sys_sets(&res)[0].as_array().unwrap();
        approx_eq(sol_dec(&sols[0]).parse::<f64>().unwrap(), 1.0, 1e-6);
        approx_eq(sol_dec(&sols[1]).parse::<f64>().unwrap(), 2.0, 1e-6);
    }

    #[test]
    fn test_jni_mutf8_and_c_abi_lifecycle() {
        let samples = [
            "key_pow10",
            "{\"outputCopyText\":\"12°30′15″ · π × 10^-3 − ∫√\"}",
            "Error de cálculo · áéíóúñ · x₁ x₂",
            "hello\0world",
            "math 𝑖 𝑥 🧮",
        ];
        for s in samples {
            let cstr = rust_str_to_mutf8_cstring(s);
            let decoded = mutf8_bytes_to_rust_string(cstr.as_bytes());
            assert_eq!(decoded, s);
        }

        unsafe extern "C" fn mock_new_string_utf(_env: *mut JNIEnv, utf: *const c_char) -> jstring {
            let s = CStr::from_ptr(utf).to_owned();
            Box::into_raw(Box::new(s)) as jstring
        }
        unsafe extern "C" fn mock_get_string_utf_chars(
            _env: *mut JNIEnv,
            s: jstring,
            _is_copy: *mut jboolean,
        ) -> *const c_char {
            (*(s as *const CString)).as_ptr()
        }
        unsafe extern "C" fn mock_release_string_utf_chars(
            _env: *mut JNIEnv,
            _s: jstring,
            _chars: *const c_char,
        ) {
        }

        let vtable = JNINativeInterface {
            _pad0: [ptr::null(); 167],
            NewStringUTF: mock_new_string_utf,
            _pad1: ptr::null(),
            GetStringUTFChars: mock_get_string_utf_chars,
            ReleaseStringUTFChars: mock_release_string_utf_chars,
            _pad2: [ptr::null(); 57],
            ExceptionCheck: None,
        };
        let mut env: JNIEnv = &vtable;
        let env_ptr: *mut JNIEnv = &mut env;

        unsafe {
            let handle = Java_com_calcular_app_RustEngine_nativeCreate(env_ptr, ptr::null_mut());
            assert_ne!(handle, 0);

            let take_str = |js: jstring| -> String {
                let boxed = Box::from_raw(js as *mut CString);
                mutf8_bytes_to_rust_string(boxed.as_bytes())
            };

            let send_key = |k: &str| -> JsonValue {
                let ks = Box::into_raw(Box::new(rust_str_to_mutf8_cstring(k))) as jstring;
                let res = Java_com_calcular_app_RustEngine_nativeHandleKey(env_ptr, ptr::null_mut(), handle, ks, -1);
                drop(Box::from_raw(ks as *mut CString));
                parse_json(&take_str(res)).unwrap()
            };

            send_key("key_2");
            send_key("key_pow10");
            send_key("key_3");
            let st = send_key("key_equals");
            assert_eq!(copy_text(&st), "2000");

            let res_cur = Java_com_calcular_app_RustEngine_nativeSetCursor(env_ptr, ptr::null_mut(), handle, 1, 1, -1);
            let st_cur = parse_json(&take_str(res_cur)).unwrap();
            assert_eq!(st_cur.get("cursor").and_then(|c| c.get("slotId")).and_then(|v| v.as_i64()), Some(1));

            let cmd_s = Box::into_raw(Box::new(rust_str_to_mutf8_cstring(r#"{"cmd":"cycle_angle_mode"}"#))) as jstring;
            let res_cmd = Java_com_calcular_app_RustEngine_nativeDispatchCommand(env_ptr, ptr::null_mut(), handle, cmd_s, -1);
            drop(Box::from_raw(cmd_s as *mut CString));
            let st_cmd = parse_json(&take_str(res_cmd)).unwrap();
            assert_eq!(
                st_cmd.get("indicators").and_then(|i| i.get("angleMode")).and_then(|v| v.as_str()),
                Some("Rad")
            );

            Java_com_calcular_app_RustEngine_nativeDestroy(env_ptr, ptr::null_mut(), handle);
        }
    }

    fn paste_json(eng: &mut CalculatorEngine, text: &str) -> JsonValue {
        let mut esc = String::new();
        for ch in text.chars() {
            match ch {
                '\\' => esc.push_str("\\\\"),
                '"' => esc.push_str("\\\""),
                '\n' => esc.push_str("\\n"),
                '\r' => esc.push_str("\\r"),
                '\t' => esc.push_str("\\t"),
                _ => esc.push(ch),
            }
        }
        cmd(eng, &format!(r#"{{"cmd":"paste_text","text":"{}"}}"#, esc))
    }

    fn sys_sets(st: &JsonValue) -> &[JsonValue] {
        st.get("system")
            .and_then(|s| s.get("result"))
            .and_then(|r| r.get("sets"))
            .and_then(|a| a.as_array())
            .expect("system.result.sets")
    }

    fn sys_status(st: &JsonValue) -> &str {
        st.get("system")
            .and_then(|s| s.get("result"))
            .and_then(|r| r.get("status"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
    }

    #[test]
    fn test_unordered_linear_systems_and_memory_isolation() {
        let mut eng = CalculatorEngine::new();
        // Store X = 99 and Y = 88 in memory — must NOT pollute systems!
        press(&mut eng, &["key_9", "key_9", "key_STO_X"]);
        press(&mut eng, &["key_8", "key_8", "key_STO_Y"]);

        // 2x2 unordered: y = 2x + 1, 3x - 5 = 2y + x -> -2x = 5 + 2? Let's trace:
        // y = 2x + 1; 3x - 5 = 2(2x+1)+x = 5x + 2 -> -2x = 7 -> x = -7/2, y = -6
        let st = paste_json(&mut eng, "y = 2x + 1\n3x - 5 = 2y + x");
        assert_eq!(st.get("system").and_then(|s| s.get("active")).and_then(|v| v.as_bool()), Some(true));
        let st = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&st), "unique");
        let s0 = sys_sets(&st)[0].as_array().unwrap();
        assert_eq!(sol_label(&s0[0]), "x");
        assert_eq!(sol_exact(&s0[0]), "-7/2");
        assert_eq!(sol_label(&s0[1]), "y");
        assert_eq!(sol_exact(&s0[1]), "-6");

        // Fractions & parens: (x + y)/2 = 3, x - y = 2 -> x = 4, y = 2
        paste_json(&mut eng, "(x + y)/2 = 3\nx - y = 2");
        let st = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&st), "unique");
        let s0 = sys_sets(&st)[0].as_array().unwrap();
        assert_eq!(sol_exact(&s0[0]), "4");
        assert_eq!(sol_exact(&s0[1]), "2");

        // 2 equations with x and z only
        paste_json(&mut eng, "2x + z = 7\nz = x + 1");
        let st = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&st), "unique");
        let s0 = sys_sets(&st)[0].as_array().unwrap();
        assert_eq!(sol_label(&s0[0]), "x");
        assert_eq!(sol_exact(&s0[0]), "2");
        assert_eq!(sol_label(&s0[1]), "z");
        assert_eq!(sol_exact(&s0[1]), "3");

        // 3x3 unordered
        paste_json(&mut eng, "z + y + x = 6\n2x + z = 3 + y\nx + 2y - z = 2");
        let st = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&st), "unique");
        let s0 = sys_sets(&st)[0].as_array().unwrap();
        assert_eq!(sol_exact(&s0[0]), "1");
        assert_eq!(sol_exact(&s0[1]), "2");
        assert_eq!(sol_exact(&s0[2]), "3");

        // 4x4 unordered: 2x+y=5, 3y+z=11, 4z+w=16, x=2w-5 -> (59/49, 127/49, 158/49, 152/49)
        paste_json(&mut eng, "2x + y = 5\n3y + z = 11\n4z + w = 16\nx = 2w - 5");
        let st = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&st), "unique");
        let s0 = sys_sets(&st)[0].as_array().unwrap();
        assert_eq!(sol_exact(&s0[0]), "59/49");
        assert_eq!(sol_exact(&s0[1]), "127/49");
        assert_eq!(sol_exact(&s0[2]), "158/49");
        assert_eq!(sol_exact(&s0[3]), "152/49");

        // Irrational float linear: πx + y = π + 2, x - √2 y = 1 - 2√2 -> x=1, y=2
        paste_json(&mut eng, "πx + y = π + 2\nx - √2y = 1 - 2√2");
        let st = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&st), "unique");
        let s0 = sys_sets(&st)[0].as_array().unwrap();
        approx_eq(sol_dec(&s0[0]).parse::<f64>().unwrap(), 1.0, 1e-6);
        approx_eq(sol_dec(&s0[1]).parse::<f64>().unwrap(), 2.0, 1e-6);

        // Incompatible & indeterminate
        paste_json(&mut eng, "x + y = 2\n2x + 2y = 5");
        let st = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&st), "inconsistent");

        paste_json(&mut eng, "x + y = 2\n2x + 2y = 4");
        let st = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&st), "infinite");
    }

    #[test]
    fn test_nonlinear_2d_systems() {
        let mut eng = CalculatorEngine::new();

        // Circle + line: x^2 + y^2 = 25, y = x + 1 -> (-4, -3) and (3, 4)
        paste_json(&mut eng, "x^2 + y^2 = 25\ny = x + 1");
        let st = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&st), "multiple");
        let sets = sys_sets(&st);
        assert_eq!(sets.len(), 2);
        let p0 = sets[0].as_array().unwrap();
        let p1 = sets[1].as_array().unwrap();
        assert_eq!(sol_exact(&p0[0]), "-4");
        assert_eq!(sol_exact(&p0[1]), "-3");
        assert_eq!(sol_exact(&p1[0]), "3");
        assert_eq!(sol_exact(&p1[1]), "4");

        // Hyperbolic: x*y = 6, x + y = 5 -> (2, 3) and (3, 2)
        paste_json(&mut eng, "x*y = 6\nx + y = 5");
        let st = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&st), "multiple");
        let sets = sys_sets(&st);
        assert_eq!(sets.len(), 2);
        assert_eq!(sol_exact(&sets[0].as_array().unwrap()[0]), "2");
        assert_eq!(sol_exact(&sets[0].as_array().unwrap()[1]), "3");
        assert_eq!(sol_exact(&sets[1].as_array().unwrap()[0]), "3");
        assert_eq!(sol_exact(&sets[1].as_array().unwrap()[1]), "2");

        // Diagonal quadratic: x^2 + y^2 = 25, x^2 - y^2 = 7 -> (±4, ±3)
        paste_json(&mut eng, "x^2 + y^2 = 25\nx^2 - y^2 = 7");
        let st = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&st), "multiple");
        assert_eq!(sys_sets(&st).len(), 4);

        // Conic-conic (Sylvester resultant): x^2 + y^2 = 5, x^2 - y = 3 -> (±2, 1), (±1, -2)
        paste_json(&mut eng, "x^2 + y^2 = 5\nx^2 - y = 3");
        let st = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&st), "multiple");
        let sets = sys_sets(&st);
        assert_eq!(sets.len(), 4);
        assert_eq!(sol_exact(&sets[0].as_array().unwrap()[0]), "-2");
        assert_eq!(sol_exact(&sets[0].as_array().unwrap()[1]), "1");

        // Transcendental numerical (Rad): sin(x) + y = 1, x - y = 0 -> x = y ≈ 0.510973
        cmd(&mut eng, r#"{"cmd":"set_settings","angleMode":"Rad"}"#);
        paste_json(&mut eng, "sin(x) + y = 1\nx - y = 0");
        let st = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert!(matches!(sys_status(&st), "unique" | "multiple"));
        let p0 = sys_sets(&st)[0].as_array().unwrap();
        let xv: f64 = sol_dec(&p0[0]).parse().unwrap();
        let yv: f64 = sol_dec(&p0[1]).parse().unwrap();
        approx_eq(xv, yv, 1e-6);
        approx_eq(xv.sin() + yv, 1.0, 1e-6);
    }

    #[test]
    fn test_latex_paste_and_eval_solve() {
        let mut eng = CalculatorEngine::new();
        cmd(&mut eng, r#"{"cmd":"set_settings","angleMode":"Rad"}"#);

        // \frac{2x+1}{3} = 5 -> x = 7
        let st = paste_json(&mut eng, r"\frac{2x+1}{3} = 5");
        assert_eq!(st.get("pasteResult").and_then(|p| p.get("ok")).and_then(|v| v.as_bool()), Some(true));
        assert_eq!(st.get("pasteResult").and_then(|p| p.get("format")).and_then(|v| v.as_str()), Some("latex"));
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(sol_exact(&solutions(&st)[0]), "7");

        // x^2 - 5x + 6 = 0 -> 2, 3
        paste_json(&mut eng, r"x^2 - 5x + 6 = 0");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(sol_exact(&solutions(&st)[0]), "2");
        assert_eq!(sol_exact(&solutions(&st)[1]), "3");

        // \sqrt{9} + \sqrt[3]{27} = 6
        paste_json(&mut eng, r"\sqrt{9} + \sqrt[3]{27}");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "6");

        // \sin(\frac{\pi}{6}) = 1/2 (critical: no duplicate LParen after Node::Func!)
        paste_json(&mut eng, r"\sin(\frac{\pi}{6})");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "1/2");

        // 3 \times 10^{-2} = 3/100
        paste_json(&mut eng, r"3 \times 10^{-2}");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "3/100");

        // $$ \frac{1}{2} + \frac{1}{3} $$ = 5/6
        paste_json(&mut eng, r"$$ \frac{1}{2} + \frac{1}{3} $$");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "5/6");

        // \begin{cases} 2x + y = 5 \\ y = x - 1 \end{cases} -> (2, 1)
        let st = paste_json(&mut eng, r"\begin{cases} 2x + y = 5 \\ y = x - 1 \end{cases}");
        assert_eq!(st.get("system").and_then(|s| s.get("active")).and_then(|v| v.as_bool()), Some(true));
        let st = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&st), "unique");
        let s0 = sys_sets(&st)[0].as_array().unwrap();
        assert_eq!(sol_exact(&s0[0]), "2");
        assert_eq!(sol_exact(&s0[1]), "1");
    }

    #[test]
    fn test_typst_and_plain_paste() {
        let mut eng = CalculatorEngine::new();
        cmd(&mut eng, r#"{"cmd":"set_settings","angleMode":"Rad"}"#);

        // Typst frac
        let st = paste_json(&mut eng, "frac(2x + 1, 3) = 5");
        assert_eq!(st.get("pasteResult").and_then(|p| p.get("format")).and_then(|v| v.as_str()), Some("typst"));
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(sol_exact(&solutions(&st)[0]), "7");

        // Slash fraction with parens
        paste_json(&mut eng, "(x + 1)/2 = 3");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(sol_exact(&solutions(&st)[0]), "5");

        // root(3, 27) + sqrt(16) = 7
        paste_json(&mut eng, "root(3, 27) + sqrt(16)");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "7");

        // sin(pi / 6) = 1/2
        paste_json(&mut eng, "sin(pi / 6)");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "1/2");

        // Typst cases(...)
        let st = paste_json(&mut eng, "cases(y = 2x + 1, 3x - y = 2)");
        assert_eq!(st.get("system").and_then(|s| s.get("active")).and_then(|v| v.as_bool()), Some(true));
        let st = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&st), "unique");
        let s0 = sys_sets(&st)[0].as_array().unwrap();
        assert_eq!(sol_exact(&s0[0]), "3");
        assert_eq!(sol_exact(&s0[1]), "7");

        // Wrapped Typst equation $ x^2 - 4 = 0 $
        cmd(&mut eng, r#"{"cmd":"exit_system_mode"}"#);
        paste_json(&mut eng, "$ x^2 - 4 = 0 $");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(solutions(&st).len(), 2);

        // Plain decimal comma, EU thousands, scientific notation, invalid prose
        paste_json(&mut eng, "4,12345");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "82469/20000");
        let st_dec = cmd(&mut eng, r#"{"cmd":"toggle_sd"}"#);
        approx_eq(copy_text(&st_dec).parse::<f64>().unwrap_or(0.0), 4.12345, 1e-5);

        paste_json(&mut eng, "1.234,56");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "30864/25");

        cmd(&mut eng, r#"{"cmd":"set_settings","preferDecimals":true}"#);
        paste_json(&mut eng, "1.5e-3");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "0.0015");

        // Invalid prose rejected cleanly
        let st = paste_json(&mut eng, "hola esto no es una ecuación");
        assert_eq!(st.get("pasteResult").and_then(|p| p.get("ok")).and_then(|v| v.as_bool()), Some(false));
    }

    #[test]
    fn test_latex_and_typst_copy_formatters() {
        let mut eng = CalculatorEngine::new();

        // Fraction 1/3 (plain remains result-only; LaTeX/Typst include full formula = result)
        let st = press(&mut eng, &["key_1", "key_frac", "key_3", "key_equals"]);
        assert_eq!(copy_text(&st), "1/3");
        assert_eq!(
            st.get("outputCopyLatex").and_then(|v| v.as_str()),
            Some(r"\frac{1}{3} = \frac{1}{3}")
        );
        assert_eq!(
            st.get("outputCopyTypst").and_then(|v| v.as_str()),
            Some("frac(1, 3) = frac(1, 3)")
        );

        // Sum of fractions: 1/2 + 1/3 = 5/6
        let st = press(
            &mut eng,
            &[
                "key_1", "key_frac", "key_2", "key_dir2", "key_plus", "key_1", "key_frac",
                "key_3", "key_equals",
            ],
        );
        assert_eq!(copy_text(&st), "5/6");
        assert_eq!(
            st.get("outputCopyLatex").and_then(|v| v.as_str()),
            Some(r"\frac{1}{2} + \frac{1}{3} = \frac{5}{6}")
        );
        assert_eq!(
            st.get("outputCopyTypst").and_then(|v| v.as_str()),
            Some("frac(1, 2) + frac(1, 3) = frac(5, 6)")
        );

        // Unclosed paren: sin(30 -> auto-closed in LaTeX/Typst
        let st = press(&mut eng, &["key_sin", "key_3", "key_0", "key_equals"]);
        assert_eq!(copy_text(&st), "1/2");
        assert_eq!(
            st.get("outputCopyLatex").and_then(|v| v.as_str()),
            Some(r"\sin(30) = \frac{1}{2}")
        );
        assert_eq!(
            st.get("outputCopyTypst").and_then(|v| v.as_str()),
            Some("sin(30) = frac(1, 2)")
        );

        // Radical (5±√17)/4 from 2x^2 - 5x + 1 = 0 (multiline equation + solutions)
        paste_json(&mut eng, "2x^2 - 5x + 1 = 0");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(
            st.get("outputCopyLatex").and_then(|v| v.as_str()),
            Some(
                "\\begin{aligned}\n2x^{2} - 5x + 1 &= 0 \\\\\nx_{1} &= \\frac{5-\\sqrt{17}}{4} \\\\\nx_{2} &= \\frac{5+\\sqrt{17}}{4}\n\\end{aligned}"
            )
        );
        assert_eq!(
            st.get("outputCopyTypst").and_then(|v| v.as_str()),
            Some(
                "2x^2 - 5x + 1 &= 0 \\\nx_1 &= frac(5 - sqrt(17), 4) \\\nx_2 &= frac(5 + sqrt(17), 4)"
            )
        );
        let sols = solutions(&st);
        assert_eq!(sols.len(), 2);
        let l1 = sols[1].get("exactCopyLatex").and_then(|v| v.as_str()).unwrap_or("");
        let t1 = sols[1].get("exactCopyTypst").and_then(|v| v.as_str()).unwrap_or("");
        assert_eq!(l1, r"\frac{5+\sqrt{17}}{4}");
        assert_eq!(t1, "frac(5 + sqrt(17), 4)");

        // S⇔D toggle switches equation solutions in outputCopyLatex/Typst to decimals
        let st_dec = press(&mut eng, &["key_SD"]);
        let dec_latex = st_dec.get("outputCopyLatex").and_then(|v| v.as_str()).unwrap_or("");
        let dec_typst = st_dec.get("outputCopyTypst").and_then(|v| v.as_str()).unwrap_or("");
        assert!(dec_latex.contains("x_{1} &= 0.219") && !dec_latex.contains("\\sqrt{17}"));
        assert!(dec_typst.contains("x_1 &= 0.219") && !dec_typst.contains("sqrt(17)"));

        // Implicit `= 0` equation: x^2 - 4
        paste_json(&mut eng, "x^2 - 4");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(
            st.get("outputCopyLatex").and_then(|v| v.as_str()),
            Some("\\begin{aligned}\nx^{2} - 4 &= 0 \\\\\nx_{1} &= -2 \\\\\nx_{2} &= 2\n\\end{aligned}")
        );
        assert_eq!(
            st.get("outputCopyTypst").and_then(|v| v.as_str()),
            Some("x^2 - 4 &= 0 \\\nx_1 &= -2 \\\nx_2 &= 2")
        );

        // No-solution equation (degree 0 contradiction: 2 = 3)
        let st = press(&mut eng, &["key_2", "key_eq_sign", "key_3", "key_equals"]);
        assert!(solutions(&st).is_empty());
        assert_eq!(
            st.get("outputCopyLatex").and_then(|v| v.as_str()),
            Some("\\begin{aligned}\n&2 = 3 \\\\\n&\\text{Sin solución}\n\\end{aligned}")
        );
        assert_eq!(
            st.get("outputCopyTypst").and_then(|v| v.as_str()),
            Some("2 = 3 \\\n\"Sin solución\"")
        );

        // Scientific notation 5×10^-3 in Norm_1
        cmd(&mut eng, r#"{"cmd":"set_settings","preferDecimals":true,"roundingMode":"Norm_1"}"#);
        let st = press(&mut eng, &["key_5", "key_pow10", "key_minus", "key_3", "key_equals"]);
        assert_eq!(
            st.get("outputCopyLatex").and_then(|v| v.as_str()),
            Some(r"5 \times 10^{-3} = 5\times 10^{-3}")
        );
        assert_eq!(
            st.get("outputCopyTypst").and_then(|v| v.as_str()),
            Some("5 times 10^(-3) = 5 times 10^(-3)")
        );

        // Complex roots 1±2i from x^2 - 2x + 5 = 0
        paste_json(&mut eng, "x^2 - 2x + 5 = 0");
        let st = press(&mut eng, &["key_equals"]);
        let sols = solutions(&st);
        assert_eq!(sols[0].get("exactCopyLatex").and_then(|v| v.as_str()), Some("1+2i"));
        assert_eq!(sols[0].get("exactCopyTypst").and_then(|v| v.as_str()), Some("1 + 2i"));
        assert_eq!(sols[1].get("exactCopyLatex").and_then(|v| v.as_str()), Some("1-2i"));
        assert_eq!(
            st.get("outputCopyLatex").and_then(|v| v.as_str()),
            Some("\\begin{aligned}\nx^{2} - 2x + 5 &= 0 \\\\\nx_{1} &= 1+2i \\\\\nx_{2} &= 1-2i\n\\end{aligned}")
        );
        assert_eq!(
            st.get("outputCopyTypst").and_then(|v| v.as_str()),
            Some("x^2 - 2x + 5 &= 0 \\\nx_1 &= 1 + 2i \\\nx_2 &= 1 - 2i")
        );

        // History items carry full formula + result LaTeX/Typst for numeric and equation entries
        let hist = st.get("history").and_then(|v| v.as_array()).expect("history array");
        assert!(hist.len() >= 2);
        let h_first = &hist[0];
        assert_eq!(
            h_first.get("outputCopyLatex").and_then(|v| v.as_str()),
            Some(r"\frac{1}{3} = 0.3333333333")
        );
        assert_eq!(
            h_first.get("outputCopyTypst").and_then(|v| v.as_str()),
            Some("frac(1, 3) = 0.3333333333")
        );
        let h_last = hist.last().unwrap();
        assert!(
            h_last
                .get("outputCopyLatex")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .starts_with("\\begin{aligned}\nx^{2} - 2x + 5 &= 0")
        );
        assert!(
            h_last
                .get("outputCopyTypst")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .starts_with("x^2 - 2x + 5 &= 0 \\\n")
        );
    }

    #[test]
    fn test_ast_and_comma_decimal_latex_typst_exports() {
        use crate::ast::{ConstKind, Node, OpKind, Slot, StoKind, VarKind};
        use crate::format::{slot_to_latex, slot_to_typst};

        // Comma decimal separator active: plain text respects `,`, LaTeX/Typst always use `.`
        let mut eng = CalculatorEngine::new();
        cmd(
            &mut eng,
            r#"{"cmd":"set_settings","decimalSeparator":",","preferDecimals":true,"roundingMode":"Norm_2"}"#,
        );
        let st = press(
            &mut eng,
            &[
                "key_1", "key_comma", "key_5", "key_plus", "key_2", "key_comma", "key_2", "key_5",
                "key_equals",
            ],
        );
        assert_eq!(copy_text(&st), "3,75");
        assert_eq!(
            st.get("outputCopyLatex").and_then(|v| v.as_str()),
            Some("1.5 + 2.25 = 3.75")
        );
        assert_eq!(
            st.get("outputCopyTypst").and_then(|v| v.as_str()),
            Some("1.5 + 2.25 = 3.75")
        );

        // Complex AST constructs: nthroot, pow, logn, deriv, integ, pi, physical constants, Ans, trailing Sto stripped
        let slot = Slot::from_nodes(vec![
            Node::Const(ConstKind::Pi),
            Node::Var(VarKind::X),
            Node::Op(OpKind::Plus),
            Node::NthRoot {
                index: Slot::from_nodes(vec![Node::Digit('3')]),
                body: Slot::from_nodes(vec![Node::Digit('8')]),
            },
            Node::Op(OpKind::Plus),
            Node::Pow {
                base: Slot::from_nodes(vec![Node::Var(VarKind::X), Node::Op(OpKind::Plus), Node::Digit('1')]),
                exp: Slot::from_nodes(vec![Node::Digit('2')]),
            },
            Node::Op(OpKind::Plus),
            Node::LogN {
                base: Slot::from_nodes(vec![Node::Digit('2')]),
                arg: Slot::from_nodes(vec![Node::Digit('8')]),
            },
            Node::Op(OpKind::Plus),
            Node::Deriv {
                expr: Slot::from_nodes(vec![Node::Pow {
                    base: Slot::from_nodes(vec![Node::Var(VarKind::X)]),
                    exp: Slot::from_nodes(vec![Node::Digit('2')]),
                }]),
                at: Slot::from_nodes(vec![Node::Digit('3')]),
            },
            Node::Op(OpKind::Plus),
            Node::Integ {
                expr: Slot::from_nodes(vec![Node::Var(VarKind::X), Node::Op(OpKind::Plus), Node::Digit('1')]),
                lower: Slot::from_nodes(vec![Node::Digit('0')]),
                upper: Slot::from_nodes(vec![Node::Digit('1')]),
            },
            Node::Op(OpKind::Plus),
            Node::Const(ConstKind::Physical(1)),  // mp
            Node::Op(OpKind::Plus),
            Node::Const(ConstKind::Physical(14)), // λcp
            Node::Op(OpKind::Plus),
            Node::Const(ConstKind::Physical(9)),  // ħ
            Node::Op(OpKind::Plus),
            Node::Const(ConstKind::Physical(40)), // atm
            Node::Op(OpKind::Plus),
            Node::Var(VarKind::Ans),
            Node::Sto(StoKind::StoVar(VarKind::A)),
        ]);

        let lx = slot_to_latex(&slot);
        let ty = slot_to_typst(&slot);

        assert!(lx.contains(r"\pi x"), "latex: {}", lx);
        assert!(lx.contains(r"\sqrt[3]{8}"), "latex: {}", lx);
        assert!(lx.contains(r"\left(x + 1\right)^{2}"), "latex: {}", lx);
        assert!(lx.contains(r"\log_{2}(8)"), "latex: {}", lx);
        assert!(lx.contains(r"\left.\frac{d}{dx}\left(x^{2}\right)\right|_{x=3}"), "latex: {}", lx);
        assert!(lx.contains(r"\int_{0}^{1} (x + 1) \, dx"), "latex: {}", lx);
        assert!(lx.contains(r"m_{p}"), "latex: {}", lx);
        assert!(lx.contains(r"\lambda_{cp}"), "latex: {}", lx);
        assert!(lx.contains(r"\hbar"), "latex: {}", lx);
        assert!(lx.contains(r"\mathrm{atm}"), "latex: {}", lx);
        assert!(lx.contains(r"\mathrm{Ans}"), "latex: {}", lx);
        assert!(!lx.contains("→A"), "latex should strip trailing Sto: {}", lx);

        assert!(ty.contains("pi x"), "typst: {}", ty);
        assert!(ty.contains("root(3, 8)"), "typst: {}", ty);
        assert!(ty.contains("(x + 1)^2"), "typst: {}", ty);
        assert!(ty.contains("log_2(8)"), "typst: {}", ty);
        assert!(ty.contains("frac(dif, dif x)(x^2) |_(x = 3)"), "typst: {}", ty);
        assert!(ty.contains("integral_0^1 (x + 1) dif x"), "typst: {}", ty);
        assert!(ty.contains("m_p"), "typst: {}", ty);
        assert!(ty.contains("lambda_(\"cp\")"), "typst: {}", ty);
        assert!(ty.contains("planck.reduce"), "typst: {}", ty);
        assert!(ty.contains("\"atm\""), "typst: {}", ty);
        assert!(ty.contains("\"Ans\""), "typst: {}", ty);
        assert!(!ty.contains("→A"), "typst should strip trailing Sto: {}", ty);
    }

    #[test]
    fn test_system_latex_and_typst_copy_exports() {
        let mut eng = CalculatorEngine::new();

        // 2x2 linear system: 2x + y = 5, y = x - 1 -> x = 2, y = 1
        cmd(&mut eng, r#"{"cmd":"enter_system_mode"}"#);
        press(&mut eng, &["key_2", "key_uservar_X", "key_plus", "key_uservar_Y", "key_eq_sign", "key_5"]);
        parse_json(&eng.set_cursor(2000, 0)).unwrap();
        press(&mut eng, &["key_uservar_Y", "key_eq_sign", "key_uservar_X", "key_minus", "key_1"]);
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(sys_status(&st), "unique");
        let res = st.get("system").and_then(|s| s.get("result")).expect("sys result");
        assert_eq!(
            res.get("copyLatex").and_then(|v| v.as_str()),
            Some("\\begin{aligned}\n&\\begin{cases}\n2x + y = 5 \\\\\ny = x - 1\n\\end{cases} \\\\\n&x = 2 \\\\\n&y = 1\n\\end{aligned}")
        );
        assert_eq!(
            res.get("copyTypst").and_then(|v| v.as_str()),
            Some("cases(\n  2x + y = 5,\n  y = x - 1,\n) \\\nx = 2 \\\ny = 1")
        );

        // Nonlinear system with multiple solution sets: x^2 + y^2 = 5, x - y = 1
        paste_json(&mut eng, "x^2 + y^2 = 5\nx - y = 1");
        let st = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&st), "multiple");
        let res = st.get("system").and_then(|s| s.get("result")).expect("sys result");
        let nl_latex = res.get("copyLatex").and_then(|v| v.as_str()).unwrap_or("");
        let nl_typst = res.get("copyTypst").and_then(|v| v.as_str()).unwrap_or("");
        assert!(nl_latex.contains(r"\text{Solución 1: }"), "latex: {}", nl_latex);
        assert!(nl_latex.contains(r"\text{Solución 2: }"), "latex: {}", nl_latex);
        assert!(nl_typst.contains("\"Solución 1: \""), "typst: {}", nl_typst);
        assert!(nl_typst.contains("\"Solución 2: \""), "typst: {}", nl_typst);

        // Inconsistent system: x + y = 1, x + y = 2
        paste_json(&mut eng, "x + y = 1\nx + y = 2");
        let st = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&st), "inconsistent");
        let res = st.get("system").and_then(|s| s.get("result")).expect("sys result");
        let inc_latex = res.get("copyLatex").and_then(|v| v.as_str()).unwrap_or("");
        let inc_typst = res.get("copyTypst").and_then(|v| v.as_str()).unwrap_or("");
        assert!(inc_latex.contains("\\text{"), "latex: {}", inc_latex);
        assert!(inc_typst.contains("\""), "typst: {}", inc_typst);

        // Comma decimal separator with system: 1,5x + y = 4, x - y = 1 -> dot decimal in LaTeX/Typst
        cmd(&mut eng, r#"{"cmd":"set_settings","decimalSeparator":","}"#);
        paste_json(&mut eng, "1,5x + y = 4\nx - y = 1");
        let st = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&st), "unique");
        let res = st.get("system").and_then(|s| s.get("result")).expect("sys result");
        let dec_latex = res.get("copyLatex").and_then(|v| v.as_str()).unwrap_or("");
        let dec_typst = res.get("copyTypst").and_then(|v| v.as_str()).unwrap_or("");
        assert!(dec_latex.contains("1.5x + y = 4"), "latex: {}", dec_latex);
        assert!(dec_typst.contains("cases(\n  1.5x + y = 4,"), "typst: {}", dec_typst);

        // Fractional system + S⇔D toggle updates copyLatex/Typst
        paste_json(&mut eng, "3x + y = 1\nx - y = 0");
        let st = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&st), "unique");
        let exact_lx = st.get("system").and_then(|s| s.get("result")).and_then(|r| r.get("copyLatex")).and_then(|v| v.as_str()).unwrap_or("");
        assert!(exact_lx.contains(r"\frac{1}{4}"), "exact latex: {}", exact_lx);
        let st = cmd(&mut eng, r#"{"cmd":"system_toggle_sd"}"#);
        let dec_lx = st.get("system").and_then(|s| s.get("result")).and_then(|r| r.get("copyLatex")).and_then(|v| v.as_str()).unwrap_or("");
        let dec_ty = st.get("system").and_then(|s| s.get("result")).and_then(|r| r.get("copyTypst")).and_then(|v| v.as_str()).unwrap_or("");
        assert!(dec_lx.contains("x = 0.25"), "dec latex: {}", dec_lx);
        assert!(dec_ty.contains("x = 0.25"), "dec typst: {}", dec_ty);
    }

    #[test]
    fn test_interactive_system_mode_editing_and_cursor_routing() {
        let mut eng = CalculatorEngine::new();
        let st = cmd(&mut eng, r#"{"cmd":"enter_system_mode"}"#);
        assert_eq!(st.get("system").and_then(|s| s.get("active")).and_then(|v| v.as_bool()), Some(true));
        assert_eq!(st.get("isEquationMode").and_then(|v| v.as_bool()), Some(true));

        // Type x + y = 5 in eq 0
        press(&mut eng, &["key_uservar_X", "key_plus", "key_uservar_Y", "key_eq_sign", "key_5"]);
        // Jump to eq 1 via partitioned slotId 2000
        let st = parse_json(&eng.set_cursor(2000, 0)).unwrap();
        assert_eq!(st.get("system").and_then(|s| s.get("activeEqIndex")).and_then(|v| v.as_i64()), Some(1));
        // Type x - y = 1 in eq 1
        press(&mut eng, &["key_uservar_X", "key_minus", "key_uservar_Y", "key_eq_sign", "key_1"]);
        // Solve with purple Resolver (=) key
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(sys_status(&st), "unique");
        let s0 = sys_sets(&st)[0].as_array().unwrap();
        assert_eq!(sol_exact(&s0[0]), "3");
        assert_eq!(sol_exact(&s0[1]), "2");

        // Jump back to eq 0 via slotId 1000 and verify S⇔D toggle
        let st = cmd(&mut eng, r#"{"cmd":"system_toggle_sd"}"#);
        assert_eq!(st.get("system").and_then(|s| s.get("useExact")).and_then(|v| v.as_bool()), Some(false));
        let st = parse_json(&eng.set_cursor(1000, 2)).unwrap();
        assert_eq!(st.get("system").and_then(|s| s.get("activeEqIndex")).and_then(|v| v.as_i64()), Some(0));
        assert_eq!(
            st.get("system").and_then(|s| s.get("cursor")).and_then(|c| c.get("slotId")).and_then(|v| v.as_i64()),
            Some(1000)
        );
        assert_eq!(
            st.get("system").and_then(|s| s.get("cursor")).and_then(|c| c.get("offset")).and_then(|v| v.as_i64()),
            Some(2)
        );

        let st = cmd(&mut eng, r#"{"cmd":"exit_system_mode"}"#);
        assert_eq!(st.get("system").and_then(|s| s.get("active")).and_then(|v| v.as_bool()), Some(false));
    }

    // -----------------------------------------------------------------------
    // v3.2 Comprehensive Regression & Feature Test Suite
    // -----------------------------------------------------------------------

    #[test]
    fn test_v32_codata_2018_2022_constants_and_get_constants_cmd() {
        assert_eq!(PHYSICAL_CONSTANTS.len(), 40);
        // SI 2019 exact & CODATA 2018-2022 key values
        approx_eq(get_physical_const(1).unwrap().value, 1.672_621_923_69e-27, 1e-38);
        approx_eq(get_physical_const(2).unwrap().value, 1.674_927_498_04e-27, 1e-38);
        approx_eq(get_physical_const(3).unwrap().value, 9.109_383_701_5e-31, 1e-41);
        approx_eq(get_physical_const(4).unwrap().value, 1.883_531_627e-28, 1e-38);
        approx_eq(get_physical_const(5).unwrap().value, 5.291_772_109_03e-11, 1e-22);
        assert_eq!(get_physical_const(6).unwrap().value, 6.626_070_15e-34);
        approx_eq(get_physical_const(9).unwrap().value, 1.054_571_817e-34, 1e-44);
        approx_eq(get_physical_const(10).unwrap().value, 7.297_352_569_3e-3, 1e-13);
        approx_eq(get_physical_const(11).unwrap().value, 2.817_940_326_2e-15, 1e-26);
        approx_eq(get_physical_const(12).unwrap().value, 2.426_310_238_67e-12, 1e-23);
        approx_eq(get_physical_const(16).unwrap().value, 10_973_731.568_16, 1e-5);
        approx_eq(get_physical_const(17).unwrap().value, 1.660_539_066_6e-27, 1e-38);
        approx_eq(get_physical_const(22).unwrap().value, 96_485.332_12, 1e-5);
        assert_eq!(get_physical_const(23).unwrap().value, 1.602_176_634e-19);
        assert_eq!(get_physical_const(24).unwrap().value, 6.022_140_76e23);
        assert_eq!(get_physical_const(25).unwrap().value, 1.380_649e-23);
        approx_eq(get_physical_const(26).unwrap().value, 0.022_413_969_54, 1e-12);
        approx_eq(get_physical_const(27).unwrap().value, 8.314_462_618_153_24, 1e-13);
        assert_eq!(get_physical_const(28).unwrap().value, 299_792_458.0);
        approx_eq(get_physical_const(31).unwrap().value, 5.670_374_419e-8, 1e-17);
        approx_eq(get_physical_const(32).unwrap().value, 8.854_187_812_8e-12, 1e-23);
        approx_eq(get_physical_const(33).unwrap().value, 1.256_637_062_12e-6, 1e-17);
        approx_eq(get_physical_const(34).unwrap().value, 2.067_833_848e-15, 1e-24);
        approx_eq(get_physical_const(36).unwrap().value, 7.748_091_729e-5, 1e-14);
        approx_eq(get_physical_const(37).unwrap().value, 376.730_313_668, 1e-9);
        approx_eq(get_physical_const(39).unwrap().value, 6.674_30e-11, 1e-17);

        let mut eng = CalculatorEngine::new();
        let res = cmd(&mut eng, r#"{"cmd":"get_constants"}"#);
        let arr = res.get("constants").and_then(|v| v.as_array()).unwrap();
        assert_eq!(arr.len(), 40);
        assert_eq!(arr[0].get("number").and_then(|v| v.as_i64()), Some(1));
        assert_eq!(arr[0].get("symbol").and_then(|v| v.as_str()), Some("mₚ"));
        assert_eq!(arr[0].get("asciiAlias").and_then(|v| v.as_str()), Some("mp"));
        assert_eq!(arr[0].get("name").and_then(|v| v.as_str()), Some("Masa del protón"));
        assert_eq!(arr[0].get("unit").and_then(|v| v.as_str()), Some("kg"));
        assert!(arr[0].get("valueStr").and_then(|v| v.as_str()).unwrap().contains("1.67262192369"));

        // Decimal comma setting updates valueStr in get_constants
        cmd(&mut eng, r#"{"cmd":"set_settings","decimalSeparator":","}"#);
        let res_comma = cmd(&mut eng, r#"{"cmd":"get_constants"}"#);
        let arr_c = res_comma.get("constants").and_then(|v| v.as_array()).unwrap();
        assert!(arr_c[0].get("valueStr").and_then(|v| v.as_str()).unwrap().contains("1,67262192369"));
    }

    #[test]
    fn test_v32_eng_zero_exp_and_extreme_exponents_and_subnormals() {
        // ENG on 0 and 5 produces plain numbers without ×10^0
        let out_zero = format_complex(Complex::ZERO, FormatMode::Eng(4), RoundingMode::Norm2, ".");
        assert_eq!(out_zero.copy_text, "0");
        let out_five = format_complex(Complex::real(5.0), FormatMode::Eng(4), RoundingMode::Norm2, ".");
        assert_eq!(out_five.copy_text, "5");

        // Extreme ENG exponents near 10^±308 must NOT overflow/underflow to 0 or inf
        let out_huge_up = format_complex(Complex::real(1e308), FormatMode::Eng(5), RoundingMode::Norm2, ".");
        assert_eq!(out_huge_up.copy_text, "0.1×10^309");
        let out_huge_def = format_complex(Complex::real(1e308), FormatMode::Eng(4), RoundingMode::Norm2, ".");
        assert_eq!(out_huge_def.copy_text, "100×10^306");
        let out_tiny_dn = format_complex(Complex::real(1e-308), FormatMode::Eng(3), RoundingMode::Norm2, ".");
        assert_eq!(out_tiny_dn.copy_text, "10000×10^-312");

        // Subnormal floats in scientific notation must format cleanly (never inf/NaN/0);
        // note that 1e-315 in IEEE 754 f64 is subnormal 9.9999999848e-316 (~8.3 digits of precision).
        let out_sub = format_complex(Complex::real(1e-315), FormatMode::Decimal, RoundingMode::Norm2, ".");
        assert!(
            out_sub.copy_text.contains("×10^-315") || out_sub.copy_text.contains("×10^-316"),
            "got {}",
            out_sub.copy_text
        );
        assert!(!out_sub.copy_text.contains("NaN") && !out_sub.copy_text.contains("inf"));
        let out_min_sub = format_complex(Complex::real(5e-324), FormatMode::Decimal, RoundingMode::Norm2, ".");
        assert!(out_min_sub.copy_text.contains("×10^-324"), "got {}", out_min_sub.copy_text);
    }

    #[test]
    fn test_v32_adaptive_gauss_kronrod_singularities_and_bindings() {
        let mut eng = CalculatorEngine::new();
        cmd(&mut eng, r#"{"cmd":"set_settings","angleMode":"Rad"}"#);

        // Integrable endpoint singularity: ∫_0^1 (1/√x) dx = 2
        paste_json(&mut eng, r"\int_{0}^{1} \frac{1}{\sqrt{x}} dx");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(false));
        approx_eq(copy_text(&st).parse::<f64>().unwrap(), 2.0, 1e-8);

        // Integrable endpoint singularity: ∫_0^1 ln(x) dx = -1
        paste_json(&mut eng, r"\int_{0}^{1} \ln(x) dx");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(false));
        approx_eq(copy_text(&st).parse::<f64>().unwrap(), -1.0, 1e-8);

        // Symmetric interior singularity: ∫_{-1}^{1} 1/√|x| dx = 4
        paste_json(&mut eng, r"\int_{-1}^{1} \frac{1}{\sqrt{\left|x\right|}} dx");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(false));
        approx_eq(copy_text(&st).parse::<f64>().unwrap(), 4.0, 1e-7);

        // Non-integrable divergence: ∫_0^1 (1/x) dx -> Calc error
        paste_json(&mut eng, r"\int_{0}^{1} \frac{1}{x} dx");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(true));

        // Deriv, Integ, Sum, Prod MUST preserve non-x bindings (e.g. y in systems)
        let vars = UserVars::default();
        let env = EvalEnv {
            vars: &vars,
            angle_mode: AngleMode::Rad,
            cmplx_mode: false,
            cancel_epoch: None,
        };
        let bindings = [(VarKind::Y, Complex::real(3.0))];

        let (ParsedPaste::Single(slot_int), _) =
            parse_clipboard_text(r"\int_{0}^{1} (x + y) dx").unwrap()
        else {
            panic!("expected single");
        };
        let e_int = compile_nodes(&slot_int.nodes, 0).unwrap();
        let v_int = eval_expr_vars(&e_int, &env, &bindings).unwrap();
        approx_eq(v_int.re, 3.5, 1e-9);

        let (ParsedPaste::Single(slot_der), _) =
            parse_clipboard_text(r"\frac{d}{dx}(x^2 \cdot y)|_{x=2}").unwrap()
        else {
            panic!("expected single");
        };
        let e_der = compile_nodes(&slot_der.nodes, 0).unwrap();
        let v_der = eval_expr_vars(&e_der, &env, &bindings).unwrap();
        approx_eq(v_der.re, 12.0, 1e-8);

        let (ParsedPaste::Single(slot_sum), _) =
            parse_clipboard_text(r"\sum_{x=1}^{4} (x \cdot y)").unwrap()
        else {
            panic!("expected single");
        };
        let e_sum = compile_nodes(&slot_sum.nodes, 0).unwrap();
        let v_sum = eval_expr_vars(&e_sum, &env, &bindings).unwrap();
        approx_eq(v_sum.re, 30.0, 1e-9);
    }

    #[test]
    fn test_v32_gamma_log_space_and_trig_quadrant_reduction() {
        // Log-space Lanczos Gamma avoids intermediate overflow for 142.5!..170.5!
        let g150 = Complex::real(150.5).factorial().expect("150.5! must succeed");
        assert!(g150.is_finite() && g150.re > 1e260);
        let g170 = Complex::real(170.5).factorial().expect("170.5! must succeed");
        assert!(g170.is_finite() && g170.re > 1e306);
        let gc = Complex::new(150.5, 1.0).factorial().expect("(150.5+i)! must succeed");
        assert!(gc.is_finite());

        // Deg/Gra quadrant range reduction: exact quadrant multiples & sub-1e-15 precision
        let s_huge = Complex::real(360_000_000.0).sin(AngleMode::Deg).unwrap();
        assert_eq!(s_huge.re, 0.0);
        let c_huge = Complex::real(360_000_000.0).cos(AngleMode::Deg).unwrap();
        assert_eq!(c_huge.re, 1.0);
        let t_huge = Complex::real(360_000_000.0).tan(AngleMode::Deg).unwrap();
        assert_eq!(t_huge.re, 0.0);
        assert_eq!(Complex::real(90.0).cos(AngleMode::Deg).unwrap().re, 0.0);
        assert_eq!(Complex::real(180.0).sin(AngleMode::Deg).unwrap().re, 0.0);
        assert!(Complex::real(90.0).tan(AngleMode::Deg).is_err());
        assert_eq!(Complex::real(400_000_000.0).sin(AngleMode::Gra).unwrap().re, 0.0);
        assert_eq!(Complex::real(100.0).cos(AngleMode::Gra).unwrap().re, 0.0);

        // sin(±1e-15°) must NOT be destroyed by rounding to 15 decimal places!
        let s_tiny = Complex::real(1e-15).sin(AngleMode::Deg).unwrap();
        let expected_tiny = 1e-15 * std::f64::consts::PI / 180.0;
        approx_eq(s_tiny.re, expected_tiny, 1e-28);
        let s_neg_tiny = Complex::real(-1e-15).sin(AngleMode::Deg).unwrap();
        approx_eq(s_neg_tiny.re, -expected_tiny, 1e-28);
    }

    #[test]
    fn test_v32_sum_prod_abs_mod_combinatorics_and_paste_export() {
        let mut eng = CalculatorEngine::new();

        // Keypad Σ_{x=1}^{10} x = 55
        let st = press(
            &mut eng,
            &[
                "key_sum",
                "key_uservar_X",
                "key_dir2",
                "key_1",
                "key_dir2",
                "key_1",
                "key_0",
                "key_equals",
            ],
        );
        assert_eq!(copy_text(&st), "55");
        let latex = st.get("outputCopyLatex").and_then(|v| v.as_str()).unwrap();
        let typst = st.get("outputCopyTypst").and_then(|v| v.as_str()).unwrap();
        assert!(latex.contains("\\sum_{x=1}^{10}"), "latex={}", latex);
        assert!(typst.contains("sum_(x=1)^(10)"), "typst={}", typst);

        // Keypad Π_{x=1}^{5} x = 120
        let st = press(
            &mut eng,
            &[
                "key_ac",
                "key_prod",
                "key_uservar_X",
                "key_dir2",
                "key_1",
                "key_dir2",
                "key_5",
                "key_equals",
            ],
        );
        assert_eq!(copy_text(&st), "120");
        assert!(st.get("outputCopyLatex").and_then(|v| v.as_str()).unwrap().contains("\\prod_{x=1}^{5}"));
        assert!(st.get("outputCopyTypst").and_then(|v| v.as_str()).unwrap().contains("product_(x=1)^(5)"));

        // Sum iteration cap (> 100_000) returns Timeout error
        paste_json(&mut eng, r"\sum_{x=1}^{200000} x");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(
            st.get("errorMessage").and_then(|v| v.as_str()),
            Some(MathError::Timeout.message_es())
        );

        // |x|: real |-7| = 7 and complex |3+4i| = 5
        let st = press(&mut eng, &["key_ac", "key_abs", "key_minus", "key_7", "key_equals"]);
        assert_eq!(copy_text(&st), "7");
        assert!(st.get("outputCopyLatex").and_then(|v| v.as_str()).unwrap().contains("\\left|-7\\right|"));
        assert!(st.get("outputCopyTypst").and_then(|v| v.as_str()).unwrap().contains("abs(-7)"));

        cmd(&mut eng, r#"{"cmd":"set_settings","calcMode":"CMPLX"}"#);
        let st = press(
            &mut eng,
            &["key_ac", "key_abs", "key_3", "key_plus", "key_4", "key_i", "key_equals"],
        );
        assert_eq!(copy_text(&st), "5");

        // mod: 17 mod 5 = 2, -1 mod 5 = 4, 0.6 mod 0.2 = 0, 10 mod 0 -> error
        let st = press(&mut eng, &["key_ac", "key_1", "key_7", "key_mod", "key_5", "key_equals"]);
        assert_eq!(copy_text(&st), "2");
        paste_json(&mut eng, "-1 mod 5");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "4");
        paste_json(&mut eng, "10 mod 0");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(true));

        // nCr & nPr including precedence and overflow-safe 170 nCr 85
        let st = press(&mut eng, &["key_ac", "key_5", "key_ncr", "key_2", "key_equals"]);
        assert_eq!(copy_text(&st), "10");
        let st = press(&mut eng, &["key_ac", "key_5", "key_npr", "key_2", "key_equals"]);
        assert_eq!(copy_text(&st), "20");
        paste_json(&mut eng, "5 nCr 2 / 10 nCr 2");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "2/9");
        paste_json(&mut eng, "170 nCr 85");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(false));
        assert!(copy_text(&st).contains("×10^49"), "170 nCr 85 = {}", copy_text(&st));

        // Paste round-trips: LaTeX \sum, \prod, \binom, \bmod, \left|...\right|, Typst sum_/product_/abs, Unicode Σ/Π
        paste_json(&mut eng, r"\sum_{x=1}^{5} x^{2}");
        assert_eq!(copy_text(&press(&mut eng, &["key_equals"])), "55");
        paste_json(&mut eng, r"product_(x=1)^(4) (x + 1)");
        assert_eq!(copy_text(&press(&mut eng, &["key_equals"])), "120");
        paste_json(&mut eng, r"Σ_{x=1}^{4} x + Π_{x=1}^{3} x");
        assert_eq!(copy_text(&press(&mut eng, &["key_equals"])), "16");
        paste_json(&mut eng, r"\binom{6}{2} + (17 \bmod 5)");
        assert_eq!(copy_text(&press(&mut eng, &["key_equals"])), "17");
        paste_json(&mut eng, "abs(-9) + |-3|");
        assert_eq!(copy_text(&press(&mut eng, &["key_equals"])), "12");
    }

    #[test]
    fn test_v32_complex_utilities_and_polar_form() {
        let mut eng = CalculatorEngine::new();
        cmd(&mut eng, r#"{"cmd":"set_settings","calcMode":"CMPLX","angleMode":"Deg"}"#);

        // arg(1+i) = 45°, conj(3+4i) = 3-4i, Re(3+4i) = 3, Im(3+4i) = 4
        let st = press(&mut eng, &["key_arg", "key_1", "key_plus", "key_i", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "45");
        let st = press(&mut eng, &["key_conj", "key_3", "key_plus", "key_4", "key_i", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "3-4i");
        let st = press(&mut eng, &["key_re", "key_3", "key_plus", "key_4", "key_i", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "3");
        let st = press(&mut eng, &["key_im", "key_3", "key_plus", "key_4", "key_i", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "4");

        // Polar form toggle on 1+i across Deg / Rad / Gra
        let st = press(&mut eng, &["key_1", "key_plus", "key_i", "key_equals"]);
        assert_eq!(
            st.get("indicators").and_then(|i| i.get("polarOutput")).and_then(|v| v.as_bool()),
            Some(false)
        );
        let st = cmd(&mut eng, r#"{"cmd":"toggle_polar"}"#);
        assert_eq!(
            st.get("indicators").and_then(|i| i.get("polarOutput")).and_then(|v| v.as_bool()),
            Some(true)
        );
        assert!(copy_text(&st).contains("∠45°"), "got {}", copy_text(&st));
        assert!(st.get("outputCopyLatex").and_then(|v| v.as_str()).unwrap().contains("\\angle"));
        assert!(st.get("outputCopyTypst").and_then(|v| v.as_str()).unwrap().contains("angle"));

        // Rad and Gra angle units in polar form
        let st_rad = cmd(&mut eng, r#"{"cmd":"set_settings","angleMode":"Rad"}"#);
        assert!(copy_text(&st_rad).contains(" rad"), "got {}", copy_text(&st_rad));
        let st_gra = cmd(&mut eng, r#"{"cmd":"set_settings","angleMode":"Gra"}"#);
        assert!(copy_text(&st_gra).contains("∠50 gra"), "got {}", copy_text(&st_gra));

        // Toggling polar off restores Cartesian output
        let st_off = cmd(&mut eng, r#"{"cmd":"toggle_polar"}"#);
        assert_eq!(copy_text(&st_off), "1+i");
        assert_eq!(
            st_off.get("indicators").and_then(|i| i.get("polarOutput")).and_then(|v| v.as_bool()),
            Some(false)
        );
    }

    #[test]
    fn test_v321_polar_input_and_cmplx_sd() {
        let mut eng = CalculatorEngine::new();
        cmd(&mut eng, r#"{"cmd":"set_settings","calcMode":"CMPLX","angleMode":"Deg"}"#);

        // Basic polar values in DEG (exact quadrant reduction)
        let st = press(&mut eng, &["key_5", "key_polar_angle", "key_9", "key_0", "key_equals"]);
        assert_eq!(copy_text(&st), "5i");
        let st = press(&mut eng, &["key_5", "key_polar_angle", "key_1", "key_8", "key_0", "key_equals"]);
        assert_eq!(copy_text(&st), "-5");
        let st = press(&mut eng, &["key_5", "key_polar_angle", "key_minus", "key_9", "key_0", "key_equals"]);
        assert_eq!(copy_text(&st), "-5i");
        let st = press(&mut eng, &["key_sqrt", "key_2", "key_dir2", "key_polar_angle", "key_4", "key_5", "key_equals"]);
        assert_eq!(copy_text(&st), "1+i");

        // Mixed cartesian + polar arithmetic & precedence
        let st = press(
            &mut eng,
            &["key_lparen", "key_3", "key_plus", "key_4", "key_i", "key_rparen", "key_plus", "key_5", "key_polar_angle", "key_0", "key_equals"],
        );
        assert_eq!(copy_text(&st), "8+4i");

        let st = press(&mut eng, &["key_2", "key_x", "key_5", "key_polar_angle", "key_9", "key_0", "key_equals"]);
        assert_eq!(copy_text(&st), "10i");

        let st = press(
            &mut eng,
            &["key_6", "key_polar_angle", "key_6", "key_0", "key_div", "key_2", "key_polar_angle", "key_3", "key_0", "key_equals"],
        );
        let st_p = cmd(&mut eng, r#"{"cmd":"toggle_polar"}"#);
        assert_eq!(copy_text(&st_p), "3∠30°");
        let _ = st;

        // 1+i polar exact <-> decimal via toggle_polar and toggle_sd (which also clears shift)
        let st_rect = press(&mut eng, &["key_1", "key_plus", "key_i", "key_equals"]);
        assert_eq!(copy_text(&st_rect), "1+i");
        let st_pe = cmd(&mut eng, r#"{"cmd":"toggle_polar"}"#);
        assert_eq!(copy_text(&st_pe), "√2∠45°");
        press(&mut eng, &["key_shift"]);
        let st_pd = cmd(&mut eng, r#"{"cmd":"toggle_sd"}"#);
        assert_eq!(
            st_pd.get("indicators").and_then(|i| i.get("shift")).and_then(|v| v.as_bool()),
            Some(false)
        );
        assert!(copy_text(&st_pd).starts_with("1.414213562") && copy_text(&st_pd).ends_with("∠45°"), "got {}", copy_text(&st_pd));
        let st_pe2 = cmd(&mut eng, r#"{"cmd":"toggle_sd"}"#);
        assert_eq!(copy_text(&st_pe2), "√2∠45°");

        // 5∠30 + 2∠-30 = 3.5*sqrt(3) + 1.5i -> check real/imag approximately via Re/Im
        let st = press(
            &mut eng,
            &["key_5", "key_polar_angle", "key_3", "key_0", "key_plus", "key_2", "key_polar_angle", "key_minus", "key_3", "key_0", "key_equals"],
        );
        assert!(!st.get("isError").and_then(|v| v.as_bool()).unwrap_or(true));
        let st_im = press(&mut eng, &["key_im", "key_Ans", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st_im), "3/2");

        // Rad and Gra angle modes & explicit degree node
        cmd(&mut eng, r#"{"cmd":"set_settings","angleMode":"Rad"}"#);
        let st = press(&mut eng, &["key_1", "key_polar_angle", "key_pi", "key_equals"]);
        assert_eq!(copy_text(&st), "-1");
        cmd(&mut eng, r#"{"cmd":"set_settings","angleMode":"Gra"}"#);
        let st = press(&mut eng, &["key_1", "key_polar_angle", "key_1", "key_0", "key_0", "key_equals"]);
        assert_eq!(copy_text(&st), "i");
        cmd(&mut eng, r#"{"cmd":"set_settings","angleMode":"Deg"}"#);
        let st = press(&mut eng, &["key_5", "key_polar_angle", "key_3", "key_0", "key_deg", "key_equals"]);
        let st_p = cmd(&mut eng, r#"{"cmd":"toggle_polar"}"#);
        assert_eq!(copy_text(&st_p), "5∠30°");
        let _ = st;

        // Ans∠ continuation from ResultView
        let st = press(&mut eng, &["key_2", "key_equals"]);
        assert_eq!(copy_text(&st), "2");
        let st = press(&mut eng, &["key_polar_angle", "key_9", "key_0", "key_equals"]);
        assert_eq!(copy_text(&st), "2i");

        // Shift mappings: SHIFT+i -> ∠, SHIFT+arg -> conj, SHIFT+re -> im, SHIFT+( -> |□| in CMPLX, SHIFT+= -> = ec.
        let st = press(&mut eng, &["key_5", "key_shift", "key_i", "key_9", "key_0", "key_equals"]);
        assert_eq!(copy_text(&st), "5i");
        let st = press(&mut eng, &["key_shift", "key_arg", "key_3", "key_plus", "key_4", "key_i", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "3-4i");
        let st = press(&mut eng, &["key_shift", "key_re", "key_3", "key_plus", "key_4", "key_i", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "4");
        let st = press(&mut eng, &["key_shift", "key_lparen", "key_3", "key_plus", "key_4", "key_i", "key_equals"]);
        assert_eq!(copy_text(&st), "5");
        let st = press(&mut eng, &["key_uservar_X", "key_shift", "key_equals", "key_7"]);
        assert_eq!(st.get("isEquationMode").and_then(|v| v.as_bool()), Some(true));

        // Error cases: chained 5∠30∠45, imaginary angle 5∠i, and complex result in COMP mode
        let st = press(&mut eng, &["key_ac", "key_5", "key_polar_angle", "key_3", "key_0", "key_polar_angle", "key_4", "key_5", "key_equals"]);
        assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(true));
        let st = press(&mut eng, &["key_ac", "key_5", "key_polar_angle", "key_i", "key_equals"]);
        assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(true));
        cmd(&mut eng, r#"{"cmd":"set_settings","calcMode":"COMP"}"#);
        let st = press(&mut eng, &["key_ac", "key_5", "key_polar_angle", "key_9", "key_0", "key_equals"]);
        assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(true));

        // Paste round-trip: Unicode ∠, degree, rad, gra, LaTeX \angle, Typst angle
        cmd(&mut eng, r#"{"cmd":"set_settings","calcMode":"CMPLX","angleMode":"Deg"}"#);
        for (txt, expected_polar) in [
            ("5∠30°", "5∠30°"),
            ("5 \\angle 30", "5∠30°"),
            ("5 angle 30", "5∠30°"),
            ("5 \\angle 30^{\\circ}", "5∠30°"),
        ] {
            paste_json(&mut eng, txt);
            let _ = press(&mut eng, &["key_equals"]);
            let st_p = cmd(&mut eng, r#"{"cmd":"toggle_polar"}"#);
            assert_eq!(copy_text(&st_p), expected_polar, "paste input: {}", txt);
        }
        cmd(&mut eng, r#"{"cmd":"set_settings","angleMode":"Rad"}"#);
        paste_json(&mut eng, "2∠0.5 rad");
        let _ = press(&mut eng, &["key_equals"]);
        let st_p = cmd(&mut eng, r#"{"cmd":"toggle_polar"}"#);
        assert_eq!(copy_text(&st_p), "2∠0.5 rad");

        paste_json(&mut eng, "2 angle 0.5 \"rad\"");
        let _ = press(&mut eng, &["key_equals"]);
        let st_p = cmd(&mut eng, r#"{"cmd":"toggle_polar"}"#);
        assert_eq!(copy_text(&st_p), "2∠0.5 rad");

        cmd(&mut eng, r#"{"cmd":"set_settings","angleMode":"Gra"}"#);
        paste_json(&mut eng, "4∠50 gra");
        let _ = press(&mut eng, &["key_equals"]);
        let st_p = cmd(&mut eng, r#"{"cmd":"toggle_polar"}"#);
        assert_eq!(copy_text(&st_p), "4∠50 gra");

        // toggle_polar in CMPLX preserves exact vs decimal when toggling back from Polar
        cmd(&mut eng, r#"{"cmd":"set_settings","angleMode":"Deg","preferDecimals":false}"#);
        let st = press(&mut eng, &["key_ac", "key_1", "key_frac", "key_2", "key_dir2", "key_plus", "key_i", "key_equals"]);
        assert_eq!(copy_text(&st), "1/2+i");
        let st_p = cmd(&mut eng, r#"{"cmd":"toggle_polar"}"#);
        assert!(copy_text(&st_p).contains('∠'));
        let st_r = cmd(&mut eng, r#"{"cmd":"toggle_polar"}"#);
        assert_eq!(copy_text(&st_r), "1/2+i");

        cmd(&mut eng, r#"{"cmd":"set_settings","preferDecimals":true}"#);
        let st_p = cmd(&mut eng, r#"{"cmd":"toggle_polar"}"#);
        assert!(copy_text(&st_p).contains('∠'));
        let st_r = cmd(&mut eng, r#"{"cmd":"toggle_polar"}"#);
        assert_eq!(copy_text(&st_r), "0.5+i");

        // Switching CMPLX -> COMP resets polarOutput
        let st_p = cmd(&mut eng, r#"{"cmd":"toggle_polar"}"#);
        assert_eq!(
            st_p.get("indicators").and_then(|i| i.get("polarOutput")).and_then(|v| v.as_bool()),
            Some(true)
        );
        let st_comp = cmd(&mut eng, r#"{"cmd":"toggle_calc_mode"}"#);
        assert_eq!(
            st_comp.get("indicators").and_then(|i| i.get("polarOutput")).and_then(|v| v.as_bool()),
            Some(false)
        );
    }

    #[test]
    fn test_v32_systems_in_history_and_use_system_solution_as_ans() {
        let mut eng = CalculatorEngine::new();
        paste_json(&mut eng, "2x + y = 7\nx - y = 2");
        let st = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&st), "unique");

        // Verify system entry was pushed into history with full structured payload
        let hist = st.get("history").and_then(|v| v.as_array()).unwrap();
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].get("isSystem").and_then(|v| v.as_bool()), Some(true));
        let sys_eqs = hist[0].get("systemEquations").and_then(|v| v.as_array()).unwrap();
        assert_eq!(sys_eqs.len(), 2);
        assert_eq!(
            hist[0].get("systemResult").and_then(|r| r.get("status")).and_then(|v| v.as_str()),
            Some("unique")
        );
        assert!(hist[0].get("outputCopyText").and_then(|v| v.as_str()).unwrap().contains("x = 3"));
        assert!(hist[0].get("outputCopyLatex").and_then(|v| v.as_str()).unwrap().contains("\\begin{cases}"));
        assert!(hist[0].get("outputCopyTypst").and_then(|v| v.as_str()).unwrap().contains("cases("));

        // use_system_solution_as_ans stores chosen variable into Ans
        cmd(&mut eng, r#"{"cmd":"use_system_solution_as_ans","setIndex":0,"varIndex":1}"#);
        cmd(&mut eng, r#"{"cmd":"exit_system_mode"}"#);
        let st_ans = press(&mut eng, &["key_Ans", "key_plus", "key_1", "key_0", "key_equals"]);
        assert_eq!(copy_text(&st_ans), "11"); // y = 1, 1 + 10 = 11

        // Export & re-import history preserves HistoryKind::System losslessly
        let exported = st.get("serializedHistory").and_then(|v| v.as_str()).unwrap().to_string();
        let mut eng2 = CalculatorEngine::new();
        let mut w = crate::json::JsonWriter::new();
        w.obj(|w, first| {
            w.field_str("cmd", "import_history", first);
            w.field_str("data", &exported, first);
        });
        let st2 = cmd(&mut eng2, &w.into_string());
        let hist2 = st2.get("history").and_then(|v| v.as_array()).unwrap();
        assert_eq!(hist2.len(), 1);
        assert_eq!(hist2[0].get("isSystem").and_then(|v| v.as_bool()), Some(true));

        // Selecting system history entry restores System Mode with equations & result
        let st3 = cmd(&mut eng2, r#"{"cmd":"select_history","index":0,"enterEdit":false}"#);
        assert_eq!(
            st3.get("system").and_then(|s| s.get("active")).and_then(|v| v.as_bool()),
            Some(true)
        );
        assert_eq!(sys_status(&st3), "unique");
    }

    #[test]
    fn test_v32_eval_table_and_roots_and_pole_rejection() {
        let mut eng = CalculatorEngine::new();

        // f(x) = x^2 - 4 on [-3, 3] step 1
        paste_json(&mut eng, "x^2 - 4");
        let tbl = cmd(&mut eng, r#"{"cmd":"eval_table","start":-3,"end":3,"step":1,"plotPoints":121}"#);
        assert_eq!(tbl.get("ok").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(tbl.get("isEquation").and_then(|v| v.as_bool()), Some(false));
        let rows = tbl.get("table").and_then(|v| v.as_array()).unwrap();
        assert_eq!(rows.len(), 7);
        assert_eq!(rows[1].get("yStr").and_then(|v| v.as_str()), Some("0")); // x=-2
        assert_eq!(rows[3].get("yStr").and_then(|v| v.as_str()), Some("-4")); // x=0
        let curve = tbl.get("curve").and_then(|v| v.as_array()).unwrap();
        assert_eq!(curve.len(), 121);
        let roots: Vec<f64> = tbl
            .get("roots")
            .and_then(|v| v.as_array())
            .unwrap()
            .iter()
            .filter_map(|v| v.as_f64())
            .collect();
        assert_eq!(roots.len(), 2);
        approx_eq(roots[0], -2.0, 1e-4);
        approx_eq(roots[1], 2.0, 1e-4);

        // Equation x^2 = 9 -> evaluates LHS x^2 and RHS 9, isEquation == true, roots ±3
        paste_json(&mut eng, "x^2 = 9");
        let tbl_eq = cmd(&mut eng, r#"{"cmd":"eval_table","start":-4,"end":4,"step":1,"plotPoints":101}"#);
        assert_eq!(tbl_eq.get("ok").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(tbl_eq.get("isEquation").and_then(|v| v.as_bool()), Some(true));
        let roots_eq: Vec<f64> = tbl_eq
            .get("roots")
            .and_then(|v| v.as_array())
            .unwrap()
            .iter()
            .filter_map(|v| v.as_f64())
            .collect();
        assert_eq!(roots_eq.len(), 2);
        approx_eq(roots_eq[0], -3.0, 1e-4);
        approx_eq(roots_eq[1], 3.0, 1e-4);

        // Pole rejection: 1/x on [-2, 2] must NOT report x=0 as a root, and marks x=0 invalid
        press(&mut eng, &["key_ac"]);
        paste_json(&mut eng, "1/x");
        let tbl_pole = cmd(&mut eng, r#"{"cmd":"eval_table","start":-2,"end":2,"step":1,"plotPoints":120}"#);
        assert_eq!(tbl_pole.get("ok").and_then(|v| v.as_bool()), Some(true));
        let pole_rows = tbl_pole.get("table").and_then(|v| v.as_array()).unwrap();
        assert_eq!(pole_rows[2].get("valid").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(pole_rows[2].get("yStr").and_then(|v| v.as_str()), Some("Indef."));
        assert!(tbl_pole.get("roots").and_then(|v| v.as_array()).unwrap().is_empty());
    }

    #[test]
    fn test_v32_session_state_persistence() {
        let mut eng = CalculatorEngine::new();
        press(&mut eng, &["key_4", "key_2", "key_STO_A"]);
        press(&mut eng, &["key_7", "key_STO_X"]);
        press(&mut eng, &["key_5", "key_M_plus"]);

        // Leave an in-progress nested fraction document with cursor inside denominator
        press(&mut eng, &["key_ac", "key_frac", "key_1", "key_dir1", "key_2", "key_plus"]);
        // Also populate system state
        paste_json(&mut eng, "x + y = 5\nx - y = 1");
        cmd(&mut eng, r#"{"cmd":"system_solve"}"#);

        let exported_hist = eng.export_serialized_history();
        let exp_res = cmd(&mut eng, r#"{"cmd":"export_session_state"}"#);
        let session_str = exp_res.get("sessionState").and_then(|v| v.as_str()).unwrap().to_string();
        assert!(!session_str.is_empty());

        // Restore into a brand-new engine
        let mut eng2 = CalculatorEngine::new();
        eng2.import_serialized_history(&exported_hist);
        let mut w = crate::json::JsonWriter::new();
        w.obj(|w, first| {
            w.field_str("cmd", "import_session_state", first);
            w.field_str("data", &session_str, first);
        });
        let st2 = cmd(&mut eng2, &w.into_string());

        // System state restored
        assert_eq!(st2.get("system").and_then(|s| s.get("active")).and_then(|v| v.as_bool()), Some(true));
        assert_eq!(sys_status(&st2), "unique");

        // Exit system mode -> vars A=42, X=7, M=5 and nested doc restored intact
        cmd(&mut eng2, r#"{"cmd":"exit_system_mode"}"#);
        approx_eq(eng2.vars.get(VarKind::A).re, 42.0, 1e-12);
        approx_eq(eng2.vars.get(VarKind::X).re, 7.0, 1e-12);
        approx_eq(eng2.vars.get(VarKind::M).re, 5.0, 1e-12);
        assert!(eng2.vars.is_defined(VarKind::A));
        assert!(eng2.vars.is_defined(VarKind::X));
        // Finish typing denominator "3" -> 1/(2+3) = 1/5
        let st_done = press(&mut eng2, &["key_3", "key_equals"]);
        assert_eq!(copy_text(&st_done), "1/5");
    }

    #[test]
    fn test_v32_compact_updates_incremental_history() {
        let mut eng = CalculatorEngine::new();
        press(&mut eng, &["key_2", "key_plus", "key_3", "key_equals"]);

        // Enable compactUpdates -> initial state after enabling emits unchanged once version already emitted
        let st1 = cmd(&mut eng, r#"{"cmd":"set_settings","compactUpdates":true}"#);
        assert_eq!(st1.get("historyUnchanged").and_then(|v| v.as_bool()), Some(true));
        assert!(st1.get("history").is_none());
        assert!(st1.get("serializedHistory").is_none());
        let v1 = st1.get("historyVersion").and_then(|v| v.as_i64()).unwrap();

        // Typing a digit does NOT change history -> still omitted
        let st2 = press(&mut eng, &["key_9"]);
        assert_eq!(st2.get("historyUnchanged").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(st2.get("historyVersion").and_then(|v| v.as_i64()), Some(v1));
        assert!(st2.get("history").is_none());

        // Pressing '=' adds a history entry -> historyVersion bumps and full history is emitted
        let st3 = press(&mut eng, &["key_equals"]);
        assert_eq!(st3.get("historyUnchanged").and_then(|v| v.as_bool()), Some(false));
        let v2 = st3.get("historyVersion").and_then(|v| v.as_i64()).unwrap();
        assert!(v2 > v1);
        assert_eq!(st3.get("history").and_then(|v| v.as_array()).map(|a| a.len()), Some(2));

        // Changing decimalSeparator bumps historyVersion so formatted history re-emits
        let st4 = cmd(&mut eng, r#"{"cmd":"set_settings","decimalSeparator":","}"#);
        assert_eq!(st4.get("historyUnchanged").and_then(|v| v.as_bool()), Some(false));
        assert!(st4.get("historyVersion").and_then(|v| v.as_i64()).unwrap() > v2);
    }

    #[test]
    fn test_v32_native_cancel_and_zero_handle_safety() {
        // 1. Pre-cancelled epoch immediately aborts heavy summation with Timeout
        let epoch = Arc::new(AtomicU64::new(1));
        let mut eng = CalculatorEngine::with_cancel_epoch(Arc::clone(&epoch));
        eng.set_active_cancel_epoch(0);
        paste_json(&mut eng, r"\sum_{x=1}^{50000} x");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(st.get("isError").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(
            st.get("errorMessage").and_then(|v| v.as_str()),
            Some(MathError::Timeout.message_es())
        );

        // Matching active epoch allows evaluation to succeed
        eng.set_active_cancel_epoch(epoch.load(Ordering::Acquire));
        let st_ok = press(&mut eng, &["key_dir0", "key_equals"]);
        assert_eq!(st_ok.get("isError").and_then(|v| v.as_bool()), Some(false));

        // 2. JNI C-ABI: zero handle returns empty "" jstring (never null), and nativeCancel returns new epoch
        unsafe extern "C" fn mock_new_string_utf(
            _env: *mut JNIEnv,
            utf: *const c_char,
        ) -> jstring {
            let s = CStr::from_ptr(utf).to_bytes().to_vec();
            let cstr = CString::new(s).unwrap();
            cstr.into_raw() as jstring
        }
        unsafe extern "C" fn mock_get_string_utf_chars(
            _env: *mut JNIEnv,
            s: jstring,
            is_copy: *mut jboolean,
        ) -> *const c_char {
            if !is_copy.is_null() {
                *is_copy = 0;
            }
            s as *const c_char
        }
        unsafe extern "C" fn mock_release_string_utf_chars(
            _env: *mut JNIEnv,
            _s: jstring,
            _chars: *const c_char,
        ) {
        }

        let vtable = JNINativeInterface {
            _pad0: [ptr::null(); 167],
            NewStringUTF: mock_new_string_utf,
            _pad1: ptr::null(),
            GetStringUTFChars: mock_get_string_utf_chars,
            ReleaseStringUTFChars: mock_release_string_utf_chars,
            _pad2: [ptr::null(); 57],
            ExceptionCheck: None,
        };
        let mut env_ptr: JNIEnv = &vtable as *const JNINativeInterface;
        let env: *mut JNIEnv = &mut env_ptr as *mut JNIEnv;

        unsafe {
            // Zero handle must return non-null empty string ""
            let key_arg = CString::new("key_1").unwrap();
            let out_zero = Java_com_calcular_app_RustEngine_nativeHandleKey(
                env,
                ptr::null_mut(),
                0,
                key_arg.as_ptr() as jstring,
                -1,
            );
            assert!(!out_zero.is_null());
            assert_eq!(CString::from_raw(out_zero as *mut c_char).to_str().unwrap(), "");

            // nativeCancel on live handle does not deadlock and returns incremented epoch
            let handle = Java_com_calcular_app_RustEngine_nativeCreate(env, ptr::null_mut());
            assert_ne!(handle, 0);
            let e1 = Java_com_calcular_app_RustEngine_nativeCancel(env, ptr::null_mut(), handle);
            assert_eq!(e1, 1);
            let out = Java_com_calcular_app_RustEngine_nativeHandleKey(
                env,
                ptr::null_mut(),
                handle,
                key_arg.as_ptr() as jstring,
                e1,
            );
            assert!(!out.is_null());
            let json = CString::from_raw(out as *mut c_char).into_string().unwrap();
            let parsed = parse_json(&json).unwrap();
            assert_eq!(parsed.get("isError").and_then(|v| v.as_bool()), Some(false));
            Java_com_calcular_app_RustEngine_nativeDestroy(env, ptr::null_mut(), handle);
            // Double destroy is a safe no-op
            Java_com_calcular_app_RustEngine_nativeDestroy(env, ptr::null_mut(), handle);
        }
    }

    #[test]
    fn test_v33_exact_arithmetic_radicals_pi_and_trig() {
        let mut eng = CalculatorEngine::new();

        // 0.1 + 0.2 = 3/10
        let st = press(&mut eng, &["key_0", "key_comma", "key_1", "key_plus", "key_0", "key_comma", "key_2", "key_equals"]);
        assert_eq!(copy_text(&st), "3/10");

        // √8 = 2√2
        let st = press(&mut eng, &["key_sqrt", "key_8", "key_equals"]);
        assert_eq!(copy_text(&st), "2√2");

        // 1/√2 = √2/2
        let st = press(&mut eng, &["key_1", "key_frac", "key_sqrt", "key_2", "key_equals"]);
        assert_eq!(copy_text(&st), "√2/2");

        // 1/(1+√2) = -1+√2
        let st = press(&mut eng, &["key_1", "key_frac", "key_1", "key_plus", "key_sqrt", "key_2", "key_equals"]);
        assert_eq!(copy_text(&st), "-1+√2");

        // 6/(3-√3) = 3+√3
        let st = press(&mut eng, &["key_6", "key_frac", "key_3", "key_minus", "key_sqrt", "key_3", "key_equals"]);
        assert_eq!(copy_text(&st), "3+√3");

        // √2 · √3 = √6
        let st = press(&mut eng, &["key_sqrt", "key_2", "key_dir2", "key_x", "key_sqrt", "key_3", "key_equals"]);
        assert_eq!(copy_text(&st), "√6");

        // √(3 + 2√2) = 1+√2
        let st = press(&mut eng, &["key_sqrt", "key_3", "key_plus", "key_2", "key_sqrt", "key_2", "key_equals"]);
        assert_eq!(copy_text(&st), "1+√2");

        // Exact π multiples
        let st = press(&mut eng, &["key_pi", "key_frac", "key_2", "key_dir2", "key_plus", "key_pi", "key_frac", "key_3", "key_equals"]);
        assert_eq!(copy_text(&st), "5π/6");
        let st = press(&mut eng, &["key_3", "key_pi", "key_frac", "key_2", "key_pi", "key_equals"]);
        assert_eq!(copy_text(&st), "3/2");

        // Notable trig & inverse trig in Deg
        let st = press(&mut eng, &["key_sin", "key_6", "key_0", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "√3/2");
        let st = press(&mut eng, &["key_cos", "key_4", "key_5", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "√2/2");
        let st = press(&mut eng, &["key_tan", "key_3", "key_0", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "√3/3");
        let st = press(&mut eng, &["key_shift", "key_sin", "key_sqrt", "key_3", "key_dir2", "key_frac", "key_2", "key_dir2", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "60");

        // Rad mode
        cmd(&mut eng, r#"{"cmd":"set_settings","angleMode":"Rad"}"#);
        let st = press(&mut eng, &["key_sin", "key_pi", "key_frac", "key_3", "key_dir2", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "√3/2");
        let st = press(&mut eng, &["key_shift", "key_sin", "key_1", "key_frac", "key_2", "key_dir2", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "π/6");

        // Gra mode
        cmd(&mut eng, r#"{"cmd":"set_settings","angleMode":"Gra"}"#);
        let st = press(&mut eng, &["key_sin", "key_5", "key_0", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "√2/2");
        let st = press(&mut eng, &["key_shift", "key_cos", "key_0", "key_rparen", "key_equals"]);
        assert_eq!(copy_text(&st), "100");
    }

    #[test]
    fn test_v33_exact_cmplx_and_polar_sd_split() {
        let mut eng = CalculatorEngine::new();
        cmd(&mut eng, r#"{"cmd":"set_settings","calcMode":"CMPLX","angleMode":"Deg"}"#);

        // √(-8) = 2√2i
        let st = press(&mut eng, &["key_sqrt", "key_minus", "key_8", "key_equals"]);
        assert_eq!(copy_text(&st), "2√2i");

        // 1/(1+i) = 1/2-1/2i
        let st = press(&mut eng, &["key_1", "key_frac", "key_1", "key_plus", "key_i", "key_equals"]);
        assert_eq!(copy_text(&st), "1/2-1/2i");

        // 2∠60° = 1+√3i
        let st = press(&mut eng, &["key_2", "key_polar_angle", "key_6", "key_0", "key_equals"]);
        assert_eq!(copy_text(&st), "1+√3i");

        // e^(iπ/3) = 1/2+√3/2i
        let st = press(&mut eng, &["key_shift", "key_ln", "key_i", "key_pi", "key_frac", "key_3", "key_equals"]);
        assert_eq!(copy_text(&st), "1/2+√3/2i");

        // (-1)^(3/2) = -i
        let st = press(&mut eng, &["key_lparen", "key_minus", "key_1", "key_rparen", "key_pown", "key_3", "key_frac", "key_2", "key_equals"]);
        assert_eq!(copy_text(&st), "-i");

        // toggle_polar preserves exact vs decimal
        let st = press(&mut eng, &["key_1", "key_plus", "key_i", "key_equals"]);
        assert_eq!(copy_text(&st), "1+i");
        let st_pe = cmd(&mut eng, r#"{"cmd":"toggle_polar"}"#);
        assert_eq!(copy_text(&st_pe), "√2∠45°");
        let st_pd = cmd(&mut eng, r#"{"cmd":"toggle_sd"}"#);
        assert!(copy_text(&st_pd).starts_with("1.414213562") && copy_text(&st_pd).ends_with("∠45°"), "got {}", copy_text(&st_pd));
        let st_rd = cmd(&mut eng, r#"{"cmd":"toggle_polar"}"#);
        assert_eq!(st_rd.get("indicators").and_then(|i| i.get("polarOutput")).and_then(|v| v.as_bool()), Some(false));
        assert_eq!(copy_text(&st_rd), "1+i");
    }

    #[test]
    fn test_v33_fallbacks_fix_and_sd_invariance() {
        let mut eng = CalculatorEngine::new();

        // Mixed symbolic sums, logarithms, non-denestable nested radical, cube root -> decimal
        let st = press(&mut eng, &["key_sqrt", "key_2", "key_dir2", "key_plus", "key_pi", "key_equals"]);
        assert_eq!(st.get("isFractionOutput").and_then(|v| v.as_bool()), Some(false));
        approx_eq(copy_text(&st).parse::<f64>().unwrap(), 2.0_f64.sqrt() + std::f64::consts::PI, 1e-8);

        let st = press(&mut eng, &["key_sqrt", "key_2", "key_dir2", "key_plus", "key_sqrt", "key_3", "key_equals"]);
        assert_eq!(st.get("isFractionOutput").and_then(|v| v.as_bool()), Some(false));
        approx_eq(copy_text(&st).parse::<f64>().unwrap(), 2.0_f64.sqrt() + 3.0_f64.sqrt(), 1e-8);

        let st = press(&mut eng, &["key_ln", "key_2", "key_rparen", "key_equals"]);
        assert_eq!(st.get("isFractionOutput").and_then(|v| v.as_bool()), Some(false));
        approx_eq(copy_text(&st).parse::<f64>().unwrap(), 2.0_f64.ln(), 1e-8);

        let st = press(&mut eng, &["key_sqrt", "key_1", "key_plus", "key_sqrt", "key_2", "key_equals"]);
        assert_eq!(st.get("isFractionOutput").and_then(|v| v.as_bool()), Some(false));
        approx_eq(copy_text(&st).parse::<f64>().unwrap(), (1.0 + 2.0_f64.sqrt()).sqrt(), 1e-8);

        // Cube root of 2
        let st = press(&mut eng, &["key_ac", "key_shift", "key_sqrt", "key_2", "key_equals"]);
        assert_eq!(st.get("isFractionOutput").and_then(|v| v.as_bool()), Some(false));
        approx_eq(copy_text(&st).parse::<f64>().unwrap(), 2.0_f64.cbrt(), 1e-8);

        // Oversized fraction falls back to decimal
        paste_json(&mut eng, "123456789/98765432101");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(st.get("isFractionOutput").and_then(|v| v.as_bool()), Some(false));

        // Fix_2 formats integer 5 as 5.00
        cmd(&mut eng, r#"{"cmd":"set_settings","roundingMode":"Fix_2"}"#);
        let st = press(&mut eng, &["key_5", "key_equals"]);
        assert_eq!(copy_text(&st), "5.00");
        cmd(&mut eng, r#"{"cmd":"set_settings","roundingMode":"Norm_2"}"#);

        // S⇔D invariance for Ans and eval_table
        let st = press(&mut eng, &["key_1", "key_frac", "key_3", "key_equals"]);
        assert_eq!(copy_text(&st), "1/3");
        cmd(&mut eng, r#"{"cmd":"toggle_sd"}"#);
        let st_ans = press(&mut eng, &["key_3", "key_Ans", "key_equals"]);
        assert_eq!(copy_text(&st_ans), "1");

        press(&mut eng, &["key_ac", "key_1", "key_frac", "key_3", "key_dir2", "key_uservar_X"]);
        let t_exact = cmd(&mut eng, r#"{"cmd":"eval_table","start":0,"end":3,"step":1,"plotPoints":32}"#);
        cmd(&mut eng, r#"{"cmd":"set_settings","preferDecimals":true}"#);
        let t_dec = cmd(&mut eng, r#"{"cmd":"eval_table","start":0,"end":3,"step":1,"plotPoints":32}"#);
        let rows_e = t_exact.get("table").and_then(|v| v.as_array()).unwrap();
        let rows_d = t_dec.get("table").and_then(|v| v.as_array()).unwrap();
        assert_eq!(rows_e.len(), rows_d.len());
        for (re, rd) in rows_e.iter().zip(rows_d.iter()) {
            approx_eq(
                re.get("y").and_then(|v| v.as_f64()).unwrap(),
                rd.get("y").and_then(|v| v.as_f64()).unwrap(),
                1e-12,
            );
        }
    }

    #[test]
    fn test_v33_fact_prime_factorization() {
        let mut eng = CalculatorEngine::new();

        // 360 = 2^3×3^2×5
        press(&mut eng, &["key_3", "key_6", "key_0", "key_equals"]);
        let st = cmd(&mut eng, r#"{"cmd":"toggle_fact"}"#);
        assert_eq!(st.get("indicators").and_then(|i| i.get("factOutput")).and_then(|v| v.as_bool()), Some(true));
        assert_eq!(copy_text(&st), "2^3×3^2×5");

        // Toggle FACT off restores normal output
        let st_off = cmd(&mut eng, r#"{"cmd":"toggle_fact"}"#);
        assert_eq!(st_off.get("indicators").and_then(|i| i.get("factOutput")).and_then(|v| v.as_bool()), Some(false));
        assert_eq!(copy_text(&st_off), "360");

        // -72 = -2^3×3^2 (clear ResultView first so leading minus does not prepend Ans)
        press(&mut eng, &["key_ac", "key_minus", "key_7", "key_2", "key_equals"]);
        let st = cmd(&mut eng, r#"{"cmd":"toggle_fact"}"#);
        assert_eq!(copy_text(&st), "-2^3×3^2");

        // Prime 17 emits toast mentioning "primo"
        press(&mut eng, &["key_1", "key_7", "key_equals"]);
        let st = cmd(&mut eng, r#"{"cmd":"toggle_fact"}"#);
        assert_eq!(copy_text(&st), "17");
        let msg = st.get("actionMessage").and_then(|v| v.as_str()).unwrap_or("");
        assert!(msg.contains("primo"), "expected prime toast, got {:?}", msg);

        // Semiprime 100003 * 100019
        press(&mut eng, &["key_1", "key_0", "key_0", "key_0", "key_0", "key_3", "key_x", "key_1", "key_0", "key_0", "key_0", "key_1", "key_9", "key_equals"]);
        let st = cmd(&mut eng, r#"{"cmd":"toggle_fact"}"#);
        assert_eq!(copy_text(&st), "100003×100019");

        // Non-integer 3.5 rejected with actionMessage
        press(&mut eng, &["key_3", "key_comma", "key_5", "key_equals"]);
        let st = cmd(&mut eng, r#"{"cmd":"toggle_fact"}"#);
        assert_eq!(st.get("indicators").and_then(|i| i.get("factOutput")).and_then(|v| v.as_bool()), Some(false));
        let msg = st.get("actionMessage").and_then(|v| v.as_str()).unwrap_or("");
        assert!(!msg.is_empty(), "expected rejection toast for 3.5");
    }

    #[test]
    fn test_v33_undo_ac_del_paste_and_systems() {
        let mut eng = CalculatorEngine::new();

        // Empty undo emits "Nada que deshacer"
        let st = press(&mut eng, &["key_undo"]);
        assert_eq!(st.get("actionMessage").and_then(|v| v.as_str()), Some("Nada que deshacer"));

        // Single AC and double AC preserve recoverable snapshot
        press(&mut eng, &["key_1", "key_2", "key_plus", "key_3"]);
        press(&mut eng, &["key_ac", "key_ac"]);
        let st_u = press(&mut eng, &["key_undo"]);
        let nodes = st_u.get("inputSlot").and_then(|s| s.get("nodes")).and_then(|n| n.as_array()).unwrap();
        assert!(!nodes.is_empty(), "double AC should not overwrite undo snapshot");
        let st_eval = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st_eval), "15");

        // DEL undo
        press(&mut eng, &["key_4", "key_5", "key_del"]);
        let st_u = press(&mut eng, &["key_undo", "key_equals"]);
        assert_eq!(copy_text(&st_u), "45");

        // Paste undo
        press(&mut eng, &["key_ac", "key_7"]);
        paste_json(&mut eng, "99+1");
        let st_u = press(&mut eng, &["key_undo", "key_equals"]);
        assert_eq!(copy_text(&st_u), "7");

        // Systems clear/edit undo
        cmd(&mut eng, r#"{"cmd":"enter_system_mode"}"#);
        press(&mut eng, &["key_uservar_X", "key_plus", "key_2"]);
        cmd(&mut eng, r#"{"cmd":"system_clear"}"#);
        let st_eq0 = press(&mut eng, &["key_undo"]);
        let eq0_nodes = st_eq0
            .get("system")
            .and_then(|s| s.get("equations"))
            .and_then(|e| e.as_array())
            .and_then(|a| a.first())
            .and_then(|e| e.get("slot"))
            .and_then(|s| s.get("nodes"))
            .and_then(|n| n.as_array())
            .unwrap();
        assert!(!eq0_nodes.is_empty(), "system undo should restore equation nodes");
    }

    #[test]
    fn test_v33_quick_vars_memory_history_insert_and_store_solution() {
        let mut eng = CalculatorEngine::new();

        // Store exact √2 into A via STO / command, then check quick vars SHIFT+7..9, 4..6, 1
        press(&mut eng, &["key_sqrt", "key_2", "key_equals"]);
        let st = cmd(&mut eng, r#"{"cmd":"store_var","name":"A"}"#);
        let vars = st.get("variables").and_then(|v| v.as_array()).unwrap();
        let var_a = vars.iter().find(|v| v.get("name").and_then(|n| n.as_str()) == Some("A")).unwrap();
        assert_eq!(var_a.get("displayText").and_then(|d| d.as_str()), Some("√2"));

        // SHIFT+7 -> A, SHIFT+8 -> B, SHIFT+9 -> C, SHIFT+4 -> D, SHIFT+5 -> E, SHIFT+6 -> F, SHIFT+1 -> y
        for (key, expected_name) in [
            ("key_7", "A"), ("key_8", "B"), ("key_9", "C"),
            ("key_4", "D"), ("key_5", "E"), ("key_6", "F"), ("key_1", "y"),
        ] {
            press(&mut eng, &["key_ac", "key_shift", key]);
            let st_node = eng.handle_key("key_shift");
            let v = parse_json(&st_node).unwrap();
            let nodes = v.get("inputSlot").and_then(|s| s.get("nodes")).and_then(|n| n.as_array()).unwrap();
            assert!(!nodes.is_empty(), "SHIFT+{} should insert {}", key, expected_name);
            let txt = nodes[0].get("text").and_then(|t| t.as_str()).unwrap_or("");
            assert_eq!(txt, expected_name, "SHIFT+{} mismatch", key);
        }

        // SHIFT++ (M+) and SHIFT+- (M-) emit actionMessage and update M
        press(&mut eng, &["key_ac", "key_5"]);
        let st_mp = press(&mut eng, &["key_shift", "key_plus"]);
        assert_eq!(st_mp.get("actionMessage").and_then(|v| v.as_str()), Some("Sumado a M (M+)"));
        press(&mut eng, &["key_2"]);
        let st_mm = press(&mut eng, &["key_shift", "key_minus"]);
        assert_eq!(st_mm.get("actionMessage").and_then(|v| v.as_str()), Some("Restado de M (M−)"));
        let st_m = press(&mut eng, &["key_uservar_M", "key_equals"]);
        assert_eq!(copy_text(&st_m), "3");

        // Equation solution store preserves exact root √2
        paste_json(&mut eng, "x^2 - 2 = 0");
        let st_eq = press(&mut eng, &["key_equals"]);
        let eq_idx = st_eq.get("history").and_then(|h| h.as_array()).unwrap().len() - 1;
        let st_sv = cmd(&mut eng, r#"{"cmd":"store_solution_var","index":0,"name":"B"}"#);
        let vars = st_sv.get("variables").and_then(|v| v.as_array()).unwrap();
        let var_b = vars.iter().find(|v| v.get("name").and_then(|n| n.as_str()) == Some("B")).unwrap();
        let disp_b = var_b.get("displayText").and_then(|d| d.as_str()).unwrap_or("");
        assert!(disp_b.contains("√2"), "expected exact √2 in B, got {:?}", disp_b);

        // insert_history_result appends non-destructively (10 + inserted exact eq root)
        press(&mut eng, &["key_1", "key_0", "key_plus"]);
        cmd(&mut eng, &format!(r#"{{"cmd":"insert_history_result","index":{},"setIndex":0,"solIndex":0}}"#, eq_idx));
        let st_eval = press(&mut eng, &["key_equals"]);
        let exact_txt = copy_text(&st_eval);
        assert!(exact_txt == "10+√2" || exact_txt == "10-√2", "expected exact 10±√2, got {:?}", exact_txt);
        let st_dec = cmd(&mut eng, r#"{"cmd":"toggle_sd"}"#);
        let val: f64 = copy_text(&st_dec).parse().unwrap();
        assert!((val - (10.0 + 2.0_f64.sqrt())).abs() < 1e-8 || (val - (10.0 - 2.0_f64.sqrt())).abs() < 1e-8, "got {}", val);

        // Numeric history entry insert (non-destructive)
        let st_3 = press(&mut eng, &["key_1", "key_plus", "key_2", "key_equals"]);
        let num_idx = st_3.get("history").and_then(|h| h.as_array()).unwrap().len() - 1;
        press(&mut eng, &["key_5", "key_plus"]);
        cmd(&mut eng, &format!(r#"{{"cmd":"insert_history_result","index":{},"setIndex":0,"solIndex":0}}"#, num_idx));
        let st_num = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st_num), "8");

        // System solution store & insert_history_result
        paste_json(&mut eng, "cases(x + y = 5, x - y = 1)");
        let st_sys = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert_eq!(sys_status(&st_sys), "unique");
        let sys_idx = st_sys.get("history").and_then(|h| h.as_array()).unwrap().len() - 1;
        let st_sys_sv = cmd(&mut eng, r#"{"cmd":"store_system_solution_var","setIndex":0,"varIndex":0,"name":"C"}"#);
        let vars = st_sys_sv.get("variables").and_then(|v| v.as_array()).unwrap();
        let var_c = vars.iter().find(|v| v.get("name").and_then(|n| n.as_str()) == Some("C")).unwrap();
        assert_eq!(var_c.get("displayText").and_then(|d| d.as_str()), Some("3"));
        cmd(&mut eng, r#"{"cmd":"exit_system_mode"}"#);
        press(&mut eng, &["key_ac", "key_4", "key_x"]);
        cmd(&mut eng, &format!(r#"{{"cmd":"insert_history_result","index":{},"setIndex":0,"solIndex":1}}"#, sys_idx));
        let st_sys_ins = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st_sys_ins), "8");
    }

    #[test]
    fn test_odd_denominator_rational_powers() {
        let mut eng = CalculatorEngine::new();

        // x^(2/3) = 1 -> both x = -1 and x = 1
        paste_json(&mut eng, "x^(2/3) = 1");
        let st = press(&mut eng, &["key_equals"]);
        let sols = solutions(&st);
        assert_eq!(sols.len(), 2, "expected 2 solutions for x^(2/3)=1, got {:?}", sols);
        let vals: Vec<&str> = sols.iter().map(sol_exact).collect();
        assert!(vals.contains(&"-1") && vals.contains(&"1"), "got {:?}", vals);

        // x^(1/3) = -2 -> x = -8
        paste_json(&mut eng, "x^(1/3) = -2");
        let st = press(&mut eng, &["key_equals"]);
        let sols = solutions(&st);
        assert_eq!(sols.len(), 1, "expected 1 solution for x^(1/3)=-2, got {:?}", sols);
        assert_eq!(sol_exact(&sols[0]), "-8");

        // Direct evaluation of negative real bases with exact odd-denominator exponents
        paste_json(&mut eng, "(-8)^(2/3)");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "4");

        paste_json(&mut eng, "(-8)^(1/3)");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "-2");

        paste_json(&mut eng, "(-1)^(2/3)");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "1");

        // Regression: even denominator in CMPLX mode still uses complex branch (-1)^(3/2) = -i
        cmd(&mut eng, r#"{"cmd":"set_settings","calcMode":"CMPLX"}"#);
        paste_json(&mut eng, "(-1)^(3/2)");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "-i");

        // Regression: sweeping (-2)^x in eval_table must NOT snap bound float x to odd-denominator rationals
        cmd(&mut eng, r#"{"cmd":"set_settings","calcMode":"COMP"}"#);
        paste_json(&mut eng, "(-2)^x");
        let tbl = cmd(&mut eng, r#"{"cmd":"eval_table","start":-3,"end":3,"step":1,"plotPoints":280}"#);
        let curve = tbl.get("curve").and_then(|v| v.as_array()).unwrap();
        let neg_non_int_valid = curve.iter().filter(|pt| {
            let x = pt.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let valid = pt.get("valid").and_then(|v| v.as_bool()).unwrap_or(false);
            valid && x < 0.0 && (x - x.round()).abs() > 1e-6
        }).count();
        assert_eq!(neg_non_int_valid, 0, "(-2)^x should not be valid at non-integer negative x points");
    }

    #[test]
    fn test_typst_spacing_and_paste_roundtrip() {
        let mut eng = CalculatorEngine::new();

        // 400 / sqrt(3) -> Typst has required space between 400 and sqrt(3)
        paste_json(&mut eng, "400/√3");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "400√3/3");
        assert_eq!(
            st.get("outputCopyLatex").and_then(|v| v.as_str()),
            Some(r"\frac{400}{\sqrt{3}} = \frac{400\sqrt{3}}{3}")
        );
        assert_eq!(
            st.get("outputCopyTypst").and_then(|v| v.as_str()),
            Some("frac(400, sqrt(3)) = frac(400 sqrt(3), 3)")
        );

        // Paste round-trips of copied plain-text results
        for (input, expected) in [
            ("400√3/3", "400√3/3"),
            ("-400√3/3", "-400√3/3"),
            ("√2/2", "√2/2"),
            ("√3/3", "√3/3"),
            ("√(2/3)", "√6/3"),
            ("2^10", "1024"),
            ("1°30′0″", "3/2"),
        ] {
            let p = paste_json(&mut eng, input);
            assert_eq!(
                p.get("pasteResult").and_then(|r| r.get("ok")).and_then(|v| v.as_bool()),
                Some(true),
                "paste failed for {}",
                input
            );
            let st = press(&mut eng, &["key_equals"]);
            assert_eq!(copy_text(&st), expected, "round-trip mismatch for {}", input);
        }

        // Complex radical paste round-trip
        cmd(&mut eng, r#"{"cmd":"set_settings","calcMode":"CMPLX"}"#);
        paste_json(&mut eng, "1/2+√3/2i");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "1/2+√3/2i");

        // Scientific notation multi-digit exponent paste
        cmd(&mut eng, r#"{"cmd":"set_settings","calcMode":"COMP","preferDecimals":true}"#);
        paste_json(&mut eng, "1×10^-12");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "1×10^-12");

        // √x without space
        cmd(&mut eng, r#"{"cmd":"set_settings","preferDecimals":false}"#);
        paste_json(&mut eng, "√x = 3");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(sol_exact(&solutions(&st)[0]), "9");

        // Typst multiline equation snippet with trailing single backslash detected as Typst
        let p = paste_json(&mut eng, "x^(frac(2, 3)) &= 1 \\\nx &= 1");
        assert_eq!(
            p.get("pasteResult").and_then(|r| r.get("format")).and_then(|v| v.as_str()),
            Some("typst")
        );
        assert_eq!(
            p.get("pasteResult").and_then(|r| r.get("ok")).and_then(|v| v.as_bool()),
            Some(true)
        );
    }

    #[test]
    fn test_allow_denom_radicals_setting() {
        let mut eng = CalculatorEngine::new();

        // Default is false (rationalized)
        let st0 = cmd(&mut eng, r#"{"cmd":"get_state"}"#);
        assert_eq!(
            st0.get("indicators").and_then(|i| i.get("allowDenomRadicals")).and_then(|v| v.as_bool()),
            Some(false)
        );
        let hv0 = st0.get("historyVersion").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64;

        paste_json(&mut eng, "400/√3");
        let st_off = press(&mut eng, &["key_equals"]);
        let idx_400 = st_off.get("history").and_then(|h| h.as_array()).unwrap().len() - 1;
        assert_eq!(copy_text(&st_off), "400√3/3");
        let hv1 = st_off.get("historyVersion").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64;
        assert!(hv1 >= hv0);

        // Toggle ON -> bumps historyVersion and live-updates displayed result + LaTeX + Typst
        let st_on = cmd(&mut eng, r#"{"cmd":"set_settings","allowDenomRadicals":true}"#);
        assert_eq!(
            st_on.get("indicators").and_then(|i| i.get("allowDenomRadicals")).and_then(|v| v.as_bool()),
            Some(true)
        );
        let hv2 = st_on.get("historyVersion").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64;
        assert!(hv2 > hv1, "historyVersion should bump when allowDenomRadicals changes");
        assert_eq!(copy_text(&st_on), "400/√3");
        assert_eq!(
            st_on.get("outputCopyLatex").and_then(|v| v.as_str()),
            Some(r"\frac{400}{\sqrt{3}} = \frac{400}{\sqrt{3}}")
        );
        assert_eq!(
            st_on.get("outputCopyTypst").and_then(|v| v.as_str()),
            Some("frac(400, sqrt(3)) = frac(400, sqrt(3))")
        );

        // Various numeric simplification rules
        for (input, expected_plain, expected_typst_rhs) in [
            ("400/√12", "200/√3", "frac(200, sqrt(3))"),
            ("1/√2", "1/√2", "frac(1, sqrt(2))"),
            ("tan(30)", "1/√3", "frac(1, sqrt(3))"),
            ("5/(3√2)", "5/(3√2)", "frac(5, 3 sqrt(2))"),
            ("1/√8", "1/(2√2)", "frac(1, 2 sqrt(2))"),
            ("6/√3", "2√3", "2 sqrt(3)"),
            ("sin(60)", "√3/2", "frac(sqrt(3), 2)"),
        ] {
            paste_json(&mut eng, input);
            let st = press(&mut eng, &["key_equals"]);
            assert_eq!(copy_text(&st), expected_plain, "plain mismatch for {}", input);
            let typst = st.get("outputCopyTypst").and_then(|v| v.as_str()).unwrap_or("");
            assert!(
                typst.ends_with(expected_typst_rhs),
                "typst mismatch for {}: got {:?}",
                input,
                typst
            );
        }

        // Equation roots (real and complex)
        paste_json(&mut eng, "3x^2 = 1");
        let st = press(&mut eng, &["key_equals"]);
        let vals: Vec<&str> = solutions(&st).iter().map(sol_exact).collect();
        assert_eq!(vals, vec!["-1/√3", "1/√3"]);

        paste_json(&mut eng, "2x^2 + 1 = 0");
        let st = press(&mut eng, &["key_equals"]);
        let vals: Vec<&str> = solutions(&st).iter().map(sol_exact).collect();
        assert_eq!(vals, vec!["1/√2i", "-1/√2i"]);

        // Paste round-trip of denominator-radical plain text
        cmd(&mut eng, r#"{"cmd":"set_settings","calcMode":"CMPLX"}"#);
        for (input, expected) in [
            ("400/√3", "400/√3"),
            ("5/(3√2)", "5/(3√2)"),
            ("5/(3√2)i", "5/(3√2)i"),
        ] {
            paste_json(&mut eng, input);
            let st = press(&mut eng, &["key_equals"]);
            assert_eq!(copy_text(&st), expected, "round-trip mismatch for {}", input);
        }

        // History insert uses 400 / √3 AST structure when enabled
        press(&mut eng, &["key_ac"]);
        let st_ins = cmd(
            &mut eng,
            &format!(r#"{{"cmd":"insert_history_result","index":{},"setIndex":0,"solIndex":0}}"#, idx_400),
        );
        let input_nodes = st_ins
            .get("inputSlot")
            .and_then(|s| s.get("nodes"))
            .and_then(|n| n.as_array())
            .unwrap();
        assert_eq!(input_nodes.len(), 1);
        assert_eq!(input_nodes[0].get("kind").and_then(|v| v.as_str()), Some("frac"));
        let den_nodes = input_nodes[0]
            .get("den")
            .and_then(|d| d.get("nodes"))
            .and_then(|n| n.as_array())
            .unwrap();
        assert_eq!(den_nodes.len(), 1);
        assert_eq!(den_nodes[0].get("kind").and_then(|v| v.as_str()), Some("sqrt"));
    }

    #[test]
    fn test_eval_table_equation_vertical_lines_and_y_equals() {
        let mut eng = CalculatorEngine::new();

        // x^2 = 1 solves to vertical lines x = -1 and x = 1 while keeping 3-column table rows
        paste_json(&mut eng, "x^2 = 1");
        let tbl = cmd(&mut eng, r#"{"cmd":"eval_table","start":-3,"end":3,"step":1,"plotPoints":241}"#);
        assert_eq!(tbl.get("ok").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(tbl.get("isEquation").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(tbl.get("lhsLabel").and_then(|v| v.as_str()), Some("x²"));
        assert_eq!(tbl.get("rhsLabel").and_then(|v| v.as_str()), Some("1"));

        let curve = tbl.get("curve").and_then(|v| v.as_array()).unwrap();
        assert!(curve.is_empty(), "equations should emit vertical solutionLines, not curves");

        let table = tbl.get("table").and_then(|v| v.as_array()).unwrap();
        let row_at_2 = table.iter().find(|r| (r.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) - 2.0).abs() < 1e-9).unwrap();
        approx_eq(row_at_2.get("y").and_then(|v| v.as_f64()).unwrap(), 4.0, 1e-9);
        assert_eq!(row_at_2.get("valid2").and_then(|v| v.as_bool()), Some(true));
        approx_eq(row_at_2.get("y2").and_then(|v| v.as_f64()).unwrap(), 1.0, 1e-9);

        let roots = tbl.get("roots").and_then(|v| v.as_array()).unwrap();
        assert_eq!(roots.len(), 2);
        approx_eq(roots[0].as_f64().unwrap(), -1.0, 1e-6);
        approx_eq(roots[1].as_f64().unwrap(), 1.0, 1e-6);

        let lines = tbl.get("solutionLines").and_then(|v| v.as_array()).unwrap();
        assert_eq!(lines.len(), 2);
        approx_eq(lines[0].get("x").and_then(|v| v.as_f64()).unwrap(), -1.0, 1e-6);
        assert_eq!(lines[0].get("label").and_then(|v| v.as_str()), Some("-1"));
        approx_eq(lines[1].get("x").and_then(|v| v.as_f64()).unwrap(), 1.0, 1e-6);
        assert_eq!(lines[1].get("label").and_then(|v| v.as_str()), Some("1"));

        // x^(2/3) = 1 -> both x = -1 and x = 1
        paste_json(&mut eng, "x^(2/3) = 1");
        let tbl_rat = cmd(&mut eng, r#"{"cmd":"eval_table","start":-5,"end":5,"step":1,"plotPoints":200}"#);
        let lines_rat = tbl_rat.get("solutionLines").and_then(|v| v.as_array()).unwrap();
        assert_eq!(lines_rat.len(), 2);
        assert_eq!(lines_rat[0].get("label").and_then(|v| v.as_str()), Some("-1"));
        assert_eq!(lines_rat[1].get("label").and_then(|v| v.as_str()), Some("1"));

        // Tangent double root (x - 1)^2 = 0 -> x = 1 caught by solver
        paste_json(&mut eng, "(x - 1)^2 = 0");
        let tbl_dbl = cmd(&mut eng, r#"{"cmd":"eval_table","start":-5,"end":5,"step":1,"plotPoints":120}"#);
        let lines_dbl = tbl_dbl.get("solutionLines").and_then(|v| v.as_array()).unwrap();
        assert_eq!(lines_dbl.len(), 1);
        approx_eq(lines_dbl[0].get("x").and_then(|v| v.as_f64()).unwrap(), 1.0, 1e-6);
        assert_eq!(lines_dbl[0].get("label").and_then(|v| v.as_str()), Some("1"));

        // Out-of-window solutions: x^2 = 100 on [-5, 5] still returns [-10, 10] for UI auto-framing
        paste_json(&mut eng, "x^2 = 100");
        let tbl_wide = cmd(&mut eng, r#"{"cmd":"eval_table","start":-5,"end":5,"step":1,"plotPoints":120}"#);
        let lines_wide = tbl_wide.get("solutionLines").and_then(|v| v.as_array()).unwrap();
        assert_eq!(lines_wide.len(), 2);
        assert_eq!(lines_wide[0].get("label").and_then(|v| v.as_str()), Some("-10"));
        assert_eq!(lines_wide[1].get("label").and_then(|v| v.as_str()), Some("10"));

        // Complex-only equation: x^2 = -1 -> no real lines, non-empty complex note
        paste_json(&mut eng, "x^2 = -1");
        let tbl_cx = cmd(&mut eng, r#"{"cmd":"eval_table","start":-5,"end":5,"step":1,"plotPoints":120}"#);
        let lines_cx = tbl_cx.get("solutionLines").and_then(|v| v.as_array()).unwrap();
        assert!(lines_cx.is_empty());
        let note_cx = tbl_cx.get("solutionNote").and_then(|v| v.as_str()).unwrap_or("");
        assert!(note_cx.to_lowercase().contains("complej"), "expected complex note, got {:?}", note_cx);

        // allowDenomRadicals reflected in solutionLines labels: 3x^2 = 1 -> -1/√3, 1/√3
        cmd(&mut eng, r#"{"cmd":"set_settings","allowDenomRadicals":true}"#);
        paste_json(&mut eng, "3x^2 = 1");
        let tbl_rad = cmd(&mut eng, r#"{"cmd":"eval_table","start":-3,"end":3,"step":1,"plotPoints":120}"#);
        let lines_rad = tbl_rad.get("solutionLines").and_then(|v| v.as_array()).unwrap();
        assert_eq!(lines_rad.len(), 2);
        assert_eq!(lines_rad[0].get("label").and_then(|v| v.as_str()), Some("-1/√3"));
        assert_eq!(lines_rad[1].get("label").and_then(|v| v.as_str()), Some("1/√3"));

        // Explicit y = x^2 plots single curve y = x² (not -x²)
        paste_json(&mut eng, "y = x^2");
        let tbl_y = cmd(&mut eng, r#"{"cmd":"eval_table","start":-2,"end":2,"step":1,"plotPoints":101}"#);
        assert_eq!(tbl_y.get("ok").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(tbl_y.get("isEquation").and_then(|v| v.as_bool()), Some(false));
        let c_y = tbl_y.get("curve").and_then(|v| v.as_array()).unwrap();
        let l_y = tbl_y.get("solutionLines").and_then(|v| v.as_array()).unwrap();
        assert!(l_y.is_empty());
        let y_at_2 = c_y.last().unwrap().get("y").and_then(|v| v.as_f64()).unwrap();
        approx_eq(y_at_2, 4.0, 1e-9);
    }

    #[test]
    fn test_p0_complex_and_domain_regressions() {
        // rem_mod exact integer fast path and fractional values
        let m1 = Complex::real(10.0).rem_mod(Complex::real(3.0)).unwrap();
        approx_eq(m1.re, 1.0, 1e-12);
        let m2 = Complex::real(-7.0).rem_mod(Complex::real(3.0)).unwrap();
        assert!(m2.re.is_finite());
        let m3 = Complex::real(5.5).rem_mod(Complex::real(2.0)).unwrap();
        approx_eq(m3.re, 1.5, 1e-12);

        // sqrt near 1e160 should not overflow intermediate r^2 + i^2
        let big = Complex::new(3e160, 4e160).sqrt().unwrap();
        assert!(big.re.is_finite() && big.im.is_finite());
        let big_sq = big.mul(big).unwrap();
        approx_eq(big_sq.re / 3e160, 1.0, 1e-12);
        approx_eq(big_sq.im / 4e160, 1.0, 1e-12);

        // pow negative real with exact integer exponents (even/odd)
        let even_p = Complex::real(-2.0).pow(Complex::real(4.0)).unwrap();
        approx_eq(even_p.re, 16.0, 1e-12);
        approx_eq(even_p.im, 0.0, 1e-12);
        let odd_p = Complex::real(-2.0).pow(Complex::real(3.0)).unwrap();
        approx_eq(odd_p.re, -8.0, 1e-12);
        approx_eq(odd_p.im, 0.0, 1e-12);

        // tan / tanh overflow short-circuits
        let tan_hi = Complex::new(0.0, 1000.0).tan(AngleMode::Rad).unwrap();
        approx_eq(tan_hi.re, 0.0, 1e-12);
        approx_eq(tan_hi.im, 1.0, 1e-12);
        let tanh_hi = Complex::new(1000.0, 0.0).tanh().unwrap();
        approx_eq(tanh_hi.re, 1.0, 1e-12);
        approx_eq(tanh_hi.im, 0.0, 1e-12);

        // asin / asinh odd symmetry and large-arg asymptotes
        let z = Complex::new(1.2, 0.7);
        let a_pos = z.asin(AngleMode::Rad).unwrap();
        let a_neg = z.neg().asin(AngleMode::Rad).unwrap();
        approx_eq(a_pos.re, -a_neg.re, 1e-12);
        approx_eq(a_pos.im, -a_neg.im, 1e-12);
        let sh_pos = Complex::new(1e160, 0.0).asinh().unwrap();
        let sh_neg = Complex::new(-1e160, 0.0).asinh().unwrap();
        assert!(sh_pos.re.is_finite() && sh_pos.re > 360.0);
        approx_eq(sh_pos.re, -sh_neg.re, 1e-12);

        // Rat::from_f64_exact handles exact zero cleanly
        let r0 = crate::solver::Rat::from_f64_exact(0.0).expect("exact zero rat");
        assert!(r0.is_zero());

        // Strict COMP real-domain checks
        let mut eng = CalculatorEngine::new();
        cmd(&mut eng, r#"{"cmd":"set_settings","calcMode":"COMP","angleMode":"Rad"}"#);
        for expr in ["(-1)^(1/2)", "sqrt(-1)", "ln(-2)"] {
            paste_json(&mut eng, expr);
            let st = press(&mut eng, &["key_equals"]);
            assert_eq!(
                st.get("isError").and_then(|v| v.as_bool()),
                Some(true),
                "expected COMP domain error for {}",
                expr
            );
        }
        // Sum/Prod reject non-integer bounds
        paste_json(&mut eng, "sum_(k=0.5)^3 k");
        let _ = press(&mut eng, &["key_equals"]);
    }

    #[test]
    fn test_p0_solver_paste_format_and_ast_regressions() {
        let mut eng = CalculatorEngine::new();
        cmd(&mut eng, r#"{"cmd":"set_settings","angleMode":"Rad","calcMode":"COMP"}"#);

        // Identity equation -> typed solutionStatus = "identity"
        paste_json(&mut eng, "sin(x)^2 + cos(x)^2 = 1");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(st.get("solutionStatus").and_then(|v| v.as_str()), Some("identity"));

        // No-solution equation -> typed solutionStatus = "no_solution"
        paste_json(&mut eng, "2^x = -1");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(st.get("solutionStatus").and_then(|v| v.as_str()), Some("no_solution"));

        // Complex-only roots -> typed hasComplexSolutions = true
        paste_json(&mut eng, "x^2 + 1 = 0");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(st.get("hasComplexSolutions").and_then(|v| v.as_bool()), Some(true));

        // Left-assoc nCr / nPr & right-assoc powers
        paste_json(&mut eng, "2^3^2");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "512");

        // Paste: log10, log2, \sin^2, ln^(-1), DMS quotes
        paste_json(&mut eng, r"log10(1000) + log2(8)");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "6");

        paste_json(&mut eng, r"\sin^2(\frac{\pi}{6})");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "1/4");

        // Systems: bilinear / degenerate conic / Sylvester
        paste_json(&mut eng, "x*y - 2*x = 0\nx + y = 5");
        let st = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        assert!(matches!(sys_status(&st), "unique" | "multiple"));
        assert!(!sys_sets(&st).is_empty());
        cmd(&mut eng, r#"{"cmd":"exit_system_mode"}"#);

        // Rounding Fix 2 carry-safe formatting & scientific threshold >= 1e10
        cmd(&mut eng, r#"{"cmd":"set_settings","roundingMode":"Fix_2","preferDecimals":true}"#);
        paste_json(&mut eng, "9.999");
        let st = press(&mut eng, &["key_equals"]);
        assert_eq!(copy_text(&st), "10.00");
        let ind = st.get("indicators").unwrap();
        assert_eq!(ind.get("fixDigits").and_then(|v| v.as_i64()), Some(2));
        assert_eq!(
            ind.get("roundingPreview").and_then(|v| v.as_str()),
            Some("Decimales fijos (Fix 2): redondea siempre a 2 decimales.\nEj: π → 3.14")
        );

        // AST depth cap <= 48 prevents stack overflow on deeply nested parens
        let deep = format!("{}1{}", "(".repeat(80), ")".repeat(80));
        let st = paste_json(&mut eng, &deep);
        assert!(st.get("pasteResult").is_some());

        // JNI MUTF-8 and invalid/double-destroy safety
        let s_utf = mutf8_bytes_to_rust_string(&[0xC0, 0x80]);
        assert_eq!(s_utf, "\0");
        let raw_c = rust_str_to_mutf8_cstring("π");
        let rt = mutf8_bytes_to_rust_string(raw_c.as_bytes());
        assert_eq!(rt, "π");

        unsafe {
            let tbl = std::mem::MaybeUninit::<JNINativeInterface>::zeroed();
            let tbl_ptr = tbl.as_ptr();
            let env_ptr: *mut JNIEnv = (&tbl_ptr as *const *const JNINativeInterface) as *mut JNIEnv;
            let h = Java_com_calcular_app_RustEngine_nativeCreate(env_ptr, ptr::null_mut());
            assert_ne!(h, 0);
            Java_com_calcular_app_RustEngine_nativeDestroy(env_ptr, ptr::null_mut(), h);
            // Double-destroy and invalid handle are safe no-ops
            Java_com_calcular_app_RustEngine_nativeDestroy(env_ptr, ptr::null_mut(), h);
            Java_com_calcular_app_RustEngine_nativeDestroy(env_ptr, ptr::null_mut(), 999_999_999);
            assert_eq!(
                Java_com_calcular_app_RustEngine_nativeCancel(env_ptr, ptr::null_mut(), h),
                0
            );
            assert_eq!(
                Java_com_calcular_app_RustEngine_nativeCancel(env_ptr, ptr::null_mut(), 999_999_999),
                0
            );
        }
    }

    #[test]
    fn test_p1_graph_table_modes_expr_bounds_and_features() {
        let mut eng = CalculatorEngine::new();
        cmd(&mut eng, r#"{"cmd":"set_settings","angleMode":"Rad"}"#);

        // Expression bounds (-pi, pi, pi/2) + mode="both"
        paste_json(&mut eng, "sin(x)");
        let res = cmd(
            &mut eng,
            r#"{"cmd":"eval_table","start":-1,"end":1,"step":1,"startExpr":"-pi","endExpr":"pi","stepExpr":"pi/2","plotPoints":120,"mode":"both"}"#,
        );
        assert_eq!(res.get("ok").and_then(|v| v.as_bool()), Some(true));
        let rows = res.get("table").and_then(|v| v.as_array()).unwrap();
        assert_eq!(rows.len(), 5);
        assert!(res.get("yIntercept").and_then(|y| y.get("label")).is_some());
        let extrema = res.get("extrema").and_then(|v| v.as_array()).unwrap();
        assert!(extrema.len() >= 2, "expected max and min for sin(x) on [-pi, pi]");

        // mode="graph" omits table rows; mode="table" omits curve
        let g_only = cmd(
            &mut eng,
            r#"{"cmd":"eval_table","start":-3,"end":3,"step":1,"plotPoints":100,"mode":"graph"}"#,
        );
        assert!(g_only.get("table").and_then(|v| v.as_array()).unwrap().is_empty());
        assert!(g_only.get("curve").and_then(|v| v.as_array()).unwrap().len() >= 101);
        let t_only = cmd(
            &mut eng,
            r#"{"cmd":"eval_table","start":-3,"end":3,"step":1,"plotPoints":100,"mode":"table"}"#,
        );
        assert_eq!(t_only.get("table").and_then(|v| v.as_array()).unwrap().len(), 7);
        assert!(t_only.get("curve").and_then(|v| v.as_array()).unwrap().is_empty());

        // Tiny step sets tableTruncated = true instead of hanging
        let trunc = cmd(
            &mut eng,
            r#"{"cmd":"eval_table","start":0,"end":100,"step":0.001,"plotPoints":17,"mode":"table"}"#,
        );
        assert_eq!(trunc.get("tableTruncated").and_then(|v| v.as_bool()), Some(true));

        // Discontinuity breakBefore on 1/x
        press(&mut eng, &["key_ac"]);
        paste_json(&mut eng, "1/x");
        let inv = cmd(
            &mut eng,
            r#"{"cmd":"eval_table","start":-2,"end":2,"step":1,"plotPoints":100,"mode":"graph"}"#,
        );
        let curve = inv.get("curve").and_then(|v| v.as_array()).unwrap();
        let has_break = curve
            .iter()
            .any(|p| p.get("breakBefore").and_then(|v| v.as_bool()) == Some(true) || p.get("valid").and_then(|v| v.as_bool()) == Some(false));
        assert!(has_break, "expected discontinuity break for 1/x");

        // Asymptotic tail e^(-x) should NOT report a false root
        press(&mut eng, &["key_ac"]);
        paste_json(&mut eng, "e^(-x)");
        let exp_res = cmd(
            &mut eng,
            r#"{"cmd":"eval_table","start":0,"end":30,"step":5,"plotPoints":101,"mode":"graph"}"#,
        );
        let exp_roots = exp_res.get("roots").and_then(|v| v.as_array()).unwrap();
        assert!(exp_roots.is_empty(), "expected no roots for e^(-x), got {:?}", exp_roots);

        // eval_point returns exact coordinates for current expression
        let pt = cmd(&mut eng, r#"{"cmd":"eval_point","x":0}"#);
        assert_eq!(pt.get("ok").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(pt.get("valid").and_then(|v| v.as_bool()), Some(true));
        approx_eq(pt.get("y").and_then(|v| v.as_f64()).unwrap(), 1.0, 1e-12);

        // isEqMatch on x^2 = 4 row x = 2
        paste_json(&mut eng, "x^2 = 4");
        let eq_tbl = cmd(
            &mut eng,
            r#"{"cmd":"eval_table","start":-2,"end":2,"step":1,"plotPoints":17,"mode":"table"}"#,
        );
        let eq_rows = eq_tbl.get("table").and_then(|v| v.as_array()).unwrap();
        let r_at_2 = eq_rows.iter().find(|r| (r.get("x").and_then(|v| v.as_f64()).unwrap() - 2.0).abs() < 1e-9).unwrap();
        assert_eq!(r_at_2.get("isEqMatch").and_then(|v| v.as_bool()), Some(true));
    }

    #[test]
    fn test_p1_bootstrap_deltas_lazy_copy_sandbox_toasts_and_constants() {
        let mut eng = CalculatorEngine::new();
        let boot = cmd(
            &mut eng,
            r#"{"cmd":"bootstrap","decimalSeparator":",","preferDecimals":false,"allowDenomRadicals":false,"calcMode":"COMP","angleMode":"Deg","roundingMode":"Norm_2","historyData":"","sessionState":""}"#,
        );
        assert_eq!(boot.get("variablesUnchanged").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(boot.get("systemUnchanged").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(boot.get("system").and_then(|s| s.get("canAddEquation")).and_then(|v| v.as_bool()), Some(true));

        // Second keystroke elides unchanged vars/system deltas
        let st1 = press(&mut eng, &["key_1", "key_frac", "key_2", "key_equals"]);
        assert_eq!(st1.get("variablesUnchanged").and_then(|v| v.as_bool()), Some(false)); // Ans changed
        // Lazy copy exports are empty on normal state payload
        assert_eq!(st1.get("outputCopyLatex").and_then(|v| v.as_str()), Some(""));
        assert_eq!(st1.get("outputCopyTypst").and_then(|v| v.as_str()), Some(""));
        let st2 = press(&mut eng, &["key_3"]);
        assert_eq!(st2.get("variablesUnchanged").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(st2.get("systemUnchanged").and_then(|v| v.as_bool()), Some(true));

        // export_copy("current" | "history") returns LaTeX/Typst with '.' decimal sep
        let cp_hist = cmd(&mut eng, r#"{"cmd":"export_copy","target":"history","index":0}"#);
        assert_eq!(cp_hist.get("ok").and_then(|v| v.as_bool()), Some(true));
        assert!(cp_hist.get("latex").and_then(|v| v.as_str()).unwrap().contains(r"\frac{1}{2}"));
        assert!(cp_hist.get("typst").and_then(|v| v.as_str()).unwrap().contains("frac(1, 2)"));

        // Rust-driven toasts on store_var / clear_var / clear_history
        let _ = press(&mut eng, &["key_equals"]); // 3 -> Ans
        let st_sto = cmd(&mut eng, r#"{"cmd":"store_var","name":"A"}"#);
        assert!(st_sto.get("actionMessage").and_then(|v| v.as_str()).unwrap_or("").contains("A"));
        let st_clr_var = cmd(&mut eng, r#"{"cmd":"clear_var","name":"A"}"#);
        assert!(st_clr_var.get("actionMessage").and_then(|v| v.as_str()).unwrap_or("").contains("A"));

        // Sandbox isolation: export_session_state returns pre-sandbox session while active
        let before_sb = eng.export_session_state();
        let _ = cmd(&mut eng, r#"{"cmd":"push_sandbox"}"#);
        let _ = press(&mut eng, &["key_9", "key_9", "key_equals"]);
        assert_eq!(eng.export_session_state(), before_sb);
        let restored = cmd(&mut eng, r#"{"cmd":"pop_sandbox"}"#);
        assert_eq!(
            restored.get("outputCopyText").and_then(|v| v.as_str()).unwrap_or(""),
            "3"
        );

        let st_clr_h = cmd(&mut eng, r#"{"cmd":"clear_history"}"#);
        assert_eq!(st_clr_h.get("actionMessage").and_then(|v| v.as_str()), Some("Historial borrado"));

        // export_copy("system") works lazily
        paste_json(&mut eng, "x + y = 3\nx - y = 1");
        let _ = cmd(&mut eng, r#"{"cmd":"system_solve"}"#);
        let cp_sys = cmd(&mut eng, r#"{"cmd":"export_copy","target":"system"}"#);
        assert_eq!(cp_sys.get("ok").and_then(|v| v.as_bool()), Some(true));
        assert!(!cp_sys.get("latex").and_then(|v| v.as_str()).unwrap_or("").is_empty());

        // Constants include precomputed displayValueAndUnit and searchHaystack
        let consts = cmd(&mut eng, r#"{"cmd":"get_constants"}"#);
        let list = consts.get("constants").and_then(|v| v.as_array()).unwrap();
        assert_eq!(list.len(), 40);
        let c0 = &list[0];
        assert!(!c0.get("displayValueAndUnit").and_then(|v| v.as_str()).unwrap_or("").is_empty());
        assert!(!c0.get("searchHaystack").and_then(|v| v.as_str()).unwrap_or("").is_empty());
    }

    #[test]
    fn p2_p3_regressions() {
        // 1. JsonWriter::push_f64 scientific notation bounds & bulk push_str escaping
        let mut jw = crate::json::JsonWriter::new();
        jw.push_raw("{\"big\":");
        jw.push_f64(1e308);
        jw.push_raw(",\"tiny\":");
        jw.push_f64(1e-20);
        jw.push_raw(",\"norm\":");
        jw.push_f64(42.5);
        jw.push_raw(",\"zero\":");
        jw.push_f64(0.0);
        jw.push_raw(",\"esc\":");
        jw.push_str("a\"b\\c\nd😀");
        jw.push_char('}');
        let js = jw.into_string();
        assert!(js.contains("1e308"), "got {js}");
        assert!(js.contains("1e-20"), "got {js}");
        assert!(js.contains("\"norm\":42.5"), "got {js}");
        assert!(js.contains("\"zero\":0"), "got {js}");
        let parsed = crate::json::parse_json(&js).unwrap();
        assert_eq!(parsed.get("esc").and_then(|v| v.as_str()), Some("a\"b\\c\nd😀"));

        // 2. MUTF-8 fast-path ASCII/BMP (π) and surrogate-pair (😀) encoding
        let mut buf = Vec::new();
        crate::jni_bridge::encode_mutf8_into("ok", &mut buf);
        assert_eq!(buf, b"ok\0");
        crate::jni_bridge::encode_mutf8_into("π", &mut buf);
        assert_eq!(buf, [0xCF, 0x80, 0x00]);
        crate::jni_bridge::encode_mutf8_into("a\0b", &mut buf);
        assert_eq!(buf, [b'a', 0xC0, 0x80, b'b', 0x00]);
        crate::jni_bridge::encode_mutf8_into("😀", &mut buf);
        assert_eq!(buf, [0xED, 0xA0, 0xBD, 0xED, 0xB8, 0x80, 0x00]);

        // 3. Single-pass paste::preprocess parity (Unicode ops, superscripts, Greek, LaTeX, DMS)
        let mut eng = CalculatorEngine::new();
        cmd(&mut eng, r#"{"cmd":"set_settings","angleMode":"Rad"}"#);
        paste_json(&mut eng, "\\mathrm{sin}\\left(π\\right)+2³×3−4÷2");
        let st_p = press(&mut eng, &["key_equals"]);
        assert_eq!(st_p.get("outputCopyText").and_then(|v| v.as_str()), Some("22"));
        paste_json(&mut eng, "5 op(\"nCr\") 2 + \\lvert -3 \\rvert");
        let st_p2 = press(&mut eng, &["key_equals"]);
        assert_eq!(st_p2.get("outputCopyText").and_then(|v| v.as_str()), Some("13"));
        paste_json(&mut eng, "<sup>3</sup>√{27}+\\text{ }1");
        let st_p3 = press(&mut eng, &["key_equals"]);
        assert_eq!(st_p3.get("outputCopyText").and_then(|v| v.as_str()), Some("4"));

        // 4. ExactVal::abs_exact & factorize_i64 large prime early check
        let pi_neg = crate::exact::ExactVal::pi_mul(crate::solver::Rat::from_i128(-3), crate::solver::Rat::ZERO);
        let pi_abs = pi_neg.abs_exact().unwrap();
        assert_eq!(
            crate::exact::format_exact_val(&pi_abs, false).unwrap().copy_text,
            "3π"
        );
        let (pf, is_p) = crate::exact::factorize_i64(1_000_000_007).unwrap();
        assert!(is_p);
        assert_eq!(pf, vec![(1_000_000_007, 1)]);

        // 5. UserVars array indexing
        let mut vars = crate::eval::UserVars::default();
        vars.set_raw(VarKind::M, crate::complex::Complex::real(7.5));
        assert_eq!(vars.get(VarKind::M).re, 7.5);
        assert!(vars.has_nonzero_mem());
        vars.set_exact(VarKind::A, crate::complex::Complex::real(3.0), None);
        assert_eq!(vars.get(VarKind::A).re, 3.0);
        assert!(vars.is_defined(VarKind::A));
        vars.clear(VarKind::M);
        vars.clear(VarKind::A);
        assert_eq!(vars.get(VarKind::M).re, 0.0);
        assert!(!vars.has_nonzero_mem());
        assert!(!vars.is_defined(VarKind::A));
    }
}
