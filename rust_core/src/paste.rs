//! Clipboard parser for Plain text, LaTeX, and Typst numbers, expressions,
//! equations, and systems (`\begin{cases}`, `cases(...)`, or multi-line `=`).
//!
//! Produces native CalculaR 2D `Slot` trees directly (remembering that
//! `Node::Func(f)` already implies the opening parenthesis `(`).

use crate::ast::{ConstKind, FuncKind, Node, OpKind, Slot, VarKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteFormat {
    Plain,
    Latex,
    Typst,
}

impl PasteFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            PasteFormat::Plain => "plain",
            PasteFormat::Latex => "latex",
            PasteFormat::Typst => "typst",
        }
    }

    pub fn display_es(self) -> &'static str {
        match self {
            PasteFormat::Plain => "Texto",
            PasteFormat::Latex => "LaTeX",
            PasteFormat::Typst => "Typst",
        }
    }
}

#[derive(Clone, Debug)]
pub enum ParsedPaste {
    Single(Slot),
    System(Vec<Slot>),
}

pub fn parse_clipboard_text(raw: &str) -> Result<(ParsedPaste, PasteFormat), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("El portapapeles está vacío".to_string());
    }

    // Limit absurd inputs cleanly
    if trimmed.len() > 8000 {
        return Err("Texto pegado demasiado largo".to_string());
    }

    let format = detect_format(trimmed);
    let cleaned = preprocess(trimmed);
    if cleaned.trim().is_empty() {
        return Err("No se pudo interpretar el texto pegado".to_string());
    }

    // 1. Check for LaTeX system environments (\begin{cases}, \begin{aligned}, \begin{align*}, \begin{array})
    if let Some(eq_strs) = extract_latex_system(&cleaned) {
        return parse_system_entries(&eq_strs, format);
    }

    // 2. Check for Typst cases(...)
    if let Some(eq_strs) = extract_typst_cases(&cleaned) {
        let fmt = if format == PasteFormat::Plain {
            PasteFormat::Typst
        } else {
            format
        };
        return parse_system_entries(&eq_strs, fmt);
    }

    // 3. Check for multi-line or semicolon-separated system (2..=4 entries with >=2 containing '=')
    if let Some(eq_strs) = extract_multiline_system(&cleaned) {
        return parse_system_entries(&eq_strs, format);
    }

    // 4. Single expression or equation
    let single_clean = cleaned.trim();
    let eq_parts = split_top_level_eq(single_clean);
    let slot = if eq_parts.len() == 2 {
        let lhs = parse_expr_to_nodes(eq_parts[0].trim(), format)?;
        let rhs = parse_expr_to_nodes(eq_parts[1].trim(), format)?;
        if lhs.is_empty() || rhs.is_empty() {
            return Err("No se pudo interpretar el texto pegado".to_string());
        }
        let mut nodes = lhs;
        nodes.push(Node::Eq);
        nodes.extend(rhs);
        Slot::from_nodes(nodes)
    } else if eq_parts.len() == 1 {
        let nodes = parse_expr_to_nodes(single_clean, format)?;
        if nodes.is_empty() {
            return Err("No se pudo interpretar el texto pegado".to_string());
        }
        Slot::from_nodes(nodes)
    } else {
        return Err("La ecuación tiene más de un signo =".to_string());
    };

    Ok((ParsedPaste::Single(slot), format))
}

fn parse_system_entries(entries: &[String], format: PasteFormat) -> Result<(ParsedPaste, PasteFormat), String> {
    let non_empty: Vec<&str> = entries
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if non_empty.is_empty() {
        return Err("No se pudo interpretar el sistema pegado".to_string());
    }
    if non_empty.len() > 4 {
        return Err("Máximo 4 ecuaciones por sistema".to_string());
    }
    if non_empty.len() == 1 {
        let eq_parts = split_top_level_eq(non_empty[0]);
        let nodes = if eq_parts.len() == 2 {
            let mut n = parse_expr_to_nodes(eq_parts[0].trim(), format)?;
            n.push(Node::Eq);
            n.extend(parse_expr_to_nodes(eq_parts[1].trim(), format)?);
            n
        } else {
            parse_expr_to_nodes(non_empty[0], format)?
        };
        return Ok((ParsedPaste::Single(Slot::from_nodes(nodes)), format));
    }

    let mut slots = Vec::with_capacity(non_empty.len());
    for entry in non_empty {
        // Strip trailing punctuation like comma/semicolon/period common in LaTeX/Typst cases
        let e = entry
            .trim()
            .trim_end_matches([',', ';', '.'])
            .trim();
        let eq_parts = split_top_level_eq(e);
        if eq_parts.len() > 2 {
            return Err("Una ecuación del sistema tiene más de un signo =".to_string());
        }
        let nodes = if eq_parts.len() == 2 {
            let lhs = parse_expr_to_nodes(eq_parts[0].trim(), format)?;
            let rhs = parse_expr_to_nodes(eq_parts[1].trim(), format)?;
            if lhs.is_empty() || rhs.is_empty() {
                return Err("No se pudo interpretar el sistema pegado".to_string());
            }
            let mut n = lhs;
            n.push(Node::Eq);
            n.extend(rhs);
            n
        } else {
            let n = parse_expr_to_nodes(e, format)?;
            if n.is_empty() {
                return Err("No se pudo interpretar el sistema pegado".to_string());
            }
            n
        };
        slots.push(Slot::from_nodes(nodes));
    }

    Ok((ParsedPaste::System(slots), format))
}

fn detect_format(raw: &str) -> PasteFormat {
    let s = raw.trim();
    if s.contains("\\begin{")
        || s.contains("\\frac")
        || s.contains("\\dfrac")
        || s.contains("\\tfrac")
        || s.contains("\\cfrac")
        || s.contains("\\sqrt")
        || s.contains("\\sin")
        || s.contains("\\cos")
        || s.contains("\\tan")
        || s.contains("\\arcsin")
        || s.contains("\\arccos")
        || s.contains("\\arctan")
        || s.contains("\\sinh")
        || s.contains("\\cosh")
        || s.contains("\\tanh")
        || s.contains("\\ln")
        || s.contains("\\log")
        || s.contains("\\exp")
        || s.contains("\\pi")
        || s.contains("\\times")
        || s.contains("\\cdot")
        || s.contains("\\div")
        || s.contains("\\int")
        || s.contains("\\sum")
        || s.contains("\\prod")
        || s.contains("\\binom")
        || s.contains("\\bmod")
        || s.contains("\\arg")
        || s.contains("\\Re")
        || s.contains("\\Im")
        || s.contains("\\left")
        || s.contains("\\right")
        || s.contains("^{\\circ}")
        || s.contains("\\\\")
    {
        return PasteFormat::Latex;
    }

    let wrapped_dollar = s.starts_with('$') && s.ends_with('$') && s.len() >= 2 && !s.starts_with("$$");
    if s.contains("cases(")
        || s.contains("frac(")
        || s.contains("root(")
        || s.contains("integral")
        || s.contains("sum_(")
        || s.contains("product_(")
        || s.contains(" dif ")
        || s.contains(" times ")
        || s.contains(" dot ")
        || s.contains(" plus ")
        || s.contains(" minus ")
        || s.contains("^(")
        || wrapped_dollar
    {
        return PasteFormat::Typst;
    }

    if s.contains('\\') {
        return PasteFormat::Latex;
    }

    PasteFormat::Plain
}

fn strip_outer_math_delims(mut s: &str) -> &str {
    loop {
        let t = s.trim();
        if t.len() >= 4 && t.starts_with("$$") && t.ends_with("$$") {
            let inner = &t[2..t.len() - 2];
            if !inner.contains("$$") {
                s = inner;
                continue;
            }
            return t;
        } else if t.len() >= 4 && t.starts_with("\\[") && t.ends_with("\\]") {
            let inner = &t[2..t.len() - 2];
            if has_unclosed_outer_pair(inner, "\\[", "\\]") {
                s = inner;
                continue;
            }
            return t;
        } else if t.len() >= 4 && t.starts_with("\\(") && t.ends_with("\\)") {
            let inner = &t[2..t.len() - 2];
            if has_unclosed_outer_pair(inner, "\\(", "\\)") {
                s = inner;
                continue;
            }
            return t;
        } else if t.len() >= 2 && t.starts_with('$') && t.ends_with('$') {
            let inner = &t[1..t.len() - 1];
            if !inner.contains('$') {
                s = inner;
            } else {
                return t;
            }
        } else {
            return t;
        }
    }
}

/// Returns true iff `inner` has balanced (no premature negative depth) `open`/`close` markers.
fn has_unclosed_outer_pair(inner: &str, open: &str, close: &str) -> bool {
    let mut depth = 0i32;
    let bytes = inner.as_bytes();
    let ob = open.as_bytes();
    let cb = close.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i..].starts_with(ob) {
            depth += 1;
            i += ob.len();
        } else if bytes[i..].starts_with(cb) {
            depth -= 1;
            if depth < 0 {
                return false;
            }
            i += cb.len();
        } else {
            i += 1;
        }
    }
    depth == 0
}

const LATEX_STRIP_CMDS: &[&str] = &[
    "\\displaystyle",
    "\\textstyle",
    "\\scriptstyle",
    "\\biggl",
    "\\biggr",
    "\\Biggl",
    "\\Biggr",
    "\\bigl",
    "\\bigr",
    "\\Bigl",
    "\\Bigr",
    "\\left.",
    "\\right.",
    "\\left",
    "\\right",
    "\\qquad",
    "\\quad",
    "\\big",
    "\\Big",
    "\\,",
    "\\;",
    "\\!",
    "\\:",
];

fn preprocess(raw: &str) -> String {
    let inner = strip_outer_math_delims(raw);
    let mut out = String::with_capacity(inner.len() + 16);
    scan_preprocess_into(inner, &mut out, 0);
    out
}

