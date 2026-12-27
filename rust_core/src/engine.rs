//! Stateful Calculator Engine v3.2 orchestrating 2D editing, live preview,
//! numeric/complex evaluation, symbolic & numerical equation solving, unordered
//! linear/non-linear systems, function table/graph evaluation, variables,
//! history (including solved systems), session persistence, and incremental UI JSON.

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::ast::{
    slot_from_compact_json, write_input_slot_json, write_slot_compact_json, ConstKind, Document,
    FuncKind, Node, OpKind, Slot, StoKind, VarKind,
};
use crate::complex::{AngleMode, Complex, MathError};
use crate::constants::PHYSICAL_CONSTANTS;
use crate::eval::{compile_nodes, eval_expr, evaluate_root, EvalEnv, Expr, UserVars};
use crate::exact::{
    eval_exact_root, exact_val_needs_parens, exact_val_to_ast_nodes, factorizable_i64,
    factorize_i64, plain_number_to_ast_nodes, ExactVal,
};
use crate::format::{
    format_complex, format_complex_inline, format_equation_copy_latex,
    format_equation_copy_typst, format_numeric_copy_latex, format_numeric_copy_typst,
    format_numeric_result, format_system_copy_latex, format_system_copy_plain,
    format_system_copy_typst, nodes_to_plain_label, FormatMode, FormattedOutput, OutputNode,
    RoundingMode,
};
use crate::json::{parse_json, JsonValue, JsonWriter};
use crate::paste::{parse_clipboard_text, ParsedPaste};
use crate::solver::{
    format_equation_summary, solve_equation, solve_unordered_system, SolvedRoot, SystemSolveOutput,
};

pub const MAX_HISTORY: usize = 50;
const MAX_UNDO: usize = 30;
const MAX_TABLE_ROWS: usize = 200;
const MAX_PLOT_POINTS: usize = 400;
const MAX_TABLE_ROOTS: usize = 24;

#[derive(Clone, Debug)]
struct UndoSnapshot {
    doc: Document,
    view_mode: ViewMode,
    history_index: usize,
    format_mode: FormatMode,
}

#[derive(Clone, Debug)]
pub struct SystemModeState {
    pub active: bool,
    pub equations: Vec<Document>,
    pub active_eq: usize,
    pub result: Option<SystemSolveOutput>,
    pub use_exact: bool,
}

