//! Output formatting engine: continued-fraction (`S⇔D`), `Fix 0..9`, `Norm 1/2`,
//! `ENG` (with `Pow10` superscripts), sexagesimal (`° ′ ″`), complex output
//! (with `newline` for multi-line decimal complex), and clean `outputCopyText`.

use crate::ast::{ConstKind, FuncKind, Node, OpKind, Slot, VarKind};
use crate::complex::{AngleMode, Complex};
use crate::constants::get_physical_const;
use crate::json::JsonWriter;
use crate::solver::{SolvedRoot, SystemSolveOutput};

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

    #[allow(clippy::should_implement_trait)]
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
    Polar { exact: bool },
    PrimeFactors,
}

#[derive(Clone, Debug)]
pub enum OutputNode {
    Text(String),
    Op(String),
    Const { text: String, italic: bool },
    Var(String),
    Frac { num: Vec<OutputNode>, den: Vec<OutputNode> },
    Sqrt { body: Vec<OutputNode> },
    Pow { base: Vec<OutputNode>, exp: Vec<OutputNode> },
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
            return normalize_decimal_commas(&self.copy_text);
        }
        output_nodes_to_latex(&self.nodes)
    }

    pub fn typst_text(&self) -> String {
        if self.nodes.is_empty() {
            return normalize_decimal_commas(&self.copy_text);
        }
        output_nodes_to_typst(&self.nodes)
    }
}

