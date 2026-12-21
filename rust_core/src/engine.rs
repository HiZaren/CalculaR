//! Stateful Calculator Engine v3.0 orchestrating 2D editing, live preview,
//! numeric/complex evaluation, symbolic & numerical equation solving, linear
//! systems, variables, history, settings, commands, and full UI state JSON emission.

use crate::ast::{
    slot_from_compact_json, write_input_slot_json, write_slot_compact_json, ConstKind, Document,
    FuncKind, Node, OpKind, Slot, StoKind, VarKind,
};
use crate::complex::{AngleMode, Complex, MathError};
use crate::eval::{evaluate_root, EvalEnv, UserVars};
use crate::format::{
    format_complex, format_complex_inline, format_equation_copy_latex, format_equation_copy_typst,
    format_numeric_copy_latex, format_numeric_copy_typst, FormatMode, FormattedOutput,
    RoundingMode,
};
use crate::json::{parse_json, JsonValue, JsonWriter};
use crate::paste::{parse_clipboard_text, ParsedPaste};
use crate::solver::{
    format_equation_summary, solve_equation, solve_linear_system_json, solve_unordered_system,
    SolvedRoot, SymbolicRoot, SystemSolveOutput,
};

pub const MAX_HISTORY: usize = 50;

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
    Numeric(Complex),
    Equation {
        solutions: Vec<SolvedRoot>,
        note: String,
    },
}

#[derive(Clone, Debug)]
pub struct HistoryEntry {
    pub input: Slot,
    pub kind: HistoryKind,
}

impl HistoryEntry {
    pub fn numeric_result(&self) -> Option<Complex> {
        match &self.kind {
            HistoryKind::Numeric(c) => Some(*c),
            HistoryKind::Equation { .. } => None,
        }
    }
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