fn scan_preprocess_into(input: &str, out: &mut String, depth: usize) {
    if depth >= 16 {
        out.push_str(input);
        return;
    }
    let mut rest = input;
    let mut prev_ascii_digit = false;

    while let Some(ch) = rest.chars().next() {
        let ch_byte = ch as u32;
        if ch_byte < 128 {
            match ch as u8 {
                b'o' => {
                    if let Some(after) = rest.strip_prefix("op(\"nCr\")") {
                        out.push_str(" nCr ");
                        rest = after;
                        prev_ascii_digit = false;
                        continue;
                    }
                    if let Some(after) = rest.strip_prefix("op(\"nPr\")") {
                        out.push_str(" nPr ");
                        rest = after;
                        prev_ascii_digit = false;
                        continue;
                    }
                    if let Some(after) = rest.strip_prefix("op(\"conj\")") {
                        out.push_str(" conj ");
                        rest = after;
                        prev_ascii_digit = false;
                        continue;
                    }
                }
                b'"' => {
                    if let Some(after) = rest.strip_prefix("\"Ans\"") {
                        out.push_str(" Ans ");
                        rest = after;
                        prev_ascii_digit = false;
                        continue;
                    }
                    if let Some(after) = rest.strip_prefix("\"rad\"") {
                        out.push(' ');
                        rest = after;
                        prev_ascii_digit = false;
                        continue;
                    }
                    if let Some(after) = rest.strip_prefix("\"gra\"") {
                        out.push(' ');
                        rest = after;
                        prev_ascii_digit = false;
                        continue;
                    }
                    if prev_ascii_digit {
                        out.push('°');
                        rest = &rest[1..];
                        prev_ascii_digit = false;
                        continue;
                    }
                }
                b'<' => {
                    if let Some(after) = rest.strip_prefix("<sup>") {
                        if let Some(end) = after.find("</sup>") {
                            let content = after[..end].trim();
                            let tail = after[end + 6..].trim_start();
                            if let Some(rem) = tail.strip_prefix('√') {
                                out.push_str(" \\sqrt[");
                                scan_preprocess_into(content, out, depth + 1);
                                out.push(']');
                                rest = rem;
                                prev_ascii_digit = false;
                                continue;
                            }
                        }
                    }
                }
                b'\\' => {
                    if let Some(after) = rest
                        .strip_prefix("\\lvert")
                        .or_else(|| rest.strip_prefix("\\rvert"))
                        .or_else(|| rest.strip_prefix("\\mid"))
                    {
                        out.push('|');
                        rest = after;
                        prev_ascii_digit = false;
                        continue;
                    }
                    let mut matched_cmd = false;
                    for &cmd in LATEX_STRIP_CMDS {
                        if let Some(after) = rest.strip_prefix(cmd) {
                            out.push(' ');
                            rest = after;
                            prev_ascii_digit = false;
                            matched_cmd = true;
                            break;
                        }
                    }
                    if matched_cmd {
                        continue;
                    }
                    for cmd in ["\\mathrm", "\\text", "\\operatorname"] {
                        if let Some(after) = rest.strip_prefix(cmd) {
                            let trimmed = after.trim_start();
                            if let Some(body_start) = trimmed.strip_prefix('{') {
                                if let Some(end_idx) = find_matching_delim(body_start, '{', '}') {
                                    let ct = body_start[..end_idx].trim();
                                    out.push(' ');
                                    if !ct.is_empty() {
                                        scan_preprocess_into(ct, out, depth + 1);
                                        out.push(' ');
                                    }
                                    rest = &body_start[end_idx + 1..];
                                    prev_ascii_digit = false;
                                    matched_cmd = true;
                                    break;
                                }
                            }
                        }
                    }
                    if matched_cmd {
                        continue;
                    }
                }
                b'~' => {
                    out.push(' ');
                    rest = &rest[1..];
                    prev_ascii_digit = false;
                    continue;
                }
                b'\'' if prev_ascii_digit => {
                    let after = &rest[1..];
                    rest = after
                        .strip_prefix('\'')
                        .or_else(|| after.strip_prefix('’'))
                        .unwrap_or(after);
                    out.push('°');
                    prev_ascii_digit = false;
                    continue;
                }
                b => {
                    out.push(b as char);
                    rest = &rest[1..];
                    prev_ascii_digit = b.is_ascii_digit();
                    continue;
                }
            }
            out.push(ch);
            rest = &rest[1..];
            prev_ascii_digit = false;
            continue;
        }

        let after = &rest[ch.len_utf8()..];
        if let Some(sup_ch) = unicode_sup_char(ch) {
            let mut next_rest = after;
            let mut single = Some(sup_ch);
            let mut sup_buf = String::new();
            while let Some(nc) = next_rest.chars().next() {
                if let Some(sc) = unicode_sup_char(nc) {
                    if let Some(first) = single.take() {
                        sup_buf.push(first);
                    }
                    sup_buf.push(sc);
                    next_rest = &next_rest[nc.len_utf8()..];
                } else {
                    break;
                }
            }
            if let Some(first) = single {
                if first.is_ascii_digit() {
                    out.push('^');
                    out.push(first);
                    prev_ascii_digit = false;
                } else {
                    out.push_str("^(");
                    out.push(first);
                    out.push(')');
                    prev_ascii_digit = false;
                }
            } else {
                out.push_str("^(");
                out.push_str(&sup_buf);
                out.push(')');
                prev_ascii_digit = false;
            }
            rest = next_rest;
            continue;
        }

        match ch {
            '−' | '–' | '—' | '﹣' => out.push('-'),
            '×' | '·' | '⋅' | '∙' => out.push('*'),
            '÷' => out.push('/'),
            '√' => out.push_str(" sqrt "),
            '∛' => out.push_str(" cbrt "),
            '∜' => out.push_str(" qtrt "),
            'π' => out.push_str(" pi "),
            'Σ' | '∑' => out.push_str(" sum "),
            'Π' | '∏' => out.push_str(" product "),
            '∫' => out.push_str(" integral "),
            '[' | '{' | ']' | '}' => out.push(ch),
            '\u{00A0}' | '\u{2009}' | '\u{200A}' | '\u{202F}' => out.push(' '),
            '′' | '″' => out.push('°'),
            '’' if prev_ascii_digit => {
                rest = after
                    .strip_prefix('\'')
                    .or_else(|| after.strip_prefix('’'))
                    .unwrap_or(after);
                out.push('°');
                prev_ascii_digit = false;
                continue;
            }
            '”' if prev_ascii_digit => out.push('°'),
            _ => out.push(ch),
        }
        rest = after;
        prev_ascii_digit = false;
    }
}

fn unicode_sup_char(ch: char) -> Option<char> {
    match ch {
        '⁰' => Some('0'),
        '¹' => Some('1'),
        '²' => Some('2'),
        '³' => Some('3'),
        '⁴' => Some('4'),
        '⁵' => Some('5'),
        '⁶' => Some('6'),
        '⁷' => Some('7'),
        '⁸' => Some('8'),
        '⁹' => Some('9'),
        '⁻' => Some('-'),
        '⁺' => Some('+'),
        _ => None,
    }
}

fn find_matching_delim(s: &str, open: char, close: char) -> Option<usize> {
    let mut depth = 1usize;
    for (idx, ch) in s.char_indices() {
        if ch == open {
            depth += 1;
        } else if ch == close {
            depth -= 1;
            if depth == 0 {
                return Some(idx);
            }
        }
    }
    None
}

fn extract_latex_system(s: &str) -> Option<Vec<String>> {
    for env in ["cases", "aligned", "align*", "align", "array"] {
        let begin = format!("\\begin{{{}}}", env);
        let end = format!("\\end{{{}}}", env);
        if let Some(bpos) = s.find(&begin) {
            let mut body_start = bpos + begin.len();
            // Skip column spec {ll} for \begin{array}{...}
            if env == "array" {
                let after = s[body_start..].trim_start();
                if let Some(spec) = after.strip_prefix('{') {
                    if let Some(spec_end) = find_matching_delim(spec, '{', '}') {
                        let offset = s[body_start..].len() - after.len();
                        body_start += offset + 1 + spec_end + 1;
                    }
                }
            }
            if let Some(epos) = s[body_start..].find(&end) {
                let body = &s[body_start..body_start + epos];
                let rows: Vec<String> = body
                    .split("\\\\")
                    .map(|row| row.replace('&', " ").trim().to_string())
                    .filter(|row| !row.is_empty())
                    .collect();
                if !rows.is_empty() {
                    return Some(rows);
                }
            }
        }
    }
    None
}

fn extract_typst_cases(s: &str) -> Option<Vec<String>> {
    let t = s.trim();
    let idx = t.find("cases(")?;
    let prefix = t[..idx].trim();
    if !prefix.is_empty() {
        return None;
    }
    let after = &t[idx + "cases(".len()..];
    let end = find_matching_delim(after, '(', ')')?;
    let trailing = after[end + 1..].trim();
    if !trailing.is_empty()
        && !trailing.starts_with("=>")
        && !trailing.starts_with("->")
        && !trailing.starts_with('⇒')
        && !trailing.starts_with('→')
        && !trailing.starts_with('|')
        && !trailing.starts_with(';')
    {
        return None;
    }
    let body = &after[..end];

    // Prefer splitting on '\' or newline if present
    if body.contains('\n') || body.contains('\\') {
        let rows: Vec<String> = body
            .replace("\\\\", "\n")
            .replace('\\', "\n")
            .split('\n')
            .map(|r| r.replace('&', " ").trim().trim_end_matches(',').trim().to_string())
            .filter(|r| !r.is_empty())
            .collect();
        if rows.len() >= 2 {
            return Some(rows);
        }
    }

    // Otherwise split on top-level commas (checking if decimal comma appears)
    let comma_parts = split_top_level_commas(body);
    if comma_parts.len() >= 2 && comma_parts.iter().all(|p| p.contains('=')) {
        return Some(
            comma_parts
                .into_iter()
                .map(|p| p.replace('&', " ").trim().to_string())
                .filter(|p| !p.is_empty())
                .collect(),
        );
    }
    if comma_parts.len() >= 2 {
        // Rejoin accidental decimal comma splits where a part has no '='
        let mut merged: Vec<String> = Vec::new();
        for part in comma_parts {
            let p = part.replace('&', " ").trim().to_string();
            if p.is_empty() {
                continue;
            }
            if !p.contains('=') && !merged.is_empty() {
                if let Some(last) = merged.last_mut() {
                    last.push(',');
                    last.push_str(&p);
                }
            } else {
                merged.push(p);
            }
        }
        if merged.len() >= 2 {
            return Some(merged);
        }
    }

    None
}

