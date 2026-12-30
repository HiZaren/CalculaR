//! Minimal, zero-dependency JSON writer and recursive-descent parser.
//!
//! Ensures all emitted strings are valid JSON AND safe for Android ART's
//! Modified UTF-8 (`NewStringUTF`) by escaping supplementary code points
//! (`> U+FFFF`) as UTF-16 surrogate pairs (`\uXXXX\uYYYY`).

#[derive(Clone, Debug, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    Str(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            JsonValue::Object(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            JsonValue::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            JsonValue::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            JsonValue::Number(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            JsonValue::Number(n) if n.is_finite() => Some(*n as i64),
            _ => None,
        }
    }

    pub fn as_usize(&self) -> Option<usize> {
        match self {
            JsonValue::Number(n) if n.is_finite() && *n >= 0.0 => Some(*n as usize),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            JsonValue::Array(arr) => Some(arr.as_slice()),
            _ => None,
        }
    }
}

/// Fast streaming JSON builder backed by a single `String`.
pub struct JsonWriter {
    buf: String,
}

impl Default for JsonWriter {
    fn default() -> Self {
        Self::new()
    }
}

impl JsonWriter {
    pub fn new() -> Self {
        Self {
            buf: String::with_capacity(512),
        }
    }

    pub fn with_capacity(cap: usize) -> Self {
        Self {
            buf: String::with_capacity(cap),
        }
    }

    pub fn into_string(self) -> String {
        self.buf
    }

    pub fn push_raw(&mut self, s: &str) {
        self.buf.push_str(s);
    }

    pub fn push_char(&mut self, c: char) {
        self.buf.push(c);
    }

    pub fn push_bool(&mut self, b: bool) {
        self.buf.push_str(if b { "true" } else { "false" });
    }

    pub fn push_i64(&mut self, n: i64) {
        use std::fmt::Write;
        let _ = write!(self.buf, "{}", n);
    }

    pub fn push_u64(&mut self, n: u64) {
        use std::fmt::Write;
        let _ = write!(self.buf, "{}", n);
    }

    pub fn push_usize(&mut self, n: usize) {
        use std::fmt::Write;
        let _ = write!(self.buf, "{}", n);
    }

    pub fn push_i128(&mut self, n: i128) {
        use std::fmt::Write;
        let _ = write!(self.buf, "{}", n);
    }

    pub fn push_f64(&mut self, n: f64) {
        use std::fmt::Write;
        if n.is_finite() {
            let v = if n == 0.0 { 0.0 } else { n };
            let abs = v.abs();
            if abs != 0.0 && !(1e-6..1e15).contains(&abs) {
                let _ = write!(self.buf, "{:e}", v);
            } else {
                let _ = write!(self.buf, "{}", v);
            }
        } else {
            self.buf.push_str("null");
        }
    }

    pub fn push_str(&mut self, s: &str) {
        use std::fmt::Write;
        self.buf.push('"');
        let bytes = s.as_bytes();
        let mut start = 0;
        let mut i = 0;
        while i < bytes.len() {
            let b = bytes[i];
            if (0x20..0xF0).contains(&b) && b != b'"' && b != b'\\' {
                i += 1;
                continue;
            }
            if i > start {
                self.buf.push_str(&s[start..i]);
            }
            if b < 0x80 {
                match b {
                    b'"' => self.buf.push_str("\\\""),
                    b'\\' => self.buf.push_str("\\\\"),
                    0x08 => self.buf.push_str("\\b"),
                    0x0C => self.buf.push_str("\\f"),
                    b'\n' => self.buf.push_str("\\n"),
                    b'\r' => self.buf.push_str("\\r"),
                    b'\t' => self.buf.push_str("\\t"),
                    _ => {
                        let _ = write!(self.buf, "\\u{:04x}", b);
                    }
                }
                i += 1;
            } else {
                // Non-BMP UTF-8 lead byte (>= 0xF0): encode as UTF-16 surrogate pair
                let ch = s[i..].chars().next().unwrap();
                let mut units = [0u16; 2];
                for u in ch.encode_utf16(&mut units) {
                    let _ = write!(self.buf, "\\u{:04x}", u);
                }
                i += ch.len_utf8();
            }
            start = i;
        }
        if start < bytes.len() {
            self.buf.push_str(&s[start..]);
        }
        self.buf.push('"');
    }

    pub fn push_key(&mut self, key: &str, first: &mut bool) {
        if !*first {
            self.buf.push(',');
        }
        *first = false;
        self.push_str(key);
        self.buf.push(':');
    }

    pub fn field_str(&mut self, key: &str, val: &str, first: &mut bool) {
        self.push_key(key, first);
        self.push_str(val);
    }

    pub fn field_bool(&mut self, key: &str, val: bool, first: &mut bool) {
        self.push_key(key, first);
        self.push_bool(val);
    }

    pub fn field_i64(&mut self, key: &str, val: i64, first: &mut bool) {
        self.push_key(key, first);
        self.push_i64(val);
    }

    pub fn field_u64(&mut self, key: &str, val: u64, first: &mut bool) {
        self.push_key(key, first);
        self.push_u64(val);
    }

    pub fn field_usize(&mut self, key: &str, val: usize, first: &mut bool) {
        self.push_key(key, first);
        self.push_usize(val);
    }

    pub fn field_f64(&mut self, key: &str, val: f64, first: &mut bool) {
        self.push_key(key, first);
        self.push_f64(val);
    }