    // v3.1 Integrated Systems Mode & Paste feedback
    pub system: SystemModeState,
    pub last_paste: Option<PasteFeedback>,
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
            system: SystemModeState::default(),
            last_paste: None,
        }
    }

    fn eval_env(&self) -> EvalEnv<'_> {
        EvalEnv {
            vars: &self.vars,
            angle_mode: self.angle_mode,
            cmplx_mode: self.calc_mode == CalcMode::Cmplx,
        }
    }

    fn default_format_mode(&self) -> FormatMode {
        if self.prefer_decimals {
            FormatMode::Decimal
        } else {
            FormatMode::Fraction
        }
    }

    /// True when top-level expression contains `Node::Eq`, OR (no `Node::Eq`,
    /// expression contains a free `Var(X)` outside `Deriv`/`Integ`, and `!user_x_defined`).
    pub fn is_slot_equation_mode(&self, slot: &Slot) -> bool {
        if slot.is_empty() {
            return false;
        }
        if slot.has_top_level_eq() {
            return true;
        }
        slot.has_free_x() && !self.vars.user_x_defined()
    }

    fn current_storable_value(&self) -> Complex {
        match self.view_mode {
            ViewMode::ResultView => {
                if let Some(entry) = self.history.get(self.history_index) {
                    match &entry.kind {
                        HistoryKind::Numeric(val) => return *val,
                        HistoryKind::Equation { solutions, .. } => {
                            if let Some(first) = solutions.first() {
                                return first.value;
                            }
                        }
                    }
                }
                self.vars.ans
            }
            ViewMode::Edit => {
                if !self.doc.is_empty()
                    && !self.is_slot_equation_mode(&self.doc.root)
                    && !self.doc.root.has_sto()
                {
                    let env = self.eval_env();
                    if let Ok((val, None)) = evaluate_root(&self.doc.root, &env) {
                        return val;
                    }
                }
                self.vars.ans
            }
            ViewMode::Error(_) => self.vars.ans,
        }
    }

    /// Main entry point for keypad events (`nativeHandleKey`).
    pub fn handle_key(&mut self, key_code: &str) -> String {
        self.last_paste = None;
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

        match cmd {
            "get_state" => {}
            "set_settings" => self.apply_settings(&val),
            "select_history" => {
                if let Some(idx) = val.get("index").and_then(|v| v.as_usize()) {
                    let enter_edit = val
                        .get("enterEdit")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    self.system.active = false;
                    self.select_history_entry(idx, enter_edit);
                }
            }
            "clear_history" => {
                self.history.clear();
                self.history_index = 0;
                if self.view_mode == ViewMode::ResultView {
                    self.doc = Document::new();
                    self.view_mode = ViewMode::Edit;
                }
            }
            "export_history" => {
                // serializedHistory is always emitted in render_state_json()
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
                    CalcMode::Cmplx => CalcMode::Comp,
                };
            }
            "toggle_sd" => {
                if self.system.active {
                    if self.system.result.is_some() {
                        self.system.use_exact = !self.system.use_exact;
                    }
                } else if self.view_mode == ViewMode::ResultView {
                    self.toggle_sd();
                }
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
                    self.system.equations.push(Document::new());
                    self.system.active_eq = self.system.equations.len() - 1;
                    self.system.result = None;
                }
            }
            "system_remove_eq" => {
                if self.system.equations.len() > 2 {
                    if let Some(idx) = val.get("index").and_then(|v| v.as_usize()) {
                        if idx < self.system.equations.len() {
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
            "solve_system" => {
                let size = val.get("size").and_then(|v| v.as_usize()).unwrap_or(0);
                let mut matrix = Vec::new();
                if let Some(rows) = val.get("matrix").and_then(|v| v.as_array()) {
                    for row in rows {
                        let mut rvec = Vec::new();
                        if let Some(cells) = row.as_array() {
                            for cell in cells {
                                rvec.push(cell.as_str().unwrap_or("").to_string());
                            }
                        }
                        matrix.push(rvec);
                    }
                }
                let env = self.eval_env();
                return solve_linear_system_json(
                    size,
                    &matrix,
                    &env,
                    self.rounding_mode,
                    &self.decimal_separator,
                );
            }
            "use_solution_as_ans" => {
                if let Some(idx) = val.get("index").and_then(|v| v.as_usize()) {
                    if self.view_mode == ViewMode::ResultView {
                        if let Some(entry) = self.history.get(self.history_index) {
                            if let HistoryKind::Equation { solutions, .. } = &entry.kind {
                                if let Some(sol) = solutions.get(idx) {
                                    self.vars.ans = sol.value;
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
                            let v = self.current_storable_value();
                            self.vars.set(var, v);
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
                    let delta = self.current_storable_value();
                    let next = match op {
                        "add" => self.vars.m.add(delta).ok(),
                        "sub" => self.vars.m.sub(delta).ok(),
                        _ => None,
                    };
                    if let Some(val_m) = next {
                        let cleaned = val_m.clean_tiny();
                        self.vars.m = cleaned;
                        if let Some(idx) = VarKind::M.user_index() {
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
                            if let Some(eq_doc) = self.system.equations.get_mut(self.system.active_eq) {
                                eq_doc.insert_leaf(Node::Var(var));
                                self.system.result = None;
                            }
                        } else {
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
                            if let Some(eq_doc) = self.system.equations.get_mut(self.system.active_eq) {
                                eq_doc.insert_leaf(Node::Const(c));
                                self.system.result = None;
                            }
                        } else {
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
                if !self.system.active && self.view_mode == ViewMode::ResultView && self.is_current_result_numeric() {
                    self.format_mode = match self.format_mode {
                        FormatMode::Eng(lvl) => FormatMode::Eng((lvl + dir).clamp(1, 9)),
                        _ => FormatMode::Eng(4),
                    };
                }
            }
            "toggle_deg_output" => {
                self.shift = false;
                if !self.system.active && self.view_mode == ViewMode::ResultView && self.is_current_result_numeric() {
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

    fn is_current_result_numeric(&self) -> bool {
        self.history
            .get(self.history_index)
            .map(|e| matches!(e.kind, HistoryKind::Numeric(_)))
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
        if let Some(sep) = val.get("decimalSeparator").and_then(|v| v.as_str()) {
            if sep == "." || sep == "," {
                self.decimal_separator = sep.to_string();
            }
        }
        if let Some(pref) = val.get("preferDecimals").and_then(|v| v.as_bool()) {
            if self.prefer_decimals != pref {
                self.prefer_decimals = pref;
                if matches!(self.format_mode, FormatMode::Fraction | FormatMode::Decimal) {
                    self.format_mode = self.default_format_mode();
                }
            }
        }
        if let Some(cm) = val.get("calcMode").and_then(|v| v.as_str()) {
            if let Some(mode) = CalcMode::from_str(cm) {
                self.calc_mode = mode;
            }
        }
        if let Some(am) = val.get("angleMode").and_then(|v| v.as_str()) {
            if let Some(mode) = AngleMode::from_str(am) {
                self.angle_mode = mode;
            }
        }
        if let Some(rm) = val.get("roundingMode").and_then(|v| v.as_str()) {
            if let Some(mode) = RoundingMode::from_str(rm) {
                self.rounding_mode = mode;
            }
        }
    }

    fn select_history_entry(&mut self, index: usize, enter_edit: bool) {
        let Some(entry) = self.history.get(index).cloned() else {
            return;
        };
        self.shift = false;
        self.history_index = index;
        self.format_mode = self.default_format_mode();
        if enter_edit {
            self.doc = Document::from_slot_at_end(entry.input);
            self.view_mode = ViewMode::Edit;
        } else {
            self.view_mode = ViewMode::ResultView;
        }
    }

    fn toggle_sd(&mut self) {
        self.format_mode = if self.format_mode == FormatMode::Fraction {
            FormatMode::Decimal
        } else {
            FormatMode::Fraction
        };
    }

    fn handle_error_key(&mut self, key_code: &str) {
        if key_code == "key_shift" {
            self.shift = !self.shift;
            return;
        }
        self.shift = false;

        match key_code {
            "key_ac" => {
                self.doc = Document::new();
                self.view_mode = ViewMode::Edit;
            }
            "key_dir0" | "key_dir2" | "key_del" => {
                self.view_mode = ViewMode::Edit;
            }
            other => {
                self.doc = Document::new();
                self.view_mode = ViewMode::Edit;
                self.handle_edit_key(other);
            }
        }
    }

    fn handle_result_view_key(&mut self, key_code: &str) {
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
                    self.doc = Document::from_slot_at_end(entry.input);
                    self.evaluate_current_doc();
                }
            }
            other => {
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

                self.execute_mapped_edit_key(other);
            }
        }
    }

    fn handle_system_key(&mut self, key_code: &str) {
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
                if let Some(eq_doc) = self.system.equations.get_mut(self.system.active_eq) {
                    if Self::apply_key_to_doc(eq_doc, other) {
                        self.system.result = None;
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
        self.system.result = Some(out);
    }

    fn handle_paste_text(&mut self, raw: &str) {
        self.shift = false;
        match parse_clipboard_text(raw) {
            Ok((ParsedPaste::System(eqs), fmt)) => {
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
                    if let Some(eq_doc) = self.system.equations.get_mut(self.system.active_eq) {
                        if has_eq && eq_doc.root.has_top_level_eq() {
                            *eq_doc = Document::from_slot_at_end(slot);
                        } else {
                            eq_doc.insert_nodes_at_cursor(slot.nodes);
                        }
                        self.system.result = None;
                    }
                } else if has_eq || self.view_mode != ViewMode::Edit {
                    self.doc = Document::from_slot_at_end(slot);
                    self.view_mode = ViewMode::Edit;
                    self.format_mode = self.default_format_mode();
                } else {
                    self.doc.insert_nodes_at_cursor(slot.nodes);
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
        if key_code == "key_shift" {
            self.shift = !self.shift;
            return;
        }

        let mapped = match self.map_key_with_shift(key_code) {
            Some(m) => m,
            None => return,
        };

        self.execute_mapped_edit_key(mapped);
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
                "key_lparen" => Some("key_perc"),
                "key_sqrt" => Some("key_sqrt3"),
                "key_pow2" => Some("key_pow3"),
                "key_pown" => Some("key_sqrtn"),
                "key_pow_minus1" => Some("key_faculty"),
                "key_integ" => Some("key_deriv"),
                "key_ln" => Some("key_epow"),
                "key_sin" => Some("key_sin_minus1"),
                "key_cos" => Some("key_cos_minus1"),
                "key_tan" => Some("key_tan_minus1"),
                "key_eng" => Some("key_back"),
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

            // Navigation & deletion
            "key_dir0" => doc.move_left(),
            "key_dir2" => doc.move_right(),
            "key_del" => doc.delete_back(),
            _ => return false,
        }
        true
    }

    fn execute_mapped_edit_key(&mut self, key: &str) {
        if Self::apply_key_to_doc(&mut self.doc, key) {
            return;
        }

        match key {
            "key_ac" => {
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
            "key_equals" => {
                if !self.doc.is_empty() {
                    self.evaluate_current_doc();
                }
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
                            self.vars.ans = first.value;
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
                if let Some(s) = sto {
                    match s {
                        StoKind::StoVar(v) => self.vars.set(v, val),
                        StoKind::MemPlus => {
                            if let Ok(sum) = self.vars.m.add(val) {
                                self.vars.m = sum.clean_tiny();
                                if let Some(idx) = VarKind::M.user_index() {
                                    self.vars.defined[idx] = self.vars.has_nonzero_mem();
                                }
                            }
                        }
                        StoKind::MemMinus => {
                            if let Ok(diff) = self.vars.m.sub(val) {
                                self.vars.m = diff.clean_tiny();
                                if let Some(idx) = VarKind::M.user_index() {
                                    self.vars.defined[idx] = self.vars.has_nonzero_mem();
                                }
                            }
                        }
                    }
                }
                self.vars.ans = val;

                let entry = HistoryEntry {
                    input: self.doc.root.clone(),
                    kind: HistoryKind::Numeric(val),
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

    fn push_history_entry(&mut self, entry: HistoryEntry) {
        self.history.push(entry);
        if self.history.len() > MAX_HISTORY {
            let excess = self.history.len() - MAX_HISTORY;
            self.history.drain(0..excess);
        }
        self.history_index = self.history.len() - 1;
        self.format_mode = self.default_format_mode();
        self.view_mode = ViewMode::ResultView;
    }

    fn compute_live_preview(&self) -> Option<FormattedOutput> {
        if self.view_mode != ViewMode::Edit {
            return None;
        }
        if self.doc.is_empty()
            || self.is_slot_equation_mode(&self.doc.root)
            || self.doc.root.has_integ()
            || self.doc.root.has_sto()
        {
            return None;
        }
        let env = self.eval_env();
        let (val, sto) = evaluate_root(&self.doc.root, &env).ok()?;
        if sto.is_some() {
            return None;
        }
        Some(format_complex(
            val,
            self.default_format_mode(),
            self.rounding_mode,
            &self.decimal_separator,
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
                        HistoryKind::Numeric(res) => {
                            w.field_f64("re", res.re, first);
                            w.field_f64("im", res.im, first);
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
                                    w.obj(|w, fs| {
                                        w.field_str("l", &sol.label, fs);
                                        w.field_f64("re", sol.value.re, fs);
                                        w.field_f64("im", sol.value.im, fs);
                                        w.field_bool("cx", sol.is_complex, fs);
                                        if let Some(ref sym) = sol.symbolic {
                                            w.push_key("sym", fs);
                                            sym.write_compact_json(w);
                                        }
                                    });
                                }
                            });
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
                        let label = sitem
                            .get("l")
                            .and_then(|v| v.as_str())
                            .unwrap_or("x")
                            .to_string();
                        let re = sitem.get("re").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let im = sitem.get("im").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        if !re.is_finite() || !im.is_finite() {
                            continue;
                        }
                        let is_complex =
                            sitem.get("cx").and_then(|v| v.as_bool()).unwrap_or(im != 0.0);
                        let symbolic = sitem
                            .get("sym")
                            .and_then(SymbolicRoot::from_compact_json);
                        solutions.push(SolvedRoot {
                            label,
                            value: Complex::new(re, im),
                            symbolic,
                            is_complex,
                        });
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
                restored.push(HistoryEntry {
                    input: slot,
                    kind: HistoryKind::Numeric(Complex::new(re, im)),
                });
            }
        }
        if restored.len() > MAX_HISTORY {
            let excess = restored.len() - MAX_HISTORY;
            restored.drain(0..excess);
        }
        if let Some(last) = restored.last() {
            match &last.kind {
                HistoryKind::Numeric(c) => self.vars.ans = *c,
                HistoryKind::Equation { solutions, .. } => {
                    if let Some(first) = solutions.first() {
                        if !first.is_complex || self.calc_mode == CalcMode::Cmplx {
                            self.vars.ans = first.value;
                        }
                    }
                }
            }
        }
        self.history = restored;
        self.history_index = self.history.len().saturating_sub(1);
    }

    /// Serializes the complete v3.0 calculator UI state JSON.
    pub fn render_state_json(&self) -> String {
        let mut w = JsonWriter::with_capacity(2560);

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
                    HistoryKind::Numeric(val) => {
                        let out = format_complex(
                            *val,
                            self.format_mode,
                            self.rounding_mode,
                            &self.decimal_separator,
                        );
                        let export_out =
                            format_complex(*val, self.format_mode, self.rounding_mode, ".");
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
                        );
                        let copy_latex = format_equation_copy_latex(
                            &entry.input,
                            solutions,
                            note,
                            use_exact,
                            self.rounding_mode,
                        );
                        let copy_typst = format_equation_copy_typst(
                            &entry.input,
                            solutions,
                            note,
                            use_exact,
                            self.rounding_mode,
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

        let serialized_history = self.export_serialized_history();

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

            // v3.0 Equation Mode, Live Preview, Solutions & Variables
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
                    sol.write_json(w, self.rounding_mode, &self.decimal_separator);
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
                    let disp = format_complex_inline(
                        val,
                        default_fmt,
                        self.rounding_mode,
                        &self.decimal_separator,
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
            w.field_bool("isOff", false, first);
            w.field_str("action", "none", first);

            // activeMenu (always none in v3.0 touch-first architecture)
            w.push_key("activeMenu", first);
            w.obj(|w, fm| {
                w.field_str("type", "none", fm);
                w.field_str("title", "", fm);
                w.field_str("inputPreview", "", fm);
                w.push_key("options", fm);
                w.arr(|_| {});
            });

            // indicators
            w.push_key("indicators", first);
            w.obj(|w, f2| {
                w.field_bool("shift", self.shift, f2);
                w.field_bool("alpha", false, f2);
                w.field_bool("sto", false, f2);
                w.field_bool("mem", self.vars.has_nonzero_mem(), f2);
                w.field_bool("cmplx", self.calc_mode == CalcMode::Cmplx, f2);
                w.field_str("angleMode", self.angle_mode.as_str(), f2);
                w.field_str("roundingMode", self.rounding_mode.as_str(), f2);
                w.field_str("decimalSeparator", &self.decimal_separator, f2);
                w.field_bool("preferDecimals", self.prefer_decimals, f2);
                w.field_bool("turnOffClose", false, f2);
            });

            // history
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
                        write_input_slot_json(w, &entry.input, &self.decimal_separator, &mut no_id);
                        match &entry.kind {
                            HistoryKind::Numeric(val) => {
                                let out = format_complex(
                                    *val,
                                    default_fmt,
                                    self.rounding_mode,
                                    &self.decimal_separator,
                                );
                                let export_out =
                                    format_complex(*val, default_fmt, self.rounding_mode, ".");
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
                                );
                                let copy_latex = format_equation_copy_latex(
                                    &entry.input,
                                    solutions,
                                    note,
                                    use_exact,
                                    self.rounding_mode,
                                );
                                let copy_typst = format_equation_copy_typst(
                                    &entry.input,
                                    solutions,
                                    note,
                                    use_exact,
                                    self.rounding_mode,
                                );
                                w.push_key("outputSlot", fh);
                                summary.write_slot_json(w);
                                w.field_str("outputCopyText", &summary.copy_text, fh);
                                w.field_str("outputCopyLatex", &copy_latex, fh);
                                w.field_str("outputCopyTypst", &copy_typst, fh);
                                w.field_bool("isEquation", true, fh);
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
                                        );
                                    }
                                });
                            }
                        }
                    });
                }
            });

            w.field_str("serializedHistory", &serialized_history, first);

            // v3.1 Integrated Unordered Systems Mode state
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
        });

        w.into_string()
    }
}
