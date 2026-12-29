//! Stateful Calculator Engine v3.2 orchestrating 2D editing, live preview,
//! numeric/complex evaluation, symbolic & numerical equation solving, unordered
//! linear/non-linear systems, function table/graph evaluation, variables,
//! history (including solved systems), session persistence, and incremental UI JSON.

use std::sync::atomic::AtomicU64;
use std::sync::Arc;

use crate::ast::{
    slot_from_compact_json, write_input_slot_json, write_slot_compact_json, ConstKind, Document,
    FuncKind, Node, OpKind, Slot, StoKind, VarKind,
};
use crate::complex::{AngleMode, Complex, MathError};
use crate::constants::{ascii_fold_lower, PHYSICAL_CONSTANTS};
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

#[derive(Clone, Debug)]
struct SandboxSnapshot {
    history: String,
    session: String,
    decimal_separator: String,
    prefer_decimals: bool,
    allow_denom_radicals: bool,
    calc_mode: CalcMode,
    angle_mode: AngleMode,
    rounding_mode: RoundingMode,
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

    // Incremental emission, lazy copy exports, sandbox, & cooperative cancellation
    pub history_version: u64,
    pub last_emitted_history_version: u64,
    pub vars_version: u64,
    pub last_emitted_vars_version: u64,
    pub system_version: u64,
    pub last_emitted_system_version: u64,
    pub compact_updates: bool,
    pub lazy_copy_exports: bool,
    sandbox_snapshot: Option<SandboxSnapshot>,
    pub cancel_epoch: Option<Arc<AtomicU64>>,
    pub active_cancel_epoch: u64,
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
            vars_version: 1,
            last_emitted_vars_version: 0,
            system_version: 1,
            last_emitted_system_version: 0,
            compact_updates: false,
            lazy_copy_exports: false,
            sandbox_snapshot: None,
            cancel_epoch: None,
            active_cancel_epoch: 0,
        }
    }

    pub fn with_cancel_epoch(cancel_epoch: Arc<AtomicU64>) -> Self {
        let mut eng = Self::new();
        eng.cancel_epoch = Some(cancel_epoch);
        eng
    }

    pub fn set_active_cancel_epoch(&mut self, epoch: u64) {
        self.active_cancel_epoch = epoch;
    }

    fn eval_env(&self) -> EvalEnv<'_> {
        EvalEnv {
            vars: &self.vars,
            angle_mode: self.angle_mode,
            cmplx_mode: self.calc_mode == CalcMode::Cmplx,
            cancel_epoch: self
                .cancel_epoch
                .as_deref()
                .map(|c| (c, self.active_cancel_epoch)),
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

    fn bump_vars_version(&mut self) {
        self.vars_version = self.vars_version.wrapping_add(1).max(1);
    }

    fn bump_system_version(&mut self) {
        self.system_version = self.system_version.wrapping_add(1).max(1);
    }

    fn infer_equation_status(solutions: &[SolvedRoot], note: &str) -> (&'static str, bool) {
        let has_complex = solutions.iter().any(|r| r.is_complex)
            || note.contains("complej")
            || note.contains("Complej");
        let status = if note.contains("Infinitas") {
            "identity"
        } else if solutions.is_empty() {
            if has_complex {
                "complex_only"
            } else if note.contains("Sin solución") {
                "no_solution"
            } else {
                "none"
            }
        } else {
            "solved"
        };
        (status, has_complex)
    }

    fn format_rounding_preview(&self) -> String {
        let sep = self.decimal_separator.as_str();
        match self.rounding_mode {
            RoundingMode::Norm2 => format!(
                "Automático (Norm 2): muestra decimales normales hasta 10⁻⁹ y solo usa ×10ⁿ en números extremos.\nEj: 0{sep}005 → 0{sep}005"
            ),
            RoundingMode::Norm1 => format!(
                "Científico pronto (Norm 1): pasa a notación científica cuando el número es menor que 0{sep}01.\nEj: 0{sep}005 → 5×10⁻³"
            ),
            RoundingMode::Fix(digits) => {
                let d = digits.clamp(0, 9);
                let sample = format_complex(
                    Complex::real(std::f64::consts::PI),
                    FormatMode::Decimal,
                    RoundingMode::Fix(d),
                    sep,
                )
                .copy_text;
                format!(
                    "Decimales fijos (Fix {d}): redondea siempre a {d} decimales.\nEj: π → {sample}"
                )
            }
        }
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
            self.bump_system_version();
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
            self.bump_system_version();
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
            "bootstrap" => {
                self.compact_updates = true;
                self.lazy_copy_exports = true;
                self.apply_settings(&val);
                if let Some(hist) = val.get("historyData").and_then(|v| v.as_str()) {
                    if !hist.is_empty() {
                        self.import_serialized_history(hist);
                    }
                }
                if let Some(sess) = val.get("sessionState").and_then(|v| v.as_str()) {
                    if !sess.is_empty() {
                        self.import_session_state(sess);
                    }
                }
                self.last_emitted_history_version = 0;
                self.last_emitted_vars_version = 0;
                self.last_emitted_system_version = 0;
            }
            "get_constants" => return self.render_constants_json(),
            "eval_table" => return self.eval_table_json(&val),
            "eval_point" => return self.eval_point_json(&val),
            "export_copy" => return self.export_copy_json(&val),
            "push_sandbox" => {
                if self.sandbox_snapshot.is_none() {
                    self.sandbox_snapshot = Some(SandboxSnapshot {
                        history: self.export_serialized_history(),
                        session: self.export_session_state(),
                        decimal_separator: self.decimal_separator.clone(),
                        prefer_decimals: self.prefer_decimals,
                        allow_denom_radicals: self.allow_denom_radicals,
                        calc_mode: self.calc_mode,
                        angle_mode: self.angle_mode,
                        rounding_mode: self.rounding_mode,
                    });
                }
            }
            "pop_sandbox" => {
                if let Some(sb) = self.sandbox_snapshot.take() {
                    self.decimal_separator = sb.decimal_separator;
                    self.prefer_decimals = sb.prefer_decimals;
                    self.allow_denom_radicals = sb.allow_denom_radicals;
                    self.calc_mode = sb.calc_mode;
                    self.angle_mode = sb.angle_mode;
                    self.rounding_mode = sb.rounding_mode;
                    if sb.history.is_empty() {
                        self.history.clear();
                        self.history_index = 0;
                        self.bump_history_version();
                    } else {
                        self.import_serialized_history(&sb.history);
                    }
                    if !sb.session.is_empty() {
                        self.import_session_state(&sb.session);
                    }
                    self.last_emitted_history_version = 0;
                    self.last_emitted_vars_version = 0;
                    self.last_emitted_system_version = 0;
                }
            }
            "export_session_state" => return self.render_export_session_json(),
            "import_session_state" => {
                if let Some(data) = val.get("data").and_then(|v| v.as_str()) {
                    self.import_session_state(data);
                }
            }
            "set_settings" => self.apply_settings(&val),
            "undo" => {
                let was_sys = self.system.active;
                self.perform_undo();
                if was_sys {
                    self.bump_system_version();
                }
            }
            "select_history" => {
                if let Some(idx) = val.get("index").and_then(|v| v.as_usize()) {
                    let enter_edit = val
                        .get("enterEdit")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    self.select_history_entry(idx, enter_edit);
                    self.bump_system_version();
                }
            }
            "insert_history_result" => {
                self.handle_insert_history_result(&val);
                if self.system.active {
                    self.bump_system_version();
                }
            }
            "clear_history" => {
                self.history.clear();
                self.history_index = 0;
                self.bump_history_version();
                if self.view_mode == ViewMode::ResultView {
                    self.doc = Document::new();
                    self.view_mode = ViewMode::Edit;
                }
                self.last_toast = Some("Historial borrado".to_string());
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
                self.bump_vars_version();
                self.bump_system_version();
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
                        self.bump_system_version();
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
                self.bump_system_version();
            }
            "exit_system_mode" => {
                self.shift = false;
                self.system.active = false;
                self.bump_system_version();
            }
            "system_select_eq" => {
                if let Some(idx) = val.get("index").and_then(|v| v.as_usize()) {
                    if idx < self.system.equations.len() {
                        self.system.active_eq = idx;
                        self.bump_system_version();
                    }
                }
            }
            "system_add_eq" => {
                if self.system.equations.len() < 4 {
                    self.push_system_undo_snapshot();
                    self.system.equations.push(Document::new());
                    self.system.active_eq = self.system.equations.len() - 1;
                    self.system.result = None;
                    self.bump_system_version();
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
                            self.bump_system_version();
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
                self.bump_system_version();
            }
            "system_solve" => {
                self.solve_current_system();
                self.bump_system_version();
            }
            "system_toggle_sd" => {
                if self.system.result.is_some() {
                    self.system.use_exact = !self.system.use_exact;
                    self.bump_system_version();
                }
            }
            "paste_text" => {
                let text = val.get("text").and_then(|v| v.as_str()).unwrap_or("");
                self.handle_paste_text(text);
                self.bump_system_version();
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
                                    self.bump_vars_version();
                                    self.last_toast = Some("Guardado en Ans".to_string());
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
                        self.bump_vars_version();
                        self.last_toast = Some("Guardado en Ans".to_string());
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
                                        self.bump_vars_version();
                                        self.last_toast = Some("Guardado en Ans".to_string());
                                    } else if var.user_index().is_some() {
                                        self.vars.set_exact(var, sol.value, ex);
                                        self.bump_vars_version();
                                        self.last_toast =
                                            Some(format!("Guardado en {}", var.display_str()));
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
                                    self.bump_vars_version();
                                    self.last_toast = Some("Guardado en Ans".to_string());
                                } else if var.user_index().is_some() {
                                    self.vars.set_exact(var, sol.value, ex);
                                    self.bump_vars_version();
                                    self.last_toast =
                                        Some(format!("Guardado en {}", var.display_str()));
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
                            self.bump_vars_version();
                            self.last_toast = Some(format!("Guardado en {}", var.display_str()));
                        }
                    }
                }
            }
            "clear_var" => {
                if let Some(name) = val.get("name").and_then(|v| v.as_str()) {
                    if let Some(var) = VarKind::from_tag(name) {
                        if var.user_index().is_some() {
                            self.vars.clear(var);
                            self.bump_vars_version();
                            self.last_toast = Some(if var == VarKind::X {
                                "x restablecida como incógnita".to_string()
                            } else {
                                format!("Variable {} borrada", var.display_str())
                            });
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
                        self.bump_vars_version();
                        self.last_toast = Some(if op == "add" {
                            "Sumado a M (M+)".to_string()
                        } else {
                            "Restado de M (M−)".to_string()
                        });
                    } else if op == "add" || op == "sub" {
                        self.last_toast = Some("Desbordamiento en M".to_string());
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
                            self.bump_system_version();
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
                            self.bump_system_version();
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
        let exact_int = self
            .history
            .get(self.history_index)
            .and_then(|e| match &e.kind {
                HistoryKind::Numeric { exact: Some(ex), .. } => ex.is_pure_real_rat(),
                _ => None,
            })
            .filter(|r| r.den == 1)
            .and_then(|r| i64::try_from(r.num).ok());
        let n_opt = exact_int.or_else(|| {
            self.history
                .get(self.history_index)
                .and_then(|e| e.numeric_result())
                .and_then(factorizable_i64)
        });
        let Some(n) = n_opt else {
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

    fn export_copy_json(&self, val: &JsonValue) -> String {
        let target = val
            .get("target")
            .and_then(|v| v.as_str())
            .unwrap_or("current");

        let err_resp = || -> String {
            let mut w = JsonWriter::with_capacity(64);
            w.obj(|w, f| {
                w.field_bool("ok", false, f);
                w.field_str("plain", "", f);
                w.field_str("latex", "", f);
                w.field_str("typst", "", f);
            });
            w.into_string()
        };

        let format_entry =
            |entry: &HistoryEntry, fmt_mode: FormatMode, use_exact: bool| -> (String, String, String) {
                match &entry.kind {
                    HistoryKind::Numeric { value: v, exact } => {
                        let out = format_numeric_result(
                            *v,
                            exact.as_ref(),
                            fmt_mode,
                            self.angle_mode,
                            self.rounding_mode,
                            &self.decimal_separator,
                            true,
                            self.allow_denom_radicals,
                        );
                        let export_opt = if self.decimal_separator == "." {
                            None
                        } else {
                            Some(format_numeric_result(
                                *v,
                                exact.as_ref(),
                                fmt_mode,
                                self.angle_mode,
                                self.rounding_mode,
                                ".",
                                true,
                                self.allow_denom_radicals,
                            ))
                        };
                        let export_out = export_opt.as_ref().unwrap_or(&out);
                        let latex = format_numeric_copy_latex(&entry.input, export_out);
                        let typst = format_numeric_copy_typst(&entry.input, export_out);
                        (out.copy_text, latex, typst)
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
                        (
                            summary.copy_text,
                            format_equation_copy_latex(
                                &entry.input,
                                solutions,
                                note,
                                use_exact,
                                self.rounding_mode,
                                self.allow_denom_radicals,
                            ),
                            format_equation_copy_typst(
                                &entry.input,
                                solutions,
                                note,
                                use_exact,
                                self.rounding_mode,
                                self.allow_denom_radicals,
                            ),
                        )
                    }
                    HistoryKind::System { equations, output } => (
                        format_system_copy_plain(
                            output,
                            use_exact,
                            self.rounding_mode,
                            &self.decimal_separator,
                            self.allow_denom_radicals,
                        ),
                        format_system_copy_latex(
                            equations,
                            output,
                            use_exact,
                            self.rounding_mode,
                            self.allow_denom_radicals,
                        ),
                        format_system_copy_typst(
                            equations,
                            output,
                            use_exact,
                            self.rounding_mode,
                            self.allow_denom_radicals,
                        ),
                    ),
                }
            };

        let result_opt: Option<(String, String, String)> = match target {
            "system" => self.system.result.as_ref().map(|sys_res| {
                let eq_slots: Vec<Slot> =
                    self.system.equations.iter().map(|d| d.root.clone()).collect();
                (
                    format_system_copy_plain(
                        sys_res,
                        self.system.use_exact,
                        self.rounding_mode,
                        &self.decimal_separator,
                        self.allow_denom_radicals,
                    ),
                    format_system_copy_latex(
                        &eq_slots,
                        sys_res,
                        self.system.use_exact,
                        self.rounding_mode,
                        self.allow_denom_radicals,
                    ),
                    format_system_copy_typst(
                        &eq_slots,
                        sys_res,
                        self.system.use_exact,
                        self.rounding_mode,
                        self.allow_denom_radicals,
                    ),
                )
            }),
            "history" => val
                .get("index")
                .and_then(|v| v.as_usize())
                .and_then(|idx| self.history.get(idx))
                .map(|entry| {
                    format_entry(entry, self.default_format_mode(), !self.prefer_decimals)
                }),
            _ => {
                if self.view_mode == ViewMode::ResultView {
                    self.history.get(self.history_index).map(|entry| {
                        format_entry(
                            entry,
                            self.format_mode,
                            self.format_mode == FormatMode::Fraction,
                        )
                    })
                } else {
                    None
                }
            }
        };

        let Some((plain, latex, typst)) = result_opt else {
            return err_resp();
        };
        let mut w = JsonWriter::with_capacity(plain.len() + latex.len() + typst.len() + 96);
        w.obj(|w, f| {
            w.field_bool("ok", true, f);
            w.field_str("plain", &plain, f);
            w.field_str("latex", &latex, f);
            w.field_str("typst", &typst, f);
        });
        w.into_string()
    }

    fn render_constants_json(&self) -> String {
        let mut w = JsonWriter::with_capacity(6144);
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
                    let display_val_unit = if c.unit.is_empty() || val_str.ends_with(c.unit) {
                        val_str.clone()
                    } else {
                        format!("{} {}", val_str, c.unit)
                    };
                    let haystack = ascii_fold_lower(&format!(
                        "{} {} {}{} {} {} {}",
                        c.number,
                        c.symbol,
                        c.text,
                        c.sub,
                        c.ascii_alias,
                        c.spanish_name,
                        display_val_unit
                    ));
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
                        w.field_str("displayValueAndUnit", &display_val_unit, fc);
                        w.field_str("searchHaystack", &haystack, fc);
                    });
                }
            });
        });
        w.into_string()
    }

    fn nodes_contain_var(nodes: &[Node], target: VarKind) -> bool {
        nodes.iter().any(|n| match n {
            Node::Var(v) => *v == target,
            Node::Frac { num, den } => {
                Self::nodes_contain_var(&num.nodes, target)
                    || Self::nodes_contain_var(&den.nodes, target)
            }
            Node::Sqrt { body } | Node::Abs { body } => {
                Self::nodes_contain_var(&body.nodes, target)
            }
            Node::NthRoot { index, body } => {
                Self::nodes_contain_var(&index.nodes, target)
                    || Self::nodes_contain_var(&body.nodes, target)
            }
            Node::Pow { base, exp } => {
                Self::nodes_contain_var(&base.nodes, target)
                    || Self::nodes_contain_var(&exp.nodes, target)
            }
            Node::Pow10 { exp } => Self::nodes_contain_var(&exp.nodes, target),
            Node::LogN { base, arg } => {
                Self::nodes_contain_var(&base.nodes, target)
                    || Self::nodes_contain_var(&arg.nodes, target)
            }
            Node::Deriv { expr, at } => {
                Self::nodes_contain_var(&expr.nodes, target)
                    || Self::nodes_contain_var(&at.nodes, target)
            }
            Node::Integ { expr, lower, upper }
            | Node::Sum { expr, lower, upper }
            | Node::Prod { expr, lower, upper } => {
                Self::nodes_contain_var(&expr.nodes, target)
                    || Self::nodes_contain_var(&lower.nodes, target)
                    || Self::nodes_contain_var(&upper.nodes, target)
            }
            _ => false,
        })
    }

    #[allow(clippy::type_complexity)]
    fn resolve_table_target(
        &self,
    ) -> Result<(Expr, Option<Expr>, bool, String, String, Vec<Node>), &'static str> {
        let target_slot: Option<&Slot> = if self.system.active {
            self.system
                .equations
                .get(self.system.active_eq)
                .map(|d| &d.root)
        } else if self.view_mode == ViewMode::ResultView {
            self.history.get(self.history_index).and_then(|e| match &e.kind {
                HistoryKind::Numeric { .. } | HistoryKind::Equation { .. } => Some(&e.input),
                HistoryKind::System { equations, .. } => equations.first(),
            })
        } else {
            Some(&self.doc.root)
        };

        let Some(slot) = target_slot else {
            return Err("Introduce una expresión o función de x");
        };

        let mut nodes = slot.nodes.as_slice();
        while matches!(nodes.last(), Some(Node::Sto(_))) {
            nodes = &nodes[..nodes.len() - 1];
        }
        if nodes.is_empty() {
            return Err("Introduce una expresión o función de x");
        }

        let eq_positions: Vec<usize> = nodes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| if matches!(n, Node::Eq) { Some(i) } else { None })
            .collect();

        if eq_positions.is_empty() {
            let e = compile_nodes(nodes, 0).map_err(|e| e.message_es())?;
            Ok((e, None, false, String::new(), String::new(), nodes.to_vec()))
        } else if eq_positions.len() == 1 {
            let eq_pos = eq_positions[0];
            let lhs_nodes = &nodes[..eq_pos];
            let rhs_nodes = &nodes[eq_pos + 1..];
            if matches!(lhs_nodes, [Node::Var(VarKind::Y)])
                && !rhs_nodes.is_empty()
                && !Self::nodes_contain_var(rhs_nodes, VarKind::Y)
            {
                let e = compile_nodes(rhs_nodes, 0).map_err(|e| e.message_es())?;
                Ok((
                    e,
                    None,
                    false,
                    String::new(),
                    String::new(),
                    rhs_nodes.to_vec(),
                ))
            } else if matches!(rhs_nodes, [Node::Var(VarKind::Y)])
                && !lhs_nodes.is_empty()
                && !Self::nodes_contain_var(lhs_nodes, VarKind::Y)
            {
                let e = compile_nodes(lhs_nodes, 0).map_err(|e| e.message_es())?;
                Ok((
                    e,
                    None,
                    false,
                    String::new(),
                    String::new(),
                    lhs_nodes.to_vec(),
                ))
            } else {
                let lhs = compile_nodes(lhs_nodes, 0).map_err(|e| e.message_es())?;
                let rhs = compile_nodes(rhs_nodes, 0).map_err(|e| e.message_es())?;
                Ok((
                    lhs,
                    Some(rhs),
                    true,
                    nodes_to_plain_label(lhs_nodes),
                    nodes_to_plain_label(rhs_nodes),
                    nodes.to_vec(),
                ))
            }
        } else {
            Err("La expresión tiene más de un signo =")
        }
    }

    fn eval_real_in_env(
        expr: &Expr,
        env: &EvalEnv<'_>,
        x: f64,
    ) -> Result<Option<f64>, MathError> {
        match eval_expr(expr, env, Some(Complex::real(x))) {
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
    }

    fn parse_range_param(
        &self,
        val: &JsonValue,
        expr_key: &str,
        num_key: &str,
        default: f64,
        env: &EvalEnv<'_>,
    ) -> Result<f64, String> {
        if let Some(raw) = val.get(expr_key).and_then(|v| v.as_str()) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                let norm = trimmed.replace(['−', '–'], "-");
                let decimal_norm = if self.decimal_separator == ","
                    || (norm.contains(',') && !norm.contains('('))
                {
                    norm.replace(',', ".")
                } else {
                    norm.clone()
                };
                if let Ok(v) = decimal_norm.parse::<f64>() {
                    if v.is_finite() {
                        return Ok(v);
                    }
                    return Err("Rango o paso inválido".to_string());
                }
                let (parsed, _) = crate::paste::parse_clipboard_text(&decimal_norm)
                    .map_err(|_| "Rango o paso inválido".to_string())?;
                let crate::paste::ParsedPaste::Single(slot) = parsed else {
                    return Err("Rango o paso inválido".to_string());
                };
                if slot.nodes.iter().any(|n| matches!(n, Node::Eq)) {
                    return Err("Rango o paso inválido".to_string());
                }
                let expr = compile_nodes(&slot.nodes, 0)
                    .map_err(|e| e.message_es().to_string())?;
                match eval_expr(&expr, env, None) {
                    Ok(c) => {
                        let clean = c.clean_tiny();
                        if clean.is_finite() && clean.im == 0.0 {
                            return Ok(clean.re);
                        }
                        return Err("Rango o paso inválido".to_string());
                    }
                    Err(MathError::Timeout) => {
                        return Err(MathError::Timeout.message_es().to_string());
                    }
                    Err(_) => return Err("Rango o paso inválido".to_string()),
                }
            }
        }
        Ok(val.get(num_key).and_then(|v| v.as_f64()).unwrap_or(default))
    }

    fn refine_bracket_root<F>(
        mut a: f64,
        mut fa: f64,
        mut b: f64,
        mut fb: f64,
        x_span: f64,
        mut eval_f: F,
    ) -> Result<Option<f64>, MathError>
    where
        F: FnMut(f64) -> Result<Option<f64>, MathError>,
    {
        if !fa.is_finite() || !fb.is_finite() || fa * fb >= 0.0 {
            return Ok(None);
        }
        let init_min = fa.abs().min(fb.abs());
        let init_max = fa.abs().max(fb.abs());
        let x_tol = 1e-12 * x_span.max(a.abs()).max(b.abs()).max(1.0);
        let mut converged = false;

        for _ in 0..50 {
            let mid = 0.5 * (a + b);
            if !mid.is_finite() || mid == a || mid == b {
                converged = (b - a).abs() <= x_tol;
                break;
            }
            match eval_f(mid)? {
                Some(fm) => {
                    if fm == 0.0 || (b - a).abs() <= x_tol {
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
                None => return Ok(None),
            }
        }

        let mid = 0.5 * (a + b);
        let mut best_f = fa.abs().min(fb.abs());
        if a != b {
            match eval_f(mid)? {
                Some(fm) => best_f = best_f.min(fm.abs()),
                None => return Ok(None),
            }
        }
        if best_f == 0.0 {
            return Ok(Some(mid));
        }
        let pole_guard = init_max.clamp(1e-3, 1.0);
        let shrunk = best_f <= init_min * 0.01 || best_f <= 1e-9;
        if (converged || best_f < 1e-5 * pole_guard) && best_f < 1e-4 && shrunk {
            Ok(Some(mid))
        } else {
            Ok(None)
        }
    }

    fn compute_robust_y_range(raw_ys: &[f64]) -> (f64, f64) {
        if raw_ys.is_empty() {
            return (-5.0, 5.0);
        }
        let mut ys: Vec<f64> = raw_ys.iter().copied().filter(|y| y.is_finite()).collect();
        if ys.is_empty() {
            return (-5.0, 5.0);
        }
        ys.sort_by(|a, b| a.total_cmp(b));

        let (mut lo, mut hi) = if ys.len() >= 8 {
            let q1 = ys[ys.len() / 4];
            let q3 = ys[(ys.len() * 3) / 4];
            let iqr = (q3 - q1).max(0.0);
            if iqr > 0.0 {
                let lo_fence = q1 - 3.0 * iqr;
                let hi_fence = q3 + 3.0 * iqr;
                let mut f_lo = ys[0];
                let mut f_hi = ys[ys.len() - 1];
                let mut count = 0usize;
                for &v in &ys {
                    if v >= lo_fence && v <= hi_fence {
                        if count == 0 {
                            f_lo = v;
                        }
                        f_hi = v;
                        count += 1;
                    }
                }
                if count * 2 >= ys.len() {
                    (f_lo, f_hi)
                } else {
                    let trim = ((ys.len() as f64 * 0.03) as usize).min((ys.len() - 1) / 3);
                    (ys[trim], ys[ys.len() - 1 - trim])
                }
            } else {
                let trim = ((ys.len() as f64 * 0.03) as usize).min((ys.len() - 1) / 3);
                (ys[trim], ys[ys.len() - 1 - trim])
            }
        } else {
            (ys[0], ys[ys.len() - 1])
        };

        if !lo.is_finite() || !hi.is_finite() {
            return (-5.0, 5.0);
        }
        let span = hi - lo;
        let mag = hi.abs().max(lo.abs());
        if span <= 1e-12 * mag.max(1e-12) {
            let pad = if mag < 1e-12 { 2.5 } else { mag * 0.5 };
            lo -= pad;
            hi += pad;
        } else {
            let pad = span * 0.16;
            lo -= pad;
            hi += pad;
        }

        let s = hi - lo;
        if lo > 0.0 && lo < s * 0.35 {
            lo = -0.1 * s;
        }
        if hi < 0.0 && -hi < s * 0.35 {
            hi = 0.1 * s;
        }
        if lo.is_finite() && hi.is_finite() && hi > lo {
            (lo, hi)
        } else {
            (-5.0, 5.0)
        }
    }

    fn eval_point_json(&self, val: &JsonValue) -> String {
        let err_json = |msg: &str, x: f64| -> String {
            let mut w = JsonWriter::with_capacity(192);
            w.obj(|w, first| {
                w.field_bool("ok", false, first);
                w.field_str("error", msg, first);
                w.field_f64("x", if x.is_finite() { x } else { 0.0 }, first);
                w.field_f64("y", 0.0, first);
                w.field_f64("y2", 0.0, first);
                w.field_bool("valid", false, first);
                w.field_bool("valid2", false, first);
                w.field_str("xLabel", "", first);
                w.field_str("yLabel", "", first);
                w.field_str("y2Label", "", first);
            });
            w.into_string()
        };

        let Some(x) = val.get("x").and_then(|v| v.as_f64()).filter(|x| x.is_finite()) else {
            return err_json("Coordenada x inválida", 0.0);
        };
        let (lhs_expr, rhs_expr, _is_eq, _lhs_lbl, _rhs_lbl, _nodes) =
            match self.resolve_table_target() {
                Ok(t) => t,
                Err(msg) => return err_json(msg, x),
            };
        let env = EvalEnv {
            vars: &self.vars,
            angle_mode: self.angle_mode,
            cmplx_mode: false,
            cancel_epoch: self
                .cancel_epoch
                .as_deref()
                .map(|c| (c, self.active_cancel_epoch)),
        };

        let fmt = |v: f64| -> String {
            format_complex(
                Complex::real(v),
                FormatMode::Decimal,
                self.rounding_mode,
                &self.decimal_separator,
            )
            .copy_text
        };

        let (y, valid, y_label) = match Self::eval_real_in_env(&lhs_expr, &env, x) {
            Ok(Some(v)) => (v, true, fmt(v)),
            Ok(None) => (0.0, false, "Indef.".to_string()),
            Err(e) => return err_json(e.message_es(), x),
        };
        let (y2, valid2, y2_label) = if let Some(ref r_expr) = rhs_expr {
            match Self::eval_real_in_env(r_expr, &env, x) {
                Ok(Some(v)) => (v, true, fmt(v)),
                Ok(None) => (0.0, false, "Indef.".to_string()),
                Err(e) => return err_json(e.message_es(), x),
            }
        } else {
            (0.0, false, String::new())
        };
        let x_label = fmt(x);

        let mut w = JsonWriter::with_capacity(256);
        w.obj(|w, first| {
            w.field_bool("ok", true, first);
            w.field_str("error", "", first);
            w.field_f64("x", x, first);
            w.field_f64("y", y, first);
            w.field_f64("y2", y2, first);
            w.field_bool("valid", valid, first);
            w.field_bool("valid2", valid2, first);
            w.field_str("xLabel", &x_label, first);
            w.field_str("yLabel", &y_label, first);
            w.field_str("y2Label", &y2_label, first);
        });
        w.into_string()
    }

    fn eval_table_json(&self, val: &JsonValue) -> String {
        let mode = val.get("mode").and_then(|v| v.as_str()).unwrap_or("both");
        let do_table = mode == "both" || mode == "table";
        let do_graph = mode == "both" || mode == "graph";

        let raw_plot_points = val
            .get("plotPoints")
            .and_then(|v| v.as_usize())
            .unwrap_or(301)
            .clamp(17, MAX_PLOT_POINTS);
        let plot_points = if raw_plot_points.is_multiple_of(2) {
            if raw_plot_points < MAX_PLOT_POINTS {
                raw_plot_points + 1
            } else {
                raw_plot_points - 1
            }
        } else {
            raw_plot_points
        };

        let err_json = |msg: &str| -> String {
            let mut w = JsonWriter::with_capacity(256);
            w.obj(|w, first| {
                w.field_bool("ok", false, first);
                w.field_str("error", msg, first);
                w.field_bool("isEquation", false, first);
                w.field_str("lhsLabel", "", first);
                w.field_str("rhsLabel", "", first);
                w.field_str("solutionNote", "", first);
                w.field_bool("tableTruncated", false, first);
                w.field_f64("suggestedYMin", -5.0, first);
                w.field_f64("suggestedYMax", 5.0, first);
                w.push_key("yIntercept", first);
                w.push_raw("null");
                w.push_key("extrema", first);
                w.arr(|_| {});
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

        let env = EvalEnv {
            vars: &self.vars,
            angle_mode: self.angle_mode,
            cmplx_mode: false,
            cancel_epoch: self
                .cancel_epoch
                .as_deref()
                .map(|c| (c, self.active_cancel_epoch)),
        };

        let start = match self.parse_range_param(val, "startExpr", "start", -5.0, &env) {
            Ok(v) => v,
            Err(msg) => return err_json(&msg),
        };
        let end = match self.parse_range_param(val, "endExpr", "end", 5.0, &env) {
            Ok(v) => v,
            Err(msg) => return err_json(&msg),
        };
        let step = match self.parse_range_param(val, "stepExpr", "step", 1.0, &env) {
            Ok(v) => v,
            Err(msg) => return err_json(&msg),
        };

        let span = end - start;
        if !start.is_finite()
            || !end.is_finite()
            || !step.is_finite()
            || !span.is_finite()
            || start >= end
            || step <= 0.0
        {
            return err_json("Rango o paso inválido");
        }

        let (lhs_expr, rhs_expr, is_equation, lhs_label, rhs_label, nodes) =
            match self.resolve_table_target() {
                Ok(t) => t,
                Err(msg) => return err_json(msg),
            };

        let fmt_dec = |v: f64| -> String {
            format_complex(
                Complex::real(v),
                FormatMode::Decimal,
                self.rounding_mode,
                &self.decimal_separator,
            )
            .copy_text
        };

        // 1. Evaluate table rows (capped at MAX_TABLE_ROWS, zero-progress guard)
        struct TableRowData {
            x: f64,
            y: f64,
            valid: bool,
            x_str: String,
            y_str: String,
            y2: f64,
            valid2: bool,
            y2_str: String,
            is_eq_match: bool,
        }
        let mut table_rows: Vec<TableRowData> = Vec::new();
        let mut table_truncated = false;
        if do_table {
            let mut prev_x: Option<f64> = None;
            for i in 0..MAX_TABLE_ROWS {
                if env.is_cancelled() {
                    return err_json(MathError::Timeout.message_es());
                }
                let mut x = start + (i as f64) * step;
                if !x.is_finite() || x > end + 1e-9 * step {
                    break;
                }
                if x > end {
                    x = end;
                }
                if x.abs() < 1e-12 * step {
                    x = 0.0;
                }
                if let Some(px) = prev_x {
                    if x <= px {
                        table_truncated = true;
                        break;
                    }
                }
                prev_x = Some(x);

                let x_str = fmt_dec(x);
                let (y1, valid1, y1_str) = match Self::eval_real_in_env(&lhs_expr, &env, x) {
                    Ok(Some(y)) => (y, true, fmt_dec(y)),
                    Ok(None) => (0.0, false, "Indef.".to_string()),
                    Err(e) => return err_json(e.message_es()),
                };

                let (y2, valid2, y2_str) = if let Some(ref r_expr) = rhs_expr {
                    match Self::eval_real_in_env(r_expr, &env, x) {
                        Ok(Some(y)) => (y, true, fmt_dec(y)),
                        Ok(None) => (0.0, false, "Indef.".to_string()),
                        Err(e) => return err_json(e.message_es()),
                    }
                } else {
                    (0.0, false, String::new())
                };

                let is_eq_match = is_equation
                    && valid1
                    && valid2
                    && (y1 - y2).abs() <= 1e-6 * y1.abs().max(y2.abs()).max(1.0);

                table_rows.push(TableRowData {
                    x,
                    y: y1,
                    valid: valid1,
                    x_str,
                    y_str: y1_str,
                    y2,
                    valid2,
                    y2_str,
                    is_eq_match,
                });

                if i + 1 == MAX_TABLE_ROWS {
                    let next_x = start + ((i + 1) as f64) * step;
                    if next_x.is_finite() && next_x <= end + 1e-9 * step && next_x > x {
                        table_truncated = true;
                    }
                }
            }
        }

        // 2 & 3. Graph analysis (equation vertical lines, or adaptive curve, roots, yIntercept, extrema)
        #[derive(Clone, Copy)]
        struct CurvePoint {
            x: f64,
            y: f64,
            valid: bool,
            break_before: bool,
        }
        struct ExtremaData {
            x: f64,
            y: f64,
            kind: &'static str,
            label: String,
        }

        let mut curve: Vec<CurvePoint> = Vec::new();
        let mut roots: Vec<f64> = Vec::new();
        let mut solution_lines: Vec<(f64, String)> = Vec::new();
        let mut solution_note = String::new();
        let mut suggested_y_min = -5.0;
        let mut suggested_y_max = 5.0;
        let mut y_intercept: Option<(f64, f64, String)> = None;
        let mut extrema: Vec<ExtremaData> = Vec::new();

        if do_graph {
            let dedup_tol = span * 1e-3;
            let zero_snap = 1e-12 * span.max(1.0);
            let dx = span / ((plot_points - 1) as f64);

            if let Some(ref r_expr) = rhs_expr {
                let mut is_identity = false;
                let mut had_complex = false;

                match solve_equation(&Slot::from_nodes(nodes), &env) {
                    Err(MathError::Timeout) => return err_json(MathError::Timeout.message_es()),
                    Ok(sol) => {
                        is_identity = sol.status == crate::solver::EquationStatus::Identity;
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
                        let Some(yl) = Self::eval_real_in_env(&lhs_expr, &env, x)? else {
                            return Ok(None);
                        };
                        let Some(yr) = Self::eval_real_in_env(r_expr, &env, x)? else {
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
                        let tol = dedup_tol.max(1e-5 * sx.abs().max(1.0));
                        if !lines.iter().any(|(old, _)| (old - sx).abs() <= tol) {
                            lines.push((sx, fmt_dec(sx)));
                        }
                    };

                    let mut samples: Vec<(f64, Option<f64>)> = Vec::with_capacity(plot_points);
                    for i in 0..plot_points {
                        if env.is_cancelled() {
                            return err_json(MathError::Timeout.message_es());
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
                        samples.push((x, cur_d));
                    }

                    for i in 0..samples.len() {
                        if env.is_cancelled() || solution_lines.len() >= MAX_TABLE_ROOTS {
                            break;
                        }
                        let (x0, d0_opt) = samples[i];
                        let Some(d0) = d0_opt else { continue };
                        if d0.abs() <= 1e-9 {
                            let prev_abs = if i > 0 { samples[i - 1].1.map(|v| v.abs()) } else { None };
                            let next_abs = if i + 1 < samples.len() { samples[i + 1].1.map(|v| v.abs()) } else { None };
                            let is_touch = if d0 == 0.0 {
                                prev_abs.is_some_and(|v| v > 0.0) || next_abs.is_some_and(|v| v > 0.0)
                            } else {
                                prev_abs.is_some_and(|v| v >= d0.abs()) && next_abs.is_some_and(|v| v >= d0.abs())
                            };
                            if is_touch {
                                push_visible_sol(x0, &mut solution_lines);
                            }
                        } else if i + 1 < samples.len() {
                            let (x1, d1_opt) = samples[i + 1];
                            if let Some(d1) = d1_opt {
                                if d0 * d1 < 0.0 {
                                    match Self::refine_bracket_root(x0, d0, x1, d1, span, &diff_at) {
                                        Ok(Some(rx)) => push_visible_sol(rx, &mut solution_lines),
                                        Ok(None) => {}
                                        Err(e) => return err_json(e.message_es()),
                                    }
                                }
                            }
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
                // Build odd grid including exact 0.0 when viewport straddles y-axis
                let mut xs: Vec<f64> = Vec::with_capacity(plot_points);
                for i in 0..plot_points {
                    let x = if i + 1 == plot_points {
                        end
                    } else {
                        start + (i as f64) * dx
                    };
                    xs.push(x);
                }
                if start < 0.0 && end > 0.0 && xs.len() >= 3 {
                    let mut best_idx = 1usize;
                    let mut best_abs = xs[1].abs();
                    for (i, &x) in xs.iter().enumerate().take(xs.len() - 1).skip(1) {
                        if x.abs() < best_abs {
                            best_abs = x.abs();
                            best_idx = i;
                        }
                    }
                    xs[best_idx] = 0.0;
                }

                let mut base_curve: Vec<CurvePoint> = Vec::with_capacity(xs.len());
                let mut valid_ys: Vec<f64> = Vec::with_capacity(xs.len());
                for x in xs {
                    if env.is_cancelled() {
                        return err_json(MathError::Timeout.message_es());
                    }
                    match Self::eval_real_in_env(&lhs_expr, &env, x) {
                        Ok(Some(y)) => {
                            valid_ys.push(y);
                            base_curve.push(CurvePoint {
                                x,
                                y,
                                valid: true,
                                break_before: false,
                            });
                        }
                        Ok(None) => base_curve.push(CurvePoint {
                            x,
                            y: 0.0,
                            valid: false,
                            break_before: true,
                        }),
                        Err(e) => return err_json(e.message_es()),
                    }
                }

                let (s_ymin, s_ymax) = Self::compute_robust_y_range(&valid_ys);
                suggested_y_min = s_ymin;
                suggested_y_max = s_ymax;
                let y_span = (s_ymax - s_ymin).max(1e-12);
                let jump_thresh = y_span * 1.5;

                // Exact y-intercept when 0 ∈ [start, end]
                if start <= 0.0 && end >= 0.0 {
                    match Self::eval_real_in_env(&lhs_expr, &env, 0.0) {
                        Ok(Some(y0)) => y_intercept = Some((0.0, y0, fmt_dec(y0))),
                        Ok(None) => {}
                        Err(e) => return err_json(e.message_es()),
                    }
                }

                // Roots on base curve (with 50-iter refined bracket and asymptotic false-root guard)
                let push_root = |roots: &mut Vec<f64>, r: f64| {
                    if roots.len() >= MAX_TABLE_ROOTS || !r.is_finite() {
                        return;
                    }
                    let snapped = if r.abs() < zero_snap { 0.0 } else { r };
                    if !roots.iter().any(|&old| (old - snapped).abs() <= dedup_tol) {
                        roots.push(snapped);
                    }
                };

                let eval_lhs = |x: f64| Self::eval_real_in_env(&lhs_expr, &env, x);
                for i in 0..base_curve.len() {
                    if env.is_cancelled() || roots.len() >= MAX_TABLE_ROOTS {
                        break;
                    }
                    let p0 = base_curve[i];
                    if !p0.valid {
                        continue;
                    }
                    if p0.y.abs() <= 1e-9 {
                        let prev_abs = if i > 0 && base_curve[i - 1].valid {
                            Some(base_curve[i - 1].y.abs())
                        } else {
                            None
                        };
                        let next_abs = if i + 1 < base_curve.len() && base_curve[i + 1].valid {
                            Some(base_curve[i + 1].y.abs())
                        } else {
                            None
                        };
                        let is_real_zero = if p0.y == 0.0 {
                            prev_abs.is_some_and(|v| v > 1e-12)
                                || next_abs.is_some_and(|v| v > 1e-12)
                        } else {
                            // Reject strictly decaying asymptotic tails like e^(-x)
                            let prev_larger = prev_abs.is_some_and(|v| v >= p0.y.abs() * 1.05);
                            let next_larger = next_abs.is_some_and(|v| v >= p0.y.abs() * 1.05);
                            prev_larger && next_larger
                        };
                        if is_real_zero {
                            push_root(&mut roots, p0.x);
                            continue;
                        }
                    }
                    if i + 1 < base_curve.len() {
                        let p1 = base_curve[i + 1];
                        if p1.valid && p0.y * p1.y < 0.0 {
                            match Self::refine_bracket_root(p0.x, p0.y, p1.x, p1.y, span, eval_lhs) {
                                Ok(Some(r)) => push_root(&mut roots, r),
                                Ok(None) => {}
                                Err(e) => return err_json(e.message_es()),
                            }
                        }
                    }
                }

                // Golden-section local extrema (max 12) skipping asymptotes/jumps
                if base_curve.len() >= 3 {
                    let phi_inv = 0.618_033_988_749_894_9_f64;
                    for i in 1..(base_curve.len() - 1) {
                        if env.is_cancelled() || extrema.len() >= 12 {
                            break;
                        }
                        let p0 = base_curve[i - 1];
                        let p1 = base_curve[i];
                        let p2 = base_curve[i + 1];
                        if !p0.valid || !p1.valid || !p2.valid {
                            continue;
                        }
                        if (p1.y - p0.y).abs() > jump_thresh || (p2.y - p1.y).abs() > jump_thresh {
                            continue;
                        }
                        let is_max = p1.y > p0.y
                            && p1.y >= p2.y
                            && (p1.y > p0.y + 1e-10 * y_span || p1.y > p2.y + 1e-10 * y_span);
                        let is_min = p1.y < p0.y
                            && p1.y <= p2.y
                            && (p1.y < p0.y - 1e-10 * y_span || p1.y < p2.y - 1e-10 * y_span);
                        if !is_max && !is_min {
                            continue;
                        }

                        let mut a = p0.x;
                        let mut b = p2.x;
                        let mut c = b - phi_inv * (b - a);
                        let mut d = a + phi_inv * (b - a);
                        let mut fc = match Self::eval_real_in_env(&lhs_expr, &env, c) {
                            Ok(v) => v,
                            Err(e) => return err_json(e.message_es()),
                        };
                        let mut fd = match Self::eval_real_in_env(&lhs_expr, &env, d) {
                            Ok(v) => v,
                            Err(e) => return err_json(e.message_es()),
                        };
                        let mut ok = fc.is_some() && fd.is_some();
                        if ok {
                            for _ in 0..30 {
                                if env.is_cancelled() {
                                    return err_json(MathError::Timeout.message_es());
                                }
                                let (Some(yc), Some(yd)) = (fc, fd) else {
                                    ok = false;
                                    break;
                                };
                                let pick_left = if is_max { yc >= yd } else { yc <= yd };
                                if pick_left {
                                    b = d;
                                    d = c;
                                    fd = fc;
                                    c = b - phi_inv * (b - a);
                                    fc = match Self::eval_real_in_env(&lhs_expr, &env, c) {
                                        Ok(v) => v,
                                        Err(e) => return err_json(e.message_es()),
                                    };
                                } else {
                                    a = c;
                                    c = d;
                                    fc = fd;
                                    d = a + phi_inv * (b - a);
                                    fd = match Self::eval_real_in_env(&lhs_expr, &env, d) {
                                        Ok(v) => v,
                                        Err(e) => return err_json(e.message_es()),
                                    };
                                }
                                if fc.is_none() || fd.is_none() {
                                    ok = false;
                                    break;
                                }
                                if (b - a).abs() <= 1e-10 * span.max(1.0) {
                                    break;
                                }
                            }
                        }
                        let (ex, ey) = if ok {
                            let mx = 0.5 * (a + b);
                            match Self::eval_real_in_env(&lhs_expr, &env, mx) {
                                Ok(Some(my)) => (mx, my),
                                Ok(None) => continue,
                                Err(e) => return err_json(e.message_es()),
                            }
                        } else {
                            (p1.x, p1.y)
                        };
                        let valid_ext = if is_max {
                            ey > p0.y && ey > p2.y && (ey - p1.y).abs() <= y_span * 2.0
                        } else {
                            ey < p0.y && ey < p2.y && (ey - p1.y).abs() <= y_span * 2.0
                        };
                        let inside_bounds = ex > p0.x + 1e-12 * span && ex < p2.x - 1e-12 * span;
                        if valid_ext
                            && inside_bounds
                            && ey.is_finite()
                            && !extrema.iter().any(|e| (e.x - ex).abs() <= dedup_tol)
                        {
                            let sx = if ex.abs() < zero_snap { 0.0 } else { ex };
                            let sy = if ey.abs() < 1e-12 * y_span { 0.0 } else { ey };
                            extrema.push(ExtremaData {
                                x: sx,
                                y: sy,
                                kind: if is_max { "max" } else { "min" },
                                label: fmt_dec(sy),
                            });
                        }
                    }
                }

                // Adaptive pole/jump subdivision setting breakBefore
                const MAX_ADAPTIVE_POINTS: usize = 240;
                let mut adaptive_budget = MAX_ADAPTIVE_POINTS;
                curve.reserve(base_curve.len() + 64);

                #[allow(clippy::too_many_arguments)]
                fn subdivide_segment(
                    engine_lhs: &Expr,
                    env: &EvalEnv<'_>,
                    a: CurvePoint,
                    b: CurvePoint,
                    depth: u8,
                    jump_thresh: f64,
                    spike_lim: f64,
                    budget: &mut usize,
                    out: &mut Vec<CurvePoint>,
                ) -> Result<(), MathError> {
                    if env.is_cancelled() {
                        return Err(MathError::Timeout);
                    }
                    if !a.valid || !b.valid {
                        out.push(CurvePoint {
                            x: b.x,
                            y: b.y,
                            valid: b.valid,
                            break_before: true,
                        });
                        return Ok(());
                    }
                    let dy = (b.y - a.y).abs();
                    if dy <= jump_thresh {
                        out.push(CurvePoint {
                            x: b.x,
                            y: b.y,
                            valid: true,
                            break_before: false,
                        });
                        return Ok(());
                    }
                    if depth >= 4 || *budget == 0 {
                        // Still jumping sharply after subdivision -> pole / jump discontinuity
                        let is_break = dy > jump_thresh * 1.4
                            || a.y.abs() > spike_lim
                            || b.y.abs() > spike_lim;
                        out.push(CurvePoint {
                            x: b.x,
                            y: b.y,
                            valid: true,
                            break_before: is_break,
                        });
                        return Ok(());
                    }
                    let mid_x = 0.5 * (a.x + b.x);
                    if mid_x == a.x || mid_x == b.x {
                        out.push(CurvePoint {
                            x: b.x,
                            y: b.y,
                            valid: true,
                            break_before: true,
                        });
                        return Ok(());
                    }
                    *budget -= 1;
                    let mid_pt = match CalculatorEngine::eval_real_in_env(engine_lhs, env, mid_x)? {
                        Some(my) => CurvePoint {
                            x: mid_x,
                            y: my,
                            valid: true,
                            break_before: false,
                        },
                        None => CurvePoint {
                            x: mid_x,
                            y: 0.0,
                            valid: false,
                            break_before: true,
                        },
                    };
                    if mid_pt.valid && mid_pt.y.abs() > spike_lim && (a.y * b.y < 0.0) {
                        out.push(CurvePoint {
                            x: b.x,
                            y: b.y,
                            valid: true,
                            break_before: true,
                        });
                        return Ok(());
                    }
                    subdivide_segment(
                        engine_lhs,
                        env,
                        a,
                        mid_pt,
                        depth + 1,
                        jump_thresh,
                        spike_lim,
                        budget,
                        out,
                    )?;
                    subdivide_segment(
                        engine_lhs,
                        env,
                        mid_pt,
                        b,
                        depth + 1,
                        jump_thresh,
                        spike_lim,
                        budget,
                        out,
                    )?;
                    Ok(())
                }

                let spike_lim = y_span * 100.0 + s_ymax.abs().max(s_ymin.abs()) * 10.0;
                if let Some(&first_pt) = base_curve.first() {
                    curve.push(CurvePoint {
                        x: first_pt.x,
                        y: first_pt.y,
                        valid: first_pt.valid,
                        break_before: true,
                    });
                    for pair in base_curve.windows(2) {
                        if let Err(e) = subdivide_segment(
                            &lhs_expr,
                            &env,
                            pair[0],
                            pair[1],
                            0,
                            jump_thresh,
                            spike_lim,
                            &mut adaptive_budget,
                            &mut curve,
                        ) {
                            return err_json(e.message_es());
                        }
                    }
                }
            }
        }

        let mut w = JsonWriter::with_capacity(
            2048 + table_rows.len() * 112 + curve.len() * 48 + solution_lines.len() * 48,
        );
        w.obj(|w, first| {
            w.field_bool("ok", true, first);
            w.field_str("error", "", first);
            w.field_bool("isEquation", is_equation, first);
            w.field_str("lhsLabel", &lhs_label, first);
            w.field_str("rhsLabel", &rhs_label, first);
            w.field_str("solutionNote", &solution_note, first);
            w.field_bool("tableTruncated", table_truncated, first);
            w.field_f64("suggestedYMin", suggested_y_min, first);
            w.field_f64("suggestedYMax", suggested_y_max, first);
            w.push_key("yIntercept", first);
            if let Some((ix, iy, ref lbl)) = y_intercept {
                w.obj(|w, fi| {
                    w.field_f64("x", ix, fi);
                    w.field_f64("y", iy, fi);
                    w.field_str("label", lbl, fi);
                });
            } else {
                w.push_raw("null");
            }
            w.push_key("extrema", first);
            w.arr(|w| {
                for (i, ex) in extrema.iter().enumerate() {
                    if i > 0 {
                        w.push_char(',');
                    }
                    w.obj(|w, fe| {
                        w.field_f64("x", ex.x, fe);
                        w.field_f64("y", ex.y, fe);
                        w.field_str("kind", ex.kind, fe);
                        w.field_str("label", &ex.label, fe);
                    });
                }
            });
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
                        w.field_bool("isEqMatch", row.is_eq_match, fr);
                    });
                }
            });
            w.push_key("curve", first);
            w.arr(|w| {
                for (i, pt) in curve.iter().enumerate() {
                    if i > 0 {
                        w.push_char(',');
                    }
                    w.obj(|w, fp| {
                        w.field_f64("x", pt.x, fp);
                        w.field_f64("y", if pt.valid { pt.y } else { 0.0 }, fp);
                        w.field_bool("valid", pt.valid, fp);
                        w.field_bool("breakBefore", pt.break_before, fp);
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
        if let Some(ref sb) = self.sandbox_snapshot {
            return sb.session.clone();
        }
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
        self.bump_vars_version();
        self.bump_system_version();
        self.last_emitted_history_version = 0;
        self.last_emitted_vars_version = 0;
        self.last_emitted_system_version = 0;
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
        let mut angle_changed = false;
        if let Some(sep) = val.get("decimalSeparator").and_then(|v| v.as_str()) {
            if (sep == "." || sep == ",") && self.decimal_separator != sep {
                self.decimal_separator = sep.to_string();
                fmt_changed = true;
            }
        }
        if let Some(pref) = val.get("preferDecimals").and_then(|v| v.as_bool()) {
            if self.prefer_decimals != pref {
                self.prefer_decimals = pref;
                self.system.use_exact = !pref;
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
                if self.angle_mode != mode {
                    self.angle_mode = mode;
                    angle_changed = true;
                }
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
        if fmt_changed || angle_changed {
            self.bump_vars_version();
            self.bump_system_version();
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
                let moved = self
                    .system
                    .equations
                    .get_mut(self.system.active_eq)
                    .is_some_and(|eq_doc| eq_doc.move_vertical(true));
                if !moved && self.system.active_eq > 0 {
                    self.system.active_eq -= 1;
                }
            }
            "key_dir1" => {
                let moved = self
                    .system
                    .equations
                    .get_mut(self.system.active_eq)
                    .is_some_and(|eq_doc| eq_doc.move_vertical(false));
                if !moved && self.system.active_eq + 1 < self.system.equations.len() {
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
                        if has_eq && (eq_doc.root.has_top_level_eq() || !eq_doc.cursor.path.is_empty()) {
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
                            self.bump_vars_version();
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
                            self.last_toast = Some(format!("Guardado en {}", v.display_str()));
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
                            } else {
                                self.last_toast = Some("Desbordamiento en M".to_string());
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
                            } else {
                                self.last_toast = Some("Desbordamiento en M".to_string());
                            }
                        }
                    }
                }
                self.vars.set_ans(val, exact.clone());
                self.bump_vars_version();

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
        self.bump_vars_version();
    }

    /// Serializes the calculator UI state JSON (with incremental history/vars/system elision when `compact_updates` is active).
    pub fn render_state_json(&mut self) -> String {
        let mut w = JsonWriter::with_capacity(2048);

        let is_error = matches!(self.view_mode, ViewMode::Error(_));
        let error_msg = match self.view_mode {
            ViewMode::Error(e) => e.message_es(),
            _ => "",
        };

        let mut active_solutions: Vec<SolvedRoot> = Vec::new();
        let mut active_solution_note = String::new();
        let mut active_solution_status = "none";
        let mut active_has_complex = false;
        let mut is_fraction_output = false;

        let include_copy = !self.lazy_copy_exports;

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
                        let (copy_latex, copy_typst) = if include_copy {
                            let export_opt = if self.decimal_separator == "." {
                                None
                            } else {
                                Some(format_numeric_result(
                                    *val,
                                    exact.as_ref(),
                                    self.format_mode,
                                    self.angle_mode,
                                    self.rounding_mode,
                                    ".",
                                    true,
                                    self.allow_denom_radicals,
                                ))
                            };
                            let export_out = export_opt.as_ref().unwrap_or(&out);
                            (
                                format_numeric_copy_latex(&entry.input, export_out),
                                format_numeric_copy_typst(&entry.input, export_out),
                            )
                        } else {
                            (String::new(), String::new())
                        };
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
                        let (copy_latex, copy_typst) = if include_copy {
                            (
                                format_equation_copy_latex(
                                    &entry.input,
                                    solutions,
                                    note,
                                    use_exact,
                                    self.rounding_mode,
                                    self.allow_denom_radicals,
                                ),
                                format_equation_copy_typst(
                                    &entry.input,
                                    solutions,
                                    note,
                                    use_exact,
                                    self.rounding_mode,
                                    self.allow_denom_radicals,
                                ),
                            )
                        } else {
                            (String::new(), String::new())
                        };
                        let (st, has_c) = Self::infer_equation_status(solutions, note);
                        active_solution_status = st;
                        active_has_complex = has_c;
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
                        let use_exact = self.format_mode == FormatMode::Fraction;
                        let plain = format_system_copy_plain(
                            output,
                            use_exact,
                            self.rounding_mode,
                            &self.decimal_separator,
                            self.allow_denom_radicals,
                        );
                        let (copy_latex, copy_typst) = if include_copy {
                            (
                                format_system_copy_latex(
                                    equations,
                                    output,
                                    use_exact,
                                    self.rounding_mode,
                                    self.allow_denom_radicals,
                                ),
                                format_system_copy_typst(
                                    equations,
                                    output,
                                    use_exact,
                                    self.rounding_mode,
                                    self.allow_denom_radicals,
                                ),
                            )
                        } else {
                            (String::new(), String::new())
                        };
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
        let skip_vars =
            self.compact_updates && self.vars_version == self.last_emitted_vars_version;
        let skip_system =
            self.compact_updates && self.system_version == self.last_emitted_system_version;

        let serialized_history = if skip_history {
            String::new()
        } else {
            self.export_serialized_history()
        };

        let fix_digits = match self.rounding_mode {
            RoundingMode::Fix(d) => d.clamp(0, 9) as i64,
            _ => -1,
        };
        let rounding_preview = self.format_rounding_preview();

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
            w.field_str("solutionStatus", active_solution_status, first);
            w.field_bool("hasComplexSolutions", active_has_complex, first);

            w.field_bool("variablesUnchanged", skip_vars, first);
            if !skip_vars {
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
                            w.field_str("displayLabel", var.display_str(), fv);
                            w.field_bool("isItalic", matches!(var, VarKind::X | VarKind::Y), fv);
                            w.field_bool("hasValue", self.vars.has_value(var), fv);
                            w.field_str("displayText", &disp.copy_text, fv);
                            w.field_bool("isUserDefined", self.vars.is_defined(var), fv);
                        });
                    }
                });
            }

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
                w.field_i64("fixDigits", fix_digits, f2);
                w.field_str("roundingPreview", &rounding_preview, f2);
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
                                    let (copy_latex, copy_typst) = if include_copy {
                                        let export_opt = if self.decimal_separator == "." {
                                            None
                                        } else {
                                            Some(format_numeric_result(
                                                *val,
                                                exact.as_ref(),
                                                default_fmt,
                                                self.angle_mode,
                                                self.rounding_mode,
                                                ".",
                                                true,
                                                self.allow_denom_radicals,
                                            ))
                                        };
                                        let export_out = export_opt.as_ref().unwrap_or(&out);
                                        (
                                            format_numeric_copy_latex(&entry.input, export_out),
                                            format_numeric_copy_typst(&entry.input, export_out),
                                        )
                                    } else {
                                        (String::new(), String::new())
                                    };
                                    w.push_key("outputSlot", fh);
                                    out.write_slot_json(w);
                                    w.field_str("outputCopyText", &out.copy_text, fh);
                                    w.field_str("outputCopyLatex", &copy_latex, fh);
                                    w.field_str("outputCopyTypst", &copy_typst, fh);
                                    w.field_bool("isEquation", false, fh);
                                    w.field_bool("isSystem", false, fh);
                                    w.field_str("solutionNote", "", fh);
                                    w.field_str("solutionStatus", "none", fh);
                                    w.field_bool("hasComplexSolutions", false, fh);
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
                                    let (copy_latex, copy_typst) = if include_copy {
                                        (
                                            format_equation_copy_latex(
                                                &entry.input,
                                                solutions,
                                                note,
                                                use_exact,
                                                self.rounding_mode,
                                                self.allow_denom_radicals,
                                            ),
                                            format_equation_copy_typst(
                                                &entry.input,
                                                solutions,
                                                note,
                                                use_exact,
                                                self.rounding_mode,
                                                self.allow_denom_radicals,
                                            ),
                                        )
                                    } else {
                                        (String::new(), String::new())
                                    };
                                    let (st, has_c) = Self::infer_equation_status(solutions, note);
                                    w.push_key("outputSlot", fh);
                                    summary.write_slot_json(w);
                                    w.field_str("outputCopyText", &summary.copy_text, fh);
                                    w.field_str("outputCopyLatex", &copy_latex, fh);
                                    w.field_str("outputCopyTypst", &copy_typst, fh);
                                    w.field_bool("isEquation", true, fh);
                                    w.field_bool("isSystem", false, fh);
                                    w.field_str("solutionNote", note, fh);
                                    w.field_str("solutionStatus", st, fh);
                                    w.field_bool("hasComplexSolutions", has_c, fh);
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
                                    let (copy_latex, copy_typst) = if include_copy {
                                        (
                                            format_system_copy_latex(
                                                equations,
                                                output,
                                                use_exact,
                                                self.rounding_mode,
                                                self.allow_denom_radicals,
                                            ),
                                            format_system_copy_typst(
                                                equations,
                                                output,
                                                use_exact,
                                                self.rounding_mode,
                                                self.allow_denom_radicals,
                                            ),
                                        )
                                    } else {
                                        (String::new(), String::new())
                                    };
                                    let summary_out = FormattedOutput::from_nodes(
                                        vec![OutputNode::Text(plain.clone())],
                                        plain.clone(),
                                        false,
                                    );
                                    let has_c = output
                                        .sets
                                        .iter()
                                        .any(|s| s.values.iter().any(|r| r.is_complex));
                                    w.push_key("outputSlot", fh);
                                    summary_out.write_slot_json(w);
                                    w.field_str("outputCopyText", &plain, fh);
                                    w.field_str("outputCopyLatex", &copy_latex, fh);
                                    w.field_str("outputCopyTypst", &copy_typst, fh);
                                    w.field_bool("isEquation", false, fh);
                                    w.field_bool("isSystem", true, fh);
                                    w.field_str("solutionNote", &output.message, fh);
                                    w.field_str("solutionStatus", &output.status, fh);
                                    w.field_bool("hasComplexSolutions", has_c, fh);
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
                                        include_copy,
                                    );
                                }
                            }
                        });
                    }
                });

                w.field_str("serializedHistory", &serialized_history, first);
            }

            // Integrated Unordered Systems Mode state (delta-elided when unchanged)
            w.field_bool("systemUnchanged", skip_system, first);
            if !skip_system {
                w.push_key("system", first);
                w.obj(|w, fs| {
                    w.field_bool("active", self.system.active, fs);
                    w.field_usize("activeEqIndex", self.system.active_eq, fs);
                    w.field_bool("useExact", self.system.use_exact, fs);
                    w.field_bool("canAddEquation", self.system.equations.len() < 4, fs);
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
                            include_copy,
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
            }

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
        if !skip_vars {
            self.last_emitted_vars_version = self.vars_version;
        }
        if !skip_system {
            self.last_emitted_system_version = self.system_version;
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