/// Converts decimal commas between ASCII digits into decimal dots (e.g. `1,5` -> `1.5`),
/// while preserving list separators like `", "`.
pub fn normalize_decimal_commas(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    for i in 0..chars.len() {
        let ch = chars[i];
        if ch == ','
            && i > 0
            && i + 1 < chars.len()
            && chars[i - 1].is_ascii_digit()
            && chars[i + 1].is_ascii_digit()
        {
            out.push('.');
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn output_nodes_to_latex(nodes: &[OutputNode]) -> String {
    let mut out = String::new();
    for node in nodes {
        match node {
            OutputNode::Text(t) => {
                if t == " rad" {
                    out.push_str("\\,\\mathrm{rad}");
                } else if t == " gra" {
                    out.push_str("\\,\\mathrm{gra}");
                } else {
                    let norm = normalize_decimal_commas(t);
                    for ch in norm.chars() {
                        match ch {
                            '°' => out.push_str("^{\\circ}"),
                            '′' => out.push('\''),
                            '″' => out.push_str("''"),
                            '−' => out.push('-'),
                            '×' => out.push_str("\\times "),
                            '÷' => out.push_str("\\div "),
                            '∠' => out.push_str(" \\angle "),
                            _ => out.push(ch),
                        }
                    }
                }
            }
            OutputNode::Op(op) => match op.as_str() {
                "−" | "-" => out.push('-'),
                "+" => out.push('+'),
                "×" | "*" => out.push_str("\\times "),
                "÷" | "/" => out.push_str("\\div "),
                "=" => out.push_str(" = "),
                "∠" => out.push_str(" \\angle "),
                other => out.push_str(other),
            },
            OutputNode::Const { text, .. } => {
                let piece = latex_symbol_part(text);
                push_latex_piece(&mut out, piece);
            }
            OutputNode::Var(v) => push_latex_piece(&mut out, v),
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
            OutputNode::Pow { base, exp } => {
                let b = output_nodes_to_latex(base);
                let e = output_nodes_to_latex(exp);
                if is_simple_latex_base(&b) {
                    out.push_str(&format!("{}^{{{}}}", b, e));
                } else {
                    out.push_str(&format!("\\left({}\\right)^{{{}}}", b, e));
                }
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
                if t == " rad" {
                    out.push_str(" \"rad\"");
                } else if t == " gra" {
                    out.push_str(" \"gra\"");
                } else {
                    let norm = normalize_decimal_commas(t);
                    for ch in norm.chars() {
                        match ch {
                            '−' => out.push('-'),
                            '×' => out.push_str(" times "),
                            '÷' => out.push_str(" div "),
                            '∠' => out.push_str(" angle "),
                            _ => out.push(ch),
                        }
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
                "÷" => out.push_str(" div "),
                "/" => out.push_str(" / "),
                "=" => out.push_str(" = "),
                "∠" => out.push_str(" angle "),
                other => out.push_str(other),
            },
            OutputNode::Const { text, .. } => {
                let piece = typst_symbol_part(text);
                push_typst_piece(&mut out, piece, true);
            }
            OutputNode::Var(v) => push_typst_piece(&mut out, v, v.len() > 1),
            OutputNode::Frac { num, den } => {
                let piece = format!(
                    "frac({}, {})",
                    output_nodes_to_typst(num),
                    output_nodes_to_typst(den)
                );
                push_typst_piece(&mut out, &piece, true);
            }
            OutputNode::Sqrt { body } => {
                let piece = format!("sqrt({})", output_nodes_to_typst(body));
                push_typst_piece(&mut out, &piece, true);
            }
            OutputNode::Pow { base, exp } => {
                let b = output_nodes_to_typst(base);
                let e = output_nodes_to_typst(exp);
                let b_fmt = if is_simple_typst_base(&b) {
                    b.clone()
                } else {
                    format!("({})", b)
                };
                let e_fmt = format_typst_script(&e, true);
                let piece = format!("{}^{}", b_fmt, e_fmt);
                push_typst_piece(&mut out, &piece, is_typst_symbol_or_keyword(&b));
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

// ---------------------------------------------------------------------------
// Full AST Formula, Equation & System Exporters (LaTeX & Typst, always `.`)
// ---------------------------------------------------------------------------

fn strip_trailing_sto(nodes: &[Node]) -> &[Node] {
    let mut end = nodes.len();
    while end > 0 && matches!(nodes[end - 1], Node::Sto(_)) {
        end -= 1;
    }
    &nodes[..end]
}

fn node_is_atom(node: &Node) -> bool {
    matches!(
        node,
        Node::Digit(_)
            | Node::DecimalPoint
            | Node::RParen
            | Node::Factorial
            | Node::Degree
            | Node::Const(_)
            | Node::Var(_)
            | Node::Frac { .. }
            | Node::Sqrt { .. }
            | Node::NthRoot { .. }
            | Node::Pow { .. }
            | Node::Pow10 { .. }
            | Node::LogN { .. }
            | Node::Deriv { .. }
            | Node::Integ { .. }
            | Node::Abs { .. }
            | Node::Sum { .. }
            | Node::Prod { .. }
    )
}

fn is_wrapped_in_parens(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() < 2 || bytes[0] != b'(' || bytes[bytes.len() - 1] != b')' {
        return false;
    }
    let mut depth = 0i32;
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'(' {
            depth += 1;
        } else if b == b')' {
            depth -= 1;
            if depth == 0 && i + 1 < bytes.len() {
                return false;
            }
        }
    }
    depth == 0
}

fn slot_has_top_level_add_sub(slot: &Slot) -> bool {
    let mut paren_depth: usize = 0;
    let mut prev_is_atom = false;
    for node in &slot.nodes {
        match node {
            Node::LParen | Node::Func(_) => {
                paren_depth += 1;
                prev_is_atom = false;
            }
            Node::RParen => {
                paren_depth = paren_depth.saturating_sub(1);
                prev_is_atom = true;
            }
            Node::Op(OpKind::Plus | OpKind::Minus) if paren_depth == 0 && prev_is_atom => {
                return true;
            }
            _ => {
                prev_is_atom = node_is_atom(node);
            }
        }
    }
    false
}

fn ends_with_latex_command(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.is_empty() || !bytes[bytes.len() - 1].is_ascii_alphabetic() {
        return false;
    }
    let mut i = bytes.len();
    while i > 0 && bytes[i - 1].is_ascii_alphabetic() {
        i -= 1;
    }
    i > 0 && bytes[i - 1] == b'\\'
}

fn push_latex_piece(out: &mut String, piece: &str) {
    if let Some(first) = piece.chars().next() {
        if first.is_ascii_alphabetic() && ends_with_latex_command(out) {
            out.push(' ');
        }
    }
    out.push_str(piece);
}

fn latex_symbol_part(s: &str) -> &str {
    match s {
        "μ" => "\\mu",
        "ħ" => "\\hbar",
        "α" => "\\alpha",
        "λ" => "\\lambda",
        "γ" => "\\gamma",
        "σ" => "\\sigma",
        "ε" => "\\varepsilon",
        "Φ" => "\\Phi",
        "π" => "\\pi",
        "∞" => "\\infty",
        "atm" => "\\mathrm{atm}",
        other => other,
    }
}

fn is_simple_latex_base(b: &str) -> bool {
    if b.len() == 1 {
        let ch = b.chars().next().unwrap();
        return ch.is_ascii_alphanumeric();
    }
    b == "\\pi" || is_wrapped_in_parens(b)
}

pub fn slot_to_latex(slot: &Slot) -> String {
    nodes_to_latex(strip_trailing_sto(&slot.nodes))
}

fn nodes_to_latex(nodes: &[Node]) -> String {
    let mut out = String::new();
    let mut open_parens: usize = 0;
    let mut prev_is_atom = false;

    for node in nodes {
        match node {
            Node::Digit(c) => {
                out.push(*c);
                prev_is_atom = true;
            }
            Node::DecimalPoint => {
                out.push('.');
                prev_is_atom = true;
            }
            Node::Op(OpKind::Plus) => {
                if prev_is_atom {
                    out.push_str(" + ");
                } else {
                    out.push('+');
                }
                prev_is_atom = false;
            }
            Node::Op(OpKind::Minus) => {
                if prev_is_atom {
                    out.push_str(" - ");
                } else {
                    out.push('-');
                }
                prev_is_atom = false;
            }
            Node::Op(OpKind::Mul) => {
                out.push_str(" \\times ");
                prev_is_atom = false;
            }
            Node::Op(OpKind::Div) => {
                out.push_str(" \\div ");
                prev_is_atom = false;
            }
            Node::Op(OpKind::Mod) => {
                out.push_str(" \\bmod ");
                prev_is_atom = false;
            }
            Node::Op(OpKind::Ncr) => {
                out.push_str(" \\mathrm{nCr} ");
                prev_is_atom = false;
            }
            Node::Op(OpKind::Npr) => {
                out.push_str(" \\mathrm{nPr} ");
                prev_is_atom = false;
            }
            Node::Op(OpKind::PolarAngle) => {
                out.push_str(" \\angle ");
                prev_is_atom = false;
            }
            Node::Eq => {
                while open_parens > 0 {
                    out.push(')');
                    open_parens -= 1;
                }
                out.push_str(" = ");
                prev_is_atom = false;
            }
            Node::LParen => {
                out.push('(');
                open_parens += 1;
                prev_is_atom = false;
            }
            Node::RParen => {
                out.push(')');
                open_parens = open_parens.saturating_sub(1);
                prev_is_atom = true;
            }
            Node::Factorial => {
                out.push('!');
                prev_is_atom = true;
            }
            Node::Degree => {
                out.push_str("^{\\circ}");
                prev_is_atom = true;
            }
            Node::Func(f) => {
                let s = match f {
                    FuncKind::Sin => "\\sin(",
                    FuncKind::Cos => "\\cos(",
                    FuncKind::Tan => "\\tan(",
                    FuncKind::Asin => "\\arcsin(",
                    FuncKind::Acos => "\\arccos(",
                    FuncKind::Atan => "\\arctan(",
                    FuncKind::Sinh => "\\sinh(",
                    FuncKind::Cosh => "\\cosh(",
                    FuncKind::Tanh => "\\tanh(",
                    FuncKind::Asinh => "\\sinh^{-1}(",
                    FuncKind::Acosh => "\\cosh^{-1}(",
                    FuncKind::Atanh => "\\tanh^{-1}(",
                    FuncKind::Log => "\\log(",
                    FuncKind::Ln => "\\ln(",
                    FuncKind::Arg => "\\arg(",
                    FuncKind::Conj => "\\operatorname{conj}(",
                    FuncKind::RealPart => "\\operatorname{Re}(",
                    FuncKind::ImagPart => "\\operatorname{Im}(",
                };
                out.push_str(s);
                open_parens += 1;
                prev_is_atom = false;
            }
            Node::Const(c) => {
                match c {
                    ConstKind::Pi => out.push_str("\\pi"),
                    ConstKind::EulerE => push_latex_piece(&mut out, "e"),
                    ConstKind::Percent => out.push_str("\\%"),
                    ConstKind::Physical(n) => {
                        if let Some(pc) = get_physical_const(*n) {
                            let base = latex_symbol_part(pc.text);
                            if pc.sub.is_empty() {
                                push_latex_piece(&mut out, base);
                            } else {
                                let sub = latex_symbol_part(pc.sub);
                                let piece = format!("{}_{{{}}}", base, sub);
                                push_latex_piece(&mut out, &piece);
                            }
                        } else {
                            out.push('?');
                        }
                    }
                }
                prev_is_atom = true;
            }
            Node::Var(v) => {
                let piece = match v {
                    VarKind::Ans => "\\mathrm{Ans}",
                    other => other.display_str(),
                };
                push_latex_piece(&mut out, piece);
                prev_is_atom = true;
            }
            Node::Sto(_) => {
                prev_is_atom = false;
            }
            Node::Frac { num, den } => {
                out.push_str("\\frac{");
                out.push_str(&slot_to_latex(num));
                out.push_str("}{");
                out.push_str(&slot_to_latex(den));
                out.push('}');
                prev_is_atom = true;
            }
            Node::Sqrt { body } => {
                out.push_str("\\sqrt{");
                out.push_str(&slot_to_latex(body));
                out.push('}');
                prev_is_atom = true;
            }
            Node::NthRoot { index, body } => {
                out.push_str("\\sqrt[");
                out.push_str(&slot_to_latex(index));
                out.push_str("]{");
                out.push_str(&slot_to_latex(body));
                out.push('}');
                prev_is_atom = true;
            }
            Node::Pow { base, exp } => {
                let b = slot_to_latex(base);
                let e = slot_to_latex(exp);
                let piece = if is_simple_latex_base(&b) {
                    format!("{}^{{{}}}", b, e)
                } else {
                    format!("\\left({}\\right)^{{{}}}", b, e)
                };
                push_latex_piece(&mut out, &piece);
                prev_is_atom = true;
            }
            Node::Pow10 { exp } => {
                let e = slot_to_latex(exp);
                if prev_is_atom {
                    out.push_str(" \\times 10^{");
                } else {
                    out.push_str("10^{");
                }
                out.push_str(&e);
                out.push('}');
                prev_is_atom = true;
            }
            Node::LogN { base, arg } => {
                out.push_str("\\log_{");
                out.push_str(&slot_to_latex(base));
                out.push_str("}(");
                out.push_str(&slot_to_latex(arg));
                out.push(')');
                prev_is_atom = true;
            }
            Node::Deriv { expr, at } => {
                out.push_str("\\left.\\frac{d}{dx}\\left(");
                out.push_str(&slot_to_latex(expr));
                out.push_str("\\right)\\right|_{x=");
                out.push_str(&slot_to_latex(at));
                out.push('}');
                prev_is_atom = true;
            }
            Node::Integ { expr, lower, upper } => {
                let e = slot_to_latex(expr);
                let l = slot_to_latex(lower);
                let u = slot_to_latex(upper);
                let e_wrapped = if slot_has_top_level_add_sub(expr) {
                    format!("({})", e)
                } else {
                    e
                };
                out.push_str("\\int_{");
                out.push_str(&l);
                out.push_str("}^{");
                out.push_str(&u);
                out.push_str("} ");
                out.push_str(&e_wrapped);
                out.push_str(" \\, dx");
                prev_is_atom = true;
            }
            Node::Abs { body } => {
                out.push_str("\\left|");
                out.push_str(&slot_to_latex(body));
                out.push_str("\\right|");
                prev_is_atom = true;
            }
            Node::Sum { expr, lower, upper } => {
                let e = slot_to_latex(expr);
                let l = slot_to_latex(lower);
                let u = slot_to_latex(upper);
                let e_wrapped = if slot_has_top_level_add_sub(expr) {
                    format!("({})", e)
                } else {
                    e
                };
                out.push_str("\\sum_{x=");
                out.push_str(&l);
                out.push_str("}^{");
                out.push_str(&u);
                out.push_str("} ");
                out.push_str(&e_wrapped);
                prev_is_atom = true;
            }
            Node::Prod { expr, lower, upper } => {
                let e = slot_to_latex(expr);
                let l = slot_to_latex(lower);
                let u = slot_to_latex(upper);
                let e_wrapped = if slot_has_top_level_add_sub(expr) {
                    format!("({})", e)
                } else {
                    e
                };
                out.push_str("\\prod_{x=");
                out.push_str(&l);
                out.push_str("}^{");
                out.push_str(&u);
                out.push_str("} ");
                out.push_str(&e_wrapped);
                prev_is_atom = true;
            }
        }
    }

    while open_parens > 0 {
        out.push(')');
        open_parens -= 1;
    }

    out.trim().to_string()
}

fn ends_with_typst_symbol(s: &str) -> bool {
    const SYMS: &[&str] = &[
        "planck.reduce",
        "infinity",
        "epsilon",
        "lambda",
        "alpha",
        "gamma",
        "sigma",
        "Phi",
        "pi",
        "mu",
    ];
    SYMS.iter().any(|sym| {
        if let Some(prefix) = s.strip_suffix(sym) {
            prefix
                .chars()
                .last()
                .map(|c| !c.is_ascii_alphanumeric() && c != '_')
                .unwrap_or(true)
        } else {
            false
        }
    })
}

fn is_typst_symbol_or_keyword(s: &str) -> bool {
    matches!(
        s,
        "pi" | "mu" | "alpha" | "lambda" | "gamma" | "sigma" | "epsilon" | "Phi" | "infinity" | "planck.reduce"
    )
}

fn push_typst_piece(out: &mut String, piece: &str, is_word: bool) {
    if let (Some(prev), Some(first)) = (out.chars().last(), piece.chars().next()) {
        let need_space = (is_word && prev.is_ascii_alphanumeric())
            || (first.is_ascii_alphanumeric() && ends_with_typst_symbol(out))
            || (first.is_ascii_alphabetic() && prev.is_ascii_alphabetic());
        if need_space {
            out.push(' ');
        }
    }
    out.push_str(piece);
}

fn typst_symbol_part(s: &str) -> &str {
    match s {
        "μ" => "mu",
        "ħ" => "planck.reduce",
        "α" => "alpha",
        "λ" => "lambda",
        "γ" => "gamma",
        "σ" => "sigma",
        "ε" => "epsilon",
        "Φ" => "Phi",
        "π" => "pi",
        "∞" => "infinity",
        "atm" => "\"atm\"",
        other => other,
    }
}

fn is_simple_typst_base(b: &str) -> bool {
    if b.is_empty() {
        return true;
    }
    if b.len() == 1 {
        return b.chars().next().unwrap().is_ascii_alphanumeric();
    }
    if b.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return true;
    }
    is_typst_symbol_or_keyword(b) || is_wrapped_in_parens(b)
}

fn is_simple_typst_script(s: &str) -> bool {
    s.len() == 1 && s.chars().next().unwrap().is_ascii_alphanumeric()
}

fn format_typst_script(s: &str, allow_symbol: bool) -> String {
    if is_simple_typst_script(s) || (allow_symbol && is_typst_symbol_or_keyword(s)) {
        s.to_string()
    } else {
        format!("({})", s)
    }
}

pub fn slot_to_typst(slot: &Slot) -> String {
    nodes_to_typst(strip_trailing_sto(&slot.nodes))
}

fn nodes_to_typst(nodes: &[Node]) -> String {
    let mut out = String::new();
    let mut open_parens: usize = 0;
    let mut prev_is_atom = false;

    for node in nodes {
        match node {
            Node::Digit(c) => {
                if ends_with_typst_symbol(&out) {
                    out.push(' ');
                }
                out.push(*c);
                prev_is_atom = true;
            }
            Node::DecimalPoint => {
                out.push('.');
                prev_is_atom = true;
            }
            Node::Op(OpKind::Plus) => {
                if prev_is_atom {
                    out.push_str(" + ");
                } else {
                    out.push('+');
                }
                prev_is_atom = false;
            }
            Node::Op(OpKind::Minus) => {
                if prev_is_atom {
                    out.push_str(" - ");
                } else {
                    out.push('-');
                }
                prev_is_atom = false;
            }
            Node::Op(OpKind::Mul) => {
                out.push_str(" times ");
                prev_is_atom = false;
            }
            Node::Op(OpKind::Div) => {
                out.push_str(" div ");
                prev_is_atom = false;
            }
            Node::Op(OpKind::Mod) => {
                out.push_str(" mod ");
                prev_is_atom = false;
            }
            Node::Op(OpKind::Ncr) => {
                out.push_str(" op(\"nCr\") ");
                prev_is_atom = false;
            }
            Node::Op(OpKind::Npr) => {
                out.push_str(" op(\"nPr\") ");
                prev_is_atom = false;
            }
            Node::Op(OpKind::PolarAngle) => {
                out.push_str(" angle ");
                prev_is_atom = false;
            }
            Node::Eq => {
                while open_parens > 0 {
                    out.push(')');
                    open_parens -= 1;
                }
                out.push_str(" = ");
                prev_is_atom = false;
            }
            Node::LParen => {
                out.push('(');
                open_parens += 1;
                prev_is_atom = false;
            }
            Node::RParen => {
                out.push(')');
                open_parens = open_parens.saturating_sub(1);
                prev_is_atom = true;
            }
            Node::Factorial => {
                out.push('!');
                prev_is_atom = true;
            }
            Node::Degree => {
                out.push('°');
                prev_is_atom = true;
            }
            Node::Func(f) => {
                let s = match f {
                    FuncKind::Sin => "sin(",
                    FuncKind::Cos => "cos(",
                    FuncKind::Tan => "tan(",
                    FuncKind::Asin => "arcsin(",
                    FuncKind::Acos => "arccos(",
                    FuncKind::Atan => "arctan(",
                    FuncKind::Sinh => "sinh(",
                    FuncKind::Cosh => "cosh(",
                    FuncKind::Tanh => "tanh(",
                    FuncKind::Asinh => "sinh^(-1)(",
                    FuncKind::Acosh => "cosh^(-1)(",
                    FuncKind::Atanh => "tanh^(-1)(",
                    FuncKind::Log => "log(",
                    FuncKind::Ln => "ln(",
                    FuncKind::Arg => "arg(",
                    FuncKind::Conj => "op(\"conj\")(",
                    FuncKind::RealPart => "Re(",
                    FuncKind::ImagPart => "Im(",
                };
                push_typst_piece(&mut out, s, true);
                open_parens += 1;
                prev_is_atom = false;
            }
            Node::Const(c) => {
                match c {
                    ConstKind::Pi => push_typst_piece(&mut out, "pi", true),
                    ConstKind::EulerE => push_typst_piece(&mut out, "e", false),
                    ConstKind::Percent => out.push('%'),
                    ConstKind::Physical(n) => {
                        if let Some(pc) = get_physical_const(*n) {
                            let base = typst_symbol_part(pc.text);
                            if pc.sub.is_empty() {
                                let is_word = base.len() > 1 && base.chars().next().map(|ch| ch.is_ascii_alphabetic()).unwrap_or(false);
                                push_typst_piece(&mut out, base, is_word);
                            } else {
                                let piece = if pc.sub == "μ" {
                                    format!("{}_mu", base)
                                } else if pc.sub == "∞" {
                                    format!("{}_infinity", base)
                                } else if pc.sub.len() == 1 && pc.sub.chars().all(|ch| ch.is_ascii_alphanumeric()) {
                                    format!("{}_{}", base, pc.sub)
                                } else {
                                    format!("{}_(\"{}\")", base, pc.sub)
                                };
                                push_typst_piece(&mut out, &piece, true);
                            }
                        } else {
                            out.push('?');
                        }
                    }
                }
                prev_is_atom = true;
            }
            Node::Var(v) => {
                match v {
                    VarKind::Ans => push_typst_piece(&mut out, "\"Ans\"", false),
                    other => push_typst_piece(&mut out, other.display_str(), false),
                }
                prev_is_atom = true;
            }
            Node::Sto(_) => {
                prev_is_atom = false;
            }
            Node::Frac { num, den } => {
                let piece = format!("frac({}, {})", slot_to_typst(num), slot_to_typst(den));
                push_typst_piece(&mut out, &piece, true);
                prev_is_atom = true;
            }
            Node::Sqrt { body } => {
                let piece = format!("sqrt({})", slot_to_typst(body));
                push_typst_piece(&mut out, &piece, true);
                prev_is_atom = true;
            }
            Node::NthRoot { index, body } => {
                let piece = format!("root({}, {})", slot_to_typst(index), slot_to_typst(body));
                push_typst_piece(&mut out, &piece, true);
                prev_is_atom = true;
            }
            Node::Pow { base, exp } => {
                let b = slot_to_typst(base);
                let e = slot_to_typst(exp);
                let b_fmt = if is_simple_typst_base(&b) {
                    b.clone()
                } else {
                    format!("({})", b)
                };
                let e_fmt = format_typst_script(&e, false);
                let piece = format!("{}^{}", b_fmt, e_fmt);
                let is_word = is_typst_symbol_or_keyword(&b);
                push_typst_piece(&mut out, &piece, is_word);
                prev_is_atom = true;
            }
            Node::Pow10 { exp } => {
                let e = slot_to_typst(exp);
                let e_fmt = if e.len() == 1 && e.chars().all(|c| c.is_ascii_digit()) {
                    e
                } else {
                    format!("({})", e)
                };
                if prev_is_atom {
                    out.push_str(" times 10^");
                } else {
                    out.push_str("10^");
                }
                out.push_str(&e_fmt);
                prev_is_atom = true;
            }
            Node::LogN { base, arg } => {
                let b = slot_to_typst(base);
                let a = slot_to_typst(arg);
                let b_fmt = format_typst_script(&b, false);
                let piece = format!("log_{}({})", b_fmt, a);
                push_typst_piece(&mut out, &piece, true);
                prev_is_atom = true;
            }
            Node::Deriv { expr, at } => {
                let piece = format!(
                    "frac(dif, dif x)({}) |_(x = {})",
                    slot_to_typst(expr),
                    slot_to_typst(at)
                );
                push_typst_piece(&mut out, &piece, true);
                prev_is_atom = true;
            }
            Node::Integ { expr, lower, upper } => {
                let l = format_typst_script(&slot_to_typst(lower), true);
                let u = format_typst_script(&slot_to_typst(upper), true);
                let e = slot_to_typst(expr);
                let e_wrapped = if slot_has_top_level_add_sub(expr) {
                    format!("({})", e)
                } else {
                    e
                };
                let piece = format!("integral_{}^{} {} dif x", l, u, e_wrapped);
                push_typst_piece(&mut out, &piece, true);
                prev_is_atom = true;
            }
            Node::Abs { body } => {
                let piece = format!("abs({})", slot_to_typst(body));
                push_typst_piece(&mut out, &piece, true);
                prev_is_atom = true;
            }
            Node::Sum { expr, lower, upper } => {
                let l = slot_to_typst(lower);
                let u = slot_to_typst(upper);
                let e = slot_to_typst(expr);
                let e_wrapped = if slot_has_top_level_add_sub(expr) {
                    format!("({})", e)
                } else {
                    e
                };
                let piece = format!("sum_(x={})^({}) {}", l, u, e_wrapped);
                push_typst_piece(&mut out, &piece, true);
                prev_is_atom = true;
            }
            Node::Prod { expr, lower, upper } => {
                let l = slot_to_typst(lower);
                let u = slot_to_typst(upper);
                let e = slot_to_typst(expr);
                let e_wrapped = if slot_has_top_level_add_sub(expr) {
                    format!("({})", e)
                } else {
                    e
                };
                let piece = format!("product_(x={})^({}) {}", l, u, e_wrapped);
                push_typst_piece(&mut out, &piece, true);
                prev_is_atom = true;
            }
        }
    }

    while open_parens > 0 {
        out.push(')');
        open_parens -= 1;
    }

    out.trim().to_string()
}

pub fn nodes_to_plain_label(nodes: &[Node]) -> String {
    fn to_sup_digit(ch: char) -> Option<char> {
        match ch {
            '0' => Some('⁰'),
            '1' => Some('¹'),
            '2' => Some('²'),
            '3' => Some('³'),
            '4' => Some('⁴'),
            '5' => Some('⁵'),
            '6' => Some('⁶'),
            '7' => Some('⁷'),
            '8' => Some('⁸'),
            '9' => Some('⁹'),
            _ => None,
        }
    }

    fn slot_has_top_op(s: &Slot) -> bool {
        s.nodes.iter().any(|n| matches!(n, Node::Op(_)))
    }

    let mut out = String::new();
    for node in nodes {
        match node {
            Node::Digit(d) => out.push(*d),
            Node::DecimalPoint => out.push('.'),
            Node::Op(op) => match op {
                OpKind::Plus => {
                    if !out.is_empty() {
                        out.push_str(" + ");
                    }
                }
                OpKind::Minus => {
                    let prev_is_atom = out
                        .chars()
                        .last()
                        .is_some_and(|c| !matches!(c, '(' | ' ' | '+' | '−' | '×' | '÷' | '∠'));
                    if prev_is_atom {
                        out.push_str(" − ");
                    } else {
                        out.push('−');
                    }
                }
                other => {
                    out.push(' ');
                    out.push_str(other.display_str());
                    out.push(' ');
                }
            },
            Node::Eq => out.push_str(" = "),
            Node::LParen => out.push('('),
            Node::RParen => out.push(')'),
            Node::Factorial => out.push('!'),
            Node::Degree => out.push('°'),
            Node::Func(f) => {
                let (name, sup) = f.display_parts();
                out.push_str(name);
                if sup == "-1" {
                    out.push_str("⁻¹");
                }
                out.push('(');
            }
            Node::Const(c) => {
                let (txt, sub, _) = c.display_parts();
                out.push_str(txt);
                out.push_str(sub);
            }
            Node::Var(v) => out.push_str(v.display_str()),
            Node::Sto(_) => {}
            Node::Frac { num, den } => {
                let n = nodes_to_plain_label(&num.nodes);
                let d = nodes_to_plain_label(&den.nodes);
                if slot_has_top_op(num) {
                    out.push('(');
                    out.push_str(&n);
                    out.push(')');
                } else {
                    out.push_str(&n);
                }
                out.push('/');
                let den_needs_parens = slot_has_top_op(den)
                    || (den.nodes.len() > 1
                        && !den
                            .nodes
                            .iter()
                            .all(|n| matches!(n, Node::Digit(_) | Node::DecimalPoint)));
                if den_needs_parens {
                    out.push('(');
                    out.push_str(&d);
                    out.push(')');
                } else {
                    out.push_str(&d);
                }
            }
            Node::Sqrt { body } => {
                let b = nodes_to_plain_label(&body.nodes);
                out.push('√');
                if body.nodes.len() > 1 || slot_has_top_op(body) {
                    out.push('(');
                    out.push_str(&b);
                    out.push(')');
                } else {
                    out.push_str(&b);
                }
            }
            Node::NthRoot { index, body } => {
                let idx = nodes_to_plain_label(&index.nodes);
                for ch in idx.chars() {
                    out.push(to_sup_digit(ch).unwrap_or(ch));
                }
                out.push('√');
                let b = nodes_to_plain_label(&body.nodes);
                if body.nodes.len() > 1 || slot_has_top_op(body) {
                    out.push('(');
                    out.push_str(&b);
                    out.push(')');
                } else {
                    out.push_str(&b);
                }
            }
            Node::Pow { base, exp } => {
                let b = nodes_to_plain_label(&base.nodes);
                let e = nodes_to_plain_label(&exp.nodes);
                if base.nodes.len() > 1 || slot_has_top_op(base) {
                    out.push('(');
                    out.push_str(&b);
                    out.push(')');
                } else {
                    out.push_str(&b);
                }
                if e == "2" {
                    out.push('²');
                } else if e == "3" {
                    out.push('³');
                } else if exp.nodes.len() == 1 {
                    if let Node::Digit(d) = exp.nodes[0] {
                        out.push(to_sup_digit(d).unwrap_or(d));
                    } else {
                        out.push('^');
                        out.push_str(&e);
                    }
                } else {
                    out.push_str("^(");
                    out.push_str(&e);
                    out.push(')');
                }
            }
            Node::Pow10 { exp } => {
                let e = nodes_to_plain_label(&exp.nodes);
                if !out.is_empty() {
                    out.push('×');
                }
                out.push_str("10^(");
                out.push_str(&e);
                out.push(')');
            }
            Node::LogN { base, arg } => {
                out.push_str("log_");
                out.push_str(&nodes_to_plain_label(&base.nodes));
                out.push('(');
                out.push_str(&nodes_to_plain_label(&arg.nodes));
                out.push(')');
            }
            Node::Deriv { expr, .. } => {
                out.push_str("d/dx(");
                out.push_str(&nodes_to_plain_label(&expr.nodes));
                out.push(')');
            }
            Node::Integ { expr, .. } => {
                out.push_str("∫(");
                out.push_str(&nodes_to_plain_label(&expr.nodes));
                out.push(')');
            }
            Node::Abs { body } => {
                out.push('|');
                out.push_str(&nodes_to_plain_label(&body.nodes));
                out.push('|');
            }
            Node::Sum { expr, .. } => {
                out.push_str("Σ(");
                out.push_str(&nodes_to_plain_label(&expr.nodes));
                out.push(')');
            }
            Node::Prod { expr, .. } => {
                out.push_str("Π(");
                out.push_str(&nodes_to_plain_label(&expr.nodes));
                out.push(')');
            }
        }
    }
    out.trim().to_string()
}

pub fn format_root_label_latex(label: &str) -> String {
    match label {
        "x₁" => "x_{1}".to_string(),
        "x₂" => "x_{2}".to_string(),
        "x₃" => "x_{3}".to_string(),
        "x₄" => "x_{4}".to_string(),
        "x₅" => "x_{5}".to_string(),
        "x₆" => "x_{6}".to_string(),
        other => {
            if let Some(rest) = other.strip_prefix('x') {
                if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                    return format!("x_{{{}}}", rest);
                }
            }
            other.to_string()
        }
    }
}

pub fn format_root_label_typst(label: &str) -> String {
    match label {
        "x₁" => "x_1".to_string(),
        "x₂" => "x_2".to_string(),
        "x₃" => "x_3".to_string(),
        "x₄" => "x_4".to_string(),
        "x₅" => "x_5".to_string(),
        "x₆" => "x_6".to_string(),
        other => {
            if let Some(rest) = other.strip_prefix('x') {
                if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                    return if rest.len() == 1 {
                        format!("x_{}", rest)
                    } else {
                        format!("x_({})", rest)
                    };
                }
            }
            other.to_string()
        }
    }
}

fn split_equation_sides(slot: &Slot) -> (Slot, Slot) {
    let nodes = strip_trailing_sto(&slot.nodes);
    if let Some(pos) = nodes.iter().position(|n| matches!(n, Node::Eq)) {
        (
            Slot::from_nodes(nodes[..pos].to_vec()),
            Slot::from_nodes(nodes[pos + 1..].to_vec()),
        )
    } else {
        (
            Slot::from_nodes(nodes.to_vec()),
            Slot::from_nodes(vec![Node::Digit('0')]),
        )
    }
}

fn escape_latex_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\textbackslash{}"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '%' => out.push_str("\\%"),
            '&' => out.push_str("\\&"),
            '#' => out.push_str("\\#"),
            '_' => out.push_str("\\_"),
            '$' => out.push_str("\\$"),
            other => out.push(other),
        }
    }
    out
}

fn escape_typst_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            other => out.push(other),
        }
    }
    out
}