fn extract_multiline_system(s: &str) -> Option<Vec<String>> {
    // Try newline split first
    let lines: Vec<String> = s
        .lines()
        .map(|l| {
            strip_outer_math_delims(l)
                .replace('&', " ")
                .trim()
                .trim_end_matches('\\')
                .trim()
                .to_string()
        })
        .filter(|l| !l.is_empty())
        .collect();
    if lines.len() >= 2 {
        let eq_count = lines.iter().filter(|l| l.contains('=')).count();
        if eq_count >= 2 {
            return Some(lines);
        }
    }

    // Try semicolon split
    if s.contains(';') {
        let parts: Vec<String> = s
            .split(';')
            .map(|l| strip_outer_math_delims(l).trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        if parts.len() >= 2 && parts.iter().filter(|l| l.contains('=')).count() >= 2 {
            return Some(parts);
        }
    }

    None
}

fn split_top_level_commas(s: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut p_depth = 0usize;
    let mut b_depth = 0usize;
    let mut k_depth = 0usize;
    for ch in s.chars() {
        match ch {
            '(' => {
                p_depth += 1;
                cur.push(ch);
            }
            ')' => {
                p_depth = p_depth.saturating_sub(1);
                cur.push(ch);
            }
            '[' => {
                b_depth += 1;
                cur.push(ch);
            }
            ']' => {
                b_depth = b_depth.saturating_sub(1);
                cur.push(ch);
            }
            '{' => {
                k_depth += 1;
                cur.push(ch);
            }
            '}' => {
                k_depth = k_depth.saturating_sub(1);
                cur.push(ch);
            }
            ',' if p_depth == 0 && b_depth == 0 && k_depth == 0 => {
                parts.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    if !cur.trim().is_empty() {
        parts.push(cur.trim().to_string());
    }
    parts
}

fn split_top_level_eq(s: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut p_depth = 0usize;
    let mut b_depth = 0usize;
    let mut k_depth = 0usize;
    for ch in s.chars() {
        match ch {
            '(' => {
                p_depth += 1;
                cur.push(ch);
            }
            ')' => {
                p_depth = p_depth.saturating_sub(1);
                cur.push(ch);
            }
            '[' => {
                b_depth += 1;
                cur.push(ch);
            }
            ']' => {
                b_depth = b_depth.saturating_sub(1);
                cur.push(ch);
            }
            '{' => {
                k_depth += 1;
                cur.push(ch);
            }
            '}' => {
                k_depth = k_depth.saturating_sub(1);
                cur.push(ch);
            }
            '=' if p_depth == 0 && b_depth == 0 && k_depth == 0 => {
                parts.push(cur);
                cur = String::new();
            }
            _ => cur.push(ch),
        }
    }
    parts.push(cur);
    parts
}

// ---------------------------------------------------------------------------
// Recursive-descent AST builder: converts Plain / LaTeX / Typst into `Vec<Node>`
// ---------------------------------------------------------------------------

struct ExprParser {
    chars: Vec<char>,
    pos: usize,
    format: PasteFormat,
    in_arg_list: bool,
    abs_depth: usize,
}

fn parse_expr_to_nodes(input: &str, format: PasteFormat) -> Result<Vec<Node>, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Expresión vacía".to_string());
    }
    let mut p = ExprParser {
        chars: trimmed.chars().collect(),
        pos: 0,
        format,
        in_arg_list: false,
        abs_depth: 0,
    };
    let nodes = p.parse_expr(0)?;
    p.skip_ws();
    if p.pos < p.chars.len() {
        return Err("No se pudo interpretar el texto pegado".to_string());
    }
    if nodes.is_empty() {
        return Err("No se pudo interpretar el texto pegado".to_string());
    }
    Ok(nodes)
}

impl ExprParser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn starts_with(&self, pat: &str) -> bool {
        for (idx, ch) in (self.pos..).zip(pat.chars()) {
            if self.chars.get(idx).copied() != Some(ch) {
                return false;
            }
        }
        true
    }

    fn read_word(&mut self) -> String {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c.is_ascii_alphabetic() {
                self.pos += 1;
            } else {
                break;
            }
        }
        self.chars[start..self.pos].iter().collect()
    }

    fn parse_expr(&mut self, depth: usize) -> Result<Vec<Node>, String> {
        if depth > 48 {
            return Err("Expresión demasiado anidada".to_string());
        }
        let mut out: Vec<Node> = Vec::new();
        loop {
            self.skip_ws();
            let Some(ch) = self.peek() else {
                break;
            };
            if matches!(ch, ')' | '}' | ']' | '=') {
                break;
            }
            if ch == ',' && self.in_arg_list {
                break;
            }
            if ch == '|'
                && self.abs_depth > 0
                && !out.is_empty()
                && !matches!(out.last(), Some(Node::Op(_) | Node::Eq))
            {
                break;
            }

            if ch == '+' {
                self.pos += 1;
                if !out.is_empty() {
                    out.push(Node::Op(OpKind::Plus));
                }
                continue;
            }
            if ch == '-' {
                self.pos += 1;
                out.push(Node::Op(OpKind::Minus));
                continue;
            }
            if ch == '*' {
                self.pos += 1;
                // Fold `× 10^{...}` or `* 10^(...)` directly into Node::Pow10 when preceded by a number/atom
                if self.try_parse_times_pow10(&mut out, depth)? {
                    continue;
                }
                out.push(Node::Op(OpKind::Mul));
                continue;
            }
            if ch == '/' {
                self.pos += 1;
                self.skip_ws();
                let num_nodes = pop_prev_frac_operand(&mut out);
                let den_nodes = self.parse_frac_operand(depth + 1)?;
                if num_nodes.is_empty() || den_nodes.is_empty() {
                    return Err("No se pudo interpretar la fracción pegada".to_string());
                }
                out.push(Node::Frac {
                    num: Slot::from_nodes(strip_outer_parens(num_nodes)),
                    den: Slot::from_nodes(strip_outer_parens(den_nodes)),
                });
                continue;
            }
            if ch == '^' {
                self.pos += 1;
                self.apply_caret_or_degree(&mut out, depth)?;
                continue;
            }
            if ch == '!' {
                self.pos += 1;
                out.push(Node::Factorial);
                continue;
            }
            if ch == '%' {
                self.pos += 1;
                out.push(Node::Const(ConstKind::Percent));
                continue;
            }
            if ch == '°' {
                self.pos += 1;
                out.push(Node::Degree);
                continue;
            }
            if ch == '∠' {
                self.pos += 1;
                out.push(Node::Op(OpKind::PolarAngle));
                continue;
            }
            if ch.is_ascii_alphabetic()
                && !out.is_empty()
                && !matches!(out.last(), Some(Node::Op(_) | Node::Eq | Node::LParen))
            {
                let save = self.pos;
                let word = self.read_word();
                if (word.eq_ignore_ascii_case("rad") || word.eq_ignore_ascii_case("gra"))
                    && !matches!(self.peek(), Some('('))
                {
                    continue;
                }
                self.pos = save;
            }

            let atom = self.parse_atom(depth + 1)?;
            if atom.is_empty() {
                return Err("No se pudo interpretar el texto pegado".to_string());
            }
            if matches!(atom.as_slice(), [Node::Op(OpKind::Mul)])
                && self.try_parse_times_pow10(&mut out, depth)?
            {
                continue;
            }
            out.extend(atom);
        }
        Ok(out)
    }

    fn parse_power_rhs(&mut self, depth: usize) -> Result<Vec<Node>, String> {
        if depth > 48 {
            return Err("Expresión demasiado anidada".to_string());
        }
        let mut exp_nodes = strip_outer_parens(self.parse_script_arg(depth + 1)?);
        self.skip_ws();
        if self.peek() == Some('^') {
            self.pos += 1;
            let next_exp = self.parse_power_rhs(depth + 1)?;
            if matches!(next_exp.as_slice(), [Node::Degree]) {
                exp_nodes.push(Node::Degree);
            } else {
                attach_power(&mut exp_nodes, next_exp)?;
            }
        }
        Ok(exp_nodes)
    }

    fn apply_caret_or_degree(&mut self, target: &mut Vec<Node>, depth: usize) -> Result<(), String> {
        let exp_nodes = self.parse_power_rhs(depth)?;
        if matches!(exp_nodes.as_slice(), [Node::Degree]) {
            target.push(Node::Degree);
            Ok(())
        } else {
            attach_power(target, exp_nodes)
        }
    }

    fn parse_frac_operand(&mut self, depth: usize) -> Result<Vec<Node>, String> {
        if depth > 48 {
            return Err("Expresión demasiado anidada".to_string());
        }
        self.skip_ws();
        let mut nodes = Vec::new();
        while let Some(s) = self.peek() {
            if s == '+' {
                self.pos += 1;
                self.skip_ws();
            } else if s == '-' {
                self.pos += 1;
                nodes.push(Node::Op(OpKind::Minus));
                self.skip_ws();
            } else {
                break;
            }
        }
        let atom = self.parse_atom(depth)?;
        if atom.is_empty() {
            return Err("Denominador vacío".to_string());
        }
        nodes.extend(atom);
        // Attach any trailing power/factorial/postfix/polar angle to the denominator operand
        loop {
            self.skip_ws();
            match self.peek() {
                Some('^') => {
                    self.pos += 1;
                    self.apply_caret_or_degree(&mut nodes, depth)?;
                }
                Some('!') => {
                    self.pos += 1;
                    nodes.push(Node::Factorial);
                }
                Some('%') => {
                    self.pos += 1;
                    nodes.push(Node::Const(ConstKind::Percent));
                }
                Some('°') => {
                    self.pos += 1;
                    nodes.push(Node::Degree);
                }
                Some('∠') => {
                    self.pos += 1;
                    nodes.push(Node::Op(OpKind::PolarAngle));
                    let rhs = self.parse_frac_operand(depth + 1)?;
                    nodes.extend(rhs);
                }
                Some(c) if c.is_ascii_alphabetic() => {
                    let save = self.pos;
                    let w = self.read_word();
                    let lw = w.to_ascii_lowercase();
                    if lw == "ncr" || lw == "npr" || lw == "angle" {
                        nodes.push(Node::Op(match lw.as_str() {
                            "ncr" => OpKind::Ncr,
                            "npr" => OpKind::Npr,
                            _ => OpKind::PolarAngle,
                        }));
                        let rhs = self.parse_frac_operand(depth + 1)?;
                        nodes.extend(rhs);
                    } else {
                        self.pos = save;
                        break;
                    }
                }
                _ => break,
            }
        }
        Ok(nodes)
    }

    fn try_parse_times_pow10(&mut self, out: &mut Vec<Node>, depth: usize) -> Result<bool, String> {
        // Only fold `10^{...}` or `10^(...)` into Pow10 if `out` ends with a digit/decimal
        let ends_with_num = matches!(out.last(), Some(Node::Digit(_) | Node::DecimalPoint));
        if !ends_with_num {
            return Ok(false);
        }
        let save = self.pos;
        self.skip_ws();
        if self.starts_with("10") {
            let after_10 = self.pos + 2;
            let next_after = self.chars.get(after_10).copied();
            if next_after == Some('^') {
                self.pos = after_10 + 1;
                let exp_nodes = self.parse_power_rhs(depth)?;
                out.push(Node::Pow10 {
                    exp: Slot::from_nodes(strip_outer_parens(exp_nodes)),
                });
                return Ok(true);
            }
        }
        self.pos = save;
        Ok(false)
    }

    fn parse_script_arg(&mut self, depth: usize) -> Result<Vec<Node>, String> {
        self.skip_ws();
        match self.peek() {
            Some('{') => self.parse_braced_group(depth),
            Some('(') => {
                self.pos += 1;
                let prev_arg = self.in_arg_list;
                self.in_arg_list = false;
                let inner = self.parse_expr(depth)?;
                self.in_arg_list = prev_arg;
                self.skip_ws();
                if self.peek() != Some(')') {
                    return Err("Paréntesis sin cerrar".to_string());
                }
                self.pos += 1;
                Ok(inner)
            }
            Some('-') => {
                self.pos += 1;
                let mut v = vec![Node::Op(OpKind::Minus)];
                let a = self.parse_single_char_or_atom(depth)?;
                v.extend(a);
                Ok(v)
            }
            Some('+') => {
                self.pos += 1;
                self.parse_single_char_or_atom(depth)
            }
            Some(_) => self.parse_single_char_or_atom(depth),
            None => Err("Exponente incompleto".to_string()),
        }
    }

    fn parse_single_char_or_atom(&mut self, depth: usize) -> Result<Vec<Node>, String> {
        self.skip_ws();
        match self.peek() {
            Some(c) if c.is_ascii_digit() || (self.format != PasteFormat::Latex && c == '.') => {
                if self.format == PasteFormat::Latex {
                    self.pos += 1;
                    Ok(vec![Node::Digit(c)])
                } else {
                    let mut nodes = Vec::new();
                    let mut seen_dot = false;
                    while let Some(d) = self.peek() {
                        if d.is_ascii_digit() {
                            nodes.push(Node::Digit(d));
                            self.pos += 1;
                        } else if d == '.' && !seen_dot {
                            seen_dot = true;
                            nodes.push(Node::DecimalPoint);
                            self.pos += 1;
                        } else {
                            break;
                        }
                    }
                    if matches!(nodes.as_slice(), [Node::DecimalPoint]) {
                        return Err("Exponente decimal inválido".to_string());
                    }
                    Ok(nodes)
                }
            }
            Some('{') => self.parse_braced_group(depth),
            Some('\\') => self.parse_latex_command(depth),
            Some(c) if c.is_ascii_alphabetic() => {
                let save = self.pos;
                let word = self.read_word();
                if word.len() == 1 {
                    match word.as_str() {
                        "x" | "X" => Ok(vec![Node::Var(VarKind::X)]),
                        "y" | "Y" => Ok(vec![Node::Var(VarKind::Y)]),
                        "z" | "Z" => Ok(vec![Node::Var(VarKind::Z)]),
                        "w" | "W" => Ok(vec![Node::Var(VarKind::W)]),
                        "e" => Ok(vec![Node::Const(ConstKind::EulerE)]),
                        "i" => Ok(vec![Node::Var(VarKind::ImagI)]),
                        "a" | "A" => Ok(vec![Node::Var(VarKind::A)]),
                        "b" | "B" => Ok(vec![Node::Var(VarKind::B)]),
                        "c" | "C" => Ok(vec![Node::Var(VarKind::C)]),
                        "d" | "D" => Ok(vec![Node::Var(VarKind::D)]),
                        "f" | "F" => Ok(vec![Node::Var(VarKind::F)]),
                        "m" | "M" => Ok(vec![Node::Var(VarKind::M)]),
                        _ => Err("Variable no reconocida en exponente".to_string()),
                    }
                } else {
                    self.pos = save;
                    self.parse_word_atom(depth)
                }
            }
            _ => Err("No se pudo interpretar el exponente".to_string()),
        }
    }

    fn parse_braced_group(&mut self, depth: usize) -> Result<Vec<Node>, String> {
        self.skip_ws();
        if self.peek() != Some('{') {
            return Err("Se esperaba '{'".to_string());
        }
        self.pos += 1;
        let prev_arg = self.in_arg_list;
        self.in_arg_list = false;
        let inner = self.parse_expr(depth)?;
        self.in_arg_list = prev_arg;
        self.skip_ws();
        if self.peek() != Some('}') {
            return Err("Llave '}' sin cerrar".to_string());
        }
        self.pos += 1;
        Ok(inner)
    }

    fn parse_latex_frac_arg(&mut self, depth: usize) -> Result<Vec<Node>, String> {
        self.skip_ws();
        if self.peek() == Some('{') {
            self.parse_braced_group(depth)
        } else {
            self.parse_single_char_or_atom(depth)
        }
    }

    fn parse_atom(&mut self, depth: usize) -> Result<Vec<Node>, String> {
        self.skip_ws();
        let Some(ch) = self.peek() else {
            return Err("Expresión incompleta".to_string());
        };

        if ch.is_ascii_digit() || ch == '.' {
            return self.parse_number();
        }
        if ch == '(' {
            self.pos += 1;
            let prev_arg = self.in_arg_list;
            self.in_arg_list = false;
            let inner = self.parse_expr(depth)?;
            self.in_arg_list = prev_arg;
            self.skip_ws();
            if self.peek() != Some(')') {
                return Err("Paréntesis sin cerrar".to_string());
            }
            self.pos += 1;
            let mut nodes = vec![Node::LParen];
            nodes.extend(inner);
            nodes.push(Node::RParen);
            return Ok(nodes);
        }
        if ch == '{' {
            let inner = self.parse_braced_group(depth)?;
            let mut nodes = vec![Node::LParen];
            nodes.extend(inner);
            nodes.push(Node::RParen);
            return Ok(nodes);
        }
        if ch == '[' {
            self.pos += 1;
            let prev_arg = self.in_arg_list;
            self.in_arg_list = false;
            let inner = self.parse_expr(depth)?;
            self.in_arg_list = prev_arg;
            self.skip_ws();
            if self.peek() != Some(']') {
                return Err("Corchete sin cerrar".to_string());
            }
            self.pos += 1;
            let mut nodes = vec![Node::LParen];
            nodes.extend(inner);
            nodes.push(Node::RParen);
            return Ok(nodes);
        }
        if ch == '|' {
            self.pos += 1;
            let prev_arg = self.in_arg_list;
            self.in_arg_list = false;
            self.abs_depth += 1;
            let inner = self.parse_expr(depth);
            self.abs_depth -= 1;
            self.in_arg_list = prev_arg;
            let inner = inner?;
            self.skip_ws();
            if self.peek() != Some('|') {
                return Err("Barra de valor absoluto sin cerrar".to_string());
            }
            self.pos += 1;
            if inner.is_empty() {
                return Err("Valor absoluto vacío".to_string());
            }
            return Ok(vec![Node::Abs {
                body: Slot::from_nodes(strip_outer_parens(inner)),
            }]);
        }
        if ch == '\\' {
            return self.parse_latex_command(depth);
        }
        if ch.is_ascii_alphabetic() {
            return self.parse_word_atom(depth);
        }

        Err(format!("Símbolo no reconocido: '{}'", ch))
    }

    fn parse_number(&mut self) -> Result<Vec<Node>, String> {
        let start = self.pos;
        let mut raw = String::new();
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || c == '.' {
                raw.push(c);
                self.pos += 1;
            } else if c == ',' && !self.in_arg_list {
                // Only consume ',' inside a number if followed by a digit
                if self.peek_at(1).map(|n| n.is_ascii_digit()).unwrap_or(false) {
                    raw.push(',');
                    self.pos += 1;
                } else {
                    break;
                }
            } else {
                break;
            }
        }
        if raw.is_empty() || raw == "." || raw == "," {
            self.pos = start;
            return Err("Número inválido".to_string());
        }

        // Normalize decimal/thousands separators
        let norm = normalize_number_literal(&raw)?;
        let mut nodes: Vec<Node> = Vec::with_capacity(norm.len() + 4);
        for c in norm.chars() {
            if c.is_ascii_digit() {
                nodes.push(Node::Digit(c));
            } else if c == '.' {
                nodes.push(Node::DecimalPoint);
            }
        }

        // Optional scientific notation: 1.5e-3 / 2.5E+6 (only when followed by digit or sign+digit)
        if matches!(self.peek(), Some('e' | 'E')) {
            let mut j = 1usize;
            let sign = if matches!(self.peek_at(j), Some('+' | '-')) {
                let s = self.peek_at(j).unwrap();
                j += 1;
                Some(s)
            } else {
                None
            };
            if self.peek_at(j).map(|c| c.is_ascii_digit()).unwrap_or(false) {
                self.pos += j;
                let mut exp_nodes = Vec::new();
                if sign == Some('-') {
                    exp_nodes.push(Node::Op(OpKind::Minus));
                }
                while let Some(d) = self.peek() {
                    if d.is_ascii_digit() {
                        exp_nodes.push(Node::Digit(d));
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                nodes.push(Node::Pow10 {
                    exp: Slot::from_nodes(exp_nodes),
                });
            }
        }

        Ok(nodes)
    }

    fn parse_latex_command(&mut self, depth: usize) -> Result<Vec<Node>, String> {
        self.pos += 1; // skip '\'
        let cmd = self.read_word();
        if cmd.is_empty() {
            if let Some(sym) = self.peek() {
                self.pos += 1;
                return match sym {
                    '%' => Ok(vec![Node::Const(ConstKind::Percent)]),
                    '{' => {
                        let inner = self.parse_expr(depth)?;
                        self.skip_ws();
                        if self.starts_with("\\}") {
                            self.pos += 2;
                        } else {
                            return Err("Llave '\\}' sin cerrar".to_string());
                        }
                        let mut nodes = vec![Node::LParen];
                        nodes.extend(inner);
                        nodes.push(Node::RParen);
                        Ok(nodes)
                    }
                    _ => Err("Comando LaTeX no reconocido".to_string()),
                };
            }
            return Err("Comando LaTeX incompleto".to_string());
        }

        match cmd.as_str() {
            "frac" | "dfrac" | "tfrac" | "cfrac" => {
                // Check for derivative \frac{d}{dx}(expr)
                let save = self.pos;
                if let (Ok(num), Ok(den)) = (
                    self.parse_latex_frac_arg(depth + 1),
                    self.parse_latex_frac_arg(depth + 1),
                ) {
                    if is_d_over_dx(&num, &den) {
                        let expr = self.parse_func_arg(depth + 1)?;
                        let at = self.parse_optional_eval_at(depth + 1)?;
                        return Ok(vec![Node::Deriv {
                            expr: Slot::from_nodes(expr),
                            at: Slot::from_nodes(at),
                        }]);
                    }
                    return Ok(vec![Node::Frac {
                        num: Slot::from_nodes(num),
                        den: Slot::from_nodes(den),
                    }]);
                }
                self.pos = save;
                Err("Fracción LaTeX inválida".to_string())
            }
            "sqrt" => {
                self.skip_ws();
                if self.peek() == Some('[') {
                    self.pos += 1;
                    let idx = self.parse_expr(depth + 1)?;
                    self.skip_ws();
                    if self.peek() != Some(']') {
                        return Err("Índice de raíz sin cerrar".to_string());
                    }
                    self.pos += 1;
                    self.skip_ws();
                    let body = if matches!(self.peek(), Some('(' | '-')) {
                        strip_outer_parens(self.parse_sqrt_arg(depth + 1)?)
                    } else {
                        self.parse_latex_frac_arg(depth + 1)?
                    };
                    Ok(vec![Node::NthRoot {
                        index: Slot::from_nodes(idx),
                        body: Slot::from_nodes(body),
                    }])
                } else {
                    let body = self.parse_latex_frac_arg(depth + 1)?;
                    Ok(vec![Node::Sqrt {
                        body: Slot::from_nodes(body),
                    }])
                }
            }
            "binom" | "tbinom" | "dbinom" => {
                let n = self.parse_latex_frac_arg(depth + 1)?;
                let r = self.parse_latex_frac_arg(depth + 1)?;
                let mut out = Vec::new();
                if n.len() > 1 {
                    out.push(Node::LParen);
                    out.extend(n);
                    out.push(Node::RParen);
                } else {
                    out.extend(n);
                }
                out.push(Node::Op(OpKind::Ncr));
                if r.len() > 1 {
                    out.push(Node::LParen);
                    out.extend(r);
                    out.push(Node::RParen);
                } else {
                    out.extend(r);
                }
                Ok(out)
            }
            "pi" => Ok(vec![Node::Const(ConstKind::Pi)]),
            "times" | "cdot" => Ok(vec![Node::Op(OpKind::Mul)]),
            "div" => Ok(vec![Node::Op(OpKind::Div)]),
            "bmod" | "mod" | "pmod" => Ok(vec![Node::Op(OpKind::Mod)]),
            "angle" => Ok(vec![Node::Op(OpKind::PolarAngle)]),
            "plus" => Ok(vec![Node::Op(OpKind::Plus)]),
            "minus" => Ok(vec![Node::Op(OpKind::Minus)]),
            "circ" => Ok(vec![Node::Degree]),
            "exp" => {
                let arg = self.parse_func_arg(depth + 1)?;
                Ok(vec![Node::Pow {
                    base: Slot::from_nodes(vec![Node::Const(ConstKind::EulerE)]),
                    exp: Slot::from_nodes(arg),
                }])
            }
            "int" => self.parse_integral(depth + 1),
            "sum" => self.parse_sum_or_prod(true, depth + 1),
            "prod" => self.parse_sum_or_prod(false, depth + 1),
            "log" => self.parse_log_or_func(FuncKind::Log, depth + 1),
            "ln" => self.parse_named_func(FuncKind::Ln, depth + 1),
            "sin" => self.parse_named_func(FuncKind::Sin, depth + 1),
            "cos" => self.parse_named_func(FuncKind::Cos, depth + 1),
            "tan" => self.parse_named_func(FuncKind::Tan, depth + 1),
            "arcsin" => self.parse_named_func(FuncKind::Asin, depth + 1),
            "arccos" => self.parse_named_func(FuncKind::Acos, depth + 1),
            "arctan" => self.parse_named_func(FuncKind::Atan, depth + 1),
            "sinh" => self.parse_named_func(FuncKind::Sinh, depth + 1),
            "cosh" => self.parse_named_func(FuncKind::Cosh, depth + 1),
            "tanh" => self.parse_named_func(FuncKind::Tanh, depth + 1),
            "arsinh" | "asinh" => self.parse_named_func(FuncKind::Asinh, depth + 1),
            "arcosh" | "acosh" => self.parse_named_func(FuncKind::Acosh, depth + 1),
            "artanh" | "atanh" => self.parse_named_func(FuncKind::Atanh, depth + 1),
            "arg" => self.parse_named_func(FuncKind::Arg, depth + 1),
            "conj" | "overline" => self.parse_named_func(FuncKind::Conj, depth + 1),
            "Re" => self.parse_named_func(FuncKind::RealPart, depth + 1),
            "Im" => self.parse_named_func(FuncKind::ImagPart, depth + 1),
            _ => Err(format!("Comando LaTeX no compatible: \\{}", cmd)),
        }
    }

    fn parse_optional_eval_at(&mut self, depth: usize) -> Result<Vec<Node>, String> {
        self.skip_ws();
        let save = self.pos;
        if self.peek() == Some('|') {
            self.pos += 1;
            self.skip_ws();
            if self.peek() == Some('_') {
                self.pos += 1;
                return self.parse_bound_script_arg(depth);
            }
            self.pos = save;
            return Ok(Vec::new());
        }
        if self.starts_with("_{") {
            self.pos += 1;
            return self.parse_bound_script_arg(depth);
        }
        Ok(Vec::new())
    }

    /// Parses a subscript bound like `{x=1}`, `(x=1)`, `{1}`, or `1`,
    /// stripping any leading `<var>=` assignment prefix.
    fn parse_bound_script_arg(&mut self, depth: usize) -> Result<Vec<Node>, String> {
        self.skip_ws();
        let close = match self.peek() {
            Some('{') => '}',
            Some('(') => ')',
            _ => return self.parse_script_arg(depth),
        };
        self.pos += 1;
        let prev_arg = self.in_arg_list;
        self.in_arg_list = false;
        let first = self.parse_expr(depth)?;
        self.skip_ws();
        let result = if self.peek() == Some('=') {
            self.pos += 1;
            self.parse_expr(depth)?
        } else {
            first
        };
        self.in_arg_list = prev_arg;
        self.skip_ws();
        if self.peek() != Some(close) {
            return Err("Límite sin cerrar".to_string());
        }
        self.pos += 1;
        Ok(strip_outer_parens(result))
    }

    fn parse_named_func(&mut self, func: FuncKind, depth: usize) -> Result<Vec<Node>, String> {
        self.skip_ws();
        // Handle \sin^{-1}(x), ln^(-1)(x), log^(-1)(x), and \sin^2(x) / sin^2(x)
        let mut wrap_pow: Option<Vec<Node>> = None;
        let mut effective = func;
        let mut exp_inv_base: Option<Vec<Node>> = None;

        if self.peek() == Some('^') {
            self.pos += 1;
            let exp = strip_outer_parens(self.parse_script_arg(depth + 1)?);
            let is_inv = matches!(
                exp.as_slice(),
                [Node::Op(OpKind::Minus), Node::Digit('1')]
            );
            if is_inv {
                if func == FuncKind::Ln {
                    exp_inv_base = Some(vec![Node::Const(ConstKind::EulerE)]);
                } else if func == FuncKind::Log {
                    exp_inv_base = Some(vec![Node::Digit('1'), Node::Digit('0')]);
                } else if let Some(inv) = inverse_func(func) {
                    effective = inv;
                } else {
                    wrap_pow = Some(exp);
                }
            } else {
                wrap_pow = Some(exp);
            }
        }

        let arg = self.parse_func_arg(depth + 1)?;
        if let Some(base_nodes) = exp_inv_base {
            return Ok(vec![Node::Pow {
                base: Slot::from_nodes(base_nodes),
                exp: Slot::from_nodes(strip_outer_parens(arg)),
            }]);
        }
        // Remember: Node::Func ALREADY implies the opening '('!
        let mut nodes = Vec::with_capacity(arg.len() + 2);
        nodes.push(Node::Func(effective));
        nodes.extend(arg);
        nodes.push(Node::RParen);
        if let Some(exp) = wrap_pow {
            return Ok(vec![Node::Pow {
                base: Slot::from_nodes(nodes),
                exp: Slot::from_nodes(exp),
            }]);
        }
        Ok(nodes)
    }

    fn parse_log_or_func(&mut self, func: FuncKind, depth: usize) -> Result<Vec<Node>, String> {
        self.skip_ws();
        if self.peek() == Some('_') {
            self.pos += 1;
            let base = self.parse_script_arg(depth + 1)?;
            let arg = self.parse_func_arg(depth + 1)?;
            return Ok(vec![Node::LogN {
                base: Slot::from_nodes(strip_outer_parens(base)),
                arg: Slot::from_nodes(strip_outer_parens(arg)),
            }]);
        }
        self.parse_named_func(func, depth)
    }

    fn parse_func_arg(&mut self, depth: usize) -> Result<Vec<Node>, String> {
        self.skip_ws();
        match self.peek() {
            Some('(') => {
                self.pos += 1;
                let prev_arg = self.in_arg_list;
                self.in_arg_list = false;
                let inner = self.parse_expr(depth)?;
                self.in_arg_list = prev_arg;
                self.skip_ws();
                if self.peek() != Some(')') {
                    return Err("Paréntesis de función sin cerrar".to_string());
                }
                self.pos += 1;
                Ok(inner)
            }
            Some('{') => self.parse_braced_group(depth),
            Some(_) => {
                // e.g. \sin -x, \sin x, or \sin \frac{\pi}{6} — allow unary +/- then atom
                let mut inner = Vec::new();
                while let Some(s) = self.peek() {
                    if s == '+' {
                        self.pos += 1;
                        self.skip_ws();
                    } else if s == '-' {
                        self.pos += 1;
                        inner.push(Node::Op(OpKind::Minus));
                        self.skip_ws();
                    } else {
                        break;
                    }
                }
                inner.extend(self.parse_atom(depth)?);
                loop {
                    self.skip_ws();
                    match self.peek() {
                        Some('^') => {
                            self.pos += 1;
                            self.apply_caret_or_degree(&mut inner, depth)?;
                        }
                        Some('/') if self.format != PasteFormat::Latex => {
                            self.pos += 1;
                            let num = pop_prev_frac_operand(&mut inner);
                            let den = self.parse_frac_operand(depth + 1)?;
                            inner.push(Node::Frac {
                                num: Slot::from_nodes(strip_outer_parens(num)),
                                den: Slot::from_nodes(strip_outer_parens(den)),
                            });
                        }
                        _ => break,
                    }
                }
                Ok(inner)
            }
            None => Err("Falta el argumento de la función".to_string()),
        }
    }

    fn parse_sqrt_arg(&mut self, depth: usize) -> Result<Vec<Node>, String> {
        self.skip_ws();
        match self.peek() {
            Some('(') => {
                self.pos += 1;
                let prev_arg = self.in_arg_list;
                self.in_arg_list = false;
                let inner = self.parse_expr(depth)?;
                self.in_arg_list = prev_arg;
                self.skip_ws();
                if self.peek() != Some(')') {
                    return Err("Paréntesis de la raíz sin cerrar".to_string());
                }
                self.pos += 1;
                Ok(inner)
            }
            Some('{') => self.parse_braced_group(depth),
            Some('-') => {
                self.pos += 1;
                let mut inner = vec![Node::Op(OpKind::Minus)];
                inner.extend(self.parse_atom(depth)?);
                loop {
                    self.skip_ws();
                    if self.peek() == Some('^') {
                        self.pos += 1;
                        self.apply_caret_or_degree(&mut inner, depth)?;
                    } else {
                        break;
                    }
                }
                Ok(inner)
            }
            Some(_) => {
                // Parse a single atom (+ optional power) without consuming `/` so `400√3/3` parses as `(400√3)/3`.
                let mut inner = self.parse_atom(depth)?;
                loop {
                    self.skip_ws();
                    if self.peek() == Some('^') {
                        self.pos += 1;
                        self.apply_caret_or_degree(&mut inner, depth)?;
                    } else {
                        break;
                    }
                }
                Ok(inner)
            }
            None => Err("Falta el argumento de la raíz".to_string()),
        }
    }

    fn parse_integral(&mut self, depth: usize) -> Result<Vec<Node>, String> {
        let mut lower = Vec::new();
        let mut upper = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some('_') {
                self.pos += 1;
                lower = self.parse_script_arg(depth + 1)?;
            } else if self.peek() == Some('^') {
                self.pos += 1;
                upper = self.parse_script_arg(depth + 1)?;
            } else {
                break;
            }
        }
        // Parse integrand until `dx` / `d x` / `dif x` (case-insensitive variable x/X)
        let mut expr_nodes = Vec::new();
        loop {
            self.skip_ws();
            if self.peek().is_none() || matches!(self.peek(), Some(')' | '}' | ']' | '=')) {
                break;
            }
            if matches!(self.peek(), Some('d')) {
                let save = self.pos;
                self.pos += 1;
                let had_ws = self.peek().is_some_and(char::is_whitespace);
                if had_ws {
                    self.skip_ws();
                    if matches!(self.peek(), Some('x' | 'X'))
                        && !self.peek_at(1).is_some_and(|c| c.is_ascii_alphabetic())
                    {
                        self.pos += 1;
                        break;
                    }
                } else if matches!(self.peek(), Some('x' | 'X'))
                    && !self.peek_at(1).is_some_and(|c| c.is_ascii_alphabetic())
                {
                    self.pos += 1;
                    break;
                } else if self.starts_with("if")
                    && self.peek_at(2).is_some_and(char::is_whitespace)
                {
                    self.pos += 2;
                    self.skip_ws();
                    if matches!(self.peek(), Some('x' | 'X')) {
                        self.pos += 1;
                    }
                    break;
                }
                self.pos = save;
            }
            match self.peek() {
                Some('+') => {
                    self.pos += 1;
                    expr_nodes.push(Node::Op(OpKind::Plus));
                }
                Some('-') => {
                    self.pos += 1;
                    expr_nodes.push(Node::Op(OpKind::Minus));
                }
                Some('*') => {
                    self.pos += 1;
                    expr_nodes.push(Node::Op(OpKind::Mul));
                }
                Some('/') => {
                    self.pos += 1;
                    let num = pop_prev_frac_operand(&mut expr_nodes);
                    let den = self.parse_frac_operand(depth + 1)?;
                    if num.is_empty() || den.is_empty() {
                        return Err("Fracción inválida en integral".to_string());
                    }
                    expr_nodes.push(Node::Frac {
                        num: Slot::from_nodes(strip_outer_parens(num)),
                        den: Slot::from_nodes(strip_outer_parens(den)),
                    });
                }
                Some('^') => {
                    self.pos += 1;
                    self.apply_caret_or_degree(&mut expr_nodes, depth)?;
                }
                Some('!') => {
                    self.pos += 1;
                    expr_nodes.push(Node::Factorial);
                }
                Some('%') => {
                    self.pos += 1;
                    expr_nodes.push(Node::Const(ConstKind::Percent));
                }
                Some('°') => {
                    self.pos += 1;
                    expr_nodes.push(Node::Degree);
                }
                Some('∠') => {
                    self.pos += 1;
                    expr_nodes.push(Node::Op(OpKind::PolarAngle));
                }
                _ => {
                    let atom = self.parse_atom(depth + 1)?;
                    expr_nodes.extend(atom);
                }
            }
        }
        if expr_nodes.is_empty() {
            return Err("Integrando vacío".to_string());
        }
        Ok(vec![Node::Integ {
            expr: Slot::from_nodes(expr_nodes),
            lower: Slot::from_nodes(strip_outer_parens(lower)),
            upper: Slot::from_nodes(strip_outer_parens(upper)),
        }])
    }

    /// Parses `\sum_{x=lo}^{hi} expr`, `sum_(x=lo)^(hi) expr`, `Σ_{...}^{...} ...`,
    /// `\prod_{x=lo}^{hi} expr`, `product_(x=lo)^(hi) expr`, or 3-argument `sum(expr, lo, hi)`.
    fn parse_sum_or_prod(&mut self, is_sum: bool, depth: usize) -> Result<Vec<Node>, String> {
        self.skip_ws();
        // Functional 3-argument form: sum(expr, lo, hi) / product(expr, lo, hi)
        if self.peek() == Some('(') {
            self.pos += 1;
            let prev_arg = self.in_arg_list;
            self.in_arg_list = true;
            let expr_nodes = self.parse_expr(depth + 1)?;
            self.skip_ws();
            if self.peek() != Some(',') {
                self.in_arg_list = prev_arg;
                return Err("Faltan límites en sumatorio/productorio".to_string());
            }
            self.pos += 1;
            let lower = self.parse_expr(depth + 1)?;
            self.skip_ws();
            if self.peek() != Some(',') {
                self.in_arg_list = prev_arg;
                return Err("Falta límite superior en sumatorio/productorio".to_string());
            }
            self.pos += 1;
            let upper = self.parse_expr(depth + 1)?;
            self.in_arg_list = prev_arg;
            self.skip_ws();
            if self.peek() != Some(')') {
                return Err("Paréntesis sin cerrar".to_string());
            }
            self.pos += 1;
            if expr_nodes.is_empty() {
                return Err("Cuerpo vacío en sumatorio/productorio".to_string());
            }
            let node = if is_sum {
                Node::Sum {
                    expr: Slot::from_nodes(strip_outer_parens(expr_nodes)),
                    lower: Slot::from_nodes(strip_outer_parens(lower)),
                    upper: Slot::from_nodes(strip_outer_parens(upper)),
                }
            } else {
                Node::Prod {
                    expr: Slot::from_nodes(strip_outer_parens(expr_nodes)),
                    lower: Slot::from_nodes(strip_outer_parens(lower)),
                    upper: Slot::from_nodes(strip_outer_parens(upper)),
                }
            };
            return Ok(vec![node]);
        }

        let mut lower = Vec::new();
        let mut upper = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some('_') {
                self.pos += 1;
                lower = self.parse_bound_script_arg(depth + 1)?;
            } else if self.peek() == Some('^') {
                self.pos += 1;
                upper = self.parse_bound_script_arg(depth + 1)?;
            } else {
                break;
            }
        }

        // Parse summand / multiplicand term (stops at top-level +, -, =, ), }, ], ,)
        let mut expr_nodes = Vec::new();
        loop {
            self.skip_ws();
            let Some(ch) = self.peek() else {
                break;
            };
            if matches!(ch, ')' | '}' | ']' | '=') {
                break;
            }
            if ch == ',' && self.in_arg_list {
                break;
            }
            if ch == '|' && self.abs_depth > 0 && !expr_nodes.is_empty() {
                break;
            }
            if matches!(ch, '+' | '-') && !expr_nodes.is_empty() {
                break;
            }
            match ch {
                '+' => {
                    self.pos += 1;
                }
                '-' => {
                    self.pos += 1;
                    expr_nodes.push(Node::Op(OpKind::Minus));
                }
                '*' => {
                    self.pos += 1;
                    expr_nodes.push(Node::Op(OpKind::Mul));
                }
                '/' => {
                    self.pos += 1;
                    let num = pop_prev_frac_operand(&mut expr_nodes);
                    let den = self.parse_frac_operand(depth + 1)?;
                    if num.is_empty() || den.is_empty() {
                        return Err("Fracción inválida en sumatorio/productorio".to_string());
                    }
                    expr_nodes.push(Node::Frac {
                        num: Slot::from_nodes(strip_outer_parens(num)),
                        den: Slot::from_nodes(strip_outer_parens(den)),
                    });
                }
                '^' => {
                    self.pos += 1;
                    self.apply_caret_or_degree(&mut expr_nodes, depth)?;
                }
                '!' => {
                    self.pos += 1;
                    expr_nodes.push(Node::Factorial);
                }
                '%' => {
                    self.pos += 1;
                    expr_nodes.push(Node::Const(ConstKind::Percent));
                }
                '°' => {
                    self.pos += 1;
                    expr_nodes.push(Node::Degree);
                }
                '∠' => {
                    self.pos += 1;
                    expr_nodes.push(Node::Op(OpKind::PolarAngle));
                }
                _ => {
                    let atom = self.parse_atom(depth + 1)?;
                    expr_nodes.extend(atom);
                }
            }
        }
        let body = strip_outer_parens(expr_nodes);
        if body.is_empty() {
            return Err("Cuerpo vacío en sumatorio/productorio".to_string());
        }
        let node = if is_sum {
            Node::Sum {
                expr: Slot::from_nodes(body),
                lower: Slot::from_nodes(strip_outer_parens(lower)),
                upper: Slot::from_nodes(strip_outer_parens(upper)),
            }
        } else {
            Node::Prod {
                expr: Slot::from_nodes(body),
                lower: Slot::from_nodes(strip_outer_parens(lower)),
                upper: Slot::from_nodes(strip_outer_parens(upper)),
            }
        };
        Ok(vec![node])
    }

    fn parse_two_arg_call(&mut self, depth: usize) -> Result<(Vec<Node>, Vec<Node>), String> {
        self.skip_ws();
        if self.peek() != Some('(') {
            return Err("Se esperaba '('".to_string());
        }
        self.pos += 1;
        let prev_arg = self.in_arg_list;
        self.in_arg_list = true;
        let first = self.parse_expr(depth)?;
        self.skip_ws();
        if self.peek() != Some(',') {
            self.in_arg_list = prev_arg;
            return Err("Falta coma separadora en función de 2 argumentos".to_string());
        }
        self.pos += 1;
        let second = self.parse_expr(depth)?;
        self.in_arg_list = prev_arg;
        self.skip_ws();
        if self.peek() != Some(')') {
            return Err("Paréntesis sin cerrar".to_string());
        }
        self.pos += 1;
        Ok((first, second))
    }

    fn parse_word_atom(&mut self, depth: usize) -> Result<Vec<Node>, String> {
        let word = self.read_word();
        let lower = word.to_ascii_lowercase();

        // Check known functions / Typst keywords first
        match lower.as_str() {
            "frac" => {
                let save = self.pos;
                self.skip_ws();
                if self.peek() == Some('(') {
                    self.pos += 1;
                    self.skip_ws();
                    if self.starts_with("dif")
                        && self.peek_at(3).is_some_and(|c| c == ',' || c.is_whitespace())
                    {
                        self.pos += 3;
                        self.skip_ws();
                        if self.peek() == Some(',') {
                            self.pos += 1;
                            self.skip_ws();
                            if self.starts_with("dif")
                                && self.peek_at(3).is_some_and(|c| c.is_whitespace())
                            {
                                self.pos += 3;
                                self.skip_ws();
                                if matches!(self.peek(), Some('x' | 'X')) {
                                    self.pos += 1;
                                    self.skip_ws();
                                    if self.peek() == Some(')') {
                                        self.pos += 1;
                                        let expr = self.parse_func_arg(depth + 1)?;
                                        let at = self.parse_optional_eval_at(depth + 1)?;
                                        return Ok(vec![Node::Deriv {
                                            expr: Slot::from_nodes(expr),
                                            at: Slot::from_nodes(at),
                                        }]);
                                    }
                                }
                            }
                        }
                    }
                }
                self.pos = save;
                let (num, den) = self.parse_two_arg_call(depth + 1)?;
                return Ok(vec![Node::Frac {
                    num: Slot::from_nodes(strip_outer_parens(num)),
                    den: Slot::from_nodes(strip_outer_parens(den)),
                }]);
            }
            "sqrt" => {
                let arg = self.parse_sqrt_arg(depth + 1)?;
                return Ok(vec![Node::Sqrt {
                    body: Slot::from_nodes(strip_outer_parens(arg)),
                }]);
            }
            "cbrt" => {
                let arg = self.parse_sqrt_arg(depth + 1)?;
                return Ok(vec![Node::NthRoot {
                    index: Slot::from_nodes(vec![Node::Digit('3')]),
                    body: Slot::from_nodes(strip_outer_parens(arg)),
                }]);
            }
            "qtrt" => {
                let arg = self.parse_sqrt_arg(depth + 1)?;
                return Ok(vec![Node::NthRoot {
                    index: Slot::from_nodes(vec![Node::Digit('4')]),
                    body: Slot::from_nodes(strip_outer_parens(arg)),
                }]);
            }
            "abs" => {
                let arg = self.parse_func_arg(depth + 1)?;
                return Ok(vec![Node::Abs {
                    body: Slot::from_nodes(strip_outer_parens(arg)),
                }]);
            }
            "root" => {
                let (idx, body) = self.parse_two_arg_call(depth + 1)?;
                return Ok(vec![Node::NthRoot {
                    index: Slot::from_nodes(strip_outer_parens(idx)),
                    body: Slot::from_nodes(strip_outer_parens(body)),
                }]);
            }
            "integral" => return self.parse_integral(depth + 1),
            "sum" => return self.parse_sum_or_prod(true, depth + 1),
            "prod" | "product" => return self.parse_sum_or_prod(false, depth + 1),
            "times" | "dot" => return Ok(vec![Node::Op(OpKind::Mul)]),
            "div" => return Ok(vec![Node::Op(OpKind::Div)]),
            "mod" => return Ok(vec![Node::Op(OpKind::Mod)]),
            "angle" => return Ok(vec![Node::Op(OpKind::PolarAngle)]),
            "ncr" => return Ok(vec![Node::Op(OpKind::Ncr)]),
            "npr" => return Ok(vec![Node::Op(OpKind::Npr)]),
            "plus" => return Ok(vec![Node::Op(OpKind::Plus)]),
            "minus" => return Ok(vec![Node::Op(OpKind::Minus)]),
            "pi" => return Ok(vec![Node::Const(ConstKind::Pi)]),
            "ans" => return Ok(vec![Node::Var(VarKind::Ans)]),
            "exp" => {
                let arg = self.parse_func_arg(depth + 1)?;
                return Ok(vec![Node::Pow {
                    base: Slot::from_nodes(vec![Node::Const(ConstKind::EulerE)]),
                    exp: Slot::from_nodes(strip_outer_parens(arg)),
                }]);
            }
            "log" => {
                // Support log10(x) and log2(x) when followed by an argument starter
                if self.peek() == Some('1') && self.peek_at(1) == Some('0') {
                    let mut j = 2usize;
                    while self.peek_at(j).is_some_and(char::is_whitespace) {
                        j += 1;
                    }
                    if self
                        .peek_at(j)
                        .is_some_and(|c| matches!(c, '(' | '{' | '\\') || c.is_ascii_alphanumeric())
                    {
                        self.pos += 2;
                        return self.parse_named_func(FuncKind::Log, depth + 1);
                    }
                } else if self.peek() == Some('2') {
                    let mut j = 1usize;
                    while self.peek_at(j).is_some_and(char::is_whitespace) {
                        j += 1;
                    }
                    if self
                        .peek_at(j)
                        .is_some_and(|c| matches!(c, '(' | '{' | '\\') || c.is_ascii_alphanumeric())
                    {
                        self.pos += 1;
                        let arg = self.parse_func_arg(depth + 1)?;
                        return Ok(vec![Node::LogN {
                            base: Slot::from_nodes(vec![Node::Digit('2')]),
                            arg: Slot::from_nodes(strip_outer_parens(arg)),
                        }]);
                    }
                }
                return self.parse_log_or_func(FuncKind::Log, depth + 1);
            }
            "ln" => return self.parse_named_func(FuncKind::Ln, depth + 1),
            "sin" => return self.parse_named_func(FuncKind::Sin, depth + 1),
            "cos" => return self.parse_named_func(FuncKind::Cos, depth + 1),
            "tan" => return self.parse_named_func(FuncKind::Tan, depth + 1),
            "asin" | "arcsin" => return self.parse_named_func(FuncKind::Asin, depth + 1),
            "acos" | "arccos" => return self.parse_named_func(FuncKind::Acos, depth + 1),
            "atan" | "arctan" => return self.parse_named_func(FuncKind::Atan, depth + 1),
            "sinh" => return self.parse_named_func(FuncKind::Sinh, depth + 1),
            "cosh" => return self.parse_named_func(FuncKind::Cosh, depth + 1),
            "tanh" => return self.parse_named_func(FuncKind::Tanh, depth + 1),
            "asinh" | "arsinh" => return self.parse_named_func(FuncKind::Asinh, depth + 1),
            "acosh" | "arcosh" => return self.parse_named_func(FuncKind::Acosh, depth + 1),
            "atanh" | "artanh" => return self.parse_named_func(FuncKind::Atanh, depth + 1),
            "arg" => return self.parse_named_func(FuncKind::Arg, depth + 1),
            "conj" => return self.parse_named_func(FuncKind::Conj, depth + 1),
            "re" => return self.parse_named_func(FuncKind::RealPart, depth + 1),
            "im" => return self.parse_named_func(FuncKind::ImagPart, depth + 1),
            "dx" => return Ok(vec![Node::Var(VarKind::D), Node::Var(VarKind::X)]),
            _ => {}
        }

        // Reject obvious English/Spanish prose words instead of turning them into x*y*z
        if word.len() >= 2 {
            // Allow short implicit variable products strictly composed of [xyzw] (e.g. "xy", "xyz")
            let all_sys_vars = word
                .chars()
                .all(|c| matches!(c.to_ascii_lowercase(), 'w'..='z'));
            if all_sys_vars && word.len() <= 4 {
                let mut out = Vec::with_capacity(word.len());
                for ch in word.chars() {
                    out.push(single_letter_node(ch)?);
                }
                return Ok(out);
            }
            return Err(format!("Texto no reconocido: '{}'", word));
        }

        // Single letter variable or constant `e` / `i`
        let ch = word.chars().next().ok_or_else(|| "Palabra vacía".to_string())?;
        Ok(vec![single_letter_node(ch)?])
    }
}

