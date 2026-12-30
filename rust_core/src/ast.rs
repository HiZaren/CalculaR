//! 2D Mathematical Expression Tree (`Slot` / `Node`), Cursor Navigation,
//! Structured Editing (`Pow10`, fraction-first `Frac`, `Pow`, `DEL`, etc.),
//! deterministic `slotId` assignment, and JSON serialization.

use crate::constants::get_physical_const;
use crate::json::{JsonValue, JsonWriter};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpKind {
    Plus,
    Minus,
    Mul,
    Div,
    Mod,
    Ncr,
    Npr,
    PolarAngle,
}

impl OpKind {
    pub fn display_str(self) -> &'static str {
        match self {
            OpKind::Plus => "+",
            OpKind::Minus => "−",
            OpKind::Mul => "×",
            OpKind::Div => "÷",
            OpKind::Mod => "mod",
            OpKind::Ncr => "nCr",
            OpKind::Npr => "nPr",
            OpKind::PolarAngle => "∠",
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            OpKind::Plus => "+",
            OpKind::Minus => "-",
            OpKind::Mul => "*",
            OpKind::Div => "/",
            OpKind::Mod => "mod",
            OpKind::Ncr => "nCr",
            OpKind::Npr => "nPr",
            OpKind::PolarAngle => "angle",
        }
    }

    pub fn from_tag(s: &str) -> Option<Self> {
        match s {
            "+" => Some(OpKind::Plus),
            "-" => Some(OpKind::Minus),
            "*" => Some(OpKind::Mul),
            "/" => Some(OpKind::Div),
            "mod" => Some(OpKind::Mod),
            "nCr" => Some(OpKind::Ncr),
            "nPr" => Some(OpKind::Npr),
            "angle" => Some(OpKind::PolarAngle),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FuncKind {
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Sinh,
    Cosh,
    Tanh,
    Asinh,
    Acosh,
    Atanh,
    Log,
    Ln,
    Arg,
    Conj,
    RealPart,
    ImagPart,
}

impl FuncKind {
    pub fn display_parts(self) -> (&'static str, &'static str) {
        match self {
            FuncKind::Sin => ("sin", ""),
            FuncKind::Cos => ("cos", ""),
            FuncKind::Tan => ("tan", ""),
            FuncKind::Asin => ("sin", "-1"),
            FuncKind::Acos => ("cos", "-1"),
            FuncKind::Atan => ("tan", "-1"),
            FuncKind::Sinh => ("sinh", ""),
            FuncKind::Cosh => ("cosh", ""),
            FuncKind::Tanh => ("tanh", ""),
            FuncKind::Asinh => ("sinh", "-1"),
            FuncKind::Acosh => ("cosh", "-1"),
            FuncKind::Atanh => ("tanh", "-1"),
            FuncKind::Log => ("log", ""),
            FuncKind::Ln => ("ln", ""),
            FuncKind::Arg => ("arg", ""),
            FuncKind::Conj => ("conj", ""),
            FuncKind::RealPart => ("Re", ""),
            FuncKind::ImagPart => ("Im", ""),
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            FuncKind::Sin => "sin",
            FuncKind::Cos => "cos",
            FuncKind::Tan => "tan",
            FuncKind::Asin => "asin",
            FuncKind::Acos => "acos",
            FuncKind::Atan => "atan",
            FuncKind::Sinh => "sinh",
            FuncKind::Cosh => "cosh",
            FuncKind::Tanh => "tanh",
            FuncKind::Asinh => "asinh",
            FuncKind::Acosh => "acosh",
            FuncKind::Atanh => "atanh",
            FuncKind::Log => "log",
            FuncKind::Ln => "ln",
            FuncKind::Arg => "arg",
            FuncKind::Conj => "conj",
            FuncKind::RealPart => "Re",
            FuncKind::ImagPart => "Im",
        }
    }

    pub fn from_tag(s: &str) -> Option<Self> {
        match s {
            "sin" => Some(FuncKind::Sin),
            "cos" => Some(FuncKind::Cos),
            "tan" => Some(FuncKind::Tan),
            "asin" => Some(FuncKind::Asin),
            "acos" => Some(FuncKind::Acos),
            "atan" => Some(FuncKind::Atan),
            "sinh" => Some(FuncKind::Sinh),
            "cosh" => Some(FuncKind::Cosh),
            "tanh" => Some(FuncKind::Tanh),
            "asinh" => Some(FuncKind::Asinh),
            "acosh" => Some(FuncKind::Acosh),
            "atanh" => Some(FuncKind::Atanh),
            "log" => Some(FuncKind::Log),
            "ln" => Some(FuncKind::Ln),
            "arg" => Some(FuncKind::Arg),
            "conj" => Some(FuncKind::Conj),
            "Re" => Some(FuncKind::RealPart),
            "Im" => Some(FuncKind::ImagPart),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VarKind {
    Ans,
    A,
    B,
    C,
    D,
    E,
    F,
    X,
    Y,
    Z,
    W,
    M,
    ImagI,
}

impl VarKind {
    pub const USER_VARS: [VarKind; 9] = [
        VarKind::A,
        VarKind::B,
        VarKind::C,
        VarKind::D,
        VarKind::E,
        VarKind::F,
        VarKind::X,
        VarKind::Y,
        VarKind::M,
    ];

    pub fn display_str(self) -> &'static str {
        match self {
            VarKind::Ans => "Ans",
            VarKind::A => "A",
            VarKind::B => "B",
            VarKind::C => "C",
            VarKind::D => "D",
            VarKind::E => "E",
            VarKind::F => "F",
            VarKind::X => "x",
            VarKind::Y => "y",
            VarKind::Z => "z",
            VarKind::W => "w",
            VarKind::M => "M",
            VarKind::ImagI => "i",
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            VarKind::Ans => "Ans",
            VarKind::A => "A",
            VarKind::B => "B",
            VarKind::C => "C",
            VarKind::D => "D",
            VarKind::E => "E",
            VarKind::F => "F",
            VarKind::X => "X",
            VarKind::Y => "Y",
            VarKind::Z => "Z",
            VarKind::W => "W",
            VarKind::M => "M",
            VarKind::ImagI => "i",
        }
    }

    pub fn user_index(self) -> Option<usize> {
        match self {
            VarKind::A => Some(0),
            VarKind::B => Some(1),
            VarKind::C => Some(2),
            VarKind::D => Some(3),
            VarKind::E => Some(4),
            VarKind::F => Some(5),
            VarKind::X => Some(6),
            VarKind::Y => Some(7),
            VarKind::M => Some(8),
            _ => None,
        }
    }

    pub fn from_tag(s: &str) -> Option<Self> {
        match s {
            "Ans" => Some(VarKind::Ans),
            "A" => Some(VarKind::A),
            "B" => Some(VarKind::B),
            "C" => Some(VarKind::C),
            "D" => Some(VarKind::D),
            "E" => Some(VarKind::E),
            "F" => Some(VarKind::F),
            "X" | "x" => Some(VarKind::X),
            "Y" | "y" => Some(VarKind::Y),
            "Z" | "z" => Some(VarKind::Z),
            "W" | "w" => Some(VarKind::W),
            "M" => Some(VarKind::M),
            "i" => Some(VarKind::ImagI),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoKind {
    StoVar(VarKind),
    MemPlus,
    MemMinus,
}

impl StoKind {
    pub fn display_str(self) -> &'static str {
        match self {
            StoKind::StoVar(VarKind::A) => "→A",
            StoKind::StoVar(VarKind::B) => "→B",
            StoKind::StoVar(VarKind::C) => "→C",
            StoKind::StoVar(VarKind::D) => "→D",
            StoKind::StoVar(VarKind::E) => "→E",
            StoKind::StoVar(VarKind::F) => "→F",
            StoKind::StoVar(VarKind::X) => "→X",
            StoKind::StoVar(VarKind::Y) => "→Y",
            StoKind::StoVar(VarKind::M) => "→M",
            StoKind::StoVar(_) => "→M",
            StoKind::MemPlus => "M+",
            StoKind::MemMinus => "M−",
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            StoKind::StoVar(VarKind::A) => "A",
            StoKind::StoVar(VarKind::B) => "B",
            StoKind::StoVar(VarKind::C) => "C",
            StoKind::StoVar(VarKind::D) => "D",
            StoKind::StoVar(VarKind::E) => "E",
            StoKind::StoVar(VarKind::F) => "F",
            StoKind::StoVar(VarKind::X) => "X",
            StoKind::StoVar(VarKind::Y) => "Y",
            StoKind::StoVar(VarKind::M) => "M",
            StoKind::StoVar(_) => "M",
            StoKind::MemPlus => "M+",
            StoKind::MemMinus => "M-",
        }
    }

    pub fn from_tag(s: &str) -> Option<Self> {
        match s {
            "A" => Some(StoKind::StoVar(VarKind::A)),
            "B" => Some(StoKind::StoVar(VarKind::B)),
            "C" => Some(StoKind::StoVar(VarKind::C)),
            "D" => Some(StoKind::StoVar(VarKind::D)),
            "E" => Some(StoKind::StoVar(VarKind::E)),
            "F" => Some(StoKind::StoVar(VarKind::F)),
            "X" => Some(StoKind::StoVar(VarKind::X)),
            "Y" => Some(StoKind::StoVar(VarKind::Y)),
            "M" => Some(StoKind::StoVar(VarKind::M)),
            "M+" => Some(StoKind::MemPlus),
            "M-" => Some(StoKind::MemMinus),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConstKind {
    Physical(u8), // 1..=40
    Pi,
    EulerE,
    Percent,
}

impl ConstKind {
    pub fn display_parts(self) -> (&'static str, &'static str, bool) {
        match self {
            ConstKind::Physical(n) => {
                if let Some(c) = get_physical_const(n) {
                    (c.text, c.sub, c.italic)
                } else {
                    ("?", "", false)
                }
            }
            ConstKind::Pi => ("π", "", true),
            ConstKind::EulerE => ("e", "", true),
            ConstKind::Percent => ("%", "", false),
        }
    }

    pub fn value(self) -> f64 {
        match self {
            ConstKind::Physical(n) => get_physical_const(n).map(|c| c.value).unwrap_or(0.0),
            ConstKind::Pi => std::f64::consts::PI,
            ConstKind::EulerE => std::f64::consts::E,
            ConstKind::Percent => 0.01,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub nodes: Vec<Node>,
}

pub fn nodes_any(nodes: &[Node], pred: &mut impl FnMut(&Node) -> bool) -> bool {
    nodes.iter().any(|node| {
        if pred(node) {
            return true;
        }
        (0..node.child_count()).any(|i| node.child(i).is_some_and(|s| nodes_any(&s.nodes, pred)))
    })
}

impl Slot {
    pub fn empty() -> Self {
        Self { nodes: Vec::new() }
    }

    pub fn from_nodes(nodes: Vec<Node>) -> Self {
        Self { nodes }
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn has_top_level_eq(&self) -> bool {
        self.nodes.iter().any(|n| matches!(n, Node::Eq))
    }

    /// Returns `true` if `VarKind::X` appears anywhere outside locally-bound
    /// `Deriv.expr`, `Integ.expr`, `Sum.expr`, and `Prod.expr` slots.
    pub fn has_free_x(&self) -> bool {
        self.nodes.iter().any(node_has_free_x)
    }

    /// Returns `true` if any `Node::Integ` appears anywhere in this slot tree.
    pub fn has_integ(&self) -> bool {
        self.nodes.iter().any(node_has_integ)
    }

    /// Returns `true` if any potentially expensive loop/quadrature node (`Integ`, `Sum`, `Prod`) appears.
    pub fn has_heavy_calc(&self) -> bool {
        self.nodes.iter().any(node_has_heavy_calc)
    }

    pub fn has_sto(&self) -> bool {
        self.nodes.iter().any(|n| matches!(n, Node::Sto(_)))
    }
}

fn node_has_free_x(node: &Node) -> bool {
    match node {
        Node::Var(VarKind::X) => true,
        Node::Deriv { at, .. } => at.has_free_x(),
        Node::Integ { lower, upper, .. }
        | Node::Sum { lower, upper, .. }
        | Node::Prod { lower, upper, .. } => lower.has_free_x() || upper.has_free_x(),
        _ => (0..node.child_count()).any(|i| {
            node.child(i).map(|s| s.has_free_x()).unwrap_or(false)
        }),
    }
}

fn node_has_integ(node: &Node) -> bool {
    match node {
        Node::Integ { .. } => true,
        _ => (0..node.child_count()).any(|i| {
            node.child(i).map(|s| s.has_integ()).unwrap_or(false)
        }),
    }
}

fn node_has_heavy_calc(node: &Node) -> bool {
    match node {
        Node::Integ { .. } | Node::Sum { .. } | Node::Prod { .. } => true,
        _ => (0..node.child_count()).any(|i| {
            node.child(i).map(|s| s.has_heavy_calc()).unwrap_or(false)
        }),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Digit(char),
    DecimalPoint,
    Op(OpKind),
    Eq,
    LParen,
    RParen,
    Factorial,
    Degree,
    Func(FuncKind),
    Const(ConstKind),
    Var(VarKind),
    Sto(StoKind),
    Frac { num: Slot, den: Slot },
    Sqrt { body: Slot },
    NthRoot { index: Slot, body: Slot },
    Pow { base: Slot, exp: Slot },
    Pow10 { exp: Slot },
    LogN { base: Slot, arg: Slot },
    Deriv { expr: Slot, at: Slot },
    Integ { expr: Slot, lower: Slot, upper: Slot },
    Abs { body: Slot },
    Sum { expr: Slot, lower: Slot, upper: Slot },
    Prod { expr: Slot, lower: Slot, upper: Slot },
}

impl Node {
    pub fn child_count(&self) -> usize {
        match self {
            Node::Sqrt { .. } | Node::Pow10 { .. } | Node::Abs { .. } => 1,
            Node::Frac { .. }
            | Node::NthRoot { .. }
            | Node::Pow { .. }
            | Node::LogN { .. }
            | Node::Deriv { .. } => 2,
            Node::Integ { .. } | Node::Sum { .. } | Node::Prod { .. } => 3,
            _ => 0,
        }
    }

    pub fn child(&self, idx: usize) -> Option<&Slot> {
        match (self, idx) {
            (Node::Sqrt { body }, 0) => Some(body),
            (Node::Pow10 { exp }, 0) => Some(exp),
            (Node::Abs { body }, 0) => Some(body),
            (Node::Frac { num, .. }, 0) => Some(num),
            (Node::Frac { den, .. }, 1) => Some(den),
            (Node::NthRoot { index, .. }, 0) => Some(index),
            (Node::NthRoot { body, .. }, 1) => Some(body),
            (Node::Pow { base, .. }, 0) => Some(base),
            (Node::Pow { exp, .. }, 1) => Some(exp),
            (Node::LogN { base, .. }, 0) => Some(base),
            (Node::LogN { arg, .. }, 1) => Some(arg),
            (Node::Deriv { expr, .. }, 0) => Some(expr),
            (Node::Deriv { at, .. }, 1) => Some(at),
            (Node::Integ { expr, .. } | Node::Sum { expr, .. } | Node::Prod { expr, .. }, 0) => {
                Some(expr)
            }
            (
                Node::Integ { lower, .. } | Node::Sum { lower, .. } | Node::Prod { lower, .. },
                1,
            ) => Some(lower),
            (
                Node::Integ { upper, .. } | Node::Sum { upper, .. } | Node::Prod { upper, .. },
                2,
            ) => Some(upper),
            _ => None,
        }
    }

    pub fn child_mut(&mut self, idx: usize) -> Option<&mut Slot> {
        match (self, idx) {
            (Node::Sqrt { body }, 0) => Some(body),
            (Node::Pow10 { exp }, 0) => Some(exp),
            (Node::Abs { body }, 0) => Some(body),
            (Node::Frac { num, .. }, 0) => Some(num),
            (Node::Frac { den, .. }, 1) => Some(den),
            (Node::NthRoot { index, .. }, 0) => Some(index),
            (Node::NthRoot { body, .. }, 1) => Some(body),
            (Node::Pow { base, .. }, 0) => Some(base),
            (Node::Pow { exp, .. }, 1) => Some(exp),
            (Node::LogN { base, .. }, 0) => Some(base),
            (Node::LogN { arg, .. }, 1) => Some(arg),
            (Node::Deriv { expr, .. }, 0) => Some(expr),
            (Node::Deriv { at, .. }, 1) => Some(at),
            (Node::Integ { expr, .. } | Node::Sum { expr, .. } | Node::Prod { expr, .. }, 0) => {
                Some(expr)
            }
            (
                Node::Integ { lower, .. } | Node::Sum { lower, .. } | Node::Prod { lower, .. },
                1,
            ) => Some(lower),
            (
                Node::Integ { upper, .. } | Node::Sum { upper, .. } | Node::Prod { upper, .. },
                2,
            ) => Some(upper),
            _ => None,
        }
    }

    pub fn all_children_empty(&self) -> bool {
        (0..self.child_count()).all(|i| self.child(i).map(|s| s.is_empty()).unwrap_or(true))
    }

    /// Consumes a container node and returns all inner nodes flattened in child order.
    pub fn into_flattened_children(self) -> Vec<Node> {
        match self {
            Node::Sqrt { body } | Node::Abs { body } => body.nodes,
            Node::Pow10 { exp } => exp.nodes,
            Node::Frac { mut num, mut den } => {
                num.nodes.append(&mut den.nodes);
                num.nodes
            }
            Node::NthRoot { mut index, mut body } => {
                index.nodes.append(&mut body.nodes);
                index.nodes
            }
            Node::Pow { mut base, mut exp } => {
                base.nodes.append(&mut exp.nodes);
                base.nodes
            }
            Node::LogN { mut base, mut arg } => {
                base.nodes.append(&mut arg.nodes);
                base.nodes
            }
            Node::Deriv { mut expr, mut at } => {
                expr.nodes.append(&mut at.nodes);
                expr.nodes
            }
            Node::Integ {
                mut expr,
                mut lower,
                mut upper,
            }
            | Node::Sum {
                mut expr,
                mut lower,
                mut upper,
            }
            | Node::Prod {
                mut expr,
                mut lower,
                mut upper,
            } => {
                expr.nodes.append(&mut lower.nodes);
                expr.nodes.append(&mut upper.nodes);
                expr.nodes
            }
            _ => Vec::new(),
        }
    }

    /// Vertical navigation target child slot when pressing Up (`up == true`) or Down (`up == false`).
    fn vertical_target(&self, current_child: usize, up: bool) -> Option<usize> {
        match (self, current_child, up) {
            // Frac: num (0) <-> den (1)
            (Node::Frac { .. }, 0, false) => Some(1),
            (Node::Frac { .. }, 1, true) => Some(0),
            // Pow: base (0) <-> exp (1)
            (Node::Pow { .. }, 0, true) => Some(1),
            (Node::Pow { .. }, 1, false) => Some(0),
            // NthRoot: index (0) <-> body (1)
            (Node::NthRoot { .. }, 1, true) => Some(0),
            (Node::NthRoot { .. }, 0, false) => Some(1),
            // LogN: base (0) <-> arg (1)
            (Node::LogN { .. }, 1, false) => Some(0),
            (Node::LogN { .. }, 0, true) => Some(1),
            // Deriv: expr (0) <-> at (1)
            (Node::Deriv { .. }, 0, false) => Some(1),
            (Node::Deriv { .. }, 1, true) => Some(0),
            // Integ / Sum / Prod: expr (0), lower (1), upper (2)
            (Node::Integ { .. } | Node::Sum { .. } | Node::Prod { .. }, 1, true) => Some(2),
            (Node::Integ { .. } | Node::Sum { .. } | Node::Prod { .. }, 2, false) => Some(1),
            (Node::Integ { .. } | Node::Sum { .. } | Node::Prod { .. }, 0, false) => Some(1),
            (Node::Integ { .. } | Node::Sum { .. } | Node::Prod { .. }, 0, true) => Some(2),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathStep {
    pub node_idx: usize,
    pub child_idx: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub path: Vec<PathStep>,
    pub offset: usize,
}

impl Cursor {
    pub fn root_start() -> Self {
        Self {
            path: Vec::new(),
            offset: 0,
        }
    }

    pub fn root_end(root: &Slot) -> Self {
        Self {
            path: Vec::new(),
            offset: root.nodes.len(),
        }
    }
}

/// Editable 2D expression document (`root` slot + active `cursor`).
#[derive(Clone, Debug)]
pub struct Document {
    pub root: Slot,
    pub cursor: Cursor,
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    pub fn new() -> Self {
        Self {
            root: Slot::empty(),
            cursor: Cursor::root_start(),
        }
    }

    pub fn from_slot_at_end(root: Slot) -> Self {
        let offset = root.nodes.len();
        Self {
            root,
            cursor: Cursor {
                path: Vec::new(),
                offset,
            },
        }
    }

    pub fn from_slot_at_start(root: Slot) -> Self {
        Self {
            root,
            cursor: Cursor::root_start(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.root.is_empty()
    }

    pub fn slot_at(&self, path: &[PathStep]) -> Option<&Slot> {
        let mut cur = &self.root;
        for step in path {
            cur = cur.nodes.get(step.node_idx)?.child(step.child_idx)?;
        }
        Some(cur)
    }

    pub fn slot_at_mut(&mut self, path: &[PathStep]) -> Option<&mut Slot> {
        slot_in_mut(&mut self.root, path)
    }

    pub fn clamp_cursor(&mut self) {
        while self.slot_at(&self.cursor.path).is_none() {
            self.cursor.path.pop();
        }
        let len = self.slot_at(&self.cursor.path).map(|s| s.nodes.len()).unwrap_or(0);
        if self.cursor.offset > len {
            self.cursor.offset = len;
        }
    }

    /// Resolves a deterministic depth-first `slotId` and `offset` into `self.cursor`.
    pub fn set_cursor_by_slot_id(&mut self, target_slot_id: i32, offset: i32) -> bool {
        if target_slot_id < 0 {
            return false;
        }
        let mut cur_id = 0i32;
        let mut path = Vec::new();
        if let Some(found_path) = find_slot_path(&self.root, target_slot_id, &mut cur_id, &mut path) {
            let len = self.slot_at(&found_path).map(|s| s.nodes.len()).unwrap_or(0);
            let clamped = if offset < 0 {
                0
            } else {
                (offset as usize).min(len)
            };
            self.cursor = Cursor {
                path: found_path,
                offset: clamped,
            };
            true
        } else {
            false
        }
    }

    /// Computes the deterministic `slotId` for `self.cursor`.
    pub fn cursor_slot_id(&self) -> i32 {
        let mut cur_id = 0i32;
        find_slot_id(&self.root, &self.cursor.path, 0, &mut cur_id).unwrap_or(0)
    }

    /// Inserts a leaf node at the current cursor and advances offset by 1.
    pub fn insert_leaf(&mut self, node: Node) {
        self.clamp_cursor();
        let offset = self.cursor.offset;
        if let Some(slot) = slot_in_mut(&mut self.root, &self.cursor.path) {
            slot.nodes.insert(offset, node);
            self.cursor.offset += 1;
        }
    }

    /// Inserts multiple nodes sequentially at the current cursor and advances offset past them.
    pub fn insert_nodes_at_cursor(&mut self, nodes: Vec<Node>) {
        if nodes.is_empty() {
            return;
        }
        self.clamp_cursor();
        if self.cursor.path.len() + max_nodes_depth(&nodes) > MAX_AST_DEPTH {
            return;
        }
        let offset = self.cursor.offset;
        let count = nodes.len();
        if let Some(slot) = slot_in_mut(&mut self.root, &self.cursor.path) {
            let tail = slot.nodes.split_off(offset);
            slot.nodes.extend(nodes);
            slot.nodes.extend(tail);
            self.cursor.offset = offset + count;
        }
    }

    /// Inserts an equation equality sign (`Node::Eq`) at top-level only.
    /// - Disallowed inside nested slots (fractions, roots, powers, integrals, derivatives).
    /// - If a top-level `=` already exists, jumps cursor immediately after it.
    pub fn insert_eq(&mut self) {
        self.clamp_cursor();
        if !self.cursor.path.is_empty() {
            return;
        }
        if let Some(existing_idx) = self.root.nodes.iter().position(|n| matches!(n, Node::Eq)) {
            self.cursor.offset = existing_idx + 1;
            return;
        }
        let offset = self.cursor.offset;
        self.root.nodes.insert(offset, Node::Eq);
        self.cursor.offset = offset + 1;
    }

    /// Inserts a container node and places cursor inside child slot `enter_child` at `enter_offset`.
    pub fn insert_container(&mut self, node: Node, enter_child: usize, enter_offset: usize) {
        self.clamp_cursor();
        if self.cursor.path.len() + node_subtree_depth(&node) > MAX_AST_DEPTH {
            return;
        }
        let offset = self.cursor.offset;
        if let Some(slot) = slot_in_mut(&mut self.root, &self.cursor.path) {
            slot.nodes.insert(offset, node);
            self.cursor.path.push(PathStep {
                node_idx: offset,
                child_idx: enter_child,
            });
            self.cursor.offset = enter_offset;
        }
    }

    /// Inserts `×10^□` (`Node::Pow10`) and immediately places cursor inside `exp` at offset 0.
    pub fn insert_pow10(&mut self) {
        self.insert_container(Node::Pow10 { exp: Slot::empty() }, 0, 0);
    }

    /// Inserts `Frac { num, den }` grabbing the preceding operand block into `num`
    /// and placing cursor in `den` (or empty `num`/`den` with cursor in `num`).
    pub fn insert_frac(&mut self) {
        self.clamp_cursor();
        let offset = self.cursor.offset;
        let path = self.cursor.path.clone();
        if let Some(slot) = self.slot_at_mut(&path) {
            let start = find_left_block_start(&slot.nodes, offset);
            let added = if start < offset {
                1 + max_nodes_depth(&slot.nodes[start..offset])
            } else {
                1
            };
            if path.len() + added > MAX_AST_DEPTH {
                return;
            }
            if start < offset {
                let grabbed: Vec<Node> = slot.nodes.drain(start..offset).collect();
                slot.nodes.insert(
                    start,
                    Node::Frac {
                        num: Slot::from_nodes(grabbed),
                        den: Slot::empty(),
                    },
                );
                self.cursor.path.push(PathStep {
                    node_idx: start,
                    child_idx: 1, // jump directly into denominator!
                });
                self.cursor.offset = 0;
            } else {
                slot.nodes.insert(
                    offset,
                    Node::Frac {
                        num: Slot::empty(),
                        den: Slot::empty(),
                    },
                );
                self.cursor.path.push(PathStep {
                    node_idx: offset,
                    child_idx: 0, // cursor in empty numerator
                });
                self.cursor.offset = 0;
            }
        }
    }

    /// Inserts `Pow { base, exp }`, grabbing the preceding operand block into `base`.
    /// - If `prefill_exp` is `Some(nodes)`:
    ///   - With preceding block: puts block in `base`, `nodes` in `exp`, cursor AFTER `Pow`.
    ///   - Without preceding block: empty `base`, `nodes` in `exp`, cursor inside `base`.
    /// - If `prefill_exp` is `None` (`x^□`):
    ///   - With preceding block: puts block in `base`, empty `exp`, cursor inside `exp`.
    ///   - Without preceding block: empty `base`, empty `exp`, cursor inside `base`.
    pub fn insert_pow(&mut self, prefill_exp: Option<Vec<Node>>) {
        self.clamp_cursor();
        let offset = self.cursor.offset;
        let path = self.cursor.path.clone();
        if let Some(slot) = self.slot_at_mut(&path) {
            let start = find_left_atom_start(&slot.nodes, offset);
            let has_block = start < offset;
            let is_prefilled = prefill_exp.is_some();
            let exp_nodes = prefill_exp.unwrap_or_default();
            let base_depth = if has_block {
                max_nodes_depth(&slot.nodes[start..offset])
            } else {
                0
            };
            let exp_depth = max_nodes_depth(&exp_nodes);
            if path.len() + 1 + base_depth.max(exp_depth) > MAX_AST_DEPTH {
                return;
            }
            let base_nodes = if has_block {
                slot.nodes.drain(start..offset).collect()
            } else {
                Vec::new()
            };
            let insert_pos = if has_block { start } else { offset };
            slot.nodes.insert(
                insert_pos,
                Node::Pow {
                    base: Slot::from_nodes(base_nodes),
                    exp: Slot::from_nodes(exp_nodes),
                },
            );
            if has_block {
                if is_prefilled {
                    self.cursor.offset = insert_pos + 1;
                } else {
                    self.cursor.path.push(PathStep {
                        node_idx: insert_pos,
                        child_idx: 1, // inside exp
                    });
                    self.cursor.offset = 0;
                }
            } else {
                self.cursor.path.push(PathStep {
                    node_idx: insert_pos,
                    child_idx: 0, // inside base
                });
                self.cursor.offset = 0;
            }
        }
    }

    /// Inserts `e^□` without grabbing the preceding block (so `2 e^□` = `2 * e^□`),
    /// placing cursor inside `exp`.
    pub fn insert_epow(&mut self) {
        self.insert_container(
            Node::Pow {
                base: Slot::from_nodes(vec![Node::Const(ConstKind::EulerE)]),
                exp: Slot::empty(),
            },
            1,
            0,
        );
    }

    /// Inserts `√□`, cursor inside `body`.
    pub fn insert_sqrt(&mut self) {
        self.insert_container(Node::Sqrt { body: Slot::empty() }, 0, 0);
    }

    /// Inserts `³√□` with prefilled `3` in `index`, cursor inside `body`.
    pub fn insert_sqrt3(&mut self) {
        self.insert_container(
            Node::NthRoot {
                index: Slot::from_nodes(vec![Node::Digit('3')]),
                body: Slot::empty(),
            },
            1,
            0,
        );
    }

    /// Inserts `ⁿ√□`, cursor inside `index`.
    pub fn insert_sqrtn(&mut self) {
        self.insert_container(
            Node::NthRoot {
                index: Slot::empty(),
                body: Slot::empty(),
            },
            0,
            0,
        );
    }

    /// Inserts `log_□(□)`, cursor inside `base`.
    pub fn insert_logn(&mut self) {
        self.insert_container(
            Node::LogN {
                base: Slot::empty(),
                arg: Slot::empty(),
            },
            0,
            0,
        );
    }

    /// Inserts `d/dx(□)|_{x=□}`, cursor inside `expr`.
    pub fn insert_deriv(&mut self) {
        self.insert_container(
            Node::Deriv {
                expr: Slot::empty(),
                at: Slot::empty(),
            },
            0,
            0,
        );
    }

    /// Inserts `∫_{□}^{□} □ dX`, cursor inside `expr`.
    pub fn insert_integ(&mut self) {
        self.insert_container(
            Node::Integ {
                expr: Slot::empty(),
                lower: Slot::empty(),
                upper: Slot::empty(),
            },
            0,
            0,
        );
    }

    /// Inserts `|□|`, cursor inside `body`.
    pub fn insert_abs(&mut self) {
        self.insert_container(Node::Abs { body: Slot::empty() }, 0, 0);
    }

    /// Inserts `Σ_{x=□}^{□} □`, cursor inside `expr`.
    pub fn insert_sum(&mut self) {
        self.insert_container(
            Node::Sum {
                expr: Slot::empty(),
                lower: Slot::empty(),
                upper: Slot::empty(),
            },
            0,
            0,
        );
    }

    /// Inserts `Π_{x=□}^{□} □`, cursor inside `expr`.
    pub fn insert_prod(&mut self) {
        self.insert_container(
            Node::Prod {
                expr: Slot::empty(),
                lower: Slot::empty(),
                upper: Slot::empty(),
            },
            0,
            0,
        );
    }

    /// Compact JSON serialization preserving root slot AND cursor path/offset.
    pub fn write_compact_json(&self, w: &mut JsonWriter) {
        w.obj(|w, first| {
            w.push_key("root", first);
            write_slot_compact_json(w, &self.root);
            w.push_key("path", first);
            w.arr(|w| {
                for (i, step) in self.cursor.path.iter().enumerate() {
                    if i > 0 {
                        w.push_char(',');
                    }
                    w.arr(|w| {
                        w.push_usize(step.node_idx);
                        w.push_char(',');
                        w.push_usize(step.child_idx);
                    });
                }
            });
            w.field_usize("off", self.cursor.offset, first);
        });
    }

    pub fn from_compact_json(val: &JsonValue) -> Option<Self> {
        let root = slot_from_compact_json(val.get("root")?)?;
        let mut path = Vec::new();
        if let Some(parr) = val.get("path").and_then(|v| v.as_array()) {
            for item in parr {
                if let Some(pair) = item.as_array() {
                    if pair.len() == 2 {
                        if let (Some(n), Some(c)) = (pair[0].as_usize(), pair[1].as_usize()) {
                            path.push(PathStep {
                                node_idx: n,
                                child_idx: c,
                            });
                        }
                    }
                }
            }
        }
        let offset = val.get("off").and_then(|v| v.as_usize()).unwrap_or(root.nodes.len());
        let mut doc = Self {
            root,
            cursor: Cursor { path, offset },
        };
        doc.clamp_cursor();
        Some(doc)
    }

    /// Appends a `Sto` node (`→A..→M`, `M+`, `M−`) at the very end of the root slot.
    pub fn append_sto(&mut self, sto: StoKind) {
        self.cursor.path.clear();
        self.root.nodes.push(Node::Sto(sto));
        self.cursor.offset = self.root.nodes.len();
    }

    pub fn move_right(&mut self) {
        self.clamp_cursor();
        let slot_len = self.slot_at(&self.cursor.path).map(|s| s.nodes.len()).unwrap_or(0);
        if self.cursor.offset < slot_len {
            let has_children = self
                .slot_at(&self.cursor.path)
                .and_then(|s| s.nodes.get(self.cursor.offset))
                .map(|n| n.child_count() > 0)
                .unwrap_or(false);
            if has_children {
                self.cursor.path.push(PathStep {
                    node_idx: self.cursor.offset,
                    child_idx: 0,
                });
                self.cursor.offset = 0;
            } else {
                self.cursor.offset += 1;
            }
        } else if let Some(step) = self.cursor.path.pop() {
            let parent_child_count = self
                .slot_at(&self.cursor.path)
                .and_then(|s| s.nodes.get(step.node_idx))
                .map(|n| n.child_count())
                .unwrap_or(0);
            if step.child_idx + 1 < parent_child_count {
                self.cursor.path.push(PathStep {
                    node_idx: step.node_idx,
                    child_idx: step.child_idx + 1,
                });
                self.cursor.offset = 0;
            } else {
                self.cursor.offset = step.node_idx + 1;
            }
        } else {
            // Wrap around from end of root to start of root
            self.cursor.offset = 0;
        }
    }

    pub fn move_left(&mut self) {
        self.clamp_cursor();
        if self.cursor.offset > 0 {
            let prev_idx = self.cursor.offset - 1;
            let child_info = self
                .slot_at(&self.cursor.path)
                .and_then(|s| s.nodes.get(prev_idx))
                .and_then(|n| {
                    let cnt = n.child_count();
                    if cnt > 0 {
                        let last = cnt - 1;
                        let len = n.child(last).map(|c| c.nodes.len()).unwrap_or(0);
                        Some((last, len))
                    } else {
                        None
                    }
                });
            if let Some((last_child, len)) = child_info {
                self.cursor.path.push(PathStep {
                    node_idx: prev_idx,
                    child_idx: last_child,
                });
                self.cursor.offset = len;
            } else {
                self.cursor.offset = prev_idx;
            }
        } else if let Some(step) = self.cursor.path.pop() {
            if step.child_idx > 0 {
                let prev_child = step.child_idx - 1;
                let len = self
                    .slot_at(&self.cursor.path)
                    .and_then(|s| s.nodes.get(step.node_idx))
                    .and_then(|n| n.child(prev_child))
                    .map(|c| c.nodes.len())
                    .unwrap_or(0);
                self.cursor.path.push(PathStep {
                    node_idx: step.node_idx,
                    child_idx: prev_child,
                });
                self.cursor.offset = len;
            } else {
                self.cursor.offset = step.node_idx;
            }
        } else {
            // Wrap around from start of root to end of root
            self.cursor.offset = self.root.nodes.len();
        }
    }

    /// Moves cursor vertically (`up == true` for ▲, `up == false` for ▼).
    /// Returns `true` if cursor moved inside a 2D structure.
    pub fn move_vertical(&mut self, up: bool) -> bool {
        self.clamp_cursor();
        // Walk upwards from deepest enclosing container to find a vertical target
        for depth in (0..self.cursor.path.len()).rev() {
            let step = self.cursor.path[depth];
            let parent_path = &self.cursor.path[..depth];
            let node = match self.slot_at(parent_path).and_then(|s| s.nodes.get(step.node_idx)) {
                Some(n) => n,
                None => continue,
            };
            // Pressing down inside Pow10.exp exits cleanly to after Pow10
            if !up && matches!(node, Node::Pow10 { .. }) {
                self.cursor.path.truncate(depth);
                self.cursor.offset = step.node_idx + 1;
                return true;
            }
            if let Some(target_child) = node.vertical_target(step.child_idx, up) {
                let target_len = node
                    .child(target_child)
                    .map(|c| c.nodes.len())
                    .unwrap_or(0);
                self.cursor.path.truncate(depth);
                self.cursor.path.push(PathStep {
                    node_idx: step.node_idx,
                    child_idx: target_child,
                });
                self.cursor.offset = self.cursor.offset.min(target_len);
                return true;
            }
        }
        false
    }

    /// Deletes at the current cursor (`DEL`).
    pub fn delete_back(&mut self) {
        self.clamp_cursor();
        if self.cursor.offset > 0 {
            let prev_idx = self.cursor.offset - 1;
            let action = self
                .slot_at(&self.cursor.path)
                .and_then(|s| s.nodes.get(prev_idx))
                .map(|n| {
                    let cnt = n.child_count();
                    if cnt == 0 {
                        (0usize, true, 0usize)
                    } else if n.all_children_empty() {
                        (cnt, true, 0usize)
                    } else {
                        let last = cnt - 1;
                        let len = n.child(last).map(|c| c.nodes.len()).unwrap_or(0);
                        (cnt, false, len)
                    }
                });
            match action {
                Some((_, true, _)) => {
                    if let Some(slot) = slot_in_mut(&mut self.root, &self.cursor.path) {
                        slot.nodes.remove(prev_idx);
                        self.cursor.offset = prev_idx;
                    }
                }
                Some((cnt, false, last_len)) => {
                    self.cursor.path.push(PathStep {
                        node_idx: prev_idx,
                        child_idx: cnt - 1,
                    });
                    self.cursor.offset = last_len;
                }
                None => {}
            }
            return;
        }

        // offset == 0 inside a child slot
        let Some(step) = self.cursor.path.pop() else {
            return; // At start of root slot: nothing to delete
        };

        if step.child_idx == 0 {
            // Unwrap the container node, lifting its contents into parent slot
            if let Some(parent_slot) = slot_in_mut(&mut self.root, &self.cursor.path) {
                let removed = parent_slot.nodes.remove(step.node_idx);
                let mut unwrapped = match removed {
                    // For Pow10, deleting when at start of empty exp removes Pow10 cleanly;
                    // if non-empty, unwraps its exp nodes into parent.
                    Node::Pow10 { exp } => exp.nodes,
                    other => other.into_flattened_children(),
                };
                for (i, n) in unwrapped.drain(..).enumerate() {
                    parent_slot.nodes.insert(step.node_idx + i, n);
                }
                self.cursor.offset = step.node_idx;
            }
        } else {
            // If we are at start of empty denominator of Frac or empty exponent of Pow,
            // unwrap keeping the numerator/base intact with cursor at end of it!
            let unwrap_keep_first = self
                .slot_at(&self.cursor.path)
                .and_then(|s| s.nodes.get(step.node_idx))
                .map(|n| match (n, step.child_idx) {
                    (Node::Frac { den, .. }, 1) => den.is_empty(),
                    (Node::Pow { exp, .. }, 1) => exp.is_empty(),
                    _ => false,
                })
                .unwrap_or(false);

            if unwrap_keep_first {
                if let Some(parent_slot) = slot_in_mut(&mut self.root, &self.cursor.path) {
                    let removed = parent_slot.nodes.remove(step.node_idx);
                    let kept = match removed {
                        Node::Frac { num, .. } => num.nodes,
                        Node::Pow { base, .. } => base.nodes,
                        _ => Vec::new(),
                    };
                    let kept_len = kept.len();
                    for (i, n) in kept.into_iter().enumerate() {
                        parent_slot.nodes.insert(step.node_idx + i, n);
                    }
                    self.cursor.offset = step.node_idx + kept_len;
                }
            } else {
                // Step back into end of previous sibling slot
                let prev_child = step.child_idx - 1;
                let prev_len = self
                    .slot_at(&self.cursor.path)
                    .and_then(|s| s.nodes.get(step.node_idx))
                    .and_then(|n| n.child(prev_child))
                    .map(|c| c.nodes.len())
                    .unwrap_or(0);
                self.cursor.path.push(PathStep {
                    node_idx: step.node_idx,
                    child_idx: prev_child,
                });
                self.cursor.offset = prev_len;
            }
        }
    }
}

pub const MAX_AST_DEPTH: usize = 48;

fn slot_subtree_depth(slot: &Slot) -> usize {
    max_nodes_depth(&slot.nodes)
}

fn max_nodes_depth(nodes: &[Node]) -> usize {
    nodes.iter().map(node_subtree_depth).max().unwrap_or(0)
}

fn node_subtree_depth(node: &Node) -> usize {
    let cnt = node.child_count();
    if cnt == 0 {
        return 0;
    }
    let mut max_child = 0usize;
    for i in 0..cnt {
        if let Some(c) = node.child(i) {
            max_child = max_child.max(slot_subtree_depth(c));
        }
    }
    1 + max_child
}

fn slot_in_mut<'a>(root: &'a mut Slot, path: &[PathStep]) -> Option<&'a mut Slot> {
    let mut cur = root;
    for step in path {
        cur = cur.nodes.get_mut(step.node_idx)?.child_mut(step.child_idx)?;
    }
    Some(cur)
}

/// Scans backwards from `offset` in `nodes` to find the start of the preceding operand block
/// (numbers, variables, constants, parenthesized/function groups, and 2D containers).
fn find_left_block_start(nodes: &[Node], offset: usize) -> usize {
    let mut i = offset;
    let mut paren_depth: i32 = 0;

    while i > 0 {
        let node = &nodes[i - 1];
        match node {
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
            Node::Eq | Node::Sto(_) => {
                // Never cross an equation `=` or store `→` boundary even with unmatched `)`
                break;
            }
            Node::Op(_) => {
                if paren_depth > 0 {
                    i -= 1;
                } else {
                    break;
                }
            }
            _ => {
                i -= 1;
            }
        }
    }
    i
}

/// Scans backwards from `offset` in `nodes` to find the start of the single atomic operand
/// immediately preceding the cursor (used for power bases so `2x²` binds `²` to `x`, not `2x`,
/// while `12²` keeps the full number run and `(x+1)²` keeps the full parenthesized group).
fn find_left_atom_start(nodes: &[Node], offset: usize) -> usize {
    if offset == 0 {
        return 0;
    }
    let mut i = offset;
    // Include any trailing postfix modifiers (`!`, `%`, `°`, `×10^...`)
    while i > 0
        && matches!(
            nodes[i - 1],
            Node::Factorial | Node::Const(ConstKind::Percent) | Node::Degree | Node::Pow10 { .. }
        )
    {
        i -= 1;
    }
    if i == 0 {
        return offset;
    }
    match &nodes[i - 1] {
        Node::Digit(_) | Node::DecimalPoint => {
            while i > 0 && matches!(nodes[i - 1], Node::Digit(_) | Node::DecimalPoint) {
                i -= 1;
            }
            i
        }
        Node::RParen => {
            let mut depth = 1i32;
            i -= 1;
            while i > 0 && depth > 0 {
                match &nodes[i - 1] {
                    Node::Eq | Node::Sto(_) => {
                        return offset;
                    }
                    Node::RParen => {
                        depth += 1;
                        i -= 1;
                    }
                    Node::LParen | Node::Func(_) => {
                        depth -= 1;
                        i -= 1;
                    }
                    _ => {
                        i -= 1;
                    }
                }
            }
            i
        }
        Node::Var(_)
        | Node::Const(_)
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
        | Node::Prod { .. } => i - 1,
        _ => offset,
    }
}

fn find_slot_path(
    slot: &Slot,
    target_id: i32,
    cur_id: &mut i32,
    path: &mut Vec<PathStep>,
) -> Option<Vec<PathStep>> {
    let my_id = *cur_id;
    *cur_id += 1;
    if my_id == target_id {
        return Some(path.clone());
    }
    for (node_idx, node) in slot.nodes.iter().enumerate() {
        for child_idx in 0..node.child_count() {
            if let Some(child_slot) = node.child(child_idx) {
                path.push(PathStep {
                    node_idx,
                    child_idx,
                });
                if let Some(found) = find_slot_path(child_slot, target_id, cur_id, path) {
                    return Some(found);
                }
                path.pop();
            }
        }
    }
    None
}

fn find_slot_id(slot: &Slot, target_path: &[PathStep], depth: usize, cur_id: &mut i32) -> Option<i32> {
    let my_id = *cur_id;
    *cur_id += 1;
    if depth == target_path.len() {
        return Some(my_id);
    }
    for (node_idx, node) in slot.nodes.iter().enumerate() {
        for child_idx in 0..node.child_count() {
            if let Some(child_slot) = node.child(child_idx) {
                if target_path[depth].node_idx == node_idx
                    && target_path[depth].child_idx == child_idx
                {
                    return find_slot_id(child_slot, target_path, depth + 1, cur_id);
                } else {
                    skip_slot_ids(child_slot, cur_id);
                }
            }
        }
    }
    None
}

fn skip_slot_ids(slot: &Slot, cur_id: &mut i32) {
    *cur_id += 1;
    for node in &slot.nodes {
        for child_idx in 0..node.child_count() {
            if let Some(child_slot) = node.child(child_idx) {
                skip_slot_ids(child_slot, cur_id);
            }
        }
    }
}

/// Serializes an input `Slot` into the UI `SlotNode` JSON schema.
/// If `next_id` is `Some(&mut id)`, assigns sequential `slotId`s (`0, 1, 2, ...`);
/// if `None`, emits `slotId: -1` (used for read-only history snapshots).
pub fn write_input_slot_json(
    w: &mut JsonWriter,
    slot: &Slot,
    decimal_sep: &str,
    next_id: &mut Option<i32>,
) {
    let slot_id = match next_id {
        Some(id) => {
            let cur = *id;
            *id += 1;
            cur
        }
        None => -1,
    };

    w.obj(|w, first| {
        w.field_i64("slotId", slot_id as i64, first);
        w.push_key("nodes", first);
        w.arr(|w| {
            for (i, node) in slot.nodes.iter().enumerate() {
                if i > 0 {
                    w.push_char(',');
                }
                write_input_node_json(w, node, decimal_sep, next_id);
            }
        });
    });
}

fn write_input_node_json(
    w: &mut JsonWriter,
    node: &Node,
    decimal_sep: &str,
    next_id: &mut Option<i32>,
) {
    match node {
        Node::Digit(c) => {
            let mut buf = [0u8; 4];
            let s = c.encode_utf8(&mut buf);
            w.obj(|w, first| {
                w.field_str("kind", "text", first);
                w.field_str("text", s, first);
                w.field_bool("italic", false, first);
            });
        }
        Node::DecimalPoint => {
            w.obj(|w, first| {
                w.field_str("kind", "text", first);
                w.field_str("text", decimal_sep, first);
                w.field_bool("italic", false, first);
            });
        }
        Node::Op(op) => {
            w.obj(|w, first| {
                w.field_str("kind", "op", first);
                w.field_str("text", op.display_str(), first);
            });
        }
        Node::Eq => {
            w.obj(|w, first| {
                w.field_str("kind", "eq", first);
            });
        }
        Node::LParen => {
            w.obj(|w, first| {
                w.field_str("kind", "text", first);
                w.field_str("text", "(", first);
                w.field_bool("italic", false, first);
            });
        }
        Node::RParen => {
            w.obj(|w, first| {
                w.field_str("kind", "text", first);
                w.field_str("text", ")", first);
                w.field_bool("italic", false, first);
            });
        }
        Node::Factorial => {
            w.obj(|w, first| {
                w.field_str("kind", "text", first);
                w.field_str("text", "!", first);
                w.field_bool("italic", false, first);
            });
        }
        Node::Degree => {
            w.obj(|w, first| {
                w.field_str("kind", "text", first);
                w.field_str("text", "°", first);
                w.field_bool("italic", false, first);
            });
        }
        Node::Func(f) => {
            let (text, sup) = f.display_parts();
            w.obj(|w, first| {
                w.field_str("kind", "func", first);
                w.field_str("text", text, first);
                w.field_str("sup", sup, first);
            });
        }
        Node::Const(c) => {
            let (text, sub, italic) = c.display_parts();
            w.obj(|w, first| {
                w.field_str("kind", "const", first);
                w.field_str("text", text, first);
                w.field_str("sub", sub, first);
                w.field_bool("italic", italic, first);
            });
        }
        Node::Var(v) => {
            w.obj(|w, first| {
                w.field_str("kind", "var", first);
                w.field_str("text", v.display_str(), first);
            });
        }
        Node::Sto(s) => {
            w.obj(|w, first| {
                w.field_str("kind", "op", first);
                w.field_str("text", s.display_str(), first);
            });
        }
        Node::Frac { num, den } => {
            w.obj(|w, first| {
                w.field_str("kind", "frac", first);
                w.push_key("num", first);
                write_input_slot_json(w, num, decimal_sep, next_id);
                w.push_key("den", first);
                write_input_slot_json(w, den, decimal_sep, next_id);
            });
        }
        Node::Sqrt { body } => {
            w.obj(|w, first| {
                w.field_str("kind", "sqrt", first);
                w.push_key("body", first);
                write_input_slot_json(w, body, decimal_sep, next_id);
            });
        }
        Node::NthRoot { index, body } => {
            w.obj(|w, first| {
                w.field_str("kind", "nthroot", first);
                w.push_key("index", first);
                write_input_slot_json(w, index, decimal_sep, next_id);
                w.push_key("body", first);
                write_input_slot_json(w, body, decimal_sep, next_id);
            });
        }
        Node::Pow { base, exp } => {
            w.obj(|w, first| {
                w.field_str("kind", "pow", first);
                w.push_key("base", first);
                write_input_slot_json(w, base, decimal_sep, next_id);
                w.push_key("exp", first);
                write_input_slot_json(w, exp, decimal_sep, next_id);
            });
        }
        Node::Pow10 { exp } => {
            w.obj(|w, first| {
                w.field_str("kind", "pow10", first);
                w.push_key("exp", first);
                write_input_slot_json(w, exp, decimal_sep, next_id);
            });
        }
        Node::LogN { base, arg } => {
            w.obj(|w, first| {
                w.field_str("kind", "logn", first);
                w.push_key("base", first);
                write_input_slot_json(w, base, decimal_sep, next_id);
                w.push_key("arg", first);
                write_input_slot_json(w, arg, decimal_sep, next_id);
            });
        }
        Node::Deriv { expr, at } => {
            w.obj(|w, first| {
                w.field_str("kind", "deriv", first);
                w.push_key("expr", first);
                write_input_slot_json(w, expr, decimal_sep, next_id);
                w.push_key("at", first);
                write_input_slot_json(w, at, decimal_sep, next_id);
            });
        }
        Node::Integ { expr, lower, upper } => {
            w.obj(|w, first| {
                w.field_str("kind", "integ", first);
                w.push_key("expr", first);
                write_input_slot_json(w, expr, decimal_sep, next_id);
                w.push_key("lower", first);
                write_input_slot_json(w, lower, decimal_sep, next_id);
                w.push_key("upper", first);
                write_input_slot_json(w, upper, decimal_sep, next_id);
            });
        }
        Node::Abs { body } => {
            w.obj(|w, first| {
                w.field_str("kind", "abs", first);
                w.push_key("body", first);
                write_input_slot_json(w, body, decimal_sep, next_id);
            });
        }
        Node::Sum { expr, lower, upper } => {
            w.obj(|w, first| {
                w.field_str("kind", "sum", first);
                w.push_key("expr", first);
                write_input_slot_json(w, expr, decimal_sep, next_id);
                w.push_key("lower", first);
                write_input_slot_json(w, lower, decimal_sep, next_id);
                w.push_key("upper", first);
                write_input_slot_json(w, upper, decimal_sep, next_id);
            });
        }
        Node::Prod { expr, lower, upper } => {
            w.obj(|w, first| {
                w.field_str("kind", "prod", first);
                w.push_key("expr", first);
                write_input_slot_json(w, expr, decimal_sep, next_id);
                w.push_key("lower", first);
                write_input_slot_json(w, lower, decimal_sep, next_id);
                w.push_key("upper", first);
                write_input_slot_json(w, upper, decimal_sep, next_id);
            });
        }
    }
}

/// Lossless compact JSON serialization of a `Slot` for history export/import.
pub fn write_slot_compact_json(w: &mut JsonWriter, slot: &Slot) {
    w.arr(|w| {
        for (i, node) in slot.nodes.iter().enumerate() {
            if i > 0 {
                w.push_char(',');
            }
            write_node_compact_json(w, node);
        }
    });
}

fn write_node_compact_json(w: &mut JsonWriter, node: &Node) {
    w.obj(|w, first| match node {
        Node::Digit(c) => {
            let mut b = [0u8; 4];
            w.field_str("t", "d", first);
            w.field_str("v", c.encode_utf8(&mut b), first);
        }
        Node::DecimalPoint => w.field_str("t", ".", first),
        Node::Op(op) => {
            w.field_str("t", "o", first);
            w.field_str("v", op.tag(), first);
        }
        Node::Eq => w.field_str("t", "=", first),
        Node::LParen => w.field_str("t", "(", first),
        Node::RParen => w.field_str("t", ")", first),
        Node::Factorial => w.field_str("t", "!", first),
        Node::Degree => w.field_str("t", "deg", first),
        Node::Func(f) => {
            w.field_str("t", "fn", first);
            w.field_str("v", f.tag(), first);
        }
        Node::Const(c) => {
            w.field_str("t", "c", first);
            match c {
                ConstKind::Physical(n) => w.field_i64("v", *n as i64, first),
                ConstKind::Pi => w.field_str("v", "pi", first),
                ConstKind::EulerE => w.field_str("v", "e", first),
                ConstKind::Percent => w.field_str("v", "%", first),
            }
        }
        Node::Var(v) => {
            w.field_str("t", "v", first);
            w.field_str("v", v.tag(), first);
        }
        Node::Sto(s) => {
            w.field_str("t", "sto", first);
            w.field_str("v", s.tag(), first);
        }
        Node::Frac { num, den } => {
            w.field_str("t", "fr", first);
            w.push_key("a", first);
            write_slot_compact_json(w, num);
            w.push_key("b", first);
            write_slot_compact_json(w, den);
        }
        Node::Sqrt { body } => {
            w.field_str("t", "sq", first);
            w.push_key("a", first);
            write_slot_compact_json(w, body);
        }
        Node::NthRoot { index, body } => {
            w.field_str("t", "nr", first);
            w.push_key("a", first);
            write_slot_compact_json(w, index);
            w.push_key("b", first);
            write_slot_compact_json(w, body);
        }
        Node::Pow { base, exp } => {
            w.field_str("t", "pw", first);
            w.push_key("a", first);
            write_slot_compact_json(w, base);
            w.push_key("b", first);
            write_slot_compact_json(w, exp);
        }
        Node::Pow10 { exp } => {
            w.field_str("t", "p10", first);
            w.push_key("a", first);
            write_slot_compact_json(w, exp);
        }
        Node::LogN { base, arg } => {
            w.field_str("t", "lg", first);
            w.push_key("a", first);
            write_slot_compact_json(w, base);
            w.push_key("b", first);
            write_slot_compact_json(w, arg);
        }
        Node::Deriv { expr, at } => {
            w.field_str("t", "dv", first);
            w.push_key("a", first);
            write_slot_compact_json(w, expr);
            w.push_key("b", first);
            write_slot_compact_json(w, at);
        }
        Node::Integ { expr, lower, upper } => {
            w.field_str("t", "in", first);
            w.push_key("a", first);
            write_slot_compact_json(w, expr);
            w.push_key("b", first);
            write_slot_compact_json(w, lower);
            w.push_key("c", first);
            write_slot_compact_json(w, upper);
        }
        Node::Abs { body } => {
            w.field_str("t", "ab", first);
            w.push_key("a", first);
            write_slot_compact_json(w, body);
        }
        Node::Sum { expr, lower, upper } => {
            w.field_str("t", "sm", first);
            w.push_key("a", first);
            write_slot_compact_json(w, expr);
            w.push_key("b", first);
            write_slot_compact_json(w, lower);
            w.push_key("c", first);
            write_slot_compact_json(w, upper);
        }
        Node::Prod { expr, lower, upper } => {
            w.field_str("t", "pr", first);
            w.push_key("a", first);
            write_slot_compact_json(w, expr);
            w.push_key("b", first);
            write_slot_compact_json(w, lower);
            w.push_key("c", first);
            write_slot_compact_json(w, upper);
        }
    });
}

pub fn slot_from_compact_json(val: &JsonValue) -> Option<Slot> {
    let arr = val.as_array()?;
    let mut nodes = Vec::with_capacity(arr.len());
    for item in arr {
        nodes.push(node_from_compact_json(item)?);
    }
    Some(Slot { nodes })
}

fn node_from_compact_json(val: &JsonValue) -> Option<Node> {
    let t = val.get("t")?.as_str()?;
    match t {
        "d" => {
            let s = val.get("v")?.as_str()?;
            let c = s.chars().next()?;
            if c.is_ascii_digit() {
                Some(Node::Digit(c))
            } else {
                None
            }
        }
        "." => Some(Node::DecimalPoint),
        "o" => Some(Node::Op(OpKind::from_tag(val.get("v")?.as_str()?)?)),
        "=" => Some(Node::Eq),
        "(" => Some(Node::LParen),
        ")" => Some(Node::RParen),
        "!" => Some(Node::Factorial),
        "deg" => Some(Node::Degree),
        "fn" => Some(Node::Func(FuncKind::from_tag(val.get("v")?.as_str()?)?)),
        "c" => {
            let v = val.get("v")?;
            if let Some(n) = v.as_i64() {
                if (1..=40).contains(&n) {
                    return Some(Node::Const(ConstKind::Physical(n as u8)));
                }
                return None;
            }
            match v.as_str()? {
                "pi" => Some(Node::Const(ConstKind::Pi)),
                "e" => Some(Node::Const(ConstKind::EulerE)),
                "%" => Some(Node::Const(ConstKind::Percent)),
                _ => None,
            }
        }
        "v" => Some(Node::Var(VarKind::from_tag(val.get("v")?.as_str()?)?)),
        "sto" => Some(Node::Sto(StoKind::from_tag(val.get("v")?.as_str()?)?)),
        "fr" => Some(Node::Frac {
            num: slot_from_compact_json(val.get("a")?)?,
            den: slot_from_compact_json(val.get("b")?)?,
        }),
        "sq" => Some(Node::Sqrt {
            body: slot_from_compact_json(val.get("a")?)?,
        }),
        "nr" => Some(Node::NthRoot {
            index: slot_from_compact_json(val.get("a")?)?,
            body: slot_from_compact_json(val.get("b")?)?,
        }),
        "pw" => Some(Node::Pow {
            base: slot_from_compact_json(val.get("a")?)?,
            exp: slot_from_compact_json(val.get("b")?)?,
        }),
        "p10" => Some(Node::Pow10 {
            exp: slot_from_compact_json(val.get("a")?)?,
        }),
        "lg" => Some(Node::LogN {
            base: slot_from_compact_json(val.get("a")?)?,
            arg: slot_from_compact_json(val.get("b")?)?,
        }),
        "dv" => Some(Node::Deriv {
            expr: slot_from_compact_json(val.get("a")?)?,
            at: slot_from_compact_json(val.get("b")?)?,
        }),
        "in" => Some(Node::Integ {
            expr: slot_from_compact_json(val.get("a")?)?,
            lower: slot_from_compact_json(val.get("b")?)?,
            upper: slot_from_compact_json(val.get("c")?)?,
        }),
        "ab" => Some(Node::Abs {
            body: slot_from_compact_json(val.get("a")?)?,
        }),
        "sm" => Some(Node::Sum {
            expr: slot_from_compact_json(val.get("a")?)?,
            lower: slot_from_compact_json(val.get("b")?)?,
            upper: slot_from_compact_json(val.get("c")?)?,
        }),
        "pr" => Some(Node::Prod {
            expr: slot_from_compact_json(val.get("a")?)?,
            lower: slot_from_compact_json(val.get("b")?)?,
            upper: slot_from_compact_json(val.get("c")?)?,
        }),
        _ => None,
    }
}