pub fn format_numeric_copy_latex(input: &Slot, output: &FormattedOutput) -> String {
    let expr = slot_to_latex(input);
    let res = output.latex_text();
    if expr.is_empty() {
        res
    } else if res.is_empty() {
        expr
    } else {
        format!("{} = {}", expr, res)
    }
}

pub fn format_numeric_copy_typst(input: &Slot, output: &FormattedOutput) -> String {
    let expr = slot_to_typst(input);
    let res = output.typst_text();
    if expr.is_empty() {
        res
    } else if res.is_empty() {
        expr
    } else {
        format!("{} = {}", expr, res)
    }
}

pub fn format_equation_copy_latex(
    input: &Slot,
    roots: &[SolvedRoot],
    note: &str,
    use_exact: bool,
    rounding: RoundingMode,
    allow_denom_radicals: bool,
) -> String {
    let (lhs_slot, rhs_slot) = split_equation_sides(input);
    let lhs = slot_to_latex(&lhs_slot);
    let rhs = slot_to_latex(&rhs_slot);

    if roots.is_empty() {
        let msg = if note.is_empty() { "Sin solución" } else { note };
        return format!(
            "\\begin{{aligned}}\n&{} = {} \\\\\n&\\text{{{}}}\n\\end{{aligned}}",
            lhs,
            rhs,
            escape_latex_text(msg)
        );
    }

    let mut lines = Vec::with_capacity(roots.len() + 1);
    lines.push(format!("{} &= {}", lhs, rhs));
    for r in roots {
        let fmt = if use_exact {
            r.format_exact(rounding, ".", allow_denom_radicals)
        } else {
            r.format_decimal(rounding, ".")
        };
        lines.push(format!(
            "{} &= {}",
            format_root_label_latex(&r.label),
            fmt.latex_text()
        ));
    }
    format!("\\begin{{aligned}}\n{}\n\\end{{aligned}}", lines.join(" \\\\\n"))
}