fn single_letter_node(ch: char) -> Result<Node, String> {
    match ch {
        'x' | 'X' => Ok(Node::Var(VarKind::X)),
        'y' | 'Y' => Ok(Node::Var(VarKind::Y)),
        'z' | 'Z' => Ok(Node::Var(VarKind::Z)),
        'w' | 'W' => Ok(Node::Var(VarKind::W)),
        'e' | 'E' => Ok(Node::Const(ConstKind::EulerE)),
        'i' | 'I' => Ok(Node::Var(VarKind::ImagI)),
        'a' | 'A' => Ok(Node::Var(VarKind::A)),
        'b' | 'B' => Ok(Node::Var(VarKind::B)),
        'c' | 'C' => Ok(Node::Var(VarKind::C)),
        'd' | 'D' => Ok(Node::Var(VarKind::D)),
        'f' | 'F' => Ok(Node::Var(VarKind::F)),
        'm' | 'M' => Ok(Node::Var(VarKind::M)),
        _ => Err(format!("Variable no reconocida: '{}'", ch)),
    }
}

fn inverse_func(f: FuncKind) -> Option<FuncKind> {
    match f {
        FuncKind::Sin => Some(FuncKind::Asin),
        FuncKind::Cos => Some(FuncKind::Acos),
        FuncKind::Tan => Some(FuncKind::Atan),
        FuncKind::Sinh => Some(FuncKind::Asinh),
        FuncKind::Cosh => Some(FuncKind::Acosh),
        FuncKind::Tanh => Some(FuncKind::Atanh),
        _ => None,
    }
}

