//! Output formatting engine: continued-fraction (`S⇔D`), `Fix 0..9`, `Norm 1/2`,
//! `ENG` (with `Pow10` superscripts), sexagesimal (`° ′ ″`), complex output
//! (with `newline` for multi-line decimal complex), and clean `outputCopyText`.

use crate::complex::Complex;
use crate::json::JsonWriter;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoundingMode {
    Norm1,
    Norm2,
    Fix(u8), // 0..=9
}

impl RoundingMode {
    pub fn as_str(self) -> &'static str {
        match self {
            RoundingMode::Norm1 => "Norm_1",
            RoundingMode::Norm2 => "Norm_2",
            RoundingMode::Fix(0) => "Fix_0",
            RoundingMode::Fix(1) => "Fix_1",
            RoundingMode::Fix(2) => "Fix_2",
            RoundingMode::Fix(3) => "Fix_3",
            RoundingMode::Fix(4) => "Fix_4",
            RoundingMode::Fix(5) => "Fix_5",
            RoundingMode::Fix(6) => "Fix_6",
            RoundingMode::Fix(7) => "Fix_7",
            RoundingMode::Fix(8) => "Fix_8",
            RoundingMode::Fix(_) => "Fix_9",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "Norm_1" => Some(RoundingMode::Norm1),
            "Norm_2" => Some(RoundingMode::Norm2),
            "Fix_0" => Some(RoundingMode::Fix(0)),
            "Fix_1" => Some(RoundingMode::Fix(1)),
            "Fix_2" => Some(RoundingMode::Fix(2)),
            "Fix_3" => Some(RoundingMode::Fix(3)),
            "Fix_4" => Some(RoundingMode::Fix(4)),
            "Fix_5" => Some(RoundingMode::Fix(5)),
            "Fix_6" => Some(RoundingMode::Fix(6)),
            "Fix_7" => Some(RoundingMode::Fix(7)),
            "Fix_8" => Some(RoundingMode::Fix(8)),
            "Fix_9" => Some(RoundingMode::Fix(9)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatMode {
    Fraction,
    Decimal,
    Sexagesimal,
    Eng(i32), // 1..=9 (4 = neutral)
}

#[derive(Clone, Debug)]
pub enum OutputNode {
    Text(String),
    Op(String),
    Var(String),
    Frac { num: Vec<OutputNode>, den: Vec<OutputNode> },
    Sqrt { body: Vec<OutputNode> },
    Pow10 { exp: Vec<OutputNode> },
    Newline,
}

#[derive(Clone, Debug)]
pub struct FormattedOutput {
    pub nodes: Vec<OutputNode>,
    pub copy_text: String,
    pub is_fraction: bool,
}

impl FormattedOutput {
    pub fn empty() -> Self {
        Self {
            nodes: Vec::new(),
            copy_text: String::new(),
            is_fraction: false,
        }
    }

    pub fn from_nodes(nodes: Vec<OutputNode>, copy_text: String, is_fraction: bool) -> Self {
        Self {
            nodes,
            copy_text,
            is_fraction,
        }
    }

    pub fn write_slot_json(&self, w: &mut JsonWriter) {
        write_output_nodes_slot(w, &self.nodes);
    }

    pub fn latex_text(&self) -> String {
        if self.nodes.is_empty() {
            return self.copy_text.clone();
        }
        output_nodes_to_latex(&self.nodes)
    }

    pub fn typst_text(&self) -> String {
        if self.nodes.is_empty() {
            return self.copy_text.clone();
        }
        output_nodes_to_typst(&self.nodes)
    }
}

pub fn output_nodes_to_latex(nodes: &[OutputNode]) -> String {
    let mut out = String::new();
    for node in nodes {
        match node {
            OutputNode::Text(t) => {
                for ch in t.chars() {
                    match ch {
                        '°' => out.push_str("^{\\circ}"),
                        '′' => out.push('\''),
                        '″' => out.push_str("''"),
                        '−' => out.push('-'),
                        '×' => out.push_str("\\times "),
                        '÷' => out.push_str("\\div "),
                        _ => out.push(ch),
                    }
                }
            }
            OutputNode::Op(op) => match op.as_str() {
                "−" | "-" => out.push('-'),
                "+" => out.push('+'),
                "×" | "*" => out.push_str("\\times "),
                "÷" | "/" => out.push_str("\\div "),
                "=" => out.push_str(" = "),
                other => out.push_str(other),
            },
            OutputNode::Var(v) => out.push_str(v),
            OutputNode::Frac { num, den } => {
                out.push_str("\\frac{");
                out.push_str(&output_nodes_to_latex(num));
                out.push_str("}{");
                out.push_str(&output_nodes_to_latex(den));
                out.push('}');
            }
            OutputNode::Sqrt { body } => {
                out.push_str("\\sqrt{");
                out.push_str(&output_nodes_to_latex(body));
                out.push('}');
            }
            OutputNode::Pow10 { exp } => {
                out.push_str("\\times 10^{");
                out.push_str(&output_nodes_to_latex(exp));
                out.push('}');
            }
            OutputNode::Newline => out.push(' '),
        }
    }
    out.trim().to_string()
}

pub fn output_nodes_to_typst(nodes: &[OutputNode]) -> String {
    let mut out = String::new();
    for (i, node) in nodes.iter().enumerate() {
        let prev_is_atom = i > 0
            && !matches!(
                nodes[i - 1],
                OutputNode::Op(_) | OutputNode::Newline
            );
        match node {
            OutputNode::Text(t) => {
                for ch in t.chars() {
                    match ch {
                        '−' => out.push('-'),
                        '×' => out.push_str(" times "),
                        '÷' => out.push_str(" / "),
                        _ => out.push(ch),
                    }
                }
            }
            OutputNode::Op(op) => match op.as_str() {
                "−" | "-" => {
                    if prev_is_atom {
                        out.push_str(" - ");
                    } else {
                        out.push('-');
                    }
                }
                "+" => {
                    if prev_is_atom {
                        out.push_str(" + ");
                    } else {
                        out.push('+');
                    }
                }
                "×" | "*" => out.push_str(" times "),
                "÷" | "/" => out.push_str(" / "),
                "=" => out.push_str(" = "),
                other => out.push_str(other),
            },
            OutputNode::Var(v) => out.push_str(v),
            OutputNode::Frac { num, den } => {
                out.push_str("frac(");
                out.push_str(&output_nodes_to_typst(num));
                out.push_str(", ");
                out.push_str(&output_nodes_to_typst(den));
                out.push(')');
            }
            OutputNode::Sqrt { body } => {
                out.push_str("sqrt(");
                out.push_str(&output_nodes_to_typst(body));
                out.push(')');
            }
            OutputNode::Pow10 { exp } => {
                let e = output_nodes_to_typst(exp);
                if e.len() == 1 && e.chars().all(|c| c.is_ascii_digit()) {
                    out.push_str(" times 10^");
                    out.push_str(&e);
                } else {
                    out.push_str(" times 10^(");
                    out.push_str(&e);
                    out.push(')');
                }
            }
            OutputNode::Newline => out.push(' '),
        }
    }
    out.trim().to_string()
}

pub fn write_output_nodes_slot(w: &mut JsonWriter, nodes: &[OutputNode]) {
    w.obj(|w, first| {
        w.field_i64("slotId", -1, first);
        w.push_key("nodes", first);
        w.arr(|w| {
            for (i, n) in nodes.iter().enumerate() {
                if i > 0 {
                    w.push_char(',');
                }
                write_output_node(w, n);
            }
        });
    });
}

fn write_output_node(w: &mut JsonWriter, node: &OutputNode) {
    match node {
        OutputNode::Text(t) => {
            w.obj(|w, first| {
                w.field_str("kind", "text", first);
                w.field_str("text", t, first);
                w.field_bool("italic", false, first);
            });
        }
        OutputNode::Op(t) => {
            w.obj(|w, first| {
                w.field_str("kind", "op", first);
                w.field_str("text", t, first);
            });
        }
        OutputNode::Var(t) => {
            w.obj(|w, first| {
                w.field_str("kind", "var", first);
                w.field_str("text", t, first);
            });
        }
        OutputNode::Frac { num, den } => {
            w.obj(|w, first| {
                w.field_str("kind", "frac", first);
                w.push_key("num", first);
                write_output_nodes_slot(w, num);
                w.push_key("den", first);
                write_output_nodes_slot(w, den);
            });
        }
        OutputNode::Sqrt { body } => {
            w.obj(|w, first| {
                w.field_str("kind", "sqrt", first);
                w.push_key("body", first);
                write_output_nodes_slot(w, body);
            });
        }
        OutputNode::Pow10 { exp } => {
            w.obj(|w, first| {
                w.field_str("kind", "pow10", first);
                w.push_key("exp", first);
                write_output_nodes_slot(w, exp);
            });
        }
        OutputNode::Newline => {
            w.obj(|w, first| {
                w.field_str("kind", "newline", first);
            });
        }
    }
}

pub fn format_complex(
    val: Complex,
    mode: FormatMode,
    rounding: RoundingMode,
    decimal_sep: &str,
) -> FormattedOutput {
    format_complex_opts(val, mode, rounding, decimal_sep, true)
}

pub fn format_complex_inline(
    val: Complex,
    mode: FormatMode,
    rounding: RoundingMode,
    decimal_sep: &str,
) -> FormattedOutput {
    format_complex_opts(val, mode, rounding, decimal_sep, false)
}

fn format_complex_opts(
    val: Complex,
    mode: FormatMode,
    rounding: RoundingMode,
    decimal_sep: &str,
    allow_newline: bool,
) -> FormattedOutput {
    let c = val.clean_tiny();
    if c.im == 0.0 {
        return format_real(c.re, mode, rounding, decimal_sep, 1e-12);
    }

    let re_fmt = format_real(c.re, mode, rounding, decimal_sep, 1e-11);
    let im_abs = c.im.abs();
    let im_neg = c.im < 0.0;
    let im_fmt = format_real(im_abs, mode, rounding, decimal_sep, 1e-11);

    let re_is_zero = re_fmt.copy_text == "0" || is_zero_fixed(&re_fmt.copy_text, decimal_sep);
    let im_is_zero = im_fmt.copy_text == "0" || is_zero_fixed(&im_fmt.copy_text, decimal_sep);

    if re_is_zero && im_is_zero {
        return format_real(0.0, mode, rounding, decimal_sep, 1e-12);
    }

    let mut nodes = Vec::new();
    let mut copy = String::new();
    let mut is_fraction = false;

    if !re_is_zero {
        nodes.extend(re_fmt.nodes);
        copy.push_str(&re_fmt.copy_text);
        is_fraction |= re_fmt.is_fraction;
    }

    if !im_is_zero {
        if !re_is_zero {
            if allow_newline && mode != FormatMode::Fraction {
                nodes.push(OutputNode::Newline);
            }
            if im_neg {
                nodes.push(OutputNode::Op("−".to_string()));
                copy.push('-');
            } else {
                nodes.push(OutputNode::Op("+".to_string()));
                copy.push('+');
            }
        } else if im_neg {
            nodes.push(OutputNode::Op("−".to_string()));
            copy.push('-');
        }

        let im_is_one = im_fmt.copy_text == "1";
        if !im_is_one {
            nodes.extend(im_fmt.nodes);
            copy.push_str(&im_fmt.copy_text);
            is_fraction |= im_fmt.is_fraction;
        }
        nodes.push(OutputNode::Var("i".to_string()));
        copy.push('i');
    }

    FormattedOutput {
        nodes,
        copy_text: copy,
        is_fraction,
    }
}

fn is_zero_fixed(s: &str, decimal_sep: &str) -> bool {
    let trimmed = s.trim_start_matches('-');
    if trimmed.is_empty() {
        return true;
    }
    let stripped = trimmed.replace(decimal_sep, "").replace('.', "");
    !stripped.is_empty() && stripped.chars().all(|c| c == '0')
}

fn format_real(
    mut num: f64,
    mode: FormatMode,
    rounding: RoundingMode,
    decimal_sep: &str,
    frac_eps: f64,
) -> FormattedOutput {
    if !num.is_finite() {
        return FormattedOutput::empty();
    }
    if num == 0.0 {
        num = 0.0;
    }

    match mode {
        FormatMode::Fraction => {
            if let Some((neg, p, q)) = to_exact_fraction(num, frac_eps) {
                let mut nodes = Vec::new();
                let mut copy = String::new();
                if neg {
                    nodes.push(OutputNode::Op("−".to_string()));
                    copy.push('-');
                }
                let ps = p.to_string();
                let qs = q.to_string();
                copy.push_str(&ps);
                copy.push('/');
                copy.push_str(&qs);
                nodes.push(OutputNode::Frac {
                    num: digits_to_nodes(&ps),
                    den: digits_to_nodes(&qs),
                });
                return FormattedOutput {
                    nodes,
                    copy_text: copy,
                    is_fraction: true,
                };
            }
            format_decimal(num, rounding, decimal_sep)
        }
        FormatMode::Sexagesimal => format_sexagesimal(num, decimal_sep),
        FormatMode::Eng(level) => format_eng(num, level, rounding, decimal_sep),
        FormatMode::Decimal => format_decimal(num, rounding, decimal_sep),
    }
}

/// Continued-fraction rational approximation matching Schulrechner:
/// returns `Some((is_neg, num, den))` iff `den > 1` and combined string length <= 9.
pub fn to_exact_fraction(num: f64, eps: f64) -> Option<(bool, i64, i64)> {
    if !num.is_finite() || num == 0.0 {
        return None;
    }
    let neg = num < 0.0;
    let abs_num = num.abs();
    if abs_num > 99_999_999.0 || abs_num < 1e-8 {
        return None;
    }

    let tol = eps * abs_num.max(1.0);
    let mut x = abs_num;
    let mut p_prev2: i64 = 0;
    let mut p_prev1: i64 = 1;
    let mut q_prev2: i64 = 1;
    let mut q_prev1: i64 = 0;

    for _ in 0..48 {
        let a = x.floor();
        if a > 1e12 {
            break;
        }
        let ai = a as i64;
        let p = ai.checked_mul(p_prev1)?.checked_add(p_prev2)?;
        let q = ai.checked_mul(q_prev1)?.checked_add(q_prev2)?;

        let approx = (p as f64) / (q as f64);
        if (approx - abs_num).abs() <= tol {
            if q <= 1 {
                return None;
            }
            let total_len = (if neg { 1 } else { 0 }) + digit_count(p) + digit_count(q);
            if total_len <= 9 {
                return Some((neg, p, q));
            } else {
                return None;
            }
        }

        // Early stop once total length already exceeds 9 digits
        if (if neg { 1 } else { 0 }) + digit_count(p) + digit_count(q) > 9 {
            return None;
        }

        let rem = x - a;
        if rem <= 1e-15 {
            break;
        }
        x = 1.0 / rem;
        p_prev2 = p_prev1;
        p_prev1 = p;
        q_prev2 = q_prev1;
        q_prev1 = q;
    }
    None
}

fn digit_count(mut n: i64) -> usize {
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

fn format_sexagesimal(num: f64, decimal_sep: &str) -> FormattedOutput {
    let neg = num < 0.0;
    let a = num.abs();
    let total_cs = (a * 360_000.0).round();
    if !total_cs.is_finite() || total_cs > (u64::MAX as f64) {
        return format_decimal(num, RoundingMode::Norm1, decimal_sep);
    }
    let cs = total_cs as u64;
    let d = cs / 360_000;
    let rem = cs % 360_000;
    let m = rem / 6_000;
    let s_cs = rem % 6_000;

    let s_str = if s_cs % 100 == 0 {
        (s_cs / 100).to_string()
    } else if s_cs % 10 == 0 {
        format!("{}{}{}", s_cs / 100, decimal_sep, (s_cs % 100) / 10)
    } else {
        format!("{}{}{:02}", s_cs / 100, decimal_sep, s_cs % 100)
    };

    let mut nodes = Vec::new();
    let mut copy = String::new();
    if neg && cs > 0 {
        nodes.push(OutputNode::Op("−".to_string()));
        copy.push('-');
    }

    let body = format!("{}°{}′{}″", d, m, s_str);
    copy.push_str(&body);
    nodes.push(OutputNode::Text(body));

    FormattedOutput {
        nodes,
        copy_text: copy,
        is_fraction: false,
    }
}

fn format_eng(
    num: f64,
    level: i32,
    rounding: RoundingMode,
    decimal_sep: &str,
) -> FormattedOutput {
    let exp = if num == 0.0 {
        0
    } else {
        let base_exp = (num.abs().log10() / 3.0).floor() as i32;
        (base_exp + level - 4) * 3
    };
    let coeff = if num == 0.0 {
        0.0
    } else {
        num / 10f64.powi(exp)
    };
    let coeff_str = match rounding {
        RoundingMode::Fix(places) => format_fixed_decimal(coeff, places as usize, decimal_sep),
        RoundingMode::Norm1 | RoundingMode::Norm2 => format_sig_figs(coeff, 10, decimal_sep),
    };
    build_sci_output(&coeff_str, exp)
}

fn format_decimal(num: f64, rounding: RoundingMode, decimal_sep: &str) -> FormattedOutput {
    let abs = num.abs();

    match rounding {
        RoundingMode::Fix(places) => {
            if abs >= 1e10 {
                return format_scientific(num, Some(places as usize), decimal_sep);
            }
            let s = format_fixed_decimal(num, places as usize, decimal_sep);
            // Re-check if rounding pushed |num| to >= 1e10
            let scale = 10f64.powi(places as i32);
            let rounded = (num * scale).round() / scale;
            if rounded.abs() >= 1e10 {
                return format_scientific(rounded, Some(places as usize), decimal_sep);
            }
            build_plain_output(&s)
        }
        RoundingMode::Norm1 | RoundingMode::Norm2 => {
            let lower = match rounding {
                RoundingMode::Norm1 => 1e-2,
                RoundingMode::Norm2 => 1e-9,
                _ => 1e-2,
            };
            // Round to 10 significant digits first to prevent boundary artifacts like 10×10^9
            let rounded = round_sig_figs(num, 10);
            let r_abs = rounded.abs();
            if r_abs >= 1e10 || (rounded != 0.0 && r_abs < lower) {
                return format_scientific(rounded, None, decimal_sep);
            }
            let s = format_sig_figs(rounded, 10, decimal_sep);
            build_plain_output(&s)
        }
    }
}

fn format_scientific(num: f64, fix_places: Option<usize>, decimal_sep: &str) -> FormattedOutput {
    if num == 0.0 {
        let s = match fix_places {
            Some(p) => format_fixed_decimal(0.0, p, decimal_sep),
            None => "0".to_string(),
        };
        return build_plain_output(&s);
    }

    let neg = num < 0.0;
    let abs = num.abs();
    let mut exp = abs.log10().floor() as i32;
    let mut mant = abs / 10f64.powi(exp);

    // Round mantissa and handle carry to 10.0
    let mant_rounded = match fix_places {
        Some(p) => {
            let sc = 10f64.powi(p as i32);
            (mant * sc).round() / sc
        }
        None => round_sig_figs(mant, 10),
    };
    if mant_rounded >= 10.0 {
        mant = mant_rounded / 10.0;
        exp += 1;
    } else {
        mant = mant_rounded;
    }

    let signed_mant = if neg { -mant } else { mant };
    let coeff_str = match fix_places {
        Some(p) => format_fixed_decimal(signed_mant, p, decimal_sep),
        None => format_sig_figs(signed_mant, 10, decimal_sep),
    };
    build_sci_output(&coeff_str, exp)
}

fn round_sig_figs(num: f64, sig: i32) -> f64 {
    if num == 0.0 || !num.is_finite() {
        return 0.0;
    }
    let exp = num.abs().log10().floor() as i32;
    let shift = sig - 1 - exp;
    if shift >= 0 && shift <= 300 {
        let sc = 10f64.powi(shift);
        let r = (num * sc).round() / sc;
        if r == 0.0 { 0.0 } else { r }
    } else if shift < 0 && shift >= -300 {
        let sc = 10f64.powi(-shift);
        let r = (num / sc).round() * sc;
        if r == 0.0 { 0.0 } else { r }
    } else {
        num
    }
}

fn format_fixed_decimal(num: f64, places: usize, decimal_sep: &str) -> String {
    let scale = 10f64.powi(places as i32);
    let mut rounded = (num * scale).round() / scale;
    if rounded == 0.0 {
        rounded = 0.0;
    }
    let raw = format!("{:.*}", places, rounded);
    if decimal_sep == "." {
        raw
    } else {
        raw.replace('.', decimal_sep)
    }
}

fn format_sig_figs(num: f64, sig: usize, decimal_sep: &str) -> String {
    if num == 0.0 || !num.is_finite() {
        return "0".to_string();
    }
    let rounded = round_sig_figs(num, sig as i32);
    if rounded == 0.0 {
        return "0".to_string();
    }
    let neg = rounded < 0.0;
    let abs = rounded.abs();
    let exp = abs.log10().floor() as i32;
    let decimals = if exp >= (sig as i32 - 1) {
        0usize
    } else {
        ((sig as i32 - 1) - exp).clamp(0, 24) as usize
    };
    let mut s = format!("{:.*}", decimals, abs);
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if decimal_sep != "." {
        s = s.replace('.', decimal_sep);
    }
    if neg && s != "0" {
        format!("-{}", s)
    } else {
        s
    }
}

fn build_plain_output(s: &str) -> FormattedOutput {
    let mut nodes = Vec::new();
    if let Some(rest) = s.strip_prefix('-') {
        nodes.push(OutputNode::Op("−".to_string()));
        nodes.push(OutputNode::Text(rest.to_string()));
    } else {
        nodes.push(OutputNode::Text(s.to_string()));
    }
    FormattedOutput {
        nodes,
        copy_text: s.to_string(),
        is_fraction: false,
    }
}

fn build_sci_output(coeff_str: &str, exp: i32) -> FormattedOutput {
    let mut nodes = Vec::new();
    if let Some(rest) = coeff_str.strip_prefix('-') {
        nodes.push(OutputNode::Op("−".to_string()));
        nodes.push(OutputNode::Text(rest.to_string()));
    } else {
        nodes.push(OutputNode::Text(coeff_str.to_string()));
    }

    let exp_nodes = if exp < 0 {
        vec![
            OutputNode::Op("−".to_string()),
            OutputNode::Text(exp.unsigned_abs().to_string()),
        ]
    } else {
        vec![OutputNode::Text(exp.to_string())]
    };
    nodes.push(OutputNode::Pow10 { exp: exp_nodes });

    let copy_text = format!("{}×10^{}", coeff_str, exp);
    FormattedOutput {
        nodes,
        copy_text,
        is_fraction: false,
    }
}

fn digits_to_nodes(s: &str) -> Vec<OutputNode> {
    vec![OutputNode::Text(s.to_string())]
}