pub fn format_equation_copy_typst(
    input: &Slot,
    roots: &[SolvedRoot],
    note: &str,
    use_exact: bool,
    rounding: RoundingMode,
    allow_denom_radicals: bool,
) -> String {
    let (lhs_slot, rhs_slot) = split_equation_sides(input);
    let lhs = slot_to_typst(&lhs_slot);
    let rhs = slot_to_typst(&rhs_slot);

    if roots.is_empty() {
        let msg = if note.is_empty() { "Sin solución" } else { note };
        return format!("{} = {} \\\n\"{}\"", lhs, rhs, escape_typst_string(msg));
    }

    let mut lines = Vec::with_capacity(roots.len() + 1);
    lines.push(format!("{} &= {}", lhs, rhs));
    for r in roots {
        let fmt = if use_exact {
            r.format_exact(rounding, ".", allow_denom_radicals)
        } else {
            r.format_decimal(rounding, ".")
        };
        lines.push(format!(
            "{} &= {}",
            format_root_label_typst(&r.label),
            fmt.typst_text()
        ));
    }
    lines.join(" \\\n")
}

pub fn format_system_copy_latex(
    equations: &[Slot],
    res: &SystemSolveOutput,
    use_exact: bool,
    rounding: RoundingMode,
    allow_denom_radicals: bool,
) -> String {
    if res.status == "none" || res.status == "error" {
        return String::new();
    }
    let eq_lines: Vec<String> = equations
        .iter()
        .filter(|eq| !strip_trailing_sto(&eq.nodes).is_empty())
        .map(|eq| {
            let (lhs, rhs) = split_equation_sides(eq);
            format!("{} = {}", slot_to_latex(&lhs), slot_to_latex(&rhs))
        })
        .collect();
    if eq_lines.is_empty() {
        return String::new();
    }

    let cases = format!("\\begin{{cases}}\n{}\n\\end{{cases}}", eq_lines.join(" \\\\\n"));
    let mut lines = vec![format!("&{}", cases)];

    if res.sets.len() == 1 {
        for root in &res.sets[0].values {
            let fmt = if use_exact {
                root.format_exact(rounding, ".", allow_denom_radicals)
            } else {
                root.format_decimal(rounding, ".")
            };
            lines.push(format!(
                "&{} = {}",
                format_root_label_latex(&root.label),
                fmt.latex_text()
            ));
        }
    } else if res.sets.len() > 1 {
        for (idx, set) in res.sets.iter().enumerate() {
            let parts: Vec<String> = set
                .values
                .iter()
                .map(|root| {
                    let fmt = if use_exact {
                        root.format_exact(rounding, ".", allow_denom_radicals)
                    } else {
                        root.format_decimal(rounding, ".")
                    };
                    format!(
                        "{} = {}",
                        format_root_label_latex(&root.label),
                        fmt.latex_text()
                    )
                })
                .collect();
            lines.push(format!(
                "&\\text{{Solución {}: }} {}",
                idx + 1,
                parts.join(",\\; ")
            ));
        }
    } else {
        let fallback = if res.status == "infinite" {
            "Infinitas soluciones"
        } else {
            "Sin solución"
        };
        let msg = if res.message.is_empty() {
            fallback
        } else {
            res.message.as_str()
        };
        lines.push(format!("&\\text{{{}}}", escape_latex_text(msg)));
    }

    format!("\\begin{{aligned}}\n{}\n\\end{{aligned}}", lines.join(" \\\\\n"))
}

