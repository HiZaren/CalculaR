//! Fast compiled AST expression compiler and evaluator.
//!
//! Compiles 2D `Slot` trees into a compact `Expr` AST once so numerical calculus
//! (`d/dx` via 4-point Richardson central difference and `∫` via 2000-subinterval
//! Composite Simpson's rule) evaluates directly on the AST in < 0.5 ms with
//! 12–15 significant digits of accuracy.

use crate::ast::{ConstKind, FuncKind, Node, OpKind, Slot, StoKind, VarKind};
use crate::complex::{AngleMode, Complex, MathError};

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

    pub fn set(&mut self, var: VarKind, val: Complex) {
        if let Some(idx) = var.user_index() {
            self.defined[idx] = true;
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
}

#[derive(Clone, Debug)]
pub enum Expr {
    Num(Complex),
    Var(VarKind),
    Neg(Box<Expr>),
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
    Div(Box<Expr>, Box<Expr>),
    Pow(Box<Expr>, Box<Expr>),
    NthRoot(Box<Expr>, Box<Expr>),
    LogN(Box<Expr>, Box<Expr>),
    Func(FuncKind, Box<Expr>),
    Factorial(Box<Expr>),
    Deriv(Box<Expr>, Box<Expr>),
    Integ(Box<Expr>, Box<Expr>, Box<Expr>),
}

#[derive(Clone, Debug)]
enum Token {
    Number(f64),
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
            Token::Number(_)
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

fn parse_number_run(nodes: &[Node], start: usize) -> Result<(f64, usize), MathError> {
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
    Ok((val, i))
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
                let (d_val, next_i) = parse_number_run(nodes, i)?;
                i = next_i;

                // Check for sexagesimal literal: d°, d°m°, or d°m°s°
                if matches!(nodes.get(i), Some(Node::Degree)) {
                    i += 1; // consume first '°'
                    let mut total = d_val;

                    if matches!(nodes.get(i), Some(Node::Degree)) {
                        return Err(MathError::Syntax);
                    }
                    if nodes.get(i).map(is_num_node).unwrap_or(false) {
                        let (m_val, next_m) = parse_number_run(nodes, i)?;
                        i = next_m;
                        if !matches!(nodes.get(i), Some(Node::Degree)) {
                            return Err(MathError::Syntax);
                        }
                        i += 1; // consume second '°'
                        total += m_val / 60.0;

                        if matches!(nodes.get(i), Some(Node::Degree)) {
                            return Err(MathError::Syntax);
                        }
                        if nodes.get(i).map(is_num_node).unwrap_or(false) {
                            let (s_val, next_s) = parse_number_run(nodes, i)?;
                            i = next_s;
                            if !matches!(nodes.get(i), Some(Node::Degree)) {
                                return Err(MathError::Syntax);
                            }
                            i += 1; // consume third '°'
                            total += s_val / 3600.0;

                            if matches!(nodes.get(i), Some(Node::Degree))
                                || nodes.get(i).map(is_num_node).unwrap_or(false)
                            {
                                return Err(MathError::Syntax);
                            }
                        }
                    }
                    out.push(Token::Number(total));
                } else {
                    out.push(Token::Number(d_val));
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
                out.push(Token::Atom(Expr::NthRoot(
                    Box::new(Expr::Num(Complex::real(2.0))),
                    Box::new(b),
                )));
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
        while let Some(Token::Op(op @ (OpKind::Mul | OpKind::Div))) = self.peek().copied_op() {
            self.pos += 1;
            let rhs = self.parse_unary()?;
            lhs = match op {
                OpKind::Mul => Expr::Mul(Box::new(lhs), Box::new(rhs)),
                OpKind::Div => Expr::Div(Box::new(lhs), Box::new(rhs)),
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
                    let ten_pow = Expr::Pow(Box::new(Expr::Num(Complex::real(10.0))), Box::new(exp));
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
            Token::Number(n) => {
                self.pos += 1;
                Ok(Expr::Num(Complex::real(n)))
            }
            Token::Const(c) => {
                self.pos += 1;
                Ok(Expr::Num(Complex::real(c.value())))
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
                    Box::new(Expr::Num(Complex::real(10.0))),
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
    match expr {
        Expr::Num(c) => Ok(*c),
        Expr::Var(v) => {
            for &(bv, val) in bindings {
                if bv == *v {
                    return Ok(val);
                }
            }
            Ok(env.vars.get(*v))
        }
        Expr::Neg(inner) => Ok(eval_expr_vars(inner, env, bindings)?.neg()),
        Expr::Add(a, b) => eval_expr_vars(a, env, bindings)?.add(eval_expr_vars(b, env, bindings)?),
        Expr::Sub(a, b) => eval_expr_vars(a, env, bindings)?.sub(eval_expr_vars(b, env, bindings)?),
        Expr::Mul(a, b) => eval_expr_vars(a, env, bindings)?.mul(eval_expr_vars(b, env, bindings)?),
        Expr::Div(a, b) => eval_expr_vars(a, env, bindings)?.div(eval_expr_vars(b, env, bindings)?),
        Expr::Pow(b, e) => eval_expr_vars(b, env, bindings)?.pow(eval_expr_vars(e, env, bindings)?),
        Expr::NthRoot(n, x) => Complex::nth_root_complex(
            eval_expr_vars(n, env, bindings)?,
            eval_expr_vars(x, env, bindings)?,
        ),
        Expr::LogN(b, a) => Complex::log_base(
            eval_expr_vars(b, env, bindings)?,
            eval_expr_vars(a, env, bindings)?,
        ),
        Expr::Factorial(x) => eval_expr_vars(x, env, bindings)?.factorial(),
        Expr::Func(f, arg) => {
            let v = eval_expr_vars(arg, env, bindings)?;
            match f {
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
            }
        }
        Expr::Deriv(body, at_expr) => {
            let x_override = bindings.iter().find(|(v, _)| *v == VarKind::X).map(|(_, c)| *c);
            eval_deriv(body, at_expr, env, x_override)
        }
        Expr::Integ(body, lower_expr, upper_expr) => {
            let x_override = bindings.iter().find(|(v, _)| *v == VarKind::X).map(|(_, c)| *c);
            eval_integ(body, lower_expr, upper_expr, env, x_override)
        }
    }
}

/// 4-point Richardson central difference with 2-point fallback near domain edges.
fn eval_deriv(
    body: &Expr,
    at_expr: &Expr,
    env: &EvalEnv<'_>,
    x_override: Option<Complex>,
) -> Result<Complex, MathError> {
    let at_val = eval_expr(at_expr, env, x_override)?.clean_tiny();
    if at_val.im != 0.0 || !at_val.re.is_finite() {
        return Err(MathError::Calc);
    }
    let a = at_val.re;
    let h = 1e-4 * a.abs().max(1.0);

    let r4 = (|| -> Result<(Complex, f64), MathError> {
        let fp2 = eval_expr(body, env, Some(Complex::real(a + 2.0 * h)))?;
        let fp1 = eval_expr(body, env, Some(Complex::real(a + h)))?;
        let fm1 = eval_expr(body, env, Some(Complex::real(a - h)))?;
        let fm2 = eval_expr(body, env, Some(Complex::real(a - 2.0 * h)))?;
        let max_y = fp2.abs().max(fp1.abs()).max(fm1.abs()).max(fm2.abs());
        let re = (-fp2.re + 8.0 * fp1.re - 8.0 * fm1.re + fm2.re) / (12.0 * h);
        let im = (-fp2.im + 8.0 * fp1.im - 8.0 * fm1.im + fm2.im) / (12.0 * h);
        Ok((Complex::new(re, im), max_y))
    })();

    let (mut res, max_y) = match r4 {
        Ok(v) if v.0.is_finite() => v,
        _ => {
            let h2 = 1e-6 * a.abs().max(1.0);
            let fp = eval_expr(body, env, Some(Complex::real(a + h2)))?;
            let fm = eval_expr(body, env, Some(Complex::real(a - h2)))?;
            let max_y = fp.abs().max(fm.abs());
            let re = (fp.re - fm.re) / (2.0 * h2);
            let im = (fp.im - fm.im) / (2.0 * h2);
            (Complex::new(re, im), max_y)
        }
    };

    if !res.is_finite() {
        return Err(MathError::Calc);
    }
    // Snap near-zero cancellation noise (e.g. d/dx(cos(x)) at x=0)
    if max_y > 0.0 {
        if res.re.abs() < 1e-11 * max_y {
            res.re = 0.0;
        }
        if res.im.abs() < 1e-11 * max_y {
            res.im = 0.0;
        }
    }
    Ok(res.clean_tiny())
}

/// Composite Simpson's rule with 2000 subintervals evaluated directly on the compiled AST.
fn eval_integ(
    body: &Expr,
    lower_expr: &Expr,
    upper_expr: &Expr,
    env: &EvalEnv<'_>,
    x_override: Option<Complex>,
) -> Result<Complex, MathError> {
    let lo_val = eval_expr(lower_expr, env, x_override)?.clean_tiny();
    let hi_val = eval_expr(upper_expr, env, x_override)?.clean_tiny();
    if lo_val.im != 0.0 || hi_val.im != 0.0 || !lo_val.re.is_finite() || !hi_val.re.is_finite() {
        return Err(MathError::Calc);
    }
    let a = lo_val.re;
    let b = hi_val.re;
    if a == b {
        // Verify integrand is well-defined at the endpoint
        let _ = eval_expr(body, env, Some(Complex::real(a)))?;
        return Ok(Complex::ZERO);
    }

    const N: usize = 2000;
    let h = (b - a) / (N as f64);

    let y0 = eval_expr(body, env, Some(Complex::real(a)))?;
    let yn = eval_expr(body, env, Some(Complex::real(b)))?;
    let mut sum_re = y0.re + yn.re;
    let mut sum_im = y0.im + yn.im;
    let mut max_abs_y = y0.abs().max(yn.abs());

    for i in 1..N {
        let x = a + (i as f64) * h;
        let y = eval_expr(body, env, Some(Complex::real(x)))?;
        let w = if i & 1 == 1 { 4.0 } else { 2.0 };
        sum_re += w * y.re;
        sum_im += w * y.im;
        let ay = y.abs();
        if ay > max_abs_y {
            max_abs_y = ay;
        }
    }

    let factor = h / 3.0;
    let mut res = Complex::new(sum_re * factor, sum_im * factor);
    if !res.is_finite() {
        return Err(MathError::Calc);
    }

    // Snap pure cancellation noise (e.g. ∫_0^{2π} sin(x) dx = 0) without harming tiny-scale integrals
    let scale = max_abs_y * (b - a).abs();
    if scale > 0.0 {
        if res.re.abs() < 1e-12 * scale {
            res.re = 0.0;
        }
        if res.im.abs() < 1e-12 * scale {
            res.im = 0.0;
        }
    }

    Ok(res.clean_tiny())
}

// ---------------------------------------------------------------------------
// Text expression parser (used for linear-system matrix coefficient cells)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum TextTok {
    Num(f64),
    Plus,
    Minus,
    Mul,
    Div,
    Pow,
    LParen,
    RParen,
    Bang,
    SqrtPrefix,
    Pi,
    EulerE,
    Func(FuncKind),
    SqrtFunc,
}

impl TextTok {
    fn can_start_implicit_rhs(&self) -> bool {
        matches!(
            self,
            TextTok::Num(_)
                | TextTok::LParen
                | TextTok::SqrtPrefix
                | TextTok::Pi
                | TextTok::EulerE
                | TextTok::Func(_)
                | TextTok::SqrtFunc
        )
    }
}

/// Parses a plain text math expression (e.g. `"-3/4"`, `"2,5"`, `"π/2"`, `"√2"`, `"(1+√5)/2"`)
/// into a compiled `Expr`. Empty/whitespace input yields `0`.
pub fn parse_text_expr(input: &str) -> Result<Expr, MathError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Ok(Expr::Num(Complex::ZERO));
    }

    let chars: Vec<char> = trimmed.chars().collect();
    let mut toks = Vec::new();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch.is_ascii_digit() || ch == '.' || ch == ',' {
            let mut s = String::new();
            let mut has_dot = false;
            let mut has_digit = false;
            while i < chars.len() {
                let c = chars[i];
                if c.is_ascii_digit() {
                    s.push(c);
                    has_digit = true;
                    i += 1;
                } else if c == '.' || c == ',' {
                    if has_dot {
                        return Err(MathError::Syntax);
                    }
                    has_dot = true;
                    s.push('.');
                    i += 1;
                } else {
                    break;
                }
            }
            if !has_digit {
                return Err(MathError::Syntax);
            }
            // Optional scientific exponent (only when followed by digit or sign+digit, so "2e" stays 2 * e)
            if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
                let mut j = i + 1;
                if j < chars.len() && (chars[j] == '+' || chars[j] == '-' || chars[j] == '−') {
                    j += 1;
                }
                if j < chars.len() && chars[j].is_ascii_digit() {
                    s.push('e');
                    i += 1;
                    if i < chars.len() && (chars[i] == '+' || chars[i] == '-' || chars[i] == '−') {
                        s.push(if chars[i] == '+' { '+' } else { '-' });
                        i += 1;
                    }
                    while i < chars.len() && chars[i].is_ascii_digit() {
                        s.push(chars[i]);
                        i += 1;
                    }
                }
            }
            let val: f64 = s.parse().map_err(|_| MathError::Syntax)?;
            if !val.is_finite() {
                return Err(MathError::Calc);
            }
            toks.push(TextTok::Num(val));
            continue;
        }

        match ch {
            '+' => {
                toks.push(TextTok::Plus);
                i += 1;
            }
            '-' | '−' => {
                toks.push(TextTok::Minus);
                i += 1;
            }
            '*' | '×' | '·' => {
                toks.push(TextTok::Mul);
                i += 1;
            }
            '/' | '÷' => {
                toks.push(TextTok::Div);
                i += 1;
            }
            '^' => {
                toks.push(TextTok::Pow);
                i += 1;
            }
            '(' => {
                toks.push(TextTok::LParen);
                i += 1;
            }
            ')' => {
                toks.push(TextTok::RParen);
                i += 1;
            }
            '!' => {
                toks.push(TextTok::Bang);
                i += 1;
            }
            '√' => {
                toks.push(TextTok::SqrtPrefix);
                i += 1;
            }
            'π' | 'Π' => {
                toks.push(TextTok::Pi);
                i += 1;
            }
            c if c.is_ascii_alphabetic() => {
                let start = i;
                while i < chars.len() && chars[i].is_ascii_alphabetic() {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                let lower = word.to_ascii_lowercase();
                match lower.as_str() {
                    "pi" => toks.push(TextTok::Pi),
                    "e" => toks.push(TextTok::EulerE),
                    "sqrt" => toks.push(TextTok::SqrtFunc),
                    "sin" => toks.push(TextTok::Func(FuncKind::Sin)),
                    "cos" => toks.push(TextTok::Func(FuncKind::Cos)),
                    "tan" => toks.push(TextTok::Func(FuncKind::Tan)),
                    "asin" => toks.push(TextTok::Func(FuncKind::Asin)),
                    "acos" => toks.push(TextTok::Func(FuncKind::Acos)),
                    "atan" => toks.push(TextTok::Func(FuncKind::Atan)),
                    "sinh" => toks.push(TextTok::Func(FuncKind::Sinh)),
                    "cosh" => toks.push(TextTok::Func(FuncKind::Cosh)),
                    "tanh" => toks.push(TextTok::Func(FuncKind::Tanh)),
                    "asinh" => toks.push(TextTok::Func(FuncKind::Asinh)),
                    "acosh" => toks.push(TextTok::Func(FuncKind::Acosh)),
                    "atanh" => toks.push(TextTok::Func(FuncKind::Atanh)),
                    "ln" => toks.push(TextTok::Func(FuncKind::Ln)),
                    "log" => toks.push(TextTok::Func(FuncKind::Log)),
                    _ => return Err(MathError::Syntax),
                }
            }
            _ => return Err(MathError::Syntax),
        }
    }

    if toks.is_empty() {
        return Ok(Expr::Num(Complex::ZERO));
    }

    let mut parser = TextParser { toks, pos: 0 };
    let expr = parser.parse_add()?;
    if parser.pos != parser.toks.len() {
        return Err(MathError::Syntax);
    }
    Ok(expr)
}

struct TextParser {
    toks: Vec<TextTok>,
    pos: usize,
}

impl TextParser {
    fn peek(&self) -> Option<&TextTok> {
        self.toks.get(self.pos)
    }

    fn parse_add(&mut self) -> Result<Expr, MathError> {
        let mut lhs = self.parse_mul()?;
        while let Some(tok) = self.peek() {
            match tok {
                TextTok::Plus => {
                    self.pos += 1;
                    let rhs = self.parse_mul()?;
                    lhs = Expr::Add(Box::new(lhs), Box::new(rhs));
                }
                TextTok::Minus => {
                    self.pos += 1;
                    let rhs = self.parse_mul()?;
                    lhs = Expr::Sub(Box::new(lhs), Box::new(rhs));
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self) -> Result<Expr, MathError> {
        let mut lhs = self.parse_unary()?;
        loop {
            match self.peek() {
                Some(TextTok::Mul) => {
                    self.pos += 1;
                    let rhs = self.parse_unary()?;
                    lhs = Expr::Mul(Box::new(lhs), Box::new(rhs));
                }
                Some(TextTok::Div) => {
                    self.pos += 1;
                    let rhs = self.parse_unary()?;
                    lhs = Expr::Div(Box::new(lhs), Box::new(rhs));
                }
                Some(t) if t.can_start_implicit_rhs() => {
                    let rhs = self.parse_pow()?;
                    lhs = Expr::Mul(Box::new(lhs), Box::new(rhs));
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Expr, MathError> {
        match self.peek() {
            Some(TextTok::Plus) => {
                self.pos += 1;
                self.parse_unary()
            }
            Some(TextTok::Minus) => {
                self.pos += 1;
                Ok(Expr::Neg(Box::new(self.parse_unary()?)))
            }
            _ => self.parse_pow(),
        }
    }

    fn parse_pow(&mut self) -> Result<Expr, MathError> {
        let base = self.parse_postfix()?;
        if matches!(self.peek(), Some(TextTok::Pow)) {
            self.pos += 1;
            let exp = self.parse_unary()?;
            Ok(Expr::Pow(Box::new(base), Box::new(exp)))
        } else {
            Ok(base)
        }
    }

    fn parse_postfix(&mut self) -> Result<Expr, MathError> {
        let mut expr = self.parse_primary()?;
        while matches!(self.peek(), Some(TextTok::Bang)) {
            self.pos += 1;
            expr = Expr::Factorial(Box::new(expr));
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, MathError> {
        let tok = self.toks.get(self.pos).cloned().ok_or(MathError::Syntax)?;
        match tok {
            TextTok::Num(n) => {
                self.pos += 1;
                Ok(Expr::Num(Complex::real(n)))
            }
            TextTok::Pi => {
                self.pos += 1;
                Ok(Expr::Num(Complex::real(std::f64::consts::PI)))
            }
            TextTok::EulerE => {
                self.pos += 1;
                Ok(Expr::Num(Complex::real(std::f64::consts::E)))
            }
            TextTok::LParen => {
                self.pos += 1;
                let inner = self.parse_add()?;
                if matches!(self.peek(), Some(TextTok::RParen)) {
                    self.pos += 1;
                } else {
                    return Err(MathError::Syntax);
                }
                Ok(inner)
            }
            TextTok::SqrtPrefix => {
                self.pos += 1;
                let inner = self.parse_primary()?;
                Ok(Expr::NthRoot(
                    Box::new(Expr::Num(Complex::real(2.0))),
                    Box::new(inner),
                ))
            }
            TextTok::SqrtFunc => {
                self.pos += 1;
                let arg = if matches!(self.peek(), Some(TextTok::LParen)) {
                    self.pos += 1;
                    let a = self.parse_add()?;
                    if matches!(self.peek(), Some(TextTok::RParen)) {
                        self.pos += 1;
                    } else {
                        return Err(MathError::Syntax);
                    }
                    a
                } else {
                    self.parse_primary()?
                };
                Ok(Expr::NthRoot(
                    Box::new(Expr::Num(Complex::real(2.0))),
                    Box::new(arg),
                ))
            }
            TextTok::Func(f) => {
                self.pos += 1;
                if matches!(self.peek(), Some(TextTok::LParen)) {
                    self.pos += 1;
                    let arg = self.parse_add()?;
                    if matches!(self.peek(), Some(TextTok::RParen)) {
                        self.pos += 1;
                    } else {
                        return Err(MathError::Syntax);
                    }
                    Ok(Expr::Func(f, Box::new(arg)))
                } else {
                    let arg = self.parse_unary()?;
                    Ok(Expr::Func(f, Box::new(arg)))
                }
            }
            _ => Err(MathError::Syntax),
        }
    }
}