    pub fn obj<F: FnOnce(&mut JsonWriter, &mut bool)>(&mut self, f: F) {
        self.buf.push('{');
        let mut first = true;
        f(self, &mut first);
        self.buf.push('}');
    }

    pub fn arr<F: FnOnce(&mut JsonWriter)>(&mut self, f: F) {
        self.buf.push('[');
        f(self);
        self.buf.push(']');
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn next_byte(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        Some(b)
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonValue, String> {
        if depth > 128 {
            return Err("JSON nesting too deep".to_string());
        }
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'[') => self.parse_array(depth + 1),
            Some(b'"') => self.parse_string().map(JsonValue::Str),
            Some(b't') => self.parse_literal(b"true", JsonValue::Bool(true)),
            Some(b'f') => self.parse_literal(b"false", JsonValue::Bool(false)),
            Some(b'n') => self.parse_literal(b"null", JsonValue::Null),
            Some(b'-') | Some(b'0'..=b'9') => self.parse_number(),
            _ => Err(format!("Unexpected token at byte {}", self.pos)),
        }
    }

    fn parse_literal(&mut self, lit: &[u8], val: JsonValue) -> Result<JsonValue, String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(format!("Invalid literal at byte {}", self.pos))
        }
    }

    fn parse_number(&mut self) -> Result<JsonValue, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(format!("Invalid number at byte {}", self.pos)),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(format!("Invalid fractional number at byte {}", self.pos));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e') | Some(b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+') | Some(b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(format!("Invalid exponent at byte {}", self.pos));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "Invalid UTF-8 in number".to_string())?;
        let n: f64 = s.parse().map_err(|_| format!("Bad number '{}'", s))?;
        Ok(JsonValue::Number(n))
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        if self.pos + 4 > self.bytes.len() {
            return Err("Truncated \\u escape".to_string());
        }
        let mut val: u16 = 0;
        for _ in 0..4 {
            let b = self.bytes[self.pos];
            self.pos += 1;
            let digit = match b {
                b'0'..=b'9' => (b - b'0') as u16,
                b'a'..=b'f' => (b - b'a' + 10) as u16,
                b'A'..=b'F' => (b - b'A' + 10) as u16,
                _ => return Err("Invalid hex digit in \\u escape".to_string()),
            };
            val = (val << 4) | digit;
        }
        Ok(val)
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if self.next_byte() != Some(b'"') {
            return Err("Expected '\"'".to_string());
        }
        let mut out = String::new();
        let mut chunk_start = self.pos;
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                if chunk_start < self.pos {
                    let s = std::str::from_utf8(&self.bytes[chunk_start..self.pos])
                        .map_err(|_| "Invalid UTF-8 in string".to_string())?;
                    out.push_str(s);
                }
                self.pos += 1;
                return Ok(out);
            } else if b == b'\\' {
                if chunk_start < self.pos {
                    let s = std::str::from_utf8(&self.bytes[chunk_start..self.pos])
                        .map_err(|_| "Invalid UTF-8 in string".to_string())?;
                    out.push_str(s);
                }
                self.pos += 1;
                let esc = self.next_byte().ok_or_else(|| "Truncated escape".to_string())?;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{08}'),
                    b'f' => out.push('\u{0C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code = self.parse_hex4()?;
                        if (0xD800..=0xDBFF).contains(&code) {
                            if self.pos + 2 <= self.bytes.len()
                                && self.bytes[self.pos] == b'\\'
                                && self.bytes[self.pos + 1] == b'u'
                            {
                                self.pos += 2;
                                let low = self.parse_hex4()?;
                                if (0xDC00..=0xDFFF).contains(&low) {
                                    let cp = 0x10000
                                        + (((code as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                                    if let Some(ch) = char::from_u32(cp) {
                                        out.push(ch);
                                    } else {
                                        return Err("Invalid surrogate pair".to_string());
                                    }
                                } else {
                                    return Err("Invalid low surrogate".to_string());
                                }
                            } else {
                                return Err("Missing low surrogate".to_string());
                            }
                        } else if let Some(ch) = char::from_u32(code as u32) {
                            out.push(ch);
                        } else {
                            return Err("Invalid unicode scalar".to_string());
                        }
                    }
                    _ => return Err(format!("Unknown escape \\{}", esc as char)),
                }
                chunk_start = self.pos;
            } else {
                self.pos += 1;
            }
        }
        Err("Unterminated string".to_string())
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonValue, String> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.next_byte() {
                Some(b',') => continue,
                Some(b']') => return Ok(JsonValue::Array(items)),
                _ => return Err(format!("Expected ',' or ']' at byte {}", self.pos)),
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonValue, String> {
        self.pos += 1; // '{'
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(entries));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.next_byte() != Some(b':') {
                return Err(format!("Expected ':' at byte {}", self.pos));
            }
            let val = self.parse_value(depth)?;
            entries.push((key, val));
            self.skip_ws();
            match self.next_byte() {
                Some(b',') => continue,
                Some(b'}') => return Ok(JsonValue::Object(entries)),
                _ => return Err(format!("Expected ',' or '}}' at byte {}", self.pos)),
            }
        }
    }
}

pub fn parse_json(input: &str) -> Result<JsonValue, String> {
    let mut p = Parser::new(input);
    let val = p.parse_value(0)?;
    p.skip_ws();
    if p.pos != p.bytes.len() {
        return Err(format!("Trailing bytes at {}", p.pos));
    }
    Ok(val)
}