pub fn format_system_copy_typst(
    equations: &[Slot],
    res: &SystemSolveOutput,
    use_exact: bool,
    rounding: RoundingMode,
    allow_denom_radicals: bool,
) -> String {
    if res.status == "none" || res.status == "error" {
        return String::new();
    }
    let eq_lines: Vec<String> = equations
        .iter()
        .filter(|eq| !strip_trailing_sto(&eq.nodes).is_empty())
        .map(|eq| {
            let (lhs, rhs) = split_equation_sides(eq);
            format!("{} = {}", slot_to_typst(&lhs), slot_to_typst(&rhs))
        })
        .collect();
    if eq_lines.is_empty() {
        return String::new();
    }

    let cases_inner: Vec<String> = eq_lines.iter().map(|l| format!("  {},", l)).collect();
    let cases = format!("cases(\n{}\n)", cases_inner.join("\n"));
    let mut lines = vec![cases];

    if res.sets.len() == 1 {
        for root in &res.sets[0].values {
            let fmt = if use_exact {
                root.format_exact(rounding, ".", allow_denom_radicals)
            } else {
                root.format_decimal(rounding, ".")
            };
            lines.push(format!(
                "{} = {}",
                format_root_label_typst(&root.label),
                fmt.typst_text()
            ));
        }
    } else if res.sets.len() > 1 {
        for (idx, set) in res.sets.iter().enumerate() {
            let parts: Vec<String> = set
                .values
                .iter()
                .map(|root| {
                    let fmt = if use_exact {
                        root.format_exact(rounding, ".", allow_denom_radicals)
                    } else {
                        root.format_decimal(rounding, ".")
                    };
                    format!(
                        "{} = {}",
                        format_root_label_typst(&root.label),
                        fmt.typst_text()
                    )
                })
                .collect();
            lines.push(format!(
                "\"Solución {}: \" {}",
                idx + 1,
                parts.join(", quad ")
            ));
        }
    } else {
        let fallback = if res.status == "infinite" {
            "Infinitas soluciones"
        } else {
            "Sin solución"
        };
        let msg = if res.message.is_empty() {
            fallback
        } else {
            res.message.as_str()
        };
        lines.push(format!("\"{}\"", escape_typst_string(msg)));
    }

    lines.join(" \\\n")
}

