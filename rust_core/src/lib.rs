//! CalculaR v3.0 Pure-Rust Mathematical Engine, 2D Expression Editor,
//! Symbolic & Numerical Equation/Systems Solver, and JNI Bridge.
//!
//! Zero external crate dependencies (`std` only) for fast offline Android cross-compilation.

pub mod ast;
pub mod complex;
pub mod constants;
pub mod engine;
pub mod eval;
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
    use std::time::Instant;

    use crate::constants::PHYSICAL_CONSTANTS;
    use crate::engine::{CalculatorEngine, MAX_HISTORY};
    use crate::jni_bridge::{
        jboolean, jstring, mutf8_bytes_to_rust_string, rust_str_to_mutf8_cstring, JNIEnv,
        JNINativeInterface, Java_com_calcular_app_RustEngine_nativeCreate,
        Java_com_calcular_app_RustEngine_nativeDestroy,
        Java_com_calcular_app_RustEngine_nativeDispatchCommand,
        Java_com_calcular_app_RustEngine_nativeHandleKey,
        Java_com_calcular_app_RustEngine_nativeSetCursor,
    };
    use crate::json::{parse_json, JsonValue};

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
        assert_eq!(st.get("isFractionOutput").and_then(|v| v.as_bool()), Some(false));
        assert!(copy_text(&st).starts_with("1.414213562"));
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
        let val: f64 = copy_text(&st).parse().unwrap();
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

        // S⇔D in complex decimal mode emits newline node between real and imaginary parts
        let st = cmd(&mut eng, r#"{"cmd":"toggle_sd"}"#);
        let has_newline = st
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

        // SHIFT + toggle_eng (without dir) decreases exp and clears shift!
        press(&mut eng, &["key_shift"]);
        let st = cmd(&mut eng, r#"{"cmd":"toggle_eng"}"#);
        assert_eq!(copy_text(&st), "1234×10^0");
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

        // SHIFT + AC does NOT turn off the app in v3.0
        let st = press(&mut eng2, &["key_shift", "key_ac"]);
        assert_eq!(st.get("isOff").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(st.get("action").and_then(|v| v.as_str()), Some("none"));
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
        let res = cmd(&mut eng, r#"{"cmd":"solve_system","size":2,"matrix":[["2","1","5"],["1","-1","1"]]}"#);
        assert_eq!(res.get("status").and_then(|v| v.as_str()), Some("unique"));
        let sols = solutions(&res);
        assert_eq!(sols.len(), 2);
        assert_eq!(sol_label(&sols[0]), "x");
        assert_eq!(sol_exact(&sols[0]), "2");
        assert_eq!(sol_label(&sols[1]), "y");
        assert_eq!(sol_exact(&sols[1]), "1");

        // 2x2 with fraction cells: (1/2)x + (1/3)y = 1, x - y = 1/2 -> x = 7/5, y = 9/10
        let res = cmd(&mut eng, r#"{"cmd":"solve_system","size":2,"matrix":[["1/2","1/3","1"],["1","-1","1/2"]]}"#);
        assert_eq!(res.get("status").and_then(|v| v.as_str()), Some("unique"));
        let sols = solutions(&res);
        assert_eq!(sol_exact(&sols[0]), "7/5");
        assert_eq!(sol_dec(&sols[0]), "1.4");
        assert_eq!(sol_exact(&sols[1]), "9/10");
        assert_eq!(sol_dec(&sols[1]), "0.9");

        // 3x3 exact fractions: x + y + z = 6, 2x - y + z = 3, x + 2y - z = 2 -> x=1, y=2, z=3
        let res = cmd(
            &mut eng,
            r#"{"cmd":"solve_system","size":3,"matrix":[["1","1","1","6"],["2","-1","1","3"],["1","2","-1","2"]]}"#,
        );
        assert_eq!(res.get("status").and_then(|v| v.as_str()), Some("unique"));
        let sols = solutions(&res);
        assert_eq!(sols.len(), 3);
        assert_eq!(sol_exact(&sols[0]), "1");
        assert_eq!(sol_exact(&sols[1]), "2");
        assert_eq!(sol_exact(&sols[2]), "3");

        // 4x4 exact fractions (including empty string = "0" and comma decimal "1,5")
        let res = cmd(
            &mut eng,
            r#"{"cmd":"solve_system","size":4,"matrix":[["2","1","","","5"],["","3","1","","11"],["","","4","1","16"],["1","","","-2","-5"]]}"#,
        );
        assert_eq!(res.get("status").and_then(|v| v.as_str()), Some("unique"));
        let sols = solutions(&res);
        assert_eq!(sols.len(), 4);
        assert_eq!(sol_label(&sols[3]), "w");
        // Check exact solution satisfies row 0..3: 2x+y=5, 3y+z=11, 4z+w=16, x-2w=-5
        let x: f64 = sol_dec(&sols[0]).parse().unwrap();
        let y: f64 = sol_dec(&sols[1]).parse().unwrap();
        let z: f64 = sol_dec(&sols[2]).parse().unwrap();
        let w: f64 = sol_dec(&sols[3]).parse().unwrap();
        approx_eq(2.0 * x + y, 5.0, 1e-8);
        approx_eq(3.0 * y + z, 11.0, 1e-8);
        approx_eq(4.0 * z + w, 16.0, 1e-8);
        approx_eq(x - 2.0 * w, -5.0, 1e-8);

        // Inconsistent system: x + y = 2, 2x + 2y = 5
        let res = cmd(&mut eng, r#"{"cmd":"solve_system","size":2,"matrix":[["1","1","2"],["2","2","5"]]}"#);
        assert_eq!(res.get("status").and_then(|v| v.as_str()), Some("inconsistent"));
        assert_eq!(res.get("message").and_then(|v| v.as_str()), Some("Sin solución (sistema incompatible)"));

        // Infinite solutions: x + y = 2, 2x + 2y = 4
        let res = cmd(&mut eng, r#"{"cmd":"solve_system","size":2,"matrix":[["1","1","2"],["2","2","4"]]}"#);
        assert_eq!(res.get("status").and_then(|v| v.as_str()), Some("infinite"));
        assert_eq!(res.get("message").and_then(|v| v.as_str()), Some("Infinitas soluciones (sistema indeterminado)"));

        // Irrational coefficients (f64 fallback): πx + y = π + 2, x - √2 y = 1 - 2√2 -> x = 1, y = 2
        let res = cmd(
            &mut eng,
            r#"{"cmd":"solve_system","size":2,"matrix":[["π","1","π+2"],["1","-√2","1-2√2"]]}"#,
        );
        assert_eq!(res.get("status").and_then(|v| v.as_str()), Some("unique"));
        let sols = solutions(&res);
        assert_eq!(sol_dec(&sols[0]), "1");
        assert_eq!(sol_dec(&sols[1]), "2");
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
                let res = Java_com_calcular_app_RustEngine_nativeHandleKey(env_ptr, ptr::null_mut(), handle, ks);
                drop(Box::from_raw(ks as *mut CString));
                parse_json(&take_str(res)).unwrap()
            };

            send_key("key_2");
            send_key("key_pow10");
            send_key("key_3");
            let st = send_key("key_equals");
            assert_eq!(copy_text(&st), "2000");

            let res_cur = Java_com_calcular_app_RustEngine_nativeSetCursor(env_ptr, ptr::null_mut(), handle, 1, 1);
            let st_cur = parse_json(&take_str(res_cur)).unwrap();
            assert_eq!(st_cur.get("cursor").and_then(|c| c.get("slotId")).and_then(|v| v.as_i64()), Some(1));

            let cmd_s = Box::into_raw(Box::new(rust_str_to_mutf8_cstring(r#"{"cmd":"cycle_angle_mode"}"#))) as jstring;
            let res_cmd = Java_com_calcular_app_RustEngine_nativeDispatchCommand(env_ptr, ptr::null_mut(), handle, cmd_s);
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
        paste_json(&mut eng, "3,14159");
        let st = press(&mut eng, &["key_equals"]);
        approx_eq(copy_text(&st).parse::<f64>().unwrap_or(0.0), 3.14159, 1e-5);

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
        assert!(lx.contains(r"{x + 1}^{2}"), "latex: {}", lx);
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
}