impl Default for SystemModeState {
    fn default() -> Self {
        Self {
            active: false,
            equations: vec![Document::new(), Document::new()],
            active_eq: 0,
            result: None,
            use_exact: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PasteFeedback {
    pub ok: bool,
    pub format: String,
    pub kind: String,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalcMode {
    Comp,
    Cmplx,
}

impl CalcMode {
    pub fn as_str(self) -> &'static str {
        match self {
            CalcMode::Comp => "COMP",
            CalcMode::Cmplx => "CMPLX",
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "COMP" => Some(CalcMode::Comp),
            "CMPLX" => Some(CalcMode::Cmplx),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    Edit,
    ResultView,
    Error(MathError),
}

#[derive(Clone, Debug)]
pub enum HistoryKind {
    Numeric {
        value: Complex,
        exact: Option<ExactVal>,
    },
    Equation {
        solutions: Vec<SolvedRoot>,
        note: String,
    },
    System {
        equations: Vec<Slot>,
        output: SystemSolveOutput,
    },
}

impl HistoryEntry {
    pub fn numeric_result(&self) -> Option<Complex> {
        match &self.kind {
            HistoryKind::Numeric { value, .. } => Some(*value),
            HistoryKind::Equation { .. } | HistoryKind::System { .. } => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct HistoryEntry {
    pub input: Slot,
    pub kind: HistoryKind,
}

pub struct CalculatorEngine {
    pub doc: Document,
    pub view_mode: ViewMode,
    pub shift: bool,
    pub vars: UserVars,
    pub history: Vec<HistoryEntry>,
    pub history_index: usize,
    pub format_mode: FormatMode,

    // Settings
    pub calc_mode: CalcMode,
    pub angle_mode: AngleMode,
    pub rounding_mode: RoundingMode,
    pub decimal_separator: String,
    pub prefer_decimals: bool,
    pub allow_denom_radicals: bool,

    // Integrated Systems Mode & Paste / Toast feedback
    pub system: SystemModeState,
    pub last_paste: Option<PasteFeedback>,
    pub last_toast: Option<String>,

    // Undo stacks (normal mode + system mode)
    undo_stack: Vec<UndoSnapshot>,
    system_undo_stack: Vec<(Vec<Document>, usize)>,

    // Incremental history emission & cooperative cancellation
    pub history_version: u64,
    pub last_emitted_history_version: u64,
    pub compact_updates: bool,
    pub cancel_flag: Option<Arc<AtomicBool>>,
}

impl Default for CalculatorEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl CalculatorEngine {
    pub fn new() -> Self {
        Self {
            doc: Document::new(),
            view_mode: ViewMode::Edit,
            shift: false,
            vars: UserVars::default(),
            history: Vec::new(),
            history_index: 0,
            format_mode: FormatMode::Fraction,
            calc_mode: CalcMode::Comp,
            angle_mode: AngleMode::Deg,
            rounding_mode: RoundingMode::Norm2,
            decimal_separator: ".".to_string(),
            prefer_decimals: false,
            allow_denom_radicals: false,
            system: SystemModeState::default(),
            last_paste: None,
            last_toast: None,
            undo_stack: Vec::new(),
            system_undo_stack: Vec::new(),
            history_version: 1,
            last_emitted_history_version: 0,
            compact_updates: false,
            cancel_flag: None,
        }
    }

    pub fn with_cancel_flag(cancel: Arc<AtomicBool>) -> Self {
        let mut eng = Self::new();
        eng.cancel_flag = Some(cancel);
        eng
    }

    fn eval_env(&self) -> EvalEnv<'_> {
        EvalEnv {
            vars: &self.vars,
            angle_mode: self.angle_mode,
            cmplx_mode: self.calc_mode == CalcMode::Cmplx,
            cancel: self.cancel_flag.as_deref(),
        }
    }

    fn default_format_mode(&self) -> FormatMode {
        if self.prefer_decimals {
            FormatMode::Decimal
        } else {
            FormatMode::Fraction
        }
    }

    fn bump_history_version(&mut self) {
        self.history_version = self.history_version.wrapping_add(1).max(1);
    }

    fn push_undo_snapshot(&mut self) {
        let snap = UndoSnapshot {
            doc: self.doc.clone(),
            view_mode: self.view_mode,
            history_index: self.history_index,
            format_mode: self.format_mode,
        };
        if self.undo_stack.len() >= MAX_UNDO {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(snap);
    }

    fn push_system_undo_snapshot(&mut self) {
        let snap = (self.system.equations.clone(), self.system.active_eq);
        if self.system_undo_stack.len() >= MAX_UNDO {
            self.system_undo_stack.remove(0);
        }
        self.system_undo_stack.push(snap);
    }

    fn perform_undo(&mut self) {
        self.shift = false;
        if self.system.active {
            if let Some((eqs, active_eq)) = self.system_undo_stack.pop() {
                self.system.equations = eqs;
                self.system.active_eq = active_eq.min(self.system.equations.len().saturating_sub(1));
                self.system.result = None;
            } else {
                self.last_toast = Some("Nada que deshacer".to_string());
            }
            return;
        }
        if let Some(snap) = self.undo_stack.pop() {
            self.doc = snap.doc;
            self.view_mode = match snap.view_mode {
                ViewMode::ResultView if self.history.is_empty() => ViewMode::Edit,
                other => other,
            };
            self.history_index = if self.history.is_empty() {
                0
            } else {
                snap.history_index.min(self.history.len() - 1)
            };
            self.format_mode = snap.format_mode;
        } else {
            self.last_toast = Some("Nada que deshacer".to_string());
        }
    }

    fn verify_exact_matches(&self, slot: &Slot, numeric: Complex, env: &EvalEnv<'_>) -> Option<ExactVal> {
        let ex = eval_exact_root(slot, env)?;
        let ec = ex.to_complex();
        let scale = numeric.abs().max(1.0);
        if (ec.re - numeric.re).abs() <= 1e-9 * scale && (ec.im - numeric.im).abs() <= 1e-9 * scale
        {
            Some(ex)
        } else {
            None
        }
    }

    /// True when top-level expression contains `Node::Eq`, OR (no `Node::Eq`,
    /// expression contains a free `Var(X)` outside `Deriv`/`Integ`/`Sum`/`Prod`, and `!user_x_defined`).
    pub fn is_slot_equation_mode(&self, slot: &Slot) -> bool {
        if slot.is_empty() {
            return false;
        }
        if slot.has_top_level_eq() {
            return true;
        }
        slot.has_free_x() && !self.vars.user_x_defined()
    }

    fn current_storable_value_with_exact(&self) -> (Complex, Option<ExactVal>) {
        if self.system.active {
            if let Some(ref res) = self.system.result {
                if let Some(first) = res.sets.first().and_then(|s| s.values.first()) {
                    let ex = first.symbolic.as_ref().and_then(ExactVal::from_symbolic_root);
                    return (first.value, ex);
                }
            }
            return (self.vars.ans, self.vars.ans_exact.clone());
        }
        match self.view_mode {
            ViewMode::ResultView => {
                if let Some(entry) = self.history.get(self.history_index) {
                    match &entry.kind {
                        HistoryKind::Numeric { value, exact } => return (*value, exact.clone()),
                        HistoryKind::Equation { solutions, .. } => {
                            if let Some(first) = solutions.first() {
                                let ex = first
                                    .symbolic
                                    .as_ref()
                                    .and_then(ExactVal::from_symbolic_root);
                                return (first.value, ex);
                            }
                        }
                        HistoryKind::System { output, .. } => {
                            if let Some(first) = output.sets.first().and_then(|s| s.values.first())
                            {
                                let ex = first
                                    .symbolic
                                    .as_ref()
                                    .and_then(ExactVal::from_symbolic_root);
                                return (first.value, ex);
                            }
                        }
                    }
                }
                (self.vars.ans, self.vars.ans_exact.clone())
            }
            ViewMode::Edit => {
                if !self.doc.is_empty()
                    && !self.is_slot_equation_mode(&self.doc.root)
                    && !self.doc.root.has_sto()
                {
                    let env = self.eval_env();
                    if let Ok((val, None)) = evaluate_root(&self.doc.root, &env) {
                        let ex = self.verify_exact_matches(&self.doc.root, val, &env);
                        return (val, ex);
                    }
                }
                (self.vars.ans, self.vars.ans_exact.clone())
            }
            ViewMode::Error(_) => (self.vars.ans, self.vars.ans_exact.clone()),
        }
    }

    /// Main entry point for keypad events (`nativeHandleKey`).
    pub fn handle_key(&mut self, key_code: &str) -> String {
        self.last_paste = None;
        self.last_toast = None;
        if self.system.active {
            self.handle_system_key(key_code);
            return self.render_state_json();
        }
        match self.view_mode {
            ViewMode::Error(_) => self.handle_error_key(key_code),
            ViewMode::ResultView => self.handle_result_view_key(key_code),
            ViewMode::Edit => self.handle_edit_key(key_code),
        }
        self.render_state_json()
    }

    /// Main entry point for 2D touch cursor positioning (`nativeSetCursor`).
    pub fn set_cursor(&mut self, slot_id: i32, offset: i32) -> String {
        self.last_paste = None;
        self.last_toast = None;
        if self.system.active {
            if slot_id >= 1000 {
                let eq_idx = ((slot_id / 1000) - 1) as usize;
                let local_id = slot_id % 1000;
                if eq_idx < self.system.equations.len() {
                    self.system.active_eq = eq_idx;
                    self.system.equations[eq_idx].set_cursor_by_slot_id(local_id, offset);
                }
            } else if let Some(eq_doc) = self.system.equations.get_mut(self.system.active_eq) {
                eq_doc.set_cursor_by_slot_id(slot_id, offset);
            }
            return self.render_state_json();
        }

        if self.view_mode == ViewMode::ResultView {
            if let Some(entry) = self.history.get(self.history_index).cloned() {
                self.doc = Document::from_slot_at_end(entry.input);
                self.view_mode = ViewMode::Edit;
                self.shift = false;
            }
        } else if matches!(self.view_mode, ViewMode::Error(_)) {
            self.view_mode = ViewMode::Edit;
            self.shift = false;
        }

        self.doc.set_cursor_by_slot_id(slot_id, offset);
        self.render_state_json()
    }

    /// Main entry point for JSON commands (`nativeDispatchCommand`).
    pub fn dispatch_command(&mut self, cmd_json: &str) -> String {
        let Ok(val) = parse_json(cmd_json) else {
            return self.render_state_json();
        };
        let Some(cmd) = val.get("cmd").and_then(|v| v.as_str()) else {
            return self.render_state_json();
        };

        if cmd != "paste_text" {
            self.last_paste = None;
        }
        self.last_toast = None;

        match cmd {
            "get_state" => {}
            "get_constants" => return self.render_constants_json(),
            "eval_table" => return self.eval_table_json(&val),
            "export_session_state" => return self.render_export_session_json(),
            "import_session_state" => {
                if let Some(data) = val.get("data").and_then(|v| v.as_str()) {
                    self.import_session_state(data);
                }
            }
            "set_settings" => self.apply_settings(&val),
            "undo" => self.perform_undo(),
            "select_history" => {
                if let Some(idx) = val.get("index").and_then(|v| v.as_usize()) {
                    let enter_edit = val
                        .get("enterEdit")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    self.select_history_entry(idx, enter_edit);
                }
            }
            "insert_history_result" => {
                self.handle_insert_history_result(&val);
            }
            "clear_history" => {
                self.history.clear();
                self.history_index = 0;
                self.bump_history_version();
                if self.view_mode == ViewMode::ResultView {
                    self.doc = Document::new();
                    self.view_mode = ViewMode::Edit;
                }
            }
            "export_history" => {
                // Force full history serialization on explicit export_history calls
                self.last_emitted_history_version = 0;
            }
            "import_history" => {
                if let Some(data) = val.get("data").and_then(|v| v.as_str()) {
                    self.import_serialized_history(data);
                }
            }
            "cycle_angle_mode" => {
                self.angle_mode = self.angle_mode.cycle();
            }
            "toggle_calc_mode" => {
                self.calc_mode = match self.calc_mode {
                    CalcMode::Comp => CalcMode::Cmplx,
                    CalcMode::Cmplx => {
                        if matches!(self.format_mode, FormatMode::Polar { .. }) {
                            self.format_mode = self.default_format_mode();
                        }
                        CalcMode::Comp
                    }
                };
            }
            "toggle_sd" => {
                self.shift = false;
                if self.system.active {
                    if self.system.result.is_some() {
                        self.system.use_exact = !self.system.use_exact;
                    }
                } else if self.view_mode == ViewMode::ResultView {
                    self.toggle_sd();
                }
            }
            "toggle_polar" => {
                self.shift = false;
                if !self.system.active
                    && self.view_mode == ViewMode::ResultView
                    && self.is_current_result_numeric()
                {
                    self.format_mode = match self.format_mode {
                        FormatMode::Polar { exact } => {
                            if exact {
                                FormatMode::Fraction
                            } else {
                                FormatMode::Decimal
                            }
                        }
                        FormatMode::Decimal => FormatMode::Polar { exact: false },
                        FormatMode::Fraction => FormatMode::Polar { exact: true },
                        _ => FormatMode::Polar {
                            exact: !self.prefer_decimals,
                        },
                    };
                }
            }
            "toggle_fact" => {
                self.handle_toggle_fact();
            }
            "enter_system_mode" => {
                self.shift = false;
                self.system.active = true;
                if self.system.equations.len() < 2 {
                    self.system.equations = vec![Document::new(), Document::new()];
                    self.system.active_eq = 0;
                } else if self.system.active_eq >= self.system.equations.len() {
                    self.system.active_eq = 0;
                }
            }
            "exit_system_mode" => {
                self.shift = false;
                self.system.active = false;
            }
            "system_select_eq" => {
                if let Some(idx) = val.get("index").and_then(|v| v.as_usize()) {
                    if idx < self.system.equations.len() {
                        self.system.active_eq = idx;
                    }
                }
            }
            "system_add_eq" => {
                if self.system.equations.len() < 4 {
                    self.push_system_undo_snapshot();
                    self.system.equations.push(Document::new());
                    self.system.active_eq = self.system.equations.len() - 1;
                    self.system.result = None;
                }
            }
            "system_remove_eq" => {
                if self.system.equations.len() > 2 {
                    if let Some(idx) = val.get("index").and_then(|v| v.as_usize()) {
                        if idx < self.system.equations.len() {
                            self.push_system_undo_snapshot();
                            self.system.equations.remove(idx);
                            if self.system.active_eq >= self.system.equations.len() {
                                self.system.active_eq = self.system.equations.len() - 1;
                            }
                            self.system.result = None;
                        }
                    }
                }
            }
            "system_clear" => {
                self.shift = false;
                if self.system.equations.iter().any(|d| !d.is_empty()) {
                    self.push_system_undo_snapshot();
                }
                self.system.equations = vec![Document::new(), Document::new()];
                self.system.active_eq = 0;
                self.system.result = None;
                self.system.use_exact = !self.prefer_decimals;
            }
            "system_solve" => {
                self.solve_current_system();
            }
            "system_toggle_sd" => {
                if self.system.result.is_some() {
                    self.system.use_exact = !self.system.use_exact;
                }
            }
            "paste_text" => {
                let text = val.get("text").and_then(|v| v.as_str()).unwrap_or("");
                self.handle_paste_text(text);
            }
            "use_solution_as_ans" => {
                if let Some(idx) = val.get("index").and_then(|v| v.as_usize()) {
                    if self.view_mode == ViewMode::ResultView {
                        if let Some(entry) = self.history.get(self.history_index) {
                            if let HistoryKind::Equation { solutions, .. } = &entry.kind {
                                if let Some(sol) = solutions.get(idx) {
                                    let ex = sol
                                        .symbolic
                                        .as_ref()
                                        .and_then(ExactVal::from_symbolic_root);
                                    self.vars.set_ans(sol.value, ex);
                                }
                            }
                        }
                    }
                }
            }
            "use_system_solution_as_ans" => {
                let set_idx = val.get("setIndex").and_then(|v| v.as_usize()).unwrap_or(0);
                let var_idx = val.get("varIndex").and_then(|v| v.as_usize()).unwrap_or(0);
                if let Some(ref res) = self.system.result {
                    if let Some(sol) = res.sets.get(set_idx).and_then(|s| s.values.get(var_idx)) {
                        let ex = sol
                            .symbolic
                            .as_ref()
                            .and_then(ExactVal::from_symbolic_root);
                        self.vars.set_ans(sol.value, ex);
                    }
                }
            }
            "store_solution_var" => {
                if let (Some(idx), Some(name)) = (
                    val.get("index").and_then(|v| v.as_usize()),
                    val.get("name").and_then(|v| v.as_str()),
                ) {
                    if let Some(var) = VarKind::from_tag(name) {
                        if let Some(entry) = self.history.get(self.history_index) {
                            if let HistoryKind::Equation { solutions, .. } = &entry.kind {
                                if let Some(sol) = solutions.get(idx) {
                                    let ex = sol
                                        .symbolic
                                        .as_ref()
                                        .and_then(ExactVal::from_symbolic_root);
                                    if var == VarKind::Ans {
                                        self.vars.set_ans(sol.value, ex);
                                    } else if var.user_index().is_some() {
                                        self.vars.set_exact(var, sol.value, ex);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            "store_system_solution_var" => {
                let set_idx = val.get("setIndex").and_then(|v| v.as_usize()).unwrap_or(0);
                let var_idx = val.get("varIndex").and_then(|v| v.as_usize()).unwrap_or(0);
                if let Some(name) = val.get("name").and_then(|v| v.as_str()) {
                    if let Some(var) = VarKind::from_tag(name) {
                        if let Some(ref res) = self.system.result {
                            if let Some(sol) =
                                res.sets.get(set_idx).and_then(|s| s.values.get(var_idx))
                            {
                                let ex = sol
                                    .symbolic
                                    .as_ref()
                                    .and_then(ExactVal::from_symbolic_root);
                                if var == VarKind::Ans {
                                    self.vars.set_ans(sol.value, ex);
                                } else if var.user_index().is_some() {
                                    self.vars.set_exact(var, sol.value, ex);
                                }
                            }
                        }
                    }
                }
            }
            "store_var" => {
                if let Some(name) = val.get("name").and_then(|v| v.as_str()) {
                    if let Some(var) = VarKind::from_tag(name) {
                        if var.user_index().is_some() {
                            let (v, ex) = self.current_storable_value_with_exact();
                            self.vars.set_exact(var, v, ex);
                        }
                    }
                }
            }
            "clear_var" => {
                if let Some(name) = val.get("name").and_then(|v| v.as_str()) {
                    if let Some(var) = VarKind::from_tag(name) {
                        if var.user_index().is_some() {
                            self.vars.clear(var);
                        }
                    }
                }
            }
            "mem_op" => {
                if let Some(op) = val.get("op").and_then(|v| v.as_str()) {
                    let (delta, delta_ex) = self.current_storable_value_with_exact();
                    let next = match op {
                        "add" => self.vars.m.add(delta).ok(),
                        "sub" => self.vars.m.sub(delta).ok(),
                        _ => None,
                    };
                    if let Some(val_m) = next {
                        let cleaned = val_m.clean_tiny();
                        let next_ex = match (self.vars.get_exact(VarKind::M), delta_ex) {
                            (Some(me), Some(de)) => {
                                let res = if op == "add" {
                                    me.checked_add(&de)
                                } else {
                                    me.checked_sub(&de)
                                };
                                res.filter(|e| e.is_displayable())
                            }
                            _ => None,
                        };
                        self.vars.m = cleaned;
                        if let Some(idx) = VarKind::M.user_index() {
                            self.vars.var_exact[idx] = next_ex;
                            self.vars.defined[idx] = self.vars.has_nonzero_mem();
                        }
                    }
                }
            }
            "insert_var" => {
                if let Some(name) = val.get("name").and_then(|v| v.as_str()) {
                    if let Some(var) = VarKind::from_tag(name) {
                        self.shift = false;
                        if self.system.active {
                            self.push_system_undo_snapshot();
                            if let Some(eq_doc) =
                                self.system.equations.get_mut(self.system.active_eq)
                            {
                                eq_doc.insert_leaf(Node::Var(var));
                                self.system.result = None;
                            }
                        } else {
                            self.push_undo_snapshot();
                            self.prepare_for_insertion();
                            self.doc.insert_leaf(Node::Var(var));
                        }
                    }
                }
            }
            "insert_const" => {
                if let Some(idx) = val.get("index").and_then(|v| v.as_i64()) {
                    let const_kind = match idx {
                        1..=40 => Some(ConstKind::Physical(idx as u8)),
                        41 => Some(ConstKind::Pi),
                        42 => Some(ConstKind::EulerE),
                        _ => None,
                    };
                    if let Some(c) = const_kind {
                        self.shift = false;
                        if self.system.active {
                            self.push_system_undo_snapshot();
                            if let Some(eq_doc) =
                                self.system.equations.get_mut(self.system.active_eq)
                            {
                                eq_doc.insert_leaf(Node::Const(c));
                                self.system.result = None;
                            }
                        } else {
                            self.push_undo_snapshot();
                            self.prepare_for_insertion();
                            self.doc.insert_leaf(Node::Const(c));
                        }
                    }
                }
            }
            "toggle_eng" => {
                let was_shift = self.shift;
                self.shift = false;
                let dir = val
                    .get("dir")
                    .and_then(|v| v.as_i64())
                    .map(|d| if d < 0 { -1 } else { 1 })
                    .unwrap_or(if was_shift { -1 } else { 1 });
                if !self.system.active
                    && self.view_mode == ViewMode::ResultView
                    && self.is_current_result_numeric()
                {
                    self.format_mode = match self.format_mode {
                        FormatMode::Eng(lvl) => FormatMode::Eng((lvl + dir).clamp(1, 9)),
                        _ => FormatMode::Eng(4),
                    };
                }
            }
            "toggle_deg_output" => {
                self.shift = false;
                if !self.system.active
                    && self.view_mode == ViewMode::ResultView
                    && self.is_current_result_numeric()
                {
                    self.format_mode = if self.format_mode == FormatMode::Sexagesimal {
                        FormatMode::Decimal
                    } else {
                        FormatMode::Sexagesimal
                    };
                }
            }
            _ => {}
        }

        self.render_state_json()
    }

    fn handle_toggle_fact(&mut self) {
        self.shift = false;
        if self.system.active {
            self.last_toast = Some("Sal del modo Sistemas para usar FACT".to_string());
            return;
        }
        if self.view_mode == ViewMode::Edit && !self.doc.is_empty() && !self.is_slot_equation_mode(&self.doc.root) {
            self.evaluate_current_doc();
        }
        if self.view_mode != ViewMode::ResultView {
            self.last_toast = Some("FACT requiere un entero (|n| ≥ 2)".to_string());
            return;
        }
        if self.format_mode == FormatMode::PrimeFactors {
            self.format_mode = self.default_format_mode();
            return;
        }
        let num_val = self
            .history
            .get(self.history_index)
            .and_then(|e| e.numeric_result());
        let Some(val) = num_val else {
            self.last_toast = Some("FACT requiere un entero (|n| ≥ 2)".to_string());
            return;
        };
        let Some(n) = factorizable_i64(val) else {
            self.last_toast = Some("FACT requiere un entero (|n| ≥ 2)".to_string());
            return;
        };
        if let Some((_, is_prime)) = factorize_i64(n) {
            self.format_mode = FormatMode::PrimeFactors;
            if is_prime {
                self.last_toast = Some(format!("{} es un número primo", n));
            }
        } else {
            self.last_toast = Some("Número fuera del rango de FACT".to_string());
        }
    }

    fn handle_insert_history_result(&mut self, val: &JsonValue) {
        let Some(index) = val.get("index").and_then(|v| v.as_usize()) else {
            return;
        };
        let set_idx = val.get("setIndex").and_then(|v| v.as_usize()).unwrap_or(0);
        let sol_idx = val.get("solIndex").and_then(|v| v.as_usize()).unwrap_or(0);
        let Some(entry) = self.history.get(index).cloned() else {
            return;
        };

        let (num_val, exact_opt) = match &entry.kind {
            HistoryKind::Numeric { value, exact } => (*value, exact.clone()),
            HistoryKind::Equation { solutions, .. } => {
                let Some(sol) = solutions.get(sol_idx) else {
                    return;
                };
                let ex = sol
                    .symbolic
                    .as_ref()
                    .and_then(ExactVal::from_symbolic_root);
                (sol.value, ex)
            }
            HistoryKind::System { output, .. } => {
                let Some(sol) = output.sets.get(set_idx).and_then(|s| s.values.get(sol_idx))
                else {
                    return;
                };
                let ex = sol
                    .symbolic
                    .as_ref()
                    .and_then(ExactVal::from_symbolic_root);
                (sol.value, ex)
            }
        };

        let (mut nodes, needs_parens) = if !self.prefer_decimals {
            if let Some(ref ex) = exact_opt {
                if ex.is_displayable() {
                    let ast_nodes = exact_val_to_ast_nodes(ex, self.allow_denom_radicals);
                    if !ast_nodes.is_empty() {
                        (ast_nodes, exact_val_needs_parens(ex))
                    } else {
                        let txt = format_complex_inline(num_val, FormatMode::Decimal, self.rounding_mode, ".").copy_text;
                        plain_number_to_ast_nodes(&txt)
                    }
                } else {
                    let txt = format_complex_inline(num_val, FormatMode::Decimal, self.rounding_mode, ".").copy_text;
                    plain_number_to_ast_nodes(&txt)
                }
            } else {
                let txt = format_complex_inline(num_val, FormatMode::Decimal, self.rounding_mode, ".").copy_text;
                plain_number_to_ast_nodes(&txt)
            }
        } else {
            let txt = format_complex_inline(num_val, FormatMode::Decimal, self.rounding_mode, ".").copy_text;
            plain_number_to_ast_nodes(&txt)
        };

        if nodes.is_empty() {
            return;
        }
        self.shift = false;

        if self.system.active {
            self.push_system_undo_snapshot();
            if let Some(eq_doc) = self.system.equations.get_mut(self.system.active_eq) {
                if needs_parens && !eq_doc.is_empty() {
                    nodes.insert(0, Node::LParen);
                    nodes.push(Node::RParen);
                }
                eq_doc.insert_nodes_at_cursor(nodes);
                self.system.result = None;
            }
        } else {
            self.push_undo_snapshot();
            if self.view_mode != ViewMode::Edit {
                self.doc = Document::new();
                self.view_mode = ViewMode::Edit;
                self.format_mode = self.default_format_mode();
            } else if needs_parens && !self.doc.is_empty() {
                nodes.insert(0, Node::LParen);
                nodes.push(Node::RParen);
            }
            self.doc.insert_nodes_at_cursor(nodes);
        }
    }

    fn render_constants_json(&self) -> String {
        let mut w = JsonWriter::with_capacity(4096);
        let sep = self.decimal_separator.as_str();
        w.obj(|w, first| {
            w.push_key("constants", first);
            w.arr(|w| {
                for (i, c) in PHYSICAL_CONSTANTS.iter().enumerate() {
                    if i > 0 {
                        w.push_char(',');
                    }
                    let val_str = if sep == "." {
                        c.value_str.to_string()
                    } else {
                        c.value_str.replace('.', sep)
                    };
                    w.obj(|w, fc| {
                        w.field_i64("number", c.number as i64, fc);
                        w.field_str("symbol", c.symbol, fc);
                        w.field_str("text", c.text, fc);
                        w.field_str("sub", c.sub, fc);
                        w.field_bool("italic", c.italic, fc);
                        w.field_str("asciiAlias", c.ascii_alias, fc);
                        w.field_str("name", c.spanish_name, fc);
                        w.field_str("valueStr", &val_str, fc);
                        w.field_str("unit", c.unit, fc);
                    });
                }
            });
        });
        w.into_string()
    }

    fn eval_table_json(&self, val: &JsonValue) -> String {
        fn nodes_contain_var(nodes: &[Node], target: VarKind) -> bool {
            nodes.iter().any(|n| match n {
                Node::Var(v) => *v == target,
                Node::Frac { num, den } => {
                    nodes_contain_var(&num.nodes, target) || nodes_contain_var(&den.nodes, target)
                }
                Node::Sqrt { body } | Node::Abs { body } => nodes_contain_var(&body.nodes, target),
                Node::NthRoot { index, body } => {
                    nodes_contain_var(&index.nodes, target) || nodes_contain_var(&body.nodes, target)
                }
                Node::Pow { base, exp } => {
                    nodes_contain_var(&base.nodes, target) || nodes_contain_var(&exp.nodes, target)
                }
                Node::Pow10 { exp } => nodes_contain_var(&exp.nodes, target),
                Node::LogN { base, arg } => {
                    nodes_contain_var(&base.nodes, target) || nodes_contain_var(&arg.nodes, target)
                }
                Node::Deriv { expr, at } => {
                    nodes_contain_var(&expr.nodes, target) || nodes_contain_var(&at.nodes, target)
                }
                Node::Integ { expr, lower, upper }
                | Node::Sum { expr, lower, upper }
                | Node::Prod { expr, lower, upper } => {
                    nodes_contain_var(&expr.nodes, target)
                        || nodes_contain_var(&lower.nodes, target)
                        || nodes_contain_var(&upper.nodes, target)
                }
                _ => false,
            })
        }

        let start = val.get("start").and_then(|v| v.as_f64()).unwrap_or(-5.0);
        let end = val.get("end").and_then(|v| v.as_f64()).unwrap_or(5.0);
        let step = val.get("step").and_then(|v| v.as_f64()).unwrap_or(1.0);
        let plot_points = val
            .get("plotPoints")
            .and_then(|v| v.as_usize())
            .unwrap_or(240)
            .clamp(16, MAX_PLOT_POINTS);

        let err_json = |msg: &str| -> String {
            let mut w = JsonWriter::with_capacity(192);
            w.obj(|w, first| {
                w.field_bool("ok", false, first);
                w.field_str("error", msg, first);
                w.field_bool("isEquation", false, first);
                w.field_str("lhsLabel", "", first);
                w.field_str("rhsLabel", "", first);
                w.field_str("solutionNote", "", first);
                w.push_key("table", first);
                w.arr(|_| {});
                w.push_key("curve", first);
                w.arr(|_| {});
                w.push_key("roots", first);
                w.arr(|_| {});
                w.push_key("solutionLines", first);
                w.arr(|_| {});
            });
            w.into_string()
        };

        if !start.is_finite() || !end.is_finite() || !step.is_finite() || start >= end || step <= 0.0
        {
            return err_json("Rango o paso inválido");
        }

        let target_slot: Option<&Slot> = if self.system.active {
            self.system.equations.get(self.system.active_eq).map(|d| &d.root)
        } else if self.view_mode == ViewMode::ResultView {
            self.history.get(self.history_index).and_then(|e| match &e.kind {
                HistoryKind::Numeric { .. } | HistoryKind::Equation { .. } => Some(&e.input),
                HistoryKind::System { equations, .. } => equations.first(),
            })
        } else {
            Some(&self.doc.root)
        };

        let Some(slot) = target_slot else {
            return err_json("Introduce una expresión o función de x");
        };

        // Strip trailing Sto nodes
        let mut nodes = slot.nodes.as_slice();
        while matches!(nodes.last(), Some(Node::Sto(_))) {
            nodes = &nodes[..nodes.len() - 1];
        }
        if nodes.is_empty() {
            return err_json("Introduce una expresión o función de x");
        }

        let eq_positions: Vec<usize> = nodes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| if matches!(n, Node::Eq) { Some(i) } else { None })
            .collect();

        let (lhs_expr, rhs_expr, is_equation, lhs_label, rhs_label) = if eq_positions.is_empty() {
            match compile_nodes(nodes, 0) {
                Ok(e) => (e, None, false, String::new(), String::new()),
                Err(e) => return err_json(e.message_es()),
            }
        } else if eq_positions.len() == 1 {
            let eq_pos = eq_positions[0];
            let lhs_nodes = &nodes[..eq_pos];
            let rhs_nodes = &nodes[eq_pos + 1..];
            if matches!(lhs_nodes, [Node::Var(VarKind::Y)])
                && !rhs_nodes.is_empty()
                && !nodes_contain_var(rhs_nodes, VarKind::Y)
            {
                match compile_nodes(rhs_nodes, 0) {
                    Ok(e) => (e, None, false, String::new(), String::new()),
                    Err(e) => return err_json(e.message_es()),
                }
            } else if matches!(rhs_nodes, [Node::Var(VarKind::Y)])
                && !lhs_nodes.is_empty()
                && !nodes_contain_var(lhs_nodes, VarKind::Y)
            {
                match compile_nodes(lhs_nodes, 0) {
                    Ok(e) => (e, None, false, String::new(), String::new()),
                    Err(e) => return err_json(e.message_es()),
                }
            } else {
                let lhs = match compile_nodes(lhs_nodes, 0) {
                    Ok(e) => e,
                    Err(e) => return err_json(e.message_es()),
                };
                let rhs = match compile_nodes(rhs_nodes, 0) {
                    Ok(e) => e,
                    Err(e) => return err_json(e.message_es()),
                };
                (
                    lhs,
                    Some(rhs),
                    true,
                    nodes_to_plain_label(lhs_nodes),
                    nodes_to_plain_label(rhs_nodes),
                )
            }
        } else {
            return err_json("La expresión tiene más de un signo =");
        };

        let env = EvalEnv {
            vars: &self.vars,
            angle_mode: self.angle_mode,
            cmplx_mode: false,
            cancel: self.cancel_flag.as_deref(),
        };

        let eval_expr_real = |expr: &Expr, x: f64| -> Result<Option<f64>, MathError> {
            match eval_expr(expr, &env, Some(Complex::real(x))) {
                Ok(c) => {
                    let clean = c.clean_tiny();
                    if clean.is_finite() && clean.im == 0.0 {
                        Ok(Some(clean.re))
                    } else {
                        Ok(None)
                    }
                }
                Err(MathError::Timeout) => Err(MathError::Timeout),
                Err(_) => Ok(None),
            }
        };

        // 1. Evaluate table rows (capped at MAX_TABLE_ROWS)
        struct TableRowData {
            x: f64,
            y: f64,
            valid: bool,
            x_str: String,
            y_str: String,
            y2: f64,
            valid2: bool,
            y2_str: String,
        }
        let mut table_rows: Vec<TableRowData> = Vec::new();
        for i in 0..MAX_TABLE_ROWS {
            if env.is_cancelled() {
                return err_json(MathError::Timeout.message_es());
            }
            let mut x = start + (i as f64) * step;
            if x > end + 1e-9 * step {
                break;
            }
            if x > end {
                x = end;
            }
            if x.abs() < 1e-12 * step {
                x = 0.0;
            }
            let x_str = format_complex(
                Complex::real(x),
                FormatMode::Decimal,
                self.rounding_mode,
                &self.decimal_separator,
            )
            .copy_text;

            let (y1, valid1, y1_str) = match eval_expr_real(&lhs_expr, x) {
                Ok(Some(y)) => {
                    let y_str = format_complex(
                        Complex::real(y),
                        FormatMode::Decimal,
                        self.rounding_mode,
                        &self.decimal_separator,
                    )
                    .copy_text;
                    (y, true, y_str)
                }
                Ok(None) => (0.0, false, "Indef.".to_string()),
                Err(e) => return err_json(e.message_es()),
            };

            let (y2, valid2, y2_str) = if let Some(ref r_expr) = rhs_expr {
                match eval_expr_real(r_expr, x) {
                    Ok(Some(y)) => {
                        let y_str = format_complex(
                            Complex::real(y),
                            FormatMode::Decimal,
                            self.rounding_mode,
                            &self.decimal_separator,
                        )
                        .copy_text;
                        (y, true, y_str)
                    }
                    Ok(None) => (0.0, false, "Indef.".to_string()),
                    Err(e) => return err_json(e.message_es()),
                }
            } else {
                (0.0, false, String::new())
            };

            table_rows.push(TableRowData {
                x,
                y: y1,
                valid: valid1,
                x_str,
                y_str: y1_str,
                y2,
                valid2,
                y2_str,
            });
        }

        // 2 & 3. Solve equations into vertical solution lines, or sample single-function curve & roots
        let mut curve: Vec<(f64, f64, bool)> = Vec::new();
        let mut roots: Vec<f64> = Vec::new();
        let mut solution_lines: Vec<(f64, String)> = Vec::new();
        let mut solution_note = String::new();
        let dedup_tol = (end - start) * 1e-3;
        let zero_snap = 1e-12 * (end - start).max(1.0);
        let dx = (end - start) / ((plot_points - 1) as f64);

        if let Some(ref r_expr) = rhs_expr {
            let mut is_identity = false;
            let mut had_complex = false;

            match solve_equation(&Slot::from_nodes(nodes.to_vec()), &env) {
                Err(MathError::Timeout) => return err_json(MathError::Timeout.message_es()),
                Ok(sol) => {
                    is_identity = sol.note.contains("Infinitas");
                    solution_note = sol.note;
                    for r in &sol.roots {
                        if r.is_complex || r.value.im.abs() > 1e-11 {
                            had_complex = true;
                            continue;
                        }
                        if !r.value.re.is_finite() {
                            continue;
                        }
                        let rx = if r.value.re.abs() < 1e-12 {
                            0.0
                        } else {
                            r.value.re
                        };
                        let label = if !self.prefer_decimals {
                            r.format_exact(
                                self.rounding_mode,
                                &self.decimal_separator,
                                self.allow_denom_radicals,
                            )
                            .copy_text
                        } else {
                            r.format_decimal(self.rounding_mode, &self.decimal_separator)
                                .copy_text
                        };
                        let tol = 1e-6 * rx.abs().max(1.0);
                        if !solution_lines.iter().any(|(old, _)| (old - rx).abs() <= tol) {
                            solution_lines.push((rx, label));
                        }
                    }
                }
                Err(_) => {}
            }

            // Visible-range supplement for periodic/transcendental equations when panned
            if !is_identity {
                let diff_at = |x: f64| -> Result<Option<f64>, MathError> {
                    let Some(yl) = eval_expr_real(&lhs_expr, x)? else {
                        return Ok(None);
                    };
                    let Some(yr) = eval_expr_real(r_expr, x)? else {
                        return Ok(None);
                    };
                    let d = yl - yr;
                    if d.is_finite() { Ok(Some(d)) } else { Ok(None) }
                };

                let push_visible_sol = |rx: f64, lines: &mut Vec<(f64, String)>| {
                    if lines.len() >= MAX_TABLE_ROOTS || !rx.is_finite() {
                        return;
                    }
                    let sx = if rx.abs() < zero_snap { 0.0 } else { rx };
                    let tol = dedup_tol.max(1e-5);
                    if !lines.iter().any(|(old, _)| (old - sx).abs() <= tol) {
                        let label = format_complex(
                            Complex::real(sx),
                            FormatMode::Decimal,
                            self.rounding_mode,
                            &self.decimal_separator,
                        )
                        .copy_text;
                        lines.push((sx, label));
                    }
                };

                let mut prev: Option<(f64, Option<f64>)> = None;
                for i in 0..plot_points {
                    if env.is_cancelled() || solution_lines.len() >= MAX_TABLE_ROOTS {
                        break;
                    }
                    let x = if i + 1 == plot_points {
                        end
                    } else {
                        start + (i as f64) * dx
                    };
                    let cur_d = match diff_at(x) {
                        Ok(d) => d,
                        Err(e) => return err_json(e.message_es()),
                    };
                    if let Some((x0, Some(d0))) = prev {
                        if d0.abs() <= 1e-9 {
                            push_visible_sol(x0, &mut solution_lines);
                        } else if let Some(d1) = cur_d {
                            if d0 * d1 < 0.0 {
                                let mut a = x0;
                                let mut fa = d0;
                                let mut b = x;
                                let mut fb = d1;
                                let mut converged = false;
                                for _ in 0..22 {
                                    let mid = 0.5 * (a + b);
                                    match diff_at(mid) {
                                        Ok(Some(fm)) => {
                                            if fm == 0.0
                                                || (b - a).abs() <= 1e-10 * (end - start).max(1.0)
                                            {
                                                a = mid;
                                                b = mid;
                                                fa = fm;
                                                fb = fm;
                                                converged = true;
                                                break;
                                            }
                                            if fa * fm <= 0.0 {
                                                b = mid;
                                                fb = fm;
                                            } else {
                                                a = mid;
                                                fa = fm;
                                            }
                                        }
                                        _ => {
                                            converged = false;
                                            break;
                                        }
                                    }
                                }
                                let mid = 0.5 * (a + b);
                                let best_f = fa.abs().min(fb.abs());
                                let pole_guard = d0.abs().max(d1.abs()).clamp(1e-3, 1.0);
                                if (converged || best_f < 1e-4 * pole_guard) && best_f < 1e-3 {
                                    push_visible_sol(mid, &mut solution_lines);
                                }
                            }
                        }
                    }
                    prev = Some((x, cur_d));
                }
                if let Some((xl, Some(dl))) = prev {
                    if dl.abs() <= 1e-9 {
                        push_visible_sol(xl, &mut solution_lines);
                    }
                }
            }

            solution_lines.sort_by(|a, b| a.0.total_cmp(&b.0));
            roots.extend(solution_lines.iter().map(|(x, _)| *x));
            if solution_lines.is_empty() && solution_note.is_empty() {
                solution_note = if had_complex {
                    "Solo soluciones complejas (sin rectas reales)".to_string()
                } else {
                    "Sin soluciones reales".to_string()
                };
            }
        } else {
            curve.reserve(plot_points);
            for i in 0..plot_points {
                if env.is_cancelled() {
                    return err_json(MathError::Timeout.message_es());
                }
                let x = if i + 1 == plot_points {
                    end
                } else {
                    start + (i as f64) * dx
                };
                match eval_expr_real(&lhs_expr, x) {
                    Ok(Some(y)) => curve.push((x, y, true)),
                    Ok(None) => curve.push((x, 0.0, false)),
                    Err(e) => return err_json(e.message_es()),
                }
            }

            let push_root = |roots: &mut Vec<f64>, r: f64| {
                if roots.len() >= MAX_TABLE_ROOTS || !r.is_finite() {
                    return;
                }
                let snapped = if r.abs() < zero_snap { 0.0 } else { r };
                if !roots.iter().any(|&old| (old - snapped).abs() <= dedup_tol) {
                    roots.push(snapped);
                }
            };

            for win in curve.windows(2) {
                if env.is_cancelled() || roots.len() >= MAX_TABLE_ROOTS {
                    break;
                }
                let (x0, y0, v0) = win[0];
                let (x1, y1, v1) = win[1];
                if !v0 {
                    continue;
                }
                if y0.abs() <= 1e-9 {
                    push_root(&mut roots, x0);
                    continue;
                }
                if v1 && y0 * y1 < 0.0 {
                    let mut a = x0;
                    let mut fa = y0;
                    let mut b = x1;
                    let mut fb = y1;
                    let mut converged = false;
                    for _ in 0..22 {
                        let mid = 0.5 * (a + b);
                        match eval_expr_real(&lhs_expr, mid) {
                            Ok(Some(fm)) => {
                                if fm == 0.0 || (b - a).abs() <= 1e-10 * (end - start).max(1.0) {
                                    a = mid;
                                    b = mid;
                                    fa = fm;
                                    fb = fm;
                                    converged = true;
                                    break;
                                }
                                if fa * fm <= 0.0 {
                                    b = mid;
                                    fb = fm;
                                } else {
                                    a = mid;
                                    fa = fm;
                                }
                            }
                            _ => {
                                converged = false;
                                break;
                            }
                        }
                    }
                    let mid = 0.5 * (a + b);
                    let best_f = fa.abs().min(fb.abs());
                    // Reject vertical asymptotes (like 1/x or tan(x)) where |f| explodes instead of shrinking
                    let pole_guard = y0.abs().max(y1.abs()).clamp(1e-3, 1.0);
                    if (converged || best_f < 1e-4 * pole_guard) && best_f < 1e-3 {
                        push_root(&mut roots, mid);
                    }
                }
            }
            if let Some(&(xl, yl, vl)) = curve.last() {
                if vl && yl.abs() <= 1e-9 {
                    push_root(&mut roots, xl);
                }
            }
        }

        let mut w = JsonWriter::with_capacity(
            2048 + table_rows.len() * 96 + curve.len() * 32 + solution_lines.len() * 48,
        );
        w.obj(|w, first| {
            w.field_bool("ok", true, first);
            w.field_str("error", "", first);
            w.field_bool("isEquation", is_equation, first);
            w.field_str("lhsLabel", &lhs_label, first);
            w.field_str("rhsLabel", &rhs_label, first);
            w.field_str("solutionNote", &solution_note, first);
            w.push_key("table", first);
            w.arr(|w| {
                for (i, row) in table_rows.iter().enumerate() {
                    if i > 0 {
                        w.push_char(',');
                    }
                    w.obj(|w, fr| {
                        w.field_f64("x", row.x, fr);
                        w.field_f64("y", if row.valid { row.y } else { 0.0 }, fr);
                        w.field_bool("valid", row.valid, fr);
                        w.field_str("xStr", &row.x_str, fr);
                        w.field_str("yStr", &row.y_str, fr);
                        w.field_f64("y2", if row.valid2 { row.y2 } else { 0.0 }, fr);
                        w.field_bool("valid2", row.valid2, fr);
                        w.field_str("y2Str", &row.y2_str, fr);
                    });
                }
            });
            w.push_key("curve", first);
            w.arr(|w| {
                for (i, (x, y, valid)) in curve.iter().enumerate() {
                    if i > 0 {
                        w.push_char(',');
                    }
                    w.obj(|w, fp| {
                        w.field_f64("x", *x, fp);
                        w.field_f64("y", if *valid { *y } else { 0.0 }, fp);
                        w.field_bool("valid", *valid, fp);
                    });
                }
            });
            w.push_key("roots", first);
            w.arr(|w| {
                for (i, &r) in roots.iter().enumerate() {
                    if i > 0 {
                        w.push_char(',');
                    }
                    w.push_f64(r);
                }
            });
            w.push_key("solutionLines", first);
            w.arr(|w| {
                for (i, (sx, label)) in solution_lines.iter().enumerate() {
                    if i > 0 {
                        w.push_char(',');
                    }
                    w.obj(|w, fl| {
                        w.field_f64("x", *sx, fl);
                        w.field_str("label", label, fl);
                    });
                }
            });
        });
        w.into_string()
    }

    pub fn export_session_state(&self) -> String {
        let mut w = JsonWriter::with_capacity(1024);
        w.obj(|w, first| {
            w.field_i64("v", 1, first);
            // Variables (Ans + A..F, X, Y, M + defined flags)
            w.push_key("vars", first);
            w.obj(|w, fv| {
                write_complex_field(w, "Ans", self.vars.ans, fv);
                for &var in &VarKind::USER_VARS {
                    write_complex_field(w, var.tag(), self.vars.get(var), fv);
                }
                w.push_key("def", fv);
                w.arr(|w| {
                    for (i, &d) in self.vars.defined.iter().enumerate() {
                        if i > 0 {
                            w.push_char(',');
                        }
                        w.push_bool(d);
                    }
                });
                if self.vars.ans_exact.is_some() || self.vars.var_exact.iter().any(|x| x.is_some())
                {
                    w.push_key("ex", fv);
                    w.obj(|w, fe| {
                        if let Some(ref ex) = self.vars.ans_exact {
                            w.push_key("Ans", fe);
                            ex.write_compact_json(w);
                        }
                        for (i, &var) in VarKind::USER_VARS.iter().enumerate() {
                            if let Some(ref ex) = self.vars.var_exact[i] {
                                w.push_key(var.tag(), fe);
                                ex.write_compact_json(w);
                            }
                        }
                    });
                }
            });

            // Document (root slot + cursor path/offset)
            w.push_key("doc", first);
            self.doc.write_compact_json(w);

            // View mode & format mode
            let vm = match self.view_mode {
                ViewMode::ResultView => "result",
                ViewMode::Edit | ViewMode::Error(_) => "edit",
            };
            w.field_str("viewMode", vm, first);

            let fm = match self.format_mode {
                FormatMode::Fraction => "frac".to_string(),
                FormatMode::Decimal => "dec".to_string(),
                FormatMode::Sexagesimal => "sex".to_string(),
                FormatMode::Eng(lvl) => format!("eng:{}", lvl),
                FormatMode::Polar { exact: true } => "polar_ex".to_string(),
                FormatMode::Polar { exact: false } => "polar".to_string(),
                FormatMode::PrimeFactors => "fact".to_string(),
            };
            w.field_str("formatMode", &fm, first);
            w.field_usize("historyIndex", self.history_index, first);

            // System mode state
            w.push_key("system", first);
            w.obj(|w, fs| {
                w.field_bool("active", self.system.active, fs);
                w.field_usize("activeEq", self.system.active_eq, fs);
                w.field_bool("useExact", self.system.use_exact, fs);
                w.push_key("equations", fs);
                w.arr(|w| {
                    for (i, eq_doc) in self.system.equations.iter().enumerate() {
                        if i > 0 {
                            w.push_char(',');
                        }
                        eq_doc.write_compact_json(w);
                    }
                });
                if let Some(ref res) = self.system.result {
                    w.push_key("result", fs);
                    res.write_compact_json(w);
                }
            });
        });
        w.into_string()
    }

    fn render_export_session_json(&self) -> String {
        let session = self.export_session_state();
        let mut w = JsonWriter::with_capacity(session.len() + 32);
        w.obj(|w, first| {
            w.field_str("sessionState", &session, first);
        });
        w.into_string()
    }

    pub fn import_session_state(&mut self, data: &str) {
        let Ok(val) = parse_json(data) else {
            return;
        };

        // 1. Restore variables
        if let Some(vars_val) = val.get("vars") {
            if let Some(ans) = read_complex_field(vars_val, "Ans") {
                self.vars.ans = ans;
            }
            self.vars.ans_exact = None;
            self.vars.var_exact = [None, None, None, None, None, None, None, None, None];
            for &var in &VarKind::USER_VARS {
                if let Some(c) = read_complex_field(vars_val, var.tag()) {
                    match var {
                        VarKind::A => self.vars.a = c,
                        VarKind::B => self.vars.b = c,
                        VarKind::C => self.vars.c = c,
                        VarKind::D => self.vars.d = c,
                        VarKind::E => self.vars.e = c,
                        VarKind::F => self.vars.f = c,
                        VarKind::X => self.vars.x = c,
                        VarKind::Y => self.vars.y = c,
                        VarKind::M => self.vars.m = c,
                        _ => {}
                    }
                }
            }
            if let Some(def_arr) = vars_val.get("def").and_then(|v| v.as_array()) {
                for (i, item) in def_arr.iter().enumerate().take(9) {
                    if let Some(b) = item.as_bool() {
                        self.vars.defined[i] = b;
                    }
                }
            }
            if let Some(ex_obj) = vars_val.get("ex") {
                if let Some(ex_val) = ex_obj.get("Ans") {
                    self.vars.ans_exact = ExactVal::from_compact_json(ex_val);
                }
                for (i, &var) in VarKind::USER_VARS.iter().enumerate() {
                    if let Some(ex_val) = ex_obj.get(var.tag()) {
                        self.vars.var_exact[i] = ExactVal::from_compact_json(ex_val);
                    }
                }
            }
        }

        // 2. Restore document + cursor
        if let Some(doc_val) = val.get("doc") {
            if let Some(doc) = Document::from_compact_json(doc_val) {
                self.doc = doc;
            }
        }

        // 3. Restore historyIndex, viewMode, formatMode
        if let Some(hi) = val.get("historyIndex").and_then(|v| v.as_usize()) {
            self.history_index = if self.history.is_empty() {
                0
            } else {
                hi.min(self.history.len() - 1)
            };
        }

        if let Some(vm) = val.get("viewMode").and_then(|v| v.as_str()) {
            self.view_mode = match vm {
                "result" if !self.history.is_empty() => ViewMode::ResultView,
                _ => ViewMode::Edit,
            };
        }

        if let Some(fm) = val.get("formatMode").and_then(|v| v.as_str()) {
            self.format_mode = if fm == "frac" {
                FormatMode::Fraction
            } else if fm == "dec" {
                FormatMode::Decimal
            } else if fm == "sex" {
                FormatMode::Sexagesimal
            } else if fm == "polar_ex" {
                FormatMode::Polar { exact: true }
            } else if fm == "polar" {
                FormatMode::Polar { exact: false }
            } else if fm == "fact" {
                FormatMode::PrimeFactors
            } else if let Some(lvl_str) = fm.strip_prefix("eng:") {
                let lvl = lvl_str.parse::<i32>().unwrap_or(4).clamp(1, 9);
                FormatMode::Eng(lvl)
            } else {
                self.default_format_mode()
            };
        }

        // 4. Restore system state
        if let Some(sys_val) = val.get("system") {
            if let Some(eq_arr) = sys_val.get("equations").and_then(|v| v.as_array()) {
                let mut eqs: Vec<Document> = eq_arr
                    .iter()
                    .filter_map(Document::from_compact_json)
                    .take(4)
                    .collect();
                while eqs.len() < 2 {
                    eqs.push(Document::new());
                }
                self.system.equations = eqs;
            }
            if let Some(ae) = sys_val.get("activeEq").and_then(|v| v.as_usize()) {
                self.system.active_eq = ae.min(self.system.equations.len().saturating_sub(1));
            }
            if let Some(ue) = sys_val.get("useExact").and_then(|v| v.as_bool()) {
                self.system.use_exact = ue;
            }
            self.system.result = sys_val
                .get("result")
                .and_then(SystemSolveOutput::from_compact_json);
            if let Some(active) = sys_val.get("active").and_then(|v| v.as_bool()) {
                self.system.active = active;
            }
        }

        self.shift = false;
        self.last_emitted_history_version = 0;
    }

    fn is_current_result_numeric(&self) -> bool {
        self.history
            .get(self.history_index)
            .map(|e| matches!(e.kind, HistoryKind::Numeric { .. }))
            .unwrap_or(false)
    }

    fn prepare_for_insertion(&mut self) {
        if self.view_mode != ViewMode::Edit {
            self.doc = Document::new();
            self.view_mode = ViewMode::Edit;
            self.format_mode = self.default_format_mode();
        }
    }

    fn apply_settings(&mut self, val: &JsonValue) {
        let mut fmt_changed = false;
        if let Some(sep) = val.get("decimalSeparator").and_then(|v| v.as_str()) {
            if (sep == "." || sep == ",") && self.decimal_separator != sep {
                self.decimal_separator = sep.to_string();
                fmt_changed = true;
            }
        }
        if let Some(pref) = val.get("preferDecimals").and_then(|v| v.as_bool()) {
            if self.prefer_decimals != pref {
                self.prefer_decimals = pref;
                fmt_changed = true;
                if matches!(self.format_mode, FormatMode::Fraction | FormatMode::Decimal) {
                    self.format_mode = self.default_format_mode();
                }
            }
        }
        if let Some(allow) = val.get("allowDenomRadicals").and_then(|v| v.as_bool()) {
            if self.allow_denom_radicals != allow {
                self.allow_denom_radicals = allow;
                fmt_changed = true;
            }
        }
        if let Some(cm) = val.get("calcMode").and_then(|v| v.as_str()) {
            if let Some(mode) = CalcMode::from_str(cm) {
                self.calc_mode = mode;
                if mode == CalcMode::Comp
                    && matches!(self.format_mode, FormatMode::Polar { .. })
                {
                    self.format_mode = self.default_format_mode();
                }
            }
        }
        if let Some(am) = val.get("angleMode").and_then(|v| v.as_str()) {
            if let Some(mode) = AngleMode::from_str(am) {
                self.angle_mode = mode;
            }
        }
        if let Some(rm) = val.get("roundingMode").and_then(|v| v.as_str()) {
            if let Some(mode) = RoundingMode::from_str(rm) {
                if self.rounding_mode != mode {
                    self.rounding_mode = mode;
                    fmt_changed = true;
                }
            }
        }
        if let Some(compact) = val.get("compactUpdates").and_then(|v| v.as_bool()) {
            self.compact_updates = compact;
        }
        if fmt_changed {
            self.bump_history_version();
        }
    }

    fn select_history_entry(&mut self, index: usize, enter_edit: bool) {
        let Some(entry) = self.history.get(index).cloned() else {
            return;
        };
        self.shift = false;
        self.history_index = index;
        match entry.kind {
            HistoryKind::System { equations, output } => {
                let mut docs: Vec<Document> = equations
                    .into_iter()
                    .map(Document::from_slot_at_end)
                    .take(4)
                    .collect();
                while docs.len() < 2 {
                    docs.push(Document::new());
                }
                self.system.equations = docs;
                self.system.active_eq = 0;
                self.system.result = Some(output);
                self.system.use_exact = !self.prefer_decimals;
                self.system.active = true;
            }
            HistoryKind::Numeric { .. } | HistoryKind::Equation { .. } => {
                self.system.active = false;
                self.format_mode = self.default_format_mode();
                if enter_edit {
                    self.doc = Document::from_slot_at_end(entry.input);
                    self.view_mode = ViewMode::Edit;
                } else {
                    self.view_mode = ViewMode::ResultView;
                }
            }
        }
    }

    fn toggle_sd(&mut self) {
        self.format_mode = match self.format_mode {
            FormatMode::Polar { exact } => FormatMode::Polar { exact: !exact },
            FormatMode::Fraction => FormatMode::Decimal,
            _ => FormatMode::Fraction,
        };
    }

    fn handle_error_key(&mut self, key_code: &str) {
        if key_code == "key_undo" {
            self.perform_undo();
            return;
        }
        if key_code == "key_shift" {
            self.shift = !self.shift;
            return;
        }
        self.shift = false;

        match key_code {
            "key_ac" => {
                self.push_undo_snapshot();
                self.doc = Document::new();
                self.view_mode = ViewMode::Edit;
            }
            "key_dir0" | "key_dir2" | "key_del" => {
                self.view_mode = ViewMode::Edit;
            }
            other => {
                self.push_undo_snapshot();
                self.doc = Document::new();
                self.view_mode = ViewMode::Edit;
                self.handle_edit_key_inner(other, false);
            }
        }
    }

    fn handle_result_view_key(&mut self, key_code: &str) {
        if key_code == "key_undo" {
            self.perform_undo();
            return;
        }
        if key_code == "key_shift" {
            self.shift = !self.shift;
            return;
        }

        let mapped = match self.map_key_with_shift(key_code) {
            Some(m) => m,
            None => return,
        };

        match mapped {
            "key_ac" => {
                self.push_undo_snapshot();
                self.doc = Document::new();
                self.view_mode = ViewMode::Edit;
                self.format_mode = self.default_format_mode();
            }
            "key_SD" => self.toggle_sd(),
            "key_deg" => {
                if self.is_current_result_numeric() {
                    self.format_mode = if self.format_mode == FormatMode::Sexagesimal {
                        FormatMode::Decimal
                    } else {
                        FormatMode::Sexagesimal
                    };
                }
            }
            "key_eng" | "key_back" => {
                if self.is_current_result_numeric() {
                    let dir = if mapped == "key_back" { -1 } else { 1 };
                    self.format_mode = match self.format_mode {
                        FormatMode::Eng(lvl) => FormatMode::Eng((lvl + dir).clamp(1, 9)),
                        _ => FormatMode::Eng(4),
                    };
                }
            }
            "key_dir3" => {
                if self.history_index > 0 {
                    self.history_index -= 1;
                    self.format_mode = self.default_format_mode();
                }
            }
            "key_dir1" => {
                if self.history_index + 1 < self.history.len() {
                    self.history_index += 1;
                    self.format_mode = self.default_format_mode();
                }
            }
            "key_dir0" => {
                if let Some(entry) = self.history.get(self.history_index).cloned() {
                    self.doc = Document::from_slot_at_end(entry.input);
                    self.view_mode = ViewMode::Edit;
                }
            }
            "key_dir2" => {
                if let Some(entry) = self.history.get(self.history_index).cloned() {
                    self.doc = Document::from_slot_at_start(entry.input);
                    self.view_mode = ViewMode::Edit;
                }
            }
            "key_equals" => {
                if let Some(entry) = self.history.get(self.history_index).cloned() {
                    if matches!(entry.kind, HistoryKind::System { .. }) {
                        self.select_history_entry(self.history_index, false);
                    } else {
                        self.doc = Document::from_slot_at_end(entry.input);
                        self.evaluate_current_doc();
                    }
                }
            }
            other => {
                self.push_undo_snapshot();
                // Start a fresh expression; prepend Ans for continuation operators/fraction
                self.doc = Document::new();
                self.view_mode = ViewMode::Edit;
                self.format_mode = self.default_format_mode();

                let should_prepend_ans = matches!(
                    other,
                    "key_plus"
                        | "key_minus"
                        | "key_x"
                        | "key_div"
                        | "key_mod"
                        | "key_ncr"
                        | "key_npr"
                        | "key_polar_angle"
                        | "key_frac"
                        | "key_pow2"
                        | "key_pow3"
                        | "key_pown"
                        | "key_pow_minus1"
                        | "key_faculty"
                        | "key_M_plus"
                        | "key_M_minus"
                ) || other.starts_with("key_STO_");

                if should_prepend_ans {
                    self.doc.insert_leaf(Node::Var(VarKind::Ans));
                }

                self.execute_mapped_edit_key_inner(other, false);
            }
        }
    }

    fn handle_system_key(&mut self, key_code: &str) {
        if key_code == "key_undo" {
            self.perform_undo();
            return;
        }
        if key_code == "key_shift" {
            self.shift = !self.shift;
            return;
        }
        let mapped = match self.map_key_with_shift(key_code) {
            Some(m) => m,
            None => return,
        };
        match mapped {
            "key_equals" => {
                self.solve_current_system();
            }
            "key_SD" => {
                if self.system.result.is_some() {
                    self.system.use_exact = !self.system.use_exact;
                }
            }
            "key_ac" => {
                let is_empty = self
                    .system
                    .equations
                    .get(self.system.active_eq)
                    .map(|d| d.is_empty())
                    .unwrap_or(true);
                if !is_empty {
                    self.push_system_undo_snapshot();
                }
                if let Some(eq_doc) = self.system.equations.get_mut(self.system.active_eq) {
                    *eq_doc = Document::new();
                }
                self.system.result = None;
                self.shift = false;
            }
            "key_dir3" => {
                if self.system.active_eq > 0 {
                    self.system.active_eq -= 1;
                }
            }
            "key_dir1" => {
                if self.system.active_eq + 1 < self.system.equations.len() {
                    self.system.active_eq += 1;
                }
            }
            other => {
                let mut mutated = false;
                if matches!(other, "key_dir0" | "key_dir2") {
                    if let Some(eq_doc) = self.system.equations.get_mut(self.system.active_eq) {
                        Self::apply_key_to_doc(eq_doc, other);
                    }
                } else {
                    let snap = (self.system.equations.clone(), self.system.active_eq);
                    if let Some(eq_doc) = self.system.equations.get_mut(self.system.active_eq) {
                        if Self::apply_key_to_doc(eq_doc, other) {
                            self.system.result = None;
                            mutated = true;
                        }
                    }
                    if mutated {
                        if self.system_undo_stack.len() >= MAX_UNDO {
                            self.system_undo_stack.remove(0);
                        }
                        self.system_undo_stack.push(snap);
                    }
                }
            }
        }
    }

    fn solve_current_system(&mut self) {
        let slots: Vec<Slot> = self.system.equations.iter().map(|d| d.root.clone()).collect();
        let env = self.eval_env();
        let out = solve_unordered_system(&slots, &env);
        self.system.use_exact = !self.prefer_decimals;

        if matches!(
            out.status.as_str(),
            "unique" | "multiple" | "inconsistent" | "infinite"
        ) {
            let primary_slot = slots
                .iter()
                .find(|s| !s.is_empty())
                .cloned()
                .unwrap_or_else(Slot::empty);
            let entry = HistoryEntry {
                input: primary_slot,
                kind: HistoryKind::System {
                    equations: slots,
                    output: out.clone(),
                },
            };
            self.append_history_entry(entry);
        }

        self.system.result = Some(out);
    }

    fn handle_paste_text(&mut self, raw: &str) {
        self.shift = false;
        match parse_clipboard_text(raw) {
            Ok((ParsedPaste::System(eqs), fmt)) => {
                if self.system.active {
                    self.push_system_undo_snapshot();
                }
                let count = eqs.len();
                self.system.active = true;
                self.system.equations = eqs.into_iter().map(Document::from_slot_at_end).collect();
                self.system.active_eq = 0;
                self.system.result = None;
                self.system.use_exact = !self.prefer_decimals;
                self.last_paste = Some(PasteFeedback {
                    ok: true,
                    format: fmt.as_str().to_string(),
                    kind: "system".to_string(),
                    message: format!("Sistema pegado ({} ecuaciones · {})", count, fmt.display_es()),
                });
            }
            Ok((ParsedPaste::Single(slot), fmt)) => {
                let has_eq = slot.has_top_level_eq();
                if self.system.active {
                    self.push_system_undo_snapshot();
                    if let Some(eq_doc) = self.system.equations.get_mut(self.system.active_eq) {
                        if has_eq && eq_doc.root.has_top_level_eq() {
                            *eq_doc = Document::from_slot_at_end(slot);
                        } else {
                            eq_doc.insert_nodes_at_cursor(slot.nodes);
                        }
                        self.system.result = None;
                    }
                } else {
                    self.push_undo_snapshot();
                    if has_eq || self.view_mode != ViewMode::Edit {
                        self.doc = Document::from_slot_at_end(slot);
                        self.view_mode = ViewMode::Edit;
                        self.format_mode = self.default_format_mode();
                    } else {
                        self.doc.insert_nodes_at_cursor(slot.nodes);
                    }
                }
                let kind = if has_eq { "equation" } else { "expr" };
                let msg = if has_eq {
                    format!("Ecuación pegada ({})", fmt.display_es())
                } else {
                    format!("Pegado ({})", fmt.display_es())
                };
                self.last_paste = Some(PasteFeedback {
                    ok: true,
                    format: fmt.as_str().to_string(),
                    kind: kind.to_string(),
                    message: msg,
                });
            }
            Err(msg) => {
                self.last_paste = Some(PasteFeedback {
                    ok: false,
                    format: "unknown".to_string(),
                    kind: "error".to_string(),
                    message: msg,
                });
            }
        }
    }

    fn handle_edit_key(&mut self, key_code: &str) {
        self.handle_edit_key_inner(key_code, true);
    }

    fn handle_edit_key_inner(&mut self, key_code: &str, record_undo: bool) {
        if key_code == "key_undo" {
            self.perform_undo();
            return;
        }
        if key_code == "key_shift" {
            self.shift = !self.shift;
            return;
        }

        let mapped = match self.map_key_with_shift(key_code) {
            Some(m) => m,
            None => return,
        };

        self.execute_mapped_edit_key_inner(mapped, record_undo);
    }

    fn map_key_with_shift<'a>(&mut self, key_code: &'a str) -> Option<&'a str> {
        if self.shift {
            self.shift = false;
            match key_code {
                "key_frac" => Some("key_div"),
                "key_pow10" => Some("key_pi"),
                "key_Ans" => Some("key_e"),
                "key_log" => Some("key_logn"),
                "key_rparen" => Some("key_deg"),
                "key_lparen" => {
                    if self.calc_mode == CalcMode::Cmplx {
                        Some("key_abs")
                    } else {
                        Some("key_perc")
                    }
                }
                "key_sqrt" => Some("key_sqrt3"),
                "key_pow2" => Some("key_pow3"),
                "key_pown" => Some("key_sqrtn"),
                "key_pow_minus1" => Some("key_faculty"),
                "key_integ" => Some("key_deriv"),
                "key_sum" => Some("key_prod"),
                "key_abs" => Some("key_mod"),
                "key_i" => Some("key_polar_angle"),
                "key_arg" => Some("key_conj"),
                "key_re" => Some("key_im"),
                "key_equals" => Some("key_eq_sign"),
                "key_ln" => Some("key_epow"),
                "key_sin" => Some("key_sin_minus1"),
                "key_cos" => Some("key_cos_minus1"),
                "key_tan" => Some("key_tan_minus1"),
                "key_eng" => Some("key_back"),
                "key_7" => Some("key_uservar_A"),
                "key_8" => Some("key_uservar_B"),
                "key_9" => Some("key_uservar_C"),
                "key_4" => Some("key_uservar_D"),
                "key_5" => Some("key_uservar_E"),
                "key_6" => Some("key_uservar_F"),
                "key_1" => Some("key_uservar_Y"),
                "key_plus" => Some("key_M_plus"),
                "key_minus" => Some("key_M_minus"),
                "key_M_plus" => Some("key_M_minus"),
                "key_ac" => Some("key_ac"),
                "key_del" => Some("key_del"),
                _ => None,
            }
        } else if self.calc_mode == CalcMode::Cmplx && key_code == "key_eng" {
            Some("key_i")
        } else {
            Some(key_code)
        }
    }

    fn apply_key_to_doc(doc: &mut Document, key: &str) -> bool {
        if let Some(num_str) = key.strip_prefix("key_CONST_") {
            if let Ok(n) = num_str.parse::<u8>() {
                if (1..=40).contains(&n) {
                    doc.insert_leaf(Node::Const(ConstKind::Physical(n)));
                    return true;
                }
            }
            return false;
        }

        match key {
            // Digits
            "key_0" => doc.insert_leaf(Node::Digit('0')),
            "key_1" => doc.insert_leaf(Node::Digit('1')),
            "key_2" => doc.insert_leaf(Node::Digit('2')),
            "key_3" => doc.insert_leaf(Node::Digit('3')),
            "key_4" => doc.insert_leaf(Node::Digit('4')),
            "key_5" => doc.insert_leaf(Node::Digit('5')),
            "key_6" => doc.insert_leaf(Node::Digit('6')),
            "key_7" => doc.insert_leaf(Node::Digit('7')),
            "key_8" => doc.insert_leaf(Node::Digit('8')),
            "key_9" => doc.insert_leaf(Node::Digit('9')),
            "key_comma" => doc.insert_leaf(Node::DecimalPoint),

            // Operators, equation sign & grouping
            "key_plus" => doc.insert_leaf(Node::Op(OpKind::Plus)),
            "key_minus" | "key_neg" => doc.insert_leaf(Node::Op(OpKind::Minus)),
            "key_x" => doc.insert_leaf(Node::Op(OpKind::Mul)),
            "key_div" => doc.insert_leaf(Node::Op(OpKind::Div)),
            "key_mod" => doc.insert_leaf(Node::Op(OpKind::Mod)),
            "key_ncr" => doc.insert_leaf(Node::Op(OpKind::Ncr)),
            "key_npr" => doc.insert_leaf(Node::Op(OpKind::Npr)),
            "key_polar_angle" => doc.insert_leaf(Node::Op(OpKind::PolarAngle)),
            "key_eq_sign" => doc.insert_eq(),
            "key_lparen" => doc.insert_leaf(Node::LParen),
            "key_rparen" => doc.insert_leaf(Node::RParen),
            "key_faculty" => doc.insert_leaf(Node::Factorial),
            "key_deg" => doc.insert_leaf(Node::Degree),

            // Constants & variables
            "key_pi" => doc.insert_leaf(Node::Const(ConstKind::Pi)),
            "key_e" => doc.insert_leaf(Node::Const(ConstKind::EulerE)),
            "key_perc" => doc.insert_leaf(Node::Const(ConstKind::Percent)),
            "key_Ans" => doc.insert_leaf(Node::Var(VarKind::Ans)),
            "key_i" => doc.insert_leaf(Node::Var(VarKind::ImagI)),
            "key_uservar_A" => doc.insert_leaf(Node::Var(VarKind::A)),
            "key_uservar_B" => doc.insert_leaf(Node::Var(VarKind::B)),
            "key_uservar_C" => doc.insert_leaf(Node::Var(VarKind::C)),
            "key_uservar_D" => doc.insert_leaf(Node::Var(VarKind::D)),
            "key_uservar_E" => doc.insert_leaf(Node::Var(VarKind::E)),
            "key_uservar_F" => doc.insert_leaf(Node::Var(VarKind::F)),
            "key_uservar_X" => doc.insert_leaf(Node::Var(VarKind::X)),
            "key_uservar_Y" => doc.insert_leaf(Node::Var(VarKind::Y)),
            "key_uservar_Z" => doc.insert_leaf(Node::Var(VarKind::Z)),
            "key_uservar_W" => doc.insert_leaf(Node::Var(VarKind::W)),
            "key_uservar_M" => doc.insert_leaf(Node::Var(VarKind::M)),

            // Functions
            "key_sin" => doc.insert_leaf(Node::Func(FuncKind::Sin)),
            "key_cos" => doc.insert_leaf(Node::Func(FuncKind::Cos)),
            "key_tan" => doc.insert_leaf(Node::Func(FuncKind::Tan)),
            "key_sin_minus1" => doc.insert_leaf(Node::Func(FuncKind::Asin)),
            "key_cos_minus1" => doc.insert_leaf(Node::Func(FuncKind::Acos)),
            "key_tan_minus1" => doc.insert_leaf(Node::Func(FuncKind::Atan)),
            "key_sinh" => doc.insert_leaf(Node::Func(FuncKind::Sinh)),
            "key_cosh" => doc.insert_leaf(Node::Func(FuncKind::Cosh)),
            "key_tanh" => doc.insert_leaf(Node::Func(FuncKind::Tanh)),
            "key_asinh" => doc.insert_leaf(Node::Func(FuncKind::Asinh)),
            "key_acosh" => doc.insert_leaf(Node::Func(FuncKind::Acosh)),
            "key_atanh" => doc.insert_leaf(Node::Func(FuncKind::Atanh)),
            "key_log" => doc.insert_leaf(Node::Func(FuncKind::Log)),
            "key_ln" => doc.insert_leaf(Node::Func(FuncKind::Ln)),
            "key_arg" => doc.insert_leaf(Node::Func(FuncKind::Arg)),
            "key_conj" => doc.insert_leaf(Node::Func(FuncKind::Conj)),
            "key_re" => doc.insert_leaf(Node::Func(FuncKind::RealPart)),
            "key_im" => doc.insert_leaf(Node::Func(FuncKind::ImagPart)),

            // 2D Structured Nodes
            "key_frac" => doc.insert_frac(),
            "key_pow10" => doc.insert_pow10(),
            "key_sqrt" => doc.insert_sqrt(),
            "key_sqrt3" => doc.insert_sqrt3(),
            "key_sqrtn" => doc.insert_sqrtn(),
            "key_pown" => doc.insert_pow(None),
            "key_pow2" => doc.insert_pow(Some(vec![Node::Digit('2')])),
            "key_pow3" => doc.insert_pow(Some(vec![Node::Digit('3')])),
            "key_pow_minus1" => {
                doc.insert_pow(Some(vec![Node::Op(OpKind::Minus), Node::Digit('1')]))
            }
            "key_epow" => doc.insert_epow(),
            "key_logn" => doc.insert_logn(),
            "key_deriv" => doc.insert_deriv(),
            "key_integ" => doc.insert_integ(),
            "key_abs" => doc.insert_abs(),
            "key_sum" => doc.insert_sum(),
            "key_prod" => doc.insert_prod(),

            // Navigation & deletion
            "key_dir0" => doc.move_left(),
            "key_dir2" => doc.move_right(),
            "key_del" => doc.delete_back(),
            _ => return false,
        }
        true
    }

    fn execute_mapped_edit_key_inner(&mut self, key: &str, record_undo: bool) {
        if matches!(key, "key_dir0" | "key_dir2") {
            Self::apply_key_to_doc(&mut self.doc, key);
            return;
        }
        let before_snap = if record_undo {
            Some(UndoSnapshot {
                doc: self.doc.clone(),
                view_mode: self.view_mode,
                history_index: self.history_index,
                format_mode: self.format_mode,
            })
        } else {
            None
        };
        if Self::apply_key_to_doc(&mut self.doc, key) {
            if let Some(snap) = before_snap {
                if key != "key_del" || !snap.doc.is_empty() {
                    if self.undo_stack.len() >= MAX_UNDO {
                        self.undo_stack.remove(0);
                    }
                    self.undo_stack.push(snap);
                }
            }
            return;
        }

        match key {
            "key_ac" => {
                if record_undo && (!self.doc.is_empty() || self.view_mode != ViewMode::Edit) {
                    self.push_undo_snapshot();
                }
                self.doc = Document::new();
                self.shift = false;
            }
            "key_dir3" => {
                if self.doc.is_empty() && !self.history.is_empty() {
                    self.history_index = self.history.len() - 1;
                    self.format_mode = self.default_format_mode();
                    self.view_mode = ViewMode::ResultView;
                } else {
                    self.doc.move_vertical(true);
                }
            }
            "key_dir1" => {
                if self.doc.is_empty() && !self.history.is_empty() {
                    self.history_index = 0;
                    self.format_mode = self.default_format_mode();
                    self.view_mode = ViewMode::ResultView;
                } else {
                    self.doc.move_vertical(false);
                }
            }

            // Direct storage keys (kept for test / shortcut compatibility)
            "key_STO_A" => self.append_sto_and_eval(StoKind::StoVar(VarKind::A)),
            "key_STO_B" => self.append_sto_and_eval(StoKind::StoVar(VarKind::B)),
            "key_STO_C" => self.append_sto_and_eval(StoKind::StoVar(VarKind::C)),
            "key_STO_D" => self.append_sto_and_eval(StoKind::StoVar(VarKind::D)),
            "key_STO_E" => self.append_sto_and_eval(StoKind::StoVar(VarKind::E)),
            "key_STO_F" => self.append_sto_and_eval(StoKind::StoVar(VarKind::F)),
            "key_STO_X" => self.append_sto_and_eval(StoKind::StoVar(VarKind::X)),
            "key_STO_Y" => self.append_sto_and_eval(StoKind::StoVar(VarKind::Y)),
            "key_STO_M" => self.append_sto_and_eval(StoKind::StoVar(VarKind::M)),
            "key_M_plus" => self.append_sto_and_eval(StoKind::MemPlus),
            "key_M_minus" => self.append_sto_and_eval(StoKind::MemMinus),

            // Evaluate or Solve
            "key_equals" if !self.doc.is_empty() => {
                self.evaluate_current_doc();
            }

            _ => {}
        }
    }

    fn append_sto_and_eval(&mut self, sto: StoKind) {
        if self.doc.is_empty() {
            return;
        }
        self.doc.append_sto(sto);
        self.evaluate_current_doc();
    }

    fn evaluate_current_doc(&mut self) {
        let env = self.eval_env();

        if self.is_slot_equation_mode(&self.doc.root) {
            match solve_equation(&self.doc.root, &env) {
                Ok(sol) => {
                    if let Some(first) = sol.roots.first() {
                        if !first.is_complex || self.calc_mode == CalcMode::Cmplx {
                            let ex = first.symbolic.as_ref().and_then(ExactVal::from_symbolic_root);
                            self.vars.set_ans(first.value, ex);
                        }
                    }
                    let entry = HistoryEntry {
                        input: self.doc.root.clone(),
                        kind: HistoryKind::Equation {
                            solutions: sol.roots,
                            note: sol.note,
                        },
                    };
                    self.push_history_entry(entry);
                }
                Err(err) => {
                    self.view_mode = ViewMode::Error(err);
                }
            }
            return;
        }

        match evaluate_root(&self.doc.root, &env) {
            Ok((val, sto)) => {
                let exact = self.verify_exact_matches(&self.doc.root, val, &env);
                if let Some(s) = sto {
                    match s {
                        StoKind::StoVar(v) => {
                            self.vars.set_exact(v, val, exact.clone());
                            self.last_toast = Some(format!("Guardado en {}", v.tag()));
                        }
                        StoKind::MemPlus => {
                            if let Ok(sum) = self.vars.m.add(val) {
                                let next_ex = match (self.vars.get_exact(VarKind::M), exact.clone())
                                {
                                    (Some(me), Some(de)) => {
                                        me.checked_add(&de).filter(|e| e.is_displayable())
                                    }
                                    _ => None,
                                };
                                self.vars.m = sum.clean_tiny();
                                if let Some(idx) = VarKind::M.user_index() {
                                    self.vars.var_exact[idx] = next_ex;
                                    self.vars.defined[idx] = self.vars.has_nonzero_mem();
                                }
                                self.last_toast = Some("Sumado a M (M+)".to_string());
                            }
                        }
                        StoKind::MemMinus => {
                            if let Ok(diff) = self.vars.m.sub(val) {
                                let next_ex = match (self.vars.get_exact(VarKind::M), exact.clone())
                                {
                                    (Some(me), Some(de)) => {
                                        me.checked_sub(&de).filter(|e| e.is_displayable())
                                    }
                                    _ => None,
                                };
                                self.vars.m = diff.clean_tiny();
                                if let Some(idx) = VarKind::M.user_index() {
                                    self.vars.var_exact[idx] = next_ex;
                                    self.vars.defined[idx] = self.vars.has_nonzero_mem();
                                }
                                self.last_toast = Some("Restado de M (M−)".to_string());
                            }
                        }
                    }
                }
                self.vars.set_ans(val, exact.clone());

                let entry = HistoryEntry {
                    input: self.doc.root.clone(),
                    kind: HistoryKind::Numeric { value: val, exact },
                };
                self.push_history_entry(entry);
            }
            Err(err) => {
                if matches!(self.doc.root.nodes.last(), Some(Node::Sto(_))) {
                    self.doc.root.nodes.pop();
                    self.doc.clamp_cursor();
                }
                self.view_mode = ViewMode::Error(err);
            }
        }
    }

    fn append_history_entry(&mut self, entry: HistoryEntry) {
        self.history.push(entry);
        if self.history.len() > MAX_HISTORY {
            let excess = self.history.len() - MAX_HISTORY;
            self.history.drain(0..excess);
        }
        self.history_index = self.history.len() - 1;
        self.bump_history_version();
    }

    fn push_history_entry(&mut self, entry: HistoryEntry) {
        self.append_history_entry(entry);
        self.format_mode = self.default_format_mode();
        self.view_mode = ViewMode::ResultView;
    }

    fn compute_live_preview(&self) -> Option<FormattedOutput> {
        if self.view_mode != ViewMode::Edit {
            return None;
        }
        if self.doc.is_empty()
            || self.is_slot_equation_mode(&self.doc.root)
            || self.doc.root.has_heavy_calc()
            || self.doc.root.has_sto()
        {
            return None;
        }
        let env = self.eval_env();
        let (val, sto) = evaluate_root(&self.doc.root, &env).ok()?;
        if sto.is_some() {
            return None;
        }
        let exact = if !self.prefer_decimals {
            self.verify_exact_matches(&self.doc.root, val, &env)
        } else {
            None
        };
        Some(format_numeric_result(
            val,
            exact.as_ref(),
            self.default_format_mode(),
            self.angle_mode,
            self.rounding_mode,
            &self.decimal_separator,
            true,
            self.allow_denom_radicals,
        ))
    }

    pub fn export_serialized_history(&self) -> String {
        let mut w = JsonWriter::with_capacity(256 + self.history.len() * 128);
        w.arr(|w| {
            for (i, entry) in self.history.iter().enumerate() {
                if i > 0 {
                    w.push_char(',');
                }
                w.obj(|w, first| {
                    w.push_key("slot", first);
                    write_slot_compact_json(w, &entry.input);
                    match &entry.kind {
                        HistoryKind::Numeric { value: res, exact } => {
                            w.field_f64("re", res.re, first);
                            w.field_f64("im", res.im, first);
                            if let Some(ex) = exact {
                                w.push_key("ex", first);
                                ex.write_compact_json(w);
                            }
                        }
                        HistoryKind::Equation { solutions, note } => {
                            w.field_bool("eq", true, first);
                            w.field_str("note", note, first);
                            w.push_key("sols", first);
                            w.arr(|w| {
                                for (j, sol) in solutions.iter().enumerate() {
                                    if j > 0 {
                                        w.push_char(',');
                                    }
                                    sol.write_compact_json(w);
                                }
                            });
                        }
                        HistoryKind::System { equations, output } => {
                            w.field_bool("sys", true, first);
                            w.push_key("eqs", first);
                            w.arr(|w| {
                                for (j, eq_slot) in equations.iter().enumerate() {
                                    if j > 0 {
                                        w.push_char(',');
                                    }
                                    write_slot_compact_json(w, eq_slot);
                                }
                            });
                            w.push_key("res", first);
                            output.write_compact_json(w);
                        }
                    }
                });
            }
        });
        w.into_string()
    }

    pub fn import_serialized_history(&mut self, data: &str) {
        let Ok(val) = parse_json(data) else {
            return;
        };
        let Some(arr) = val.as_array() else {
            return;
        };
        let mut restored = Vec::new();
        for item in arr {
            let is_sys = item.get("sys").and_then(|v| v.as_bool()).unwrap_or(false);
            if is_sys {
                let eqs: Vec<Slot> = item
                    .get("eqs")
                    .and_then(|v| v.as_array())
                    .map(|earr| earr.iter().filter_map(slot_from_compact_json).collect())
                    .unwrap_or_default();
                let Some(output) = item
                    .get("res")
                    .and_then(SystemSolveOutput::from_compact_json)
                else {
                    continue;
                };
                if eqs.is_empty() {
                    continue;
                }
                let primary = item
                    .get("slot")
                    .and_then(slot_from_compact_json)
                    .unwrap_or_else(|| eqs[0].clone());
                restored.push(HistoryEntry {
                    input: primary,
                    kind: HistoryKind::System {
                        equations: eqs,
                        output,
                    },
                });
                continue;
            }

            let Some(slot_val) = item.get("slot") else {
                continue;
            };
            let Some(slot) = slot_from_compact_json(slot_val) else {
                continue;
            };
            let is_eq = item.get("eq").and_then(|v| v.as_bool()).unwrap_or(false);
            if is_eq {
                let note = item
                    .get("note")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let mut solutions = Vec::new();
                if let Some(sarr) = item.get("sols").and_then(|v| v.as_array()) {
                    for sitem in sarr {
                        if let Some(sol) = SolvedRoot::from_compact_json(sitem) {
                            solutions.push(sol);
                        }
                    }
                }
                restored.push(HistoryEntry {
                    input: slot,
                    kind: HistoryKind::Equation { solutions, note },
                });
            } else {
                let re = item.get("re").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let im = item.get("im").and_then(|v| v.as_f64()).unwrap_or(0.0);
                if !re.is_finite() || !im.is_finite() {
                    continue;
                }
                let exact = item.get("ex").and_then(ExactVal::from_compact_json);
                restored.push(HistoryEntry {
                    input: slot,
                    kind: HistoryKind::Numeric {
                        value: Complex::new(re, im),
                        exact,
                    },
                });
            }
        }
        if restored.len() > MAX_HISTORY {
            let excess = restored.len() - MAX_HISTORY;
            restored.drain(0..excess);
        }
        if let Some(last) = restored.last() {
            match &last.kind {
                HistoryKind::Numeric { value, exact } => {
                    self.vars.set_ans(*value, exact.clone());
                }
                HistoryKind::Equation { solutions, .. } => {
                    if let Some(first) = solutions.first() {
                        if !first.is_complex || self.calc_mode == CalcMode::Cmplx {
                            let ex = first.symbolic.as_ref().and_then(ExactVal::from_symbolic_root);
                            self.vars.set_ans(first.value, ex);
                        }
                    }
                }
                HistoryKind::System { .. } => {}
            }
        }
        self.history = restored;
        self.history_index = self.history.len().saturating_sub(1);
        self.bump_history_version();
    }

    /// Serializes the calculator UI state JSON (with incremental history elision when `compact_updates` is active).
    pub fn render_state_json(&mut self) -> String {
        let mut w = JsonWriter::with_capacity(2048);

        let is_error = matches!(self.view_mode, ViewMode::Error(_));
        let error_msg = match self.view_mode {
            ViewMode::Error(e) => e.message_es(),
            _ => "",
        };

        let mut active_solutions: Vec<SolvedRoot> = Vec::new();
        let mut active_solution_note = String::new();
        let mut is_fraction_output = false;

        let (
            active_input_slot,
            active_output,
            has_result,
            cursor_visible,
            cursor_slot_id,
            cursor_offset,
            output_copy_latex,
            output_copy_typst,
        ) = if self.view_mode == ViewMode::ResultView {
            if let Some(entry) = self.history.get(self.history_index) {
                match &entry.kind {
                    HistoryKind::Numeric { value: val, exact } => {
                        let out = format_numeric_result(
                            *val,
                            exact.as_ref(),
                            self.format_mode,
                            self.angle_mode,
                            self.rounding_mode,
                            &self.decimal_separator,
                            true,
                            self.allow_denom_radicals,
                        );
                        let export_out = format_numeric_result(
                            *val,
                            exact.as_ref(),
                            self.format_mode,
                            self.angle_mode,
                            self.rounding_mode,
                            ".",
                            true,
                            self.allow_denom_radicals,
                        );
                        let copy_latex = format_numeric_copy_latex(&entry.input, &export_out);
                        let copy_typst = format_numeric_copy_typst(&entry.input, &export_out);
                        is_fraction_output = out.is_fraction;
                        (
                            entry.input.clone(),
                            out,
                            true,
                            false,
                            0,
                            0,
                            copy_latex,
                            copy_typst,
                        )
                    }
                    HistoryKind::Equation { solutions, note } => {
                        let use_exact = self.format_mode == FormatMode::Fraction;
                        let summary = format_equation_summary(
                            solutions,
                            note,
                            use_exact,
                            self.rounding_mode,
                            &self.decimal_separator,
                            self.allow_denom_radicals,
                        );
                        let copy_latex = format_equation_copy_latex(
                            &entry.input,
                            solutions,
                            note,
                            use_exact,
                            self.rounding_mode,
                            self.allow_denom_radicals,
                        );
                        let copy_typst = format_equation_copy_typst(
                            &entry.input,
                            solutions,
                            note,
                            use_exact,
                            self.rounding_mode,
                            self.allow_denom_radicals,
                        );
                        active_solutions = solutions.clone();
                        active_solution_note = note.clone();
                        is_fraction_output = use_exact;
                        (
                            entry.input.clone(),
                            summary,
                            true,
                            false,
                            0,
                            0,
                            copy_latex,
                            copy_typst,
                        )
                    }
                    HistoryKind::System { equations, output } => {
                        let use_exact = !self.prefer_decimals;
                        let plain = format_system_copy_plain(
                            output,
                            use_exact,
                            self.rounding_mode,
                            &self.decimal_separator,
                            self.allow_denom_radicals,
                        );
                        let copy_latex = format_system_copy_latex(
                            equations,
                            output,
                            use_exact,
                            self.rounding_mode,
                            self.allow_denom_radicals,
                        );
                        let copy_typst = format_system_copy_typst(
                            equations,
                            output,
                            use_exact,
                            self.rounding_mode,
                            self.allow_denom_radicals,
                        );
                        let out = FormattedOutput::from_nodes(
                            vec![OutputNode::Text(plain.clone())],
                            plain,
                            false,
                        );
                        (
                            entry.input.clone(),
                            out,
                            true,
                            false,
                            0,
                            0,
                            copy_latex,
                            copy_typst,
                        )
                    }
                }
            } else {
                (
                    Slot::empty(),
                    FormattedOutput::empty(),
                    false,
                    false,
                    0,
                    0,
                    String::new(),
                    String::new(),
                )
            }
        } else {
            let vis = !is_error;
            (
                self.doc.root.clone(),
                FormattedOutput::empty(),
                false,
                vis,
                self.doc.cursor_slot_id(),
                self.doc.cursor.offset,
                String::new(),
                String::new(),
            )
        };

        let is_equation_mode = if self.system.active {
            true
        } else if self.view_mode == ViewMode::ResultView {
            self.history
                .get(self.history_index)
                .map(|e| matches!(e.kind, HistoryKind::Equation { .. }))
                .unwrap_or(false)
        } else {
            self.is_slot_equation_mode(&self.doc.root)
        };

        let preview = if self.system.active {
            None
        } else {
            self.compute_live_preview()
        };
        let has_preview = preview.is_some();
        let preview_out = preview.unwrap_or_else(FormattedOutput::empty);

        let skip_history =
            self.compact_updates && self.history_version == self.last_emitted_history_version;
        let serialized_history = if skip_history {
            String::new()
        } else {
            self.export_serialized_history()
        };

        w.obj(|w, first| {
            // inputSlot with sequential slotIds 0, 1, 2, ...
            w.push_key("inputSlot", first);
            let mut next_id = Some(0i32);
            write_input_slot_json(w, &active_input_slot, &self.decimal_separator, &mut next_id);

            // outputSlot & copy text (plain, LaTeX, Typst)
            w.push_key("outputSlot", first);
            active_output.write_slot_json(w);
            w.field_str("outputCopyText", &active_output.copy_text, first);
            w.field_str("outputCopyLatex", &output_copy_latex, first);
            w.field_str("outputCopyTypst", &output_copy_typst, first);
            w.field_bool("hasResult", has_result, first);
            w.field_bool("isFractionOutput", has_result && is_fraction_output, first);

            // Equation Mode, Live Preview, Solutions & Variables
            w.field_bool("isEquationMode", is_equation_mode, first);
            w.field_bool("hasPreview", has_preview, first);
            w.push_key("previewSlot", first);
            preview_out.write_slot_json(w);

            w.push_key("solutions", first);
            w.arr(|w| {
                for (i, sol) in active_solutions.iter().enumerate() {
                    if i > 0 {
                        w.push_char(',');
                    }
                    sol.write_json(
                        w,
                        self.rounding_mode,
                        &self.decimal_separator,
                        self.allow_denom_radicals,
                    );
                }
            });
            w.field_str("solutionNote", &active_solution_note, first);

            w.push_key("variables", first);
            w.arr(|w| {
                let default_fmt = self.default_format_mode();
                for (i, &var) in VarKind::USER_VARS.iter().enumerate() {
                    if i > 0 {
                        w.push_char(',');
                    }
                    let val = self.vars.get(var);
                    let disp = format_numeric_result(
                        val,
                        self.vars.get_exact(var).as_ref(),
                        default_fmt,
                        self.angle_mode,
                        self.rounding_mode,
                        &self.decimal_separator,
                        false,
                        self.allow_denom_radicals,
                    );
                    w.obj(|w, fv| {
                        w.field_str("name", var.tag(), fv);
                        w.field_bool("hasValue", self.vars.has_value(var), fv);
                        w.field_str("displayText", &disp.copy_text, fv);
                        w.field_bool("isUserDefined", self.vars.is_defined(var), fv);
                    });
                }
            });

            // cursor
            w.push_key("cursor", first);
            w.obj(|w, f2| {
                w.field_i64("slotId", cursor_slot_id as i64, f2);
                w.field_usize("offset", cursor_offset, f2);
                w.field_bool("visible", cursor_visible, f2);
            });

            w.field_bool("isError", is_error, first);
            w.field_str("errorMessage", error_msg, first);

            // indicators
            w.push_key("indicators", first);
            w.obj(|w, f2| {
                w.field_bool("shift", self.shift, f2);
                w.field_bool("mem", self.vars.has_nonzero_mem(), f2);
                w.field_bool("cmplx", self.calc_mode == CalcMode::Cmplx, f2);
                w.field_str("angleMode", self.angle_mode.as_str(), f2);
                w.field_str("roundingMode", self.rounding_mode.as_str(), f2);
                w.field_str("decimalSeparator", &self.decimal_separator, f2);
                w.field_bool("preferDecimals", self.prefer_decimals, f2);
                w.field_bool("allowDenomRadicals", self.allow_denom_radicals, f2);
                w.field_bool(
                    "polarOutput",
                    has_result && matches!(self.format_mode, FormatMode::Polar { .. }),
                    f2,
                );
                w.field_bool(
                    "factOutput",
                    has_result && self.format_mode == FormatMode::PrimeFactors,
                    f2,
                );
            });

            // Incremental history version & optional full history payload
            w.field_u64("historyVersion", self.history_version, first);
            w.field_bool("historyUnchanged", skip_history, first);

            if !skip_history {
                w.push_key("history", first);
                w.arr(|w| {
                    let default_fmt = self.default_format_mode();
                    let use_exact = !self.prefer_decimals;
                    for (idx, entry) in self.history.iter().enumerate() {
                        if idx > 0 {
                            w.push_char(',');
                        }
                        w.obj(|w, fh| {
                            w.field_usize("index", idx, fh);
                            w.push_key("inputSlot", fh);
                            let mut no_id = None;
                            write_input_slot_json(
                                w,
                                &entry.input,
                                &self.decimal_separator,
                                &mut no_id,
                            );
                            match &entry.kind {
                                HistoryKind::Numeric { value: val, exact } => {
                                    let out = format_numeric_result(
                                        *val,
                                        exact.as_ref(),
                                        default_fmt,
                                        self.angle_mode,
                                        self.rounding_mode,
                                        &self.decimal_separator,
                                        true,
                                        self.allow_denom_radicals,
                                    );
                                    let export_out = format_numeric_result(
                                        *val,
                                        exact.as_ref(),
                                        default_fmt,
                                        self.angle_mode,
                                        self.rounding_mode,
                                        ".",
                                        true,
                                        self.allow_denom_radicals,
                                    );
                                    let copy_latex =
                                        format_numeric_copy_latex(&entry.input, &export_out);
                                    let copy_typst =
                                        format_numeric_copy_typst(&entry.input, &export_out);
                                    w.push_key("outputSlot", fh);
                                    out.write_slot_json(w);
                                    w.field_str("outputCopyText", &out.copy_text, fh);
                                    w.field_str("outputCopyLatex", &copy_latex, fh);
                                    w.field_str("outputCopyTypst", &copy_typst, fh);
                                    w.field_bool("isEquation", false, fh);
                                    w.field_bool("isSystem", false, fh);
                                    w.field_str("solutionNote", "", fh);
                                    w.push_key("solutions", fh);
                                    w.arr(|_| {});
                                }
                                HistoryKind::Equation { solutions, note } => {
                                    let summary = format_equation_summary(
                                        solutions,
                                        note,
                                        use_exact,
                                        self.rounding_mode,
                                        &self.decimal_separator,
                                        self.allow_denom_radicals,
                                    );
                                    let copy_latex = format_equation_copy_latex(
                                        &entry.input,
                                        solutions,
                                        note,
                                        use_exact,
                                        self.rounding_mode,
                                        self.allow_denom_radicals,
                                    );
                                    let copy_typst = format_equation_copy_typst(
                                        &entry.input,
                                        solutions,
                                        note,
                                        use_exact,
                                        self.rounding_mode,
                                        self.allow_denom_radicals,
                                    );
                                    w.push_key("outputSlot", fh);
                                    summary.write_slot_json(w);
                                    w.field_str("outputCopyText", &summary.copy_text, fh);
                                    w.field_str("outputCopyLatex", &copy_latex, fh);
                                    w.field_str("outputCopyTypst", &copy_typst, fh);
                                    w.field_bool("isEquation", true, fh);
                                    w.field_bool("isSystem", false, fh);
                                    w.field_str("solutionNote", note, fh);
                                    w.push_key("solutions", fh);
                                    w.arr(|w| {
                                        for (j, sol) in solutions.iter().enumerate() {
                                            if j > 0 {
                                                w.push_char(',');
                                            }
                                            sol.write_json(
                                                w,
                                                self.rounding_mode,
                                                &self.decimal_separator,
                                                self.allow_denom_radicals,
                                            );
                                        }
                                    });
                                }
                                HistoryKind::System { equations, output } => {
                                    let plain = format_system_copy_plain(
                                        output,
                                        use_exact,
                                        self.rounding_mode,
                                        &self.decimal_separator,
                                        self.allow_denom_radicals,
                                    );
                                    let copy_latex = format_system_copy_latex(
                                        equations,
                                        output,
                                        use_exact,
                                        self.rounding_mode,
                                        self.allow_denom_radicals,
                                    );
                                    let copy_typst = format_system_copy_typst(
                                        equations,
                                        output,
                                        use_exact,
                                        self.rounding_mode,
                                        self.allow_denom_radicals,
                                    );
                                    let summary_out = FormattedOutput::from_nodes(
                                        vec![OutputNode::Text(plain.clone())],
                                        plain.clone(),
                                        false,
                                    );
                                    w.push_key("outputSlot", fh);
                                    summary_out.write_slot_json(w);
                                    w.field_str("outputCopyText", &plain, fh);
                                    w.field_str("outputCopyLatex", &copy_latex, fh);
                                    w.field_str("outputCopyTypst", &copy_typst, fh);
                                    w.field_bool("isEquation", false, fh);
                                    w.field_bool("isSystem", true, fh);
                                    w.field_str("solutionNote", &output.message, fh);
                                    w.push_key("solutions", fh);
                                    w.arr(|_| {});
                                    w.push_key("systemEquations", fh);
                                    w.arr(|w| {
                                        let mut first_eq = true;
                                        for eq_slot in equations {
                                            if eq_slot.is_empty() {
                                                continue;
                                            }
                                            if !first_eq {
                                                w.push_char(',');
                                            }
                                            first_eq = false;
                                            let mut no_id = None;
                                            write_input_slot_json(
                                                w,
                                                eq_slot,
                                                &self.decimal_separator,
                                                &mut no_id,
                                            );
                                        }
                                    });
                                    w.push_key("systemResult", fh);
                                    output.write_json(
                                        w,
                                        equations,
                                        use_exact,
                                        self.rounding_mode,
                                        &self.decimal_separator,
                                        self.allow_denom_radicals,
                                    );
                                }
                            }
                        });
                    }
                });

                w.field_str("serializedHistory", &serialized_history, first);
            }

            // Integrated Unordered Systems Mode state
            w.push_key("system", first);
            w.obj(|w, fs| {
                w.field_bool("active", self.system.active, fs);
                w.field_usize("activeEqIndex", self.system.active_eq, fs);
                w.field_bool("useExact", self.system.use_exact, fs);
                w.push_key("equations", fs);
                w.arr(|w| {
                    for (i, eq_doc) in self.system.equations.iter().enumerate() {
                        if i > 0 {
                            w.push_char(',');
                        }
                        w.obj(|w, fe| {
                            w.field_usize("index", i, fe);
                            w.push_key("slot", fe);
                            let mut eq_slot_id = Some(((i as i32) + 1) * 1000);
                            write_input_slot_json(
                                w,
                                &eq_doc.root,
                                &self.decimal_separator,
                                &mut eq_slot_id,
                            );
                        });
                    }
                });
                let active_base = ((self.system.active_eq as i32) + 1) * 1000;
                let (sys_cursor_slot, sys_cursor_off) = self
                    .system
                    .equations
                    .get(self.system.active_eq)
                    .map(|d| (active_base + d.cursor_slot_id(), d.cursor.offset))
                    .unwrap_or((active_base, 0));
                w.push_key("cursor", fs);
                w.obj(|w, fc| {
                    w.field_i64("slotId", sys_cursor_slot as i64, fc);
                    w.field_usize("offset", sys_cursor_off, fc);
                    w.field_bool("visible", self.system.active, fc);
                });
                w.push_key("result", fs);
                if let Some(ref sys_res) = self.system.result {
                    let eq_slots: Vec<Slot> =
                        self.system.equations.iter().map(|d| d.root.clone()).collect();
                    sys_res.write_json(
                        w,
                        &eq_slots,
                        self.system.use_exact,
                        self.rounding_mode,
                        &self.decimal_separator,
                        self.allow_denom_radicals,
                    );
                } else {
                    w.obj(|w, fr| {
                        w.field_str("status", "none", fr);
                        w.field_str("message", "", fr);
                        w.field_bool("isNonlinear", false, fr);
                        w.field_str("copyLatex", "", fr);
                        w.field_str("copyTypst", "", fr);
                        w.push_key("sets", fr);
                        w.arr(|_| {});
                    });
                }
            });

            if let Some(ref pf) = self.last_paste {
                w.push_key("pasteResult", first);
                w.obj(|w, fp| {
                    w.field_bool("ok", pf.ok, fp);
                    w.field_str("format", &pf.format, fp);
                    w.field_str("kind", &pf.kind, fp);
                    w.field_str("message", &pf.message, fp);
                });
            }
            if let Some(ref msg) = self.last_toast {
                w.field_str("actionMessage", msg, first);
            }
        });

        if !skip_history {
            self.last_emitted_history_version = self.history_version;
        }

        w.into_string()
    }
}

fn write_complex_field(w: &mut JsonWriter, key: &str, c: Complex, first: &mut bool) {
    w.push_key(key, first);
    w.arr(|w| {
        w.push_f64(c.re);
        w.push_char(',');
        w.push_f64(c.im);
    });
}

fn read_complex_field(obj: &JsonValue, key: &str) -> Option<Complex> {
    let pair = obj.get(key)?.as_array()?;
    if pair.len() != 2 {
        return None;
    }
    let re = pair[0].as_f64()?;
    let im = pair[1].as_f64()?;
    if re.is_finite() && im.is_finite() {
        Some(Complex::new(re, im))
    } else {
        None
    }
}