pub fn format_system_copy_plain(
    res: &SystemSolveOutput,
    use_exact: bool,
    rounding: RoundingMode,
    decimal_sep: &str,
    allow_denom_radicals: bool,
) -> String {
    if res.status == "none" || res.status == "error" {
        return String::new();
    }
    if res.sets.len() == 1 {
        let parts: Vec<String> = res.sets[0]
            .values
            .iter()
            .map(|root| {
                let fmt = if use_exact {
                    root.format_exact(rounding, decimal_sep, allow_denom_radicals)
                } else {
                    root.format_decimal(rounding, decimal_sep)
                };
                format!("{} = {}", root.label, fmt.copy_text)
            })
            .collect();
        parts.join(", ")
    } else if res.sets.len() > 1 {
        let sets_str: Vec<String> = res
            .sets
            .iter()
            .enumerate()
            .map(|(idx, set)| {
                let parts: Vec<String> = set
                    .values
                    .iter()
                    .map(|root| {
                        let fmt = if use_exact {
                            root.format_exact(rounding, decimal_sep, allow_denom_radicals)
                        } else {
                            root.format_decimal(rounding, decimal_sep)
                        };
                        format!("{} = {}", root.label, fmt.copy_text)
                    })
                    .collect();
                format!("Solución {}: {}", idx + 1, parts.join(", "))
            })
            .collect();
        sets_str.join("; ")
    } else if !res.message.is_empty() {
        res.message.clone()
    } else if res.status == "infinite" {
        "Infinitas soluciones".to_string()
    } else {
        "Sin solución".to_string()
    }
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
        OutputNode::Const { text, italic } => {
            w.obj(|w, first| {
                w.field_str("kind", "const", first);
                w.field_str("text", text, first);
                w.field_str("sub", "", first);
                w.field_bool("italic", *italic, first);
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
        OutputNode::Pow { base, exp } => {
            w.obj(|w, first| {
                w.field_str("kind", "pow", first);
                w.push_key("base", first);
                write_output_nodes_slot(w, base);
                w.push_key("exp", first);
                write_output_nodes_slot(w, exp);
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

#[allow(clippy::too_many_arguments)]
pub fn format_numeric_result(
    val: Complex,
    exact: Option<&crate::exact::ExactVal>,
    mode: FormatMode,
    angle_mode: AngleMode,
    rounding: RoundingMode,
    decimal_sep: &str,
    allow_newline: bool,
    allow_denom_radicals: bool,
) -> FormattedOutput {
    match mode {
        FormatMode::Fraction => {
            if let Some(ex) = exact {
                if let Some(out) =
                    crate::exact::format_exact_val(ex, allow_newline, allow_denom_radicals)
                {
                    if out.is_fraction
                        || matches!(rounding, RoundingMode::Norm1 | RoundingMode::Norm2)
                    {
                        return out;
                    }
                }
            }
            format_complex_opts(val, FormatMode::Fraction, angle_mode, rounding, decimal_sep, allow_newline)
        }
        FormatMode::Decimal => {
            format_complex_opts(val, FormatMode::Decimal, angle_mode, rounding, decimal_sep, allow_newline)
        }
        FormatMode::Polar { exact: use_exact } => {
            if use_exact {
                if let Some(ex) = exact {
                    if let Some(out) =
                        crate::exact::format_polar_exact(ex, angle_mode, allow_denom_radicals)
                    {
                        return out;
                    }
                }
            }
            format_polar(val, angle_mode, rounding, decimal_sep)
        }
        FormatMode::PrimeFactors => {
            if let Some(n) = crate::exact::factorizable_i64(val) {
                if let Some((out, _)) = crate::exact::format_prime_factors(n) {
                    return out;
                }
            }
            format_complex_opts(val, FormatMode::Decimal, angle_mode, rounding, decimal_sep, allow_newline)
        }
        other => format_complex_opts(val, other, angle_mode, rounding, decimal_sep, allow_newline),
    }
}

pub fn format_complex(
    val: Complex,
    mode: FormatMode,
    rounding: RoundingMode,
    decimal_sep: &str,
) -> FormattedOutput {
    format_complex_opts(val, mode, AngleMode::Deg, rounding, decimal_sep, true)
}

pub fn format_complex_with_angle(
    val: Complex,
    mode: FormatMode,
    angle_mode: AngleMode,
    rounding: RoundingMode,
    decimal_sep: &str,
) -> FormattedOutput {
    format_complex_opts(val, mode, angle_mode, rounding, decimal_sep, true)
}

pub fn format_complex_inline(
    val: Complex,
    mode: FormatMode,
    rounding: RoundingMode,
    decimal_sep: &str,
) -> FormattedOutput {
    format_complex_opts(val, mode, AngleMode::Deg, rounding, decimal_sep, false)
}

fn format_polar(
    val: Complex,
    angle_mode: AngleMode,
    rounding: RoundingMode,
    decimal_sep: &str,
) -> FormattedOutput {
    let c = val.clean_tiny();
    if !c.is_finite() {
        return FormattedOutput::empty();
    }
    let r = c.abs();
    let theta = c.arg_in_mode(angle_mode).map(|v| v.re).unwrap_or(0.0);
    if !r.is_finite() || !theta.is_finite() {
        return FormattedOutput::empty();
    }
    let r_fmt = format_decimal(r, rounding, decimal_sep);
    let t_fmt = format_decimal(theta, rounding, decimal_sep);

    let unit_str = match angle_mode {
        AngleMode::Deg => "°",
        AngleMode::Rad => " rad",
        AngleMode::Gra => " gra",
    };

    let mut nodes = Vec::with_capacity(r_fmt.nodes.len() + t_fmt.nodes.len() + 2);
    nodes.extend(r_fmt.nodes);
    nodes.push(OutputNode::Op("∠".to_string()));
    nodes.extend(t_fmt.nodes);
    nodes.push(OutputNode::Text(unit_str.to_string()));

    let copy_text = format!("{}∠{}{}", r_fmt.copy_text, t_fmt.copy_text, unit_str);
    FormattedOutput {
        nodes,
        copy_text,
        is_fraction: false,
    }
}

fn format_complex_opts(
    val: Complex,
    mode: FormatMode,
    angle_mode: AngleMode,
    rounding: RoundingMode,
    decimal_sep: &str,
    allow_newline: bool,
) -> FormattedOutput {
    if matches!(mode, FormatMode::Polar { .. }) {
        return format_polar(val, angle_mode, rounding, decimal_sep);
    }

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
        FormatMode::Decimal | FormatMode::Polar { .. } | FormatMode::PrimeFactors => {
            format_decimal(num, rounding, decimal_sep)
        }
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
            let total_len = usize::from(neg) + digit_count(p) + digit_count(q);
            if total_len <= 9 {
                return Some((neg, p, q));
            } else {
                return None;
            }
        }

        // Early stop once total length already exceeds 9 digits
        if usize::from(neg) + digit_count(p) + digit_count(q) > 9 {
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

    let s_str = if s_cs.is_multiple_of(100) {
        (s_cs / 100).to_string()
    } else if s_cs.is_multiple_of(10) {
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

/// Computes `num * 10^(-exp)` safely without intermediate overflow/underflow
/// across the entire finite `f64` range (including subnormals down to `5e-324`
/// and numbers near `±1.79e308`).
fn div_pow10_safe(num: f64, exp: i32) -> f64 {
    if num == 0.0 || exp == 0 || !num.is_finite() {
        return num;
    }
    let mut rem = exp.saturating_neg();
    let mut val = num;
    while rem > 300 {
        val *= 1e300;
        rem -= 300;
    }
    while rem < -300 {
        val *= 1e-300;
        rem += 300;
    }
    if rem >= 0 {
        val * 10f64.powi(rem)
    } else {
        val / 10f64.powi(-rem)
    }
}

fn format_eng(
    num: f64,
    level: i32,
    rounding: RoundingMode,
    decimal_sep: &str,
) -> FormattedOutput {
    if !num.is_finite() {
        return FormattedOutput::empty();
    }
    let exp = if num == 0.0 {
        0
    } else {
        let base_exp = (num.abs().log10() / 3.0).floor() as i32;
        (base_exp + level - 4) * 3
    };
    let coeff = if num == 0.0 {
        0.0
    } else {
        div_pow10_safe(num, exp)
    };
    if !coeff.is_finite() {
        return format_scientific(num, None, decimal_sep);
    }
    let coeff_str = match rounding {
        RoundingMode::Fix(places) => format_fixed_decimal(coeff, places as usize, decimal_sep),
        RoundingMode::Norm1 | RoundingMode::Norm2 => format_sig_figs(coeff, 10, decimal_sep),
    };
    if exp == 0 {
        build_plain_output(&coeff_str)
    } else {
        build_sci_output(&coeff_str, exp)
    }
}

fn round_fixed_carry_safe(num: f64, places: usize) -> f64 {
    if num == 0.0 || !num.is_finite() {
        return 0.0;
    }
    let p = places.min(9);
    let abs = num.abs();
    let int_part = abs.trunc();
    let frac_part = abs.fract();
    let scale = 10f64.powi(p as i32);
    let frac_scaled = (frac_part * scale).round();
    let mag = if frac_scaled >= scale {
        int_part + 1.0
    } else {
        int_part + frac_scaled / scale
    };
    if mag == 0.0 {
        0.0
    } else if num < 0.0 {
        -mag
    } else {
        mag
    }
}

fn format_decimal(num: f64, rounding: RoundingMode, decimal_sep: &str) -> FormattedOutput {
    if !num.is_finite() {
        return FormattedOutput::empty();
    }
    let abs = num.abs();

    match rounding {
        RoundingMode::Fix(places) => {
            let p = (places as usize).min(9);
            if abs >= 1e10 {
                return format_scientific(num, Some(p), decimal_sep);
            }
            let rounded = round_fixed_carry_safe(num, p);
            if !rounded.is_finite() || rounded.abs() >= 1e10 {
                return format_scientific(rounded, Some(p), decimal_sep);
            }
            let s = format_fixed_decimal(num, p, decimal_sep);
            build_plain_output(&s)
        }
        RoundingMode::Norm1 | RoundingMode::Norm2 => {
            let lower = match rounding {
                RoundingMode::Norm1 => 1e-2,
                RoundingMode::Norm2 => 1e-9,
                _ => 1e-2,
            };
            // Bypass round_sig_figs for large magnitudes and let format_scientific round the mantissa
            if abs >= 1e10 {
                return format_scientific(num, None, decimal_sep);
            }
            let rounded = round_sig_figs(num, 10);
            if !rounded.is_finite() {
                return format_scientific(num, None, decimal_sep);
            }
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
    if !num.is_finite() {
        return FormattedOutput::empty();
    }
    let fix_places = fix_places.map(|p| p.min(9));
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
    let mut mant = div_pow10_safe(abs, exp);
    if !mant.is_finite() {
        return FormattedOutput::empty();
    }
    if mant < 1.0 && mant > 0.0 {
        mant *= 10.0;
        exp = exp.saturating_sub(1);
    } else if mant >= 10.0 {
        mant /= 10.0;
        exp = exp.saturating_add(1);
    }

    // Round mantissa and handle carry to 10.0
    let mant_rounded = match fix_places {
        Some(p) => round_fixed_carry_safe(mant, p),
        None => round_sig_figs(mant, 10),
    };
    if mant_rounded >= 10.0 {
        mant = mant_rounded / 10.0;
        exp = exp.saturating_add(1);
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
    let shift = sig.saturating_sub(1).saturating_sub(exp);
    if (0..=300).contains(&shift) {
        let sc = 10f64.powi(shift);
        let r = (num * sc).round() / sc;
        if !r.is_finite() {
            num
        } else if r == 0.0 {
            0.0
        } else {
            r
        }
    } else if (-300..0).contains(&shift) {
        let sc = 10f64.powi(-shift);
        let r = (num / sc).round() * sc;
        if !r.is_finite() {
            num
        } else if r == 0.0 {
            0.0
        } else {
            r
        }
    } else {
        num
    }
}

fn format_fixed_decimal(num: f64, places: usize, decimal_sep: &str) -> String {
    if !num.is_finite() {
        return "0".to_string();
    }
    let p = places.min(9);
    let abs = num.abs();
    let int_part = abs.trunc();
    let frac_part = abs.fract();
    let scale = 10f64.powi(p as i32);
    let frac_scaled = (frac_part * scale).round();
    let (int_carried, frac_int) = if frac_scaled >= scale {
        (int_part + 1.0, 0u64)
    } else {
        (int_part, frac_scaled as u64)
    };
    let is_zero = int_carried == 0.0 && frac_int == 0;
    let sign = if num < 0.0 && !is_zero { "-" } else { "" };
    if p == 0 {
        format!("{}{:.0}", sign, int_carried)
    } else {
        format!(
            "{}{:.0}{}{:0>width$}",
            sign,
            int_carried,
            decimal_sep,
            frac_int,
            width = p
        )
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