fn is_d_over_dx(num: &[Node], den: &[Node]) -> bool {
    matches!(num, [Node::Var(VarKind::D)])
        && matches!(den, [Node::Var(VarKind::D), Node::Var(VarKind::X)])
}

fn normalize_number_literal(raw: &str) -> Result<String, String> {
    let dot_count = raw.chars().filter(|&c| c == '.').count();
    let comma_count = raw.chars().filter(|&c| c == ',').count();

    if dot_count == 0 && comma_count == 0 {
        return Ok(raw.to_string());
    }
    if dot_count > 0 && comma_count > 0 {
        // The last separator is the decimal separator; the other is thousands separator
        let last_dot = raw.rfind('.').unwrap();
        let last_comma = raw.rfind(',').unwrap();
        let (dec_sep, thou_sep) = if last_comma > last_dot {
            (',', '.')
        } else {
            ('.', ',')
        };
        let cleaned = raw.replace(thou_sep, "").replace(dec_sep, ".");
        validate_single_dot_number(&cleaned)?;
        return Ok(cleaned);
    }
    if comma_count == 1 && dot_count == 0 {
        let cleaned = raw.replace(',', ".");
        validate_single_dot_number(&cleaned)?;
        return Ok(cleaned);
    }
    if dot_count == 1 && comma_count == 0 {
        validate_single_dot_number(raw)?;
        return Ok(raw.to_string());
    }
    // Multiple of the same separator (e.g. 1.234.567 or 1,234,567) -> thousands separators
    let sep = if dot_count > 1 { '.' } else { ',' };
    let parts: Vec<&str> = raw.split(sep).collect();
    if parts.len() >= 2
        && !parts[0].is_empty()
        && parts[0].len() <= 3
        && parts[1..].iter().all(|p| p.len() == 3 && p.chars().all(|c| c.is_ascii_digit()))
    {
        return Ok(parts.concat());
    }
    Err("Número inválido".to_string())
}

