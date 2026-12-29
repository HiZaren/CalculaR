//! Fast compiled AST expression compiler and evaluator.
//!
//! Compiles 2D `Slot` trees into a compact `Expr` AST once so numerical calculus
//! (`d/dx` via 4-point Richardson central difference, `∫` via adaptive Gauss-Kronrod
//! G7-K15 quadrature, `Σ` summation, and `Π` product) evaluates directly on the AST
//! with cancellation support and evaluation step budgets.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::ast::{ConstKind, FuncKind, Node, OpKind, Slot, StoKind, VarKind};
use crate::complex::{AngleMode, Complex, MathError};
use crate::exact::ExactVal;
use crate::solver::Rat;

const MAX_SUM_PROD_ITERS: i64 = 100_000;
const MAX_TOTAL_EVAL_STEPS: usize = 200_000;
const MAX_INTEG_SUBDIVISIONS: usize = 400;

#[derive(Clone, Debug)]
pub struct UserVars {
    pub ans: Complex,
    pub a: Complex,
    pub b: Complex,
    pub c: Complex,
    pub d: Complex,
    pub e: Complex,
    pub f: Complex,
    pub x: Complex,
    pub y: Complex,
    pub m: Complex,
    pub defined: [bool; 9],
    pub ans_exact: Option<ExactVal>,
    pub var_exact: [Option<ExactVal>; 9],
}

impl Default for UserVars {
    fn default() -> Self {
        Self {
            ans: Complex::ZERO,
            a: Complex::ZERO,
            b: Complex::ZERO,
            c: Complex::ZERO,
            d: Complex::ZERO,
            e: Complex::ZERO,
            f: Complex::ZERO,
            x: Complex::ZERO,
            y: Complex::ZERO,
            m: Complex::ZERO,
            defined: [false; 9],
            ans_exact: None,
            var_exact: [None, None, None, None, None, None, None, None, None],
        }
    }
}

impl UserVars {
    pub fn get(&self, var: VarKind) -> Complex {
        match var {
            VarKind::Ans => self.ans,
            VarKind::A => self.a,
            VarKind::B => self.b,
            VarKind::C => self.c,
            VarKind::D => self.d,
            VarKind::E => self.e,
            VarKind::F => self.f,
            VarKind::X => self.x,
            VarKind::Y => self.y,
            VarKind::Z | VarKind::W => Complex::ZERO,
            VarKind::M => self.m,
            VarKind::ImagI => Complex::I,
        }
    }

    pub fn get_exact(&self, var: VarKind) -> Option<ExactVal> {
        match var {
            VarKind::Ans => self.ans_exact.clone(),
            VarKind::ImagI => Some(ExactVal::imag_i()),
            other => other
                .user_index()
                .and_then(|i| self.var_exact[i].clone())
                .or_else(|| {
                    if !self.is_defined(other) {
                        let v = self.get(other);
                        if v.re == 0.0 && v.im == 0.0 {
                            return Some(ExactVal::zero());
                        }
                    }
                    None
                }),
        }
    }

    pub fn set_ans(&mut self, val: Complex, exact: Option<ExactVal>) {
        self.ans = val;
        self.ans_exact = exact;
    }

    pub fn set(&mut self, var: VarKind, val: Complex) {
        self.set_exact(var, val, None);
    }

    pub fn set_exact(&mut self, var: VarKind, val: Complex, exact: Option<ExactVal>) {
        if let Some(idx) = var.user_index() {
            self.defined[idx] = true;
            self.var_exact[idx] = exact;
        }
        match var {
            VarKind::A => self.a = val,
            VarKind::B => self.b = val,
            VarKind::C => self.c = val,
            VarKind::D => self.d = val,
            VarKind::E => self.e = val,
            VarKind::F => self.f = val,
            VarKind::X => self.x = val,
            VarKind::Y => self.y = val,
            VarKind::M => self.m = val,
            _ => {}
        }
    }

    pub fn clear(&mut self, var: VarKind) {
        if let Some(idx) = var.user_index() {
            self.defined[idx] = false;
            self.var_exact[idx] = None;
        }
        match var {
            VarKind::A => self.a = Complex::ZERO,
            VarKind::B => self.b = Complex::ZERO,
            VarKind::C => self.c = Complex::ZERO,
            VarKind::D => self.d = Complex::ZERO,
            VarKind::E => self.e = Complex::ZERO,
            VarKind::F => self.f = Complex::ZERO,
            VarKind::X => self.x = Complex::ZERO,
            VarKind::Y => self.y = Complex::ZERO,
            VarKind::M => self.m = Complex::ZERO,
            _ => {}
        }
    }

    pub fn is_defined(&self, var: VarKind) -> bool {
        var.user_index().map(|i| self.defined[i]).unwrap_or(false)
    }

    pub fn user_x_defined(&self) -> bool {
        self.is_defined(VarKind::X)
    }

    pub fn has_value(&self, var: VarKind) -> bool {
        let v = self.get(var);
        self.is_defined(var) || v.re != 0.0 || v.im != 0.0
    }

    pub fn has_nonzero_mem(&self) -> bool {
        self.m.re != 0.0 || self.m.im != 0.0
    }
}

#[derive(Clone, Debug)]
pub struct EvalEnv<'a> {
    pub vars: &'a UserVars,
    pub angle_mode: AngleMode,
    pub cmplx_mode: bool,
    pub cancel_epoch: Option<(&'a AtomicU64, u64)>,
}

impl<'a> EvalEnv<'a> {
    #[inline]
    pub fn is_cancelled(&self) -> bool {
        self.cancel_epoch
            .map(|(epoch, expected)| epoch.load(Ordering::Relaxed) != expected)
            .unwrap_or(false)
    }