fn validate_single_dot_number(s: &str) -> Result<(), String> {
    let dots = s.chars().filter(|&c| c == '.').count();
    if dots > 1 || s.ends_with('.') {
        return Err("Número inválido".to_string());
    }
    Ok(())
}

fn strip_outer_parens(mut nodes: Vec<Node>) -> Vec<Node> {
    while nodes.len() >= 2 && matches!(nodes.first(), Some(Node::LParen)) && matches!(nodes.last(), Some(Node::RParen)) {
        // Verify first '(' matches the very last ')'
        let mut depth = 0i32;
        let mut matches_end = false;
        for (i, n) in nodes.iter().enumerate() {
            match n {
                Node::LParen | Node::Func(_) => depth += 1,
                Node::RParen => {
                    depth -= 1;
                    if depth == 0 {
                        matches_end = i == nodes.len() - 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        if matches_end {
            nodes.remove(nodes.len() - 1);
            nodes.remove(0);
        } else {
            break;
        }
    }
    nodes
}

fn pop_prev_frac_operand(out: &mut Vec<Node>) -> Vec<Node> {
    if out.is_empty() {
        return Vec::new();
    }
    let mut i = out.len();
    let mut paren_depth = 0i32;
    while i > 0 {
        match out[i - 1] {
            Node::RParen => {
                paren_depth += 1;
                i -= 1;
            }
            Node::LParen | Node::Func(_) => {
                if paren_depth > 0 {
                    paren_depth -= 1;
                    i -= 1;
                } else {
                    break;
                }
            }
            Node::Op(OpKind::Ncr | OpKind::Npr | OpKind::PolarAngle) => i -= 1,
            Node::Op(_) | Node::Eq | Node::Sto(_) => {
                if paren_depth > 0 {
                    i -= 1;
                } else {
                    break;
                }
            }
            _ => i -= 1,
        }
    }
    out.split_off(i)
}

fn attach_power(out: &mut Vec<Node>, exp_nodes: Vec<Node>) -> Result<(), String> {
    if out.is_empty() {
        return Err("Falta la base del exponente".to_string());
    }
    let mut i = out.len();
    while i > 0
        && matches!(
            out[i - 1],
            Node::Factorial | Node::Const(ConstKind::Percent) | Node::Degree | Node::Pow10 { .. }
        )
    {
        i -= 1;
    }
    if i == 0 {
        return Err("Base de exponente inválida".to_string());
    }
    let start = match out[i - 1] {
        Node::Op(_) | Node::Eq | Node::Sto(_) | Node::LParen | Node::Func(_) => {
            return Err("Base de exponente inválida".to_string());
        }
        Node::Digit(_) | Node::DecimalPoint => {
            let mut j = i;
            while j > 0 && matches!(out[j - 1], Node::Digit(_) | Node::DecimalPoint) {
                j -= 1;
            }
            j
        }
        Node::RParen => {
            let mut j = i - 1;
            let mut depth = 1i32;
            while j > 0 && depth > 0 {
                match out[j - 1] {
                    Node::RParen => {
                        depth += 1;
                        j -= 1;
                    }
                    Node::LParen | Node::Func(_) => {
                        depth -= 1;
                        j -= 1;
                    }
                    _ => j -= 1,
                }
            }
            j
        }
        _ => i - 1,
    };
    let base = out.split_off(start);
    if base.is_empty() {
        return Err("Falta la base del exponente".to_string());
    }
    out.push(Node::Pow {
        base: Slot::from_nodes(base),
        exp: Slot::from_nodes(exp_nodes),
    });
    Ok(())
}