    #[inline]
    pub fn with_cmplx(&self, cmplx: bool) -> Self {
        Self {
            vars: self.vars,
            angle_mode: self.angle_mode,
            cmplx_mode: cmplx,
            cancel_epoch: self.cancel_epoch,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Expr {
    Num(Complex),
    Lit { val: f64, exact: Option<Rat> },
    Const(ConstKind),
    Var(VarKind),
    Neg(Box<Expr>),
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
    Div(Box<Expr>, Box<Expr>),
    Mod(Box<Expr>, Box<Expr>),
    Ncr(Box<Expr>, Box<Expr>),
    Npr(Box<Expr>, Box<Expr>),
    Polar(Box<Expr>, Box<Expr>),
    Pow(Box<Expr>, Box<Expr>),
    Sqrt(Box<Expr>),
    NthRoot(Box<Expr>, Box<Expr>),
    LogN(Box<Expr>, Box<Expr>),
    Abs(Box<Expr>),
    Func(FuncKind, Box<Expr>),
    Factorial(Box<Expr>),
    Deriv(Box<Expr>, Box<Expr>),
    Integ(Box<Expr>, Box<Expr>, Box<Expr>),
    Sum(Box<Expr>, Box<Expr>, Box<Expr>),
    Prod(Box<Expr>, Box<Expr>, Box<Expr>),
}

#[derive(Clone, Debug)]
enum Token {
    Number(f64, Option<Rat>),
    Op(OpKind),
    LParen,
    RParen,
    Factorial,
    Func(FuncKind),
    Const(ConstKind),
    Var(VarKind),
    Pow10(Expr),
    Atom(Expr),
}

impl Token {
    fn can_start_implicit_rhs(&self) -> bool {
        matches!(
            self,
            Token::Number(_, _)
                | Token::LParen
                | Token::Func(_)
                | Token::Const(_)
                | Token::Var(_)
                | Token::Atom(_)
        )
    }
}

/// Evaluates a root `Slot`, returning `(result, optional_sto_action)`.
pub fn evaluate_root(root: &Slot, env: &EvalEnv<'_>) -> Result<(Complex, Option<StoKind>), MathError> {
    if root.nodes.is_empty() {
        return Err(MathError::Syntax);
    }

    let (slice, sto) = match root.nodes.last() {
        Some(Node::Sto(s)) => (&root.nodes[..root.nodes.len() - 1], Some(*s)),
        _ => (root.nodes.as_slice(), None),
    };

    if slice.is_empty() {
        return Err(MathError::Syntax);
    }

    let expr = compile_nodes(slice, 0)?;
    let raw = eval_expr(&expr, env, None)?;
    let val = raw.clean_tiny();

    if !val.is_finite() {
        return Err(MathError::Calc);
    }
    if !env.cmplx_mode && val.im != 0.0 {
        return Err(MathError::Calc);
    }

    Ok((val, sto))
}

fn compile_slot(slot: &Slot, depth: usize) -> Result<Expr, MathError> {
    if slot.nodes.is_empty() {
        return Err(MathError::Syntax);
    }
    compile_nodes(&slot.nodes, depth)
}

pub fn compile_nodes(nodes: &[Node], depth: usize) -> Result<Expr, MathError> {
    if depth > 64 {
        return Err(MathError::Syntax);
    }
    let tokens = tokenize(nodes, depth)?;
    if tokens.is_empty() {
        return Err(MathError::Syntax);
    }
    let mut parser = Parser { tokens, pos: 0 };
    let expr = parser.parse_add()?;
    if parser.pos != parser.tokens.len() {
        return Err(MathError::Syntax);
    }
    Ok(expr)
}

fn parse_exact_decimal_rat(s: &str) -> Option<Rat> {
    let mut num: i128 = 0;
    let mut den: i128 = 1;
    let mut seen_dot = false;
    let mut sig_digits = 0usize;
    let mut leading_zero = true;

    for ch in s.chars() {
        if ch == '.' {
            if seen_dot {
                return None;
            }
            seen_dot = true;
            continue;
        }
        let d = ch.to_digit(10)? as i128;
        if d != 0 || !leading_zero {
            leading_zero = false;
            sig_digits += 1;
            if sig_digits > 15 {
                return None;
            }
        }
        num = num.checked_mul(10)?.checked_add(d)?;
        if seen_dot {
            den = den.checked_mul(10)?;
        }
    }
    Rat::new(num, den)
}

fn parse_number_run(nodes: &[Node], start: usize) -> Result<(f64, Option<Rat>, usize), MathError> {
    let mut s = String::new();
    let mut has_dot = false;
    let mut has_digit = false;
    let mut i = start;
    while i < nodes.len() {
        match nodes[i] {
            Node::Digit(c) => {
                s.push(c);
                has_digit = true;
                i += 1;
            }
            Node::DecimalPoint => {
                if has_dot {
                    return Err(MathError::Syntax);
                }
                has_dot = true;
                s.push('.');
                i += 1;
            }
            _ => break,
        }
    }
    if !has_digit {
        return Err(MathError::Syntax);
    }
    let val: f64 = s.parse().map_err(|_| MathError::Syntax)?;
    if !val.is_finite() {
        return Err(MathError::Calc);
    }
    let exact = parse_exact_decimal_rat(&s);
    Ok((val, exact, i))
}

fn is_num_node(n: &Node) -> bool {
    matches!(n, Node::Digit(_) | Node::DecimalPoint)
}

fn tokenize(nodes: &[Node], depth: usize) -> Result<Vec<Token>, MathError> {
    let mut out = Vec::with_capacity(nodes.len());
    let mut i = 0;

    while i < nodes.len() {
        match &nodes[i] {
            Node::Digit(_) | Node::DecimalPoint => {
                let (d_val, d_exact, next_i) = parse_number_run(nodes, i)?;
                i = next_i;

                // Check for sexagesimal literal: d°, d°m°, or d°m°s°
                if matches!(nodes.get(i), Some(Node::Degree)) {
                    i += 1; // consume first '°'
                    let mut total = d_val;
                    let mut total_exact = d_exact;

                    if matches!(nodes.get(i), Some(Node::Degree)) {
                        return Err(MathError::Syntax);
                    }
                    if nodes.get(i).map(is_num_node).unwrap_or(false) {
                        let (m_val, m_exact, next_m) = parse_number_run(nodes, i)?;
                        i = next_m;
                        if !matches!(nodes.get(i), Some(Node::Degree)) {
                            return Err(MathError::Syntax);
                        }
                        i += 1; // consume second '°'
                        total += m_val / 60.0;
                        total_exact = total_exact
                            .and_then(|t| m_exact.and_then(|m| m.checked_div(Rat::from_i128(60)).and_then(|f| t.checked_add(f))));

                        if matches!(nodes.get(i), Some(Node::Degree)) {
                            return Err(MathError::Syntax);
                        }
                        if nodes.get(i).map(is_num_node).unwrap_or(false) {
                            let (s_val, s_exact, next_s) = parse_number_run(nodes, i)?;
                            i = next_s;
                            if !matches!(nodes.get(i), Some(Node::Degree)) {
                                return Err(MathError::Syntax);
                            }
                            i += 1; // consume third '°'
                            total += s_val / 3600.0;
                            total_exact = total_exact.and_then(|t| {
                                s_exact.and_then(|s| {
                                    s.checked_div(Rat::from_i128(3600))
                                        .and_then(|f| t.checked_add(f))
                                })
                            });

                            if matches!(nodes.get(i), Some(Node::Degree))
                                || nodes.get(i).map(is_num_node).unwrap_or(false)
                            {
                                return Err(MathError::Syntax);
                            }
                        }
                    }
                    out.push(Token::Number(total, total_exact));
                } else {
                    out.push(Token::Number(d_val, d_exact));
                }
            }
            Node::Degree => return Err(MathError::Syntax),
            Node::Eq => return Err(MathError::Syntax),
            Node::Op(op) => {
                out.push(Token::Op(*op));
                i += 1;
            }
            Node::LParen => {
                out.push(Token::LParen);
                i += 1;
            }
            Node::RParen => {
                out.push(Token::RParen);
                i += 1;
            }
            Node::Factorial => {
                out.push(Token::Factorial);
                i += 1;
            }
            Node::Func(f) => {
                out.push(Token::Func(*f));
                i += 1;
            }
            Node::Const(c) => {
                out.push(Token::Const(*c));
                i += 1;
            }
            Node::Var(v) => {
                out.push(Token::Var(*v));
                i += 1;
            }
            Node::Sto(_) => {
                // Sto is only valid at the very end of the root slot (already stripped)
                return Err(MathError::Syntax);
            }
            Node::Frac { num, den } => {
                let n = compile_slot(num, depth + 1)?;
                let d = compile_slot(den, depth + 1)?;
                out.push(Token::Atom(Expr::Div(Box::new(n), Box::new(d))));
                i += 1;
            }
            Node::Sqrt { body } => {
                let b = compile_slot(body, depth + 1)?;
                out.push(Token::Atom(Expr::Sqrt(Box::new(b))));
                i += 1;
            }
            Node::NthRoot { index, body } => {
                let idx = compile_slot(index, depth + 1)?;
                let b = compile_slot(body, depth + 1)?;
                out.push(Token::Atom(Expr::NthRoot(Box::new(idx), Box::new(b))));
                i += 1;
            }
            Node::Pow { base, exp } => {
                let b = compile_slot(base, depth + 1)?;
                let e = compile_slot(exp, depth + 1)?;
                out.push(Token::Atom(Expr::Pow(Box::new(b), Box::new(e))));
                i += 1;
            }
            Node::Pow10 { exp } => {
                let e = compile_slot(exp, depth + 1)?;
                out.push(Token::Pow10(e));
                i += 1;
            }
            Node::LogN { base, arg } => {
                let b = compile_slot(base, depth + 1)?;
                let a = compile_slot(arg, depth + 1)?;
                out.push(Token::Atom(Expr::LogN(Box::new(b), Box::new(a))));
                i += 1;
            }
            Node::Deriv { expr, at } => {
                let f = compile_slot(expr, depth + 1)?;
                let a = compile_slot(at, depth + 1)?;
                out.push(Token::Atom(Expr::Deriv(Box::new(f), Box::new(a))));
                i += 1;
            }
            Node::Integ { expr, lower, upper } => {
                let f = compile_slot(expr, depth + 1)?;
                let lo = compile_slot(lower, depth + 1)?;
                let hi = compile_slot(upper, depth + 1)?;
                out.push(Token::Atom(Expr::Integ(Box::new(f), Box::new(lo), Box::new(hi))));
                i += 1;
            }
            Node::Abs { body } => {
                let b = compile_slot(body, depth + 1)?;
                out.push(Token::Atom(Expr::Abs(Box::new(b))));
                i += 1;
            }
            Node::Sum { expr, lower, upper } => {
                let f = compile_slot(expr, depth + 1)?;
                let lo = compile_slot(lower, depth + 1)?;
                let hi = compile_slot(upper, depth + 1)?;
                out.push(Token::Atom(Expr::Sum(Box::new(f), Box::new(lo), Box::new(hi))));
                i += 1;
            }
            Node::Prod { expr, lower, upper } => {
                let f = compile_slot(expr, depth + 1)?;
                let lo = compile_slot(lower, depth + 1)?;
                let hi = compile_slot(upper, depth + 1)?;
                out.push(Token::Atom(Expr::Prod(Box::new(f), Box::new(lo), Box::new(hi))));
                i += 1;
            }
        }
    }

    Ok(out)
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn parse_add(&mut self) -> Result<Expr, MathError> {
        let mut lhs = self.parse_mul()?;
        while let Some(Token::Op(op @ (OpKind::Plus | OpKind::Minus))) = self.peek().copied_op() {
            self.pos += 1;
            let rhs = self.parse_mul()?;
            lhs = match op {
                OpKind::Plus => Expr::Add(Box::new(lhs), Box::new(rhs)),
                OpKind::Minus => Expr::Sub(Box::new(lhs), Box::new(rhs)),
                _ => unreachable!(),
            };
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self) -> Result<Expr, MathError> {
        let mut lhs = self.parse_unary()?;
        while let Some(Token::Op(op @ (OpKind::Mul | OpKind::Div | OpKind::Mod))) =
            self.peek().copied_op()
        {
            self.pos += 1;
            let rhs = self.parse_unary()?;
            lhs = match op {
                OpKind::Mul => Expr::Mul(Box::new(lhs), Box::new(rhs)),
                OpKind::Div => Expr::Div(Box::new(lhs), Box::new(rhs)),
                OpKind::Mod => Expr::Mod(Box::new(lhs), Box::new(rhs)),
                _ => unreachable!(),
            };
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Expr, MathError> {
        if let Some(Token::Op(OpKind::Plus)) = self.peek().copied_op() {
            self.pos += 1;
            return self.parse_unary();
        }
        if let Some(Token::Op(OpKind::Minus)) = self.peek().copied_op() {
            self.pos += 1;
            let inner = self.parse_unary()?;
            return Ok(Expr::Neg(Box::new(inner)));
        }
        self.parse_comb()
    }

    fn parse_unary_polar(&mut self) -> Result<Expr, MathError> {
        if let Some(Token::Op(OpKind::Plus)) = self.peek().copied_op() {
            self.pos += 1;
            return self.parse_unary_polar();
        }
        if let Some(Token::Op(OpKind::Minus)) = self.peek().copied_op() {
            self.pos += 1;
            let inner = self.parse_unary_polar()?;
            return Ok(Expr::Neg(Box::new(inner)));
        }
        self.parse_polar()
    }

    /// Combinatorics (`nCr`, `nPr`) binds tighter than `×`/`÷`/`mod` and is left-associative
    /// so `5 nCr 2 ÷ 10 nCr 2 = 2/9` and `5 nCr 3 nCr 2 = (5 nCr 3) nCr 2 = 45`.
    fn parse_comb(&mut self) -> Result<Expr, MathError> {
        let mut lhs = self.parse_polar()?;
        while let Some(Token::Op(op @ (OpKind::Ncr | OpKind::Npr))) = self.peek().copied_op() {
            self.pos += 1;
            let rhs = self.parse_unary_polar()?;
            lhs = match op {
                OpKind::Ncr => Expr::Ncr(Box::new(lhs), Box::new(rhs)),
                OpKind::Npr => Expr::Npr(Box::new(lhs), Box::new(rhs)),
                _ => unreachable!(),
            };
        }
        Ok(lhs)
    }

    /// Polar operator (`r∠θ`) binds tighter than `×`/`÷`/`+`/`-`/`nCr`/`nPr`
    /// and looser than implicit multiplication (`5∠2π` = `5∠(2π)`).
    /// Non-associative: chained `5∠30∠45` is rejected as a syntax error.
    fn parse_polar(&mut self) -> Result<Expr, MathError> {
        let lhs = self.parse_implicit_mul()?;
        if let Some(Token::Op(OpKind::PolarAngle)) = self.peek().copied_op() {
            self.pos += 1;
            let rhs = self.parse_polar_angle_rhs()?;
            if matches!(self.peek().copied_op(), Some(Token::Op(OpKind::PolarAngle))) {
                return Err(MathError::Syntax);
            }
            return Ok(Expr::Polar(Box::new(lhs), Box::new(rhs)));
        }
        Ok(lhs)
    }

    fn parse_polar_angle_rhs(&mut self) -> Result<Expr, MathError> {
        if let Some(Token::Op(OpKind::Plus)) = self.peek().copied_op() {
            self.pos += 1;
            return self.parse_polar_angle_rhs();
        }
        if let Some(Token::Op(OpKind::Minus)) = self.peek().copied_op() {
            self.pos += 1;
            let inner = self.parse_polar_angle_rhs()?;
            return Ok(Expr::Neg(Box::new(inner)));
        }
        self.parse_implicit_mul()
    }

    fn parse_implicit_mul(&mut self) -> Result<Expr, MathError> {
        let mut lhs = self.parse_postfix()?;
        while let Some(tok) = self.peek() {
            if tok.can_start_implicit_rhs() {
                let rhs = self.parse_postfix()?;
                lhs = Expr::Mul(Box::new(lhs), Box::new(rhs));
            } else {
                break;
            }
        }
        Ok(lhs)
    }

    fn parse_postfix(&mut self) -> Result<Expr, MathError> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.peek() {
                Some(Token::Factorial) => {
                    self.pos += 1;
                    expr = Expr::Factorial(Box::new(expr));
                }
                Some(Token::Pow10(_)) => {
                    let exp = match self.tokens[self.pos].clone() {
                        Token::Pow10(e) => e,
                        _ => unreachable!(),
                    };
                    self.pos += 1;
                    let ten_pow = Expr::Pow(
                        Box::new(Expr::Lit {
                            val: 10.0,
                            exact: Some(Rat::from_i128(10)),
                        }),
                        Box::new(exp),
                    );
                    expr = Expr::Mul(Box::new(expr), Box::new(ten_pow));
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, MathError> {
        let tok = self.tokens.get(self.pos).cloned().ok_or(MathError::Syntax)?;
        match tok {
            Token::Number(n, exact) => {
                self.pos += 1;
                Ok(Expr::Lit { val: n, exact })
            }
            Token::Const(c) => {
                self.pos += 1;
                Ok(Expr::Const(c))
            }
            Token::Var(v) => {
                self.pos += 1;
                Ok(Expr::Var(v))
            }
            Token::Atom(expr) => {
                self.pos += 1;
                Ok(expr)
            }
            Token::Pow10(exp) => {
                // Standalone ×10^exp at start of expression or after operator => 10^exp
                self.pos += 1;
                Ok(Expr::Pow(
                    Box::new(Expr::Lit {
                        val: 10.0,
                        exact: Some(Rat::from_i128(10)),
                    }),
                    Box::new(exp),
                ))
            }
            Token::LParen => {
                self.pos += 1;
                let inner = self.parse_add()?;
                if matches!(self.peek(), Some(Token::RParen)) {
                    self.pos += 1;
                } else if self.pos < self.tokens.len() {
                    return Err(MathError::Syntax);
                }
                Ok(inner)
            }
            Token::Func(f) => {
                self.pos += 1;
                let arg = self.parse_add()?;
                if matches!(self.peek(), Some(Token::RParen)) {
                    self.pos += 1;
                } else if self.pos < self.tokens.len() {
                    return Err(MathError::Syntax);
                }
                Ok(Expr::Func(f, Box::new(arg)))
            }
            Token::Op(_) | Token::RParen | Token::Factorial => Err(MathError::Syntax),
        }
    }
}

trait TokenExt {
    fn copied_op(self) -> Option<Token>;
}

impl TokenExt for Option<&Token> {
    fn copied_op(self) -> Option<Token> {
        match self {
            Some(Token::Op(op)) => Some(Token::Op(*op)),
            _ => None,
        }
    }
}

pub fn eval_expr(expr: &Expr, env: &EvalEnv<'_>, x_override: Option<Complex>) -> Result<Complex, MathError> {
    if let Some(x) = x_override {
        let bindings = [(VarKind::X, x)];
        eval_expr_vars(expr, env, &bindings)
    } else {
        eval_expr_vars(expr, env, &[])
    }
}

pub fn eval_expr_vars(
    expr: &Expr,
    env: &EvalEnv<'_>,
    bindings: &[(VarKind, Complex)],
) -> Result<Complex, MathError> {
    let mut budget = MAX_TOTAL_EVAL_STEPS;
    eval_expr_inner(expr, env, bindings, &mut budget)
}

fn eval_exact_rat_exp(
    expr: &Expr,
    env: &EvalEnv<'_>,
    bindings: &[(VarKind, Complex)],
    depth: usize,
) -> Option<Rat> {
    if depth > 24 {
        return None;
    }
    match expr {
        Expr::Lit { exact: Some(r), .. } => Some(*r),
        Expr::Num(c) => {
            if c.im == 0.0
                && c.re.is_finite()
                && (c.re - c.re.round()).abs() == 0.0
                && c.re.abs() <= 1e15
            {
                Some(Rat::from_i128(c.re.round() as i128))
            } else {
                None
            }
        }
        Expr::Const(ConstKind::Percent) => Rat::new(1, 100),
        Expr::Var(v) => {
            // Bound variables (e.g., graph/solver sweep on x) must never be snapped to exact env values.
            if bindings.iter().any(|&(bv, _)| bv == *v) {
                return None;
            }
            env.vars.get_exact(*v)?.is_pure_real_rat()
        }
        Expr::Neg(a) => eval_exact_rat_exp(a, env, bindings, depth + 1)?.checked_neg(),
        Expr::Abs(a) => {
            let r = eval_exact_rat_exp(a, env, bindings, depth + 1)?;
            Rat::new(r.num.checked_abs()?, r.den)
        }
        Expr::Add(a, b) => {
            let ra = eval_exact_rat_exp(a, env, bindings, depth + 1)?;
            let rb = eval_exact_rat_exp(b, env, bindings, depth + 1)?;
            ra.checked_add(rb)
        }
        Expr::Sub(a, b) => {
            let ra = eval_exact_rat_exp(a, env, bindings, depth + 1)?;
            let rb = eval_exact_rat_exp(b, env, bindings, depth + 1)?;
            ra.checked_sub(rb)
        }
        Expr::Mul(a, b) => {
            let ra = eval_exact_rat_exp(a, env, bindings, depth + 1)?;
            let rb = eval_exact_rat_exp(b, env, bindings, depth + 1)?;
            ra.checked_mul(rb)
        }
        Expr::Div(a, b) => {
            let ra = eval_exact_rat_exp(a, env, bindings, depth + 1)?;
            let rb = eval_exact_rat_exp(b, env, bindings, depth + 1)?;
            if rb.is_zero() {
                None
            } else {
                ra.checked_div(rb)
            }
        }
        Expr::Pow(a, b) => {
            let ra = eval_exact_rat_exp(a, env, bindings, depth + 1)?;
            let rb = eval_exact_rat_exp(b, env, bindings, depth + 1)?;
            if rb.den != 1 || rb.num.unsigned_abs() > 12 {
                return None;
            }
            if rb.num == 0 {
                return Some(Rat::ONE);
            }
            let base = if rb.num < 0 {
                if ra.is_zero() {
                    return None;
                }
                Rat::new(ra.den, ra.num)?
            } else {
                ra
            };
            let mut acc = Rat::ONE;
            for _ in 0..rb.num.unsigned_abs() {
                acc = acc.checked_mul(base)?;
            }
            Some(acc)
        }
        _ => None,
    }
}

fn eval_expr_inner(
    expr: &Expr,
    env: &EvalEnv<'_>,
    bindings: &[(VarKind, Complex)],
    budget: &mut usize,
) -> Result<Complex, MathError> {
    match expr {
        Expr::Num(c) => Ok(*c),
        Expr::Lit { val, .. } => Ok(Complex::real(*val)),
        Expr::Const(c) => Ok(Complex::real(c.value())),
        Expr::Var(v) => {
            for &(bv, val) in bindings {
                if bv == *v {
                    return Ok(val);
                }
            }
            Ok(env.vars.get(*v))
        }
        Expr::Neg(inner) => Ok(eval_expr_inner(inner, env, bindings, budget)?.neg()),
        Expr::Add(a, b) => eval_expr_inner(a, env, bindings, budget)?
            .add(eval_expr_inner(b, env, bindings, budget)?),
        Expr::Sub(a, b) => eval_expr_inner(a, env, bindings, budget)?
            .sub(eval_expr_inner(b, env, bindings, budget)?),
        Expr::Mul(a, b) => eval_expr_inner(a, env, bindings, budget)?
            .mul(eval_expr_inner(b, env, bindings, budget)?),
        Expr::Div(a, b) => eval_expr_inner(a, env, bindings, budget)?
            .div(eval_expr_inner(b, env, bindings, budget)?),
        Expr::Mod(a, b) => eval_expr_inner(a, env, bindings, budget)?
            .rem_mod(eval_expr_inner(b, env, bindings, budget)?),
        Expr::Ncr(a, b) => eval_expr_inner(a, env, bindings, budget)?
            .ncr(eval_expr_inner(b, env, bindings, budget)?),
        Expr::Npr(a, b) => eval_expr_inner(a, env, bindings, budget)?
            .npr(eval_expr_inner(b, env, bindings, budget)?),
        Expr::Polar(r_expr, theta_expr) => {
            let r = eval_expr_inner(r_expr, env, bindings, budget)?.clean_tiny();
            let theta = eval_expr_inner(theta_expr, env, bindings, budget)?.clean_tiny();
            if !r.re.is_finite() || !theta.re.is_finite() || r.im != 0.0 || theta.im != 0.0 {
                return Err(MathError::Calc);
            }
            let cos_t = Complex::real(theta.re).cos(env.angle_mode)?.re;
            let sin_t = Complex::real(theta.re).sin(env.angle_mode)?.re;
            let res = Complex::new(r.re * cos_t, r.re * sin_t).clean_tiny();
            if !res.is_finite() {
                return Err(MathError::Calc);
            }
            Ok(res)
        }
        Expr::Pow(b, e) => {
            let bv = eval_expr_inner(b, env, bindings, budget)?;
            let ev = eval_expr_inner(e, env, bindings, budget)?;
            let bv_c = bv.clean_tiny();
            let ev_c = ev.clean_tiny();
            if bv_c.im == 0.0 && bv_c.re < 0.0 && ev_c.im == 0.0 {
                if let Some(rat) = eval_exact_rat_exp(e, env, bindings, 0) {
                    if rat.den > 1 && !rat.den.unsigned_abs().is_multiple_of(2) {
                        let base_abs = -bv_c.re;
                        let mag = if rat.den == 3 && rat.num.unsigned_abs() <= 30 {
                            base_abs.cbrt().powi(rat.num as i32)
                        } else {
                            base_abs.powf((rat.num as f64) / (rat.den as f64))
                        };
                        if !mag.is_finite() {
                            return Err(MathError::Calc);
                        }
                        let signed = if rat.num.unsigned_abs().is_multiple_of(2) {
                            mag
                        } else {
                            -mag
                        };
                        return Ok(Complex::real(signed).clean_tiny());
                    }
                }
            }
            let res = bv.pow(ev)?;
            if !env.cmplx_mode && res.im != 0.0 {
                return Err(MathError::Calc);
            }
            Ok(res)
        }
        Expr::Sqrt(x) => {
            let res = eval_expr_inner(x, env, bindings, budget)?.sqrt()?;
            if !env.cmplx_mode && res.im != 0.0 {
                return Err(MathError::Calc);
            }
            Ok(res)
        }
        Expr::NthRoot(n, x) => {
            let res = Complex::nth_root_complex(
                eval_expr_inner(n, env, bindings, budget)?,
                eval_expr_inner(x, env, bindings, budget)?,
            )?;
            if !env.cmplx_mode && res.im != 0.0 {
                return Err(MathError::Calc);
            }
            Ok(res)
        }
        Expr::LogN(b, a) => {
            let bv = eval_expr_inner(b, env, bindings, budget)?;
            let av = eval_expr_inner(a, env, bindings, budget)?;
            if !env.cmplx_mode && (bv.im != 0.0 || av.im != 0.0 || bv.re <= 0.0 || av.re <= 0.0) {
                return Err(MathError::Calc);
            }
            let res = Complex::log_base(bv, av)?;
            if !env.cmplx_mode && res.im != 0.0 {
                return Err(MathError::Calc);
            }
            Ok(res)
        }
        Expr::Abs(inner) => {
            let z = eval_expr_inner(inner, env, bindings, budget)?;
            let m = z.abs();
            if m.is_finite() {
                Ok(Complex::real(m))
            } else {
                Err(MathError::Calc)
            }
        }
        Expr::Factorial(x) => eval_expr_inner(x, env, bindings, budget)?.factorial(),
        Expr::Func(f, arg) => {
            let v = eval_expr_inner(arg, env, bindings, budget)?;
            let res = match f {
                FuncKind::Sin => v.sin(env.angle_mode),
                FuncKind::Cos => v.cos(env.angle_mode),
                FuncKind::Tan => v.tan(env.angle_mode),
                FuncKind::Asin => v.asin(env.angle_mode),
                FuncKind::Acos => v.acos(env.angle_mode),
                FuncKind::Atan => v.atan(env.angle_mode),
                FuncKind::Sinh => v.sinh(),
                FuncKind::Cosh => v.cosh(),
                FuncKind::Tanh => v.tanh(),
                FuncKind::Asinh => v.asinh(),
                FuncKind::Acosh => v.acosh(),
                FuncKind::Atanh => v.atanh(),
                FuncKind::Log => v.log10(),
                FuncKind::Ln => v.ln(),
                FuncKind::Arg => v.arg_in_mode(env.angle_mode),
                FuncKind::Conj => Ok(v.conj()),
                FuncKind::RealPart => Ok(Complex::real(v.clean_tiny().re)),
                FuncKind::ImagPart => Ok(Complex::real(v.clean_tiny().im)),
            }?;
            if !env.cmplx_mode
                && matches!(
                    f,
                    FuncKind::Ln
                        | FuncKind::Log
                        | FuncKind::Asin
                        | FuncKind::Acos
                        | FuncKind::Acosh
                        | FuncKind::Atanh
                )
                && res.im != 0.0
            {
                return Err(MathError::Calc);
            }
            Ok(res)
        }
        Expr::Deriv(body, at_expr) => eval_deriv(body, at_expr, env, bindings, budget),
        Expr::Integ(body, lower_expr, upper_expr) => {
            eval_integ(body, lower_expr, upper_expr, env, bindings, budget)
        }
        Expr::Sum(body, lower_expr, upper_expr) => {
            eval_sum_or_prod(body, lower_expr, upper_expr, env, bindings, budget, true)
        }
        Expr::Prod(body, lower_expr, upper_expr) => {
            eval_sum_or_prod(body, lower_expr, upper_expr, env, bindings, budget, false)
        }
    }
}

/// Builds a stack-allocated bindings slice overriding only `VarKind::X` while preserving
/// all other bound variables (e.g. `y, z, w` inside systems of equations).
#[inline]
fn make_x_bindings(
    parent: &[(VarKind, Complex)],
    x_val: Complex,
    buf: &mut [(VarKind, Complex); 8],
) -> usize {
    let mut len = 0usize;
    let mut replaced = false;
    for &(k, v) in parent {
        if len >= buf.len() {
            break;
        }
        if k == VarKind::X {
            buf[len] = (VarKind::X, x_val);
            replaced = true;
        } else {
            buf[len] = (k, v);
        }
        len += 1;
    }
    if !replaced && len < buf.len() {
        buf[len] = (VarKind::X, x_val);
        len += 1;
    }
    len
}

#[inline]
fn consume_budget(env: &EvalEnv<'_>, budget: &mut usize) -> Result<(), MathError> {
    if env.is_cancelled() || *budget == 0 {
        return Err(MathError::Timeout);
    }
    *budget -= 1;
    Ok(())
}

/// 4-point Richardson central difference with 2-point and one-sided 3-point fallbacks near domain edges.
fn eval_deriv(
    body: &Expr,
    at_expr: &Expr,
    env: &EvalEnv<'_>,
    bindings: &[(VarKind, Complex)],
    budget: &mut usize,
) -> Result<Complex, MathError> {
    consume_budget(env, budget)?;
    let at_val = eval_expr_inner(at_expr, env, bindings, budget)?.clean_tiny();
    if at_val.im != 0.0 || !at_val.re.is_finite() {
        return Err(MathError::Calc);
    }
    let a = at_val.re;
    let h = if a.abs() > 0.0 && a.abs() < 1.0 {
        (1e-4 * a.abs()).max(1e-8)
    } else {
        1e-4 * a.abs().max(1.0)
    };
    let mut local = [(VarKind::X, Complex::ZERO); 8];

    let mut eval_at = |x: f64| -> Result<Complex, MathError> {
        consume_budget(env, budget)?;
        let len = make_x_bindings(bindings, Complex::real(x), &mut local);
        let v = eval_expr_inner(body, env, &local[..len], budget)?;
        if !env.cmplx_mode && v.im != 0.0 {
            return Err(MathError::Calc);
        }
        Ok(v)
    };

    let r4 = (|| -> Result<(Complex, f64, f64), MathError> {
        let fp2 = eval_at(a + 2.0 * h)?;
        let fp1 = eval_at(a + h)?;
        let fm1 = eval_at(a - h)?;
        let fm2 = eval_at(a - 2.0 * h)?;
        let max_y = fp2.abs().max(fp1.abs()).max(fm1.abs()).max(fm2.abs());
        let re = (-fp2.re + 8.0 * fp1.re - 8.0 * fm1.re + fm2.re) / (12.0 * h);
        let im = (-fp2.im + 8.0 * fp1.im - 8.0 * fm1.im + fm2.im) / (12.0 * h);
        Ok((Complex::new(re, im), max_y, h))
    })();

    let (mut res, max_y, h_used) = match r4 {
        Ok(v) if v.0.is_finite() => v,
        Err(MathError::Timeout) => return Err(MathError::Timeout),
        _ => {
            let h2 = if a.abs() > 0.0 && a.abs() < 1.0 {
                (1e-6 * a.abs()).max(1e-9)
            } else {
                1e-6 * a.abs().max(1.0)
            };
            let r2 = (|| -> Result<(Complex, f64, f64), MathError> {
                let fp = eval_at(a + h2)?;
                let fm = eval_at(a - h2)?;
                let max_y = fp.abs().max(fm.abs());
                let re = (fp.re - fm.re) / (2.0 * h2);
                let im = (fp.im - fm.im) / (2.0 * h2);
                Ok((Complex::new(re, im), max_y, h2))
            })();
            match r2 {
                Ok(v) if v.0.is_finite() => v,
                Err(MathError::Timeout) => return Err(MathError::Timeout),
                _ => {
                    let h3 = (1e-5 * a.abs().max(1e-4)).max(1e-9);
                    let f0 = eval_at(a)?;
                    let fwd = (|| -> Result<(Complex, f64, f64), MathError> {
                        let f1 = eval_at(a + h3)?;
                        let f2 = eval_at(a + 2.0 * h3)?;
                        let max_y = f0.abs().max(f1.abs()).max(f2.abs());
                        let re = (-3.0 * f0.re + 4.0 * f1.re - f2.re) / (2.0 * h3);
                        let im = (-3.0 * f0.im + 4.0 * f1.im - f2.im) / (2.0 * h3);
                        Ok((Complex::new(re, im), max_y, h3))
                    })();
                    match fwd {
                        Ok(v) if v.0.is_finite() => v,
                        Err(MathError::Timeout) => return Err(MathError::Timeout),
                        _ => {
                            let f1 = eval_at(a - h3)?;
                            let f2 = eval_at(a - 2.0 * h3)?;
                            let max_y = f0.abs().max(f1.abs()).max(f2.abs());
                            let re = (3.0 * f0.re - 4.0 * f1.re + f2.re) / (2.0 * h3);
                            let im = (3.0 * f0.im - 4.0 * f1.im + f2.im) / (2.0 * h3);
                            (Complex::new(re, im), max_y, h3)
                        }
                    }
                }
            }
        }
    };

    if !res.is_finite() {
        return Err(MathError::Calc);
    }
    // Snap near-zero cancellation noise using derivative-scaled units [f]/[x]
    if max_y > 0.0 && h_used > 0.0 {
        let noise = 100.0 * f64::EPSILON * (max_y / h_used);
        if res.re.abs() < noise {
            res.re = 0.0;
        }
        if res.im.abs() < noise {
            res.im = 0.0;
        }
    }
    Ok(res.clean_tiny())
}

// ---------------------------------------------------------------------------
// Adaptive Gauss-Kronrod G7-K15 Numerical Integration (QUADPACK QK15 nodes)
// ---------------------------------------------------------------------------

const XGK: [f64; 8] = [
    0.991_455_371_120_812_6,
    0.949_107_912_342_758_5,
    0.864_864_423_359_769_1,
    0.741_531_185_599_394_4,
    0.586_087_235_467_691_1,
    0.405_845_151_377_397_2,
    0.207_784_955_007_898_5,
    0.0,
];

const WGK: [f64; 8] = [
    0.022_935_322_010_529_224,
    0.063_092_092_629_978_56,
    0.104_790_010_322_250_18,
    0.140_653_259_715_525_92,
    0.169_004_726_639_267_9,
    0.190_350_578_064_785_4,
    0.204_432_940_075_298_9,
    0.209_482_141_084_727_82,
];

const WG: [f64; 4] = [
    0.129_484_966_168_869_7,
    0.279_705_391_489_276_7,
    0.381_830_050_505_119,
    0.417_959_183_673_469_4,
];

#[derive(Clone, Copy)]
struct GkPanel {
    a: f64,
    b: f64,
    val: Complex,
    abs_val: f64,
    err: f64,
}

fn eval_gk15_panel(
    body: &Expr,
    a: f64,
    b: f64,
    env: &EvalEnv<'_>,
    bindings: &[(VarKind, Complex)],
    budget: &mut usize,
) -> Result<GkPanel, MathError> {
    if env.is_cancelled() || *budget < 15 {
        return Err(MathError::Timeout);
    }
    *budget -= 15;

    let center = 0.5 * (a + b);
    let half = 0.5 * (b - a);
    let abs_half = half.abs();
    let mut local = [(VarKind::X, Complex::ZERO); 8];

    let mut eval_at = |x: f64| -> Result<Complex, MathError> {
        let len = make_x_bindings(bindings, Complex::real(x), &mut local);
        let v = eval_expr_inner(body, env, &local[..len], budget)?;
        if !v.is_finite() {
            return Err(MathError::Calc);
        }
        Ok(v)
    };

    let fc = eval_at(center)?;
    let mut res_g_re = WG[3] * fc.re;
    let mut res_g_im = WG[3] * fc.im;
    let mut res_k_re = WGK[7] * fc.re;
    let mut res_k_im = WGK[7] * fc.im;
    let mut res_abs = WGK[7] * fc.abs();

    for j in 0..7 {
        let dx = half * XGK[j];
        let f1 = eval_at(center - dx)?;
        let f2 = eval_at(center + dx)?;
        let fsum_re = f1.re + f2.re;
        let fsum_im = f1.im + f2.im;
        res_k_re += WGK[j] * fsum_re;
        res_k_im += WGK[j] * fsum_im;
        res_abs += WGK[j] * (f1.abs() + f2.abs());
        if j & 1 == 1 {
            let wg = WG[j / 2];
            res_g_re += wg * fsum_re;
            res_g_im += wg * fsum_im;
        }
    }

    let val = Complex::new(res_k_re * half, res_k_im * half);
    let g_val = Complex::new(res_g_re * half, res_g_im * half);
    if !val.is_finite() || !g_val.is_finite() {
        return Err(MathError::Calc);
    }
    let err = (val.re - g_val.re).hypot(val.im - g_val.im);
    let abs_val = res_abs * abs_half;

    Ok(GkPanel {
        a,
        b,
        val,
        abs_val,
        err,
    })
}

/// Adaptive Gauss-Kronrod G7-K15 quadrature using best-first subdivision.
/// Open interior abscissae handle integrable endpoint singularities (e.g. `1/√x`, `ln(x)`)
/// cleanly while step budgets and `env.is_cancelled()` guarantee termination.
fn eval_integ(
    body: &Expr,
    lower_expr: &Expr,
    upper_expr: &Expr,
    env: &EvalEnv<'_>,
    bindings: &[(VarKind, Complex)],
    budget: &mut usize,
) -> Result<Complex, MathError> {
    consume_budget(env, budget)?;
    let lo_val = eval_expr_inner(lower_expr, env, bindings, budget)?.clean_tiny();
    let hi_val = eval_expr_inner(upper_expr, env, bindings, budget)?.clean_tiny();
    if lo_val.im != 0.0 || hi_val.im != 0.0 || !lo_val.re.is_finite() || !hi_val.re.is_finite() {
        return Err(MathError::Calc);
    }
    let a = lo_val.re;
    let b = hi_val.re;
    if a == b {
        // Verify integrand is well-defined at the endpoint
        let mut local = [(VarKind::X, Complex::ZERO); 8];
        let len = make_x_bindings(bindings, Complex::real(a), &mut local);
        let _ = eval_expr_inner(body, env, &local[..len], budget)?;
        return Ok(Complex::ZERO);
    }

    let mut panels: Vec<GkPanel> = Vec::with_capacity(64);
    match eval_gk15_panel(body, a, b, env, bindings, budget) {
        Ok(p) => panels.push(p),
        Err(MathError::Timeout) => return Err(MathError::Timeout),
        Err(MathError::Calc) => {
            // Retry once split at midpoint so a symmetric midpoint singularity (e.g. 1/√|x| on [-1,1])
            // becomes an endpoint avoided by open Gauss-Kronrod nodes.
            let mid = 0.5 * (a + b);
            if mid == a || mid == b {
                return Err(MathError::Calc);
            }
            panels.push(eval_gk15_panel(body, a, mid, env, bindings, budget)?);
            panels.push(eval_gk15_panel(body, mid, b, env, bindings, budget)?);
        }
        Err(other) => return Err(other),
    }

    let mut total_re: f64 = panels.iter().map(|p| p.val.re).sum();
    let mut total_im: f64 = panels.iter().map(|p| p.val.im).sum();
    let mut total_abs: f64 = panels.iter().map(|p| p.abs_val).sum();
    let mut total_err: f64 = panels.iter().map(|p| p.err).sum();

    const EPS_ABS: f64 = 1e-11;
    const EPS_REL: f64 = 1e-11;

    let mut converged = false;

    for _ in 0..MAX_INTEG_SUBDIVISIONS {
        if env.is_cancelled() {
            return Err(MathError::Timeout);
        }
        let mag = total_re.hypot(total_im).max(total_abs);
        let tol = EPS_ABS.max(EPS_REL * mag);
        if total_err <= tol {
            converged = true;
            break;
        }

        // Select the splittable panel with the largest error estimate
        let mut best_idx: Option<usize> = None;
        let mut best_err = -1.0f64;
        for (idx, p) in panels.iter().enumerate() {
            let mid = 0.5 * (p.a + p.b);
            let width = (p.b - p.a).abs();
            let scale = p.a.abs().max(p.b.abs());
            let can_split = mid != p.a && mid != p.b && (scale == 0.0 || width > 8.0 * f64::EPSILON * scale);
            if can_split && p.err > best_err {
                best_err = p.err;
                best_idx = Some(idx);
            }
        }

        let Some(idx) = best_idx else {
            break;
        };

        let panel = panels.swap_remove(idx);
        let mid = 0.5 * (panel.a + panel.b);
        let left = eval_gk15_panel(body, panel.a, mid, env, bindings, budget)?;
        let right = eval_gk15_panel(body, mid, panel.b, env, bindings, budget)?;

        total_re = total_re - panel.val.re + left.val.re + right.val.re;
        total_im = total_im - panel.val.im + left.val.im + right.val.im;
        total_abs = total_abs - panel.abs_val + left.abs_val + right.abs_val;
        total_err = (total_err - panel.err + left.err + right.err).max(0.0);

        panels.push(left);
        panels.push(right);
    }

    let mut res = Complex::new(total_re, total_im);
    if !res.is_finite() {
        return Err(MathError::Calc);
    }

    // Reject divergent / non-convergent integrals (e.g. ∫_0^1 1/x dx whose endpoint panel
    // retains constant O(1) error even after 400 subdivisions).
    let mag = res.abs().max(total_abs).max(1.0);
    if !converged && total_err > 1e-4 * mag {
        return Err(MathError::Calc);
    }

    // Snap pure cancellation noise (e.g. ∫_0^{2π} sin(x) dx = 0) without harming tiny-scale integrals
    if total_abs > 0.0 {
        if res.re.abs() < 1e-12 * total_abs {
            res.re = 0.0;
        }
        if res.im.abs() < 1e-12 * total_abs {
            res.im = 0.0;
        }
    }

    Ok(res.clean_tiny())
}

/// Evaluates finite summation `Σ_{x=lo}^{hi} body` (`is_sum == true`) or
/// finite product `Π_{x=lo}^{hi} body` (`is_sum == false`).
fn eval_sum_or_prod(
    body: &Expr,
    lower_expr: &Expr,
    upper_expr: &Expr,
    env: &EvalEnv<'_>,
    bindings: &[(VarKind, Complex)],
    budget: &mut usize,
    is_sum: bool,
) -> Result<Complex, MathError> {
    consume_budget(env, budget)?;
    let lo_val = eval_expr_inner(lower_expr, env, bindings, budget)?.clean_tiny();
    let hi_val = eval_expr_inner(upper_expr, env, bindings, budget)?.clean_tiny();
    if lo_val.im != 0.0 || hi_val.im != 0.0 || !lo_val.re.is_finite() || !hi_val.re.is_finite() {
        return Err(MathError::Calc);
    }
    if lo_val.re.abs() > 1e15 || hi_val.re.abs() > 1e15 {
        return Err(MathError::Calc);
    }
    if (lo_val.re - lo_val.re.round()).abs() > 1e-9
        || (hi_val.re - hi_val.re.round()).abs() > 1e-9
    {
        return Err(MathError::Calc);
    }
    let lo = lo_val.re.round() as i64;
    let hi = hi_val.re.round() as i64;
    if lo > hi {
        return Ok(if is_sum { Complex::ZERO } else { Complex::ONE });
    }
    let count = hi - lo + 1;
    if count > MAX_SUM_PROD_ITERS {
        return Err(MathError::Timeout);
    }

    let mut acc = if is_sum { Complex::ZERO } else { Complex::ONE };
    let mut local = [(VarKind::X, Complex::ZERO); 8];

    for k in lo..=hi {
        consume_budget(env, budget)?;
        let len = make_x_bindings(bindings, Complex::real(k as f64), &mut local);
        let term = eval_expr_inner(body, env, &local[..len], budget)?;
        acc = if is_sum {
            acc.add(term)?
        } else {
            acc.mul(term)?
        };
    }

    Ok(acc.clean_tiny())
}
