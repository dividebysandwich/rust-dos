//! Minimal JScript interpreter for `<script>` blocks in local HTML pages
//! hosted by the built-in WebBrowser control (such as `links.js` in Das
//! Geheimnis der Ringe, which populates tables via `window.document.write`).
//!
//! Only the synchronous script subset needed to generate HTML during page
//! load is implemented: `var` bindings, numbers, strings, booleans, arrays
//! (`new Array(...)`, `.length`, nested indexing, reference semantics),
//! objects, also ones that `new` makes with a function of the page,
//! `function` declarations and expressions, `if`/`else`, `switch`, `for`,
//! `while`, `do..while`, `try`/`catch`/`finally`, `return`, ternary `?:`,
//! `typeof`, common built-ins (`navigator`, `document.all`, `Math`, `Date`,
//! `parseInt`, `String`/`Array` methods), and
//! `document.write`/`document.writeln` (with or without `window.`).
//! Execution is bounded by a step limit so a malformed script cannot stall
//! the emulator.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const MAX_STEPS: usize = 500_000;
const MAX_DEPTH: usize = 64;
const MAX_VAL_DEPTH: u8 = 32;
const MAX_STR_LEN: usize = 1_048_576;
const MAX_PARSE_DEPTH: usize = 64;

/// Wall-clock snapshot passed to `new Date()`, read from the emulated machine
/// clock in `mod.rs`.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    pub year: i32,
    pub month: u32, // 0..=11 (JScript getMonth)
    pub day: u32,   // 1..=31
    pub dow: u32,   // 0=Sun..=6=Sat
    pub hours: u32,
    pub minutes: u32,
    pub seconds: u32,
    pub epoch_ms: i64,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            year: 2000,
            month: 0,
            day: 1,
            dow: 6,
            hours: 12,
            minutes: 0,
            seconds: 0,
            epoch_ms: 946_728_000_000,
        }
    }
}

impl Clock {
    /// The clock at `ms` milliseconds after 1970, in the machine's own time,
    /// if a date can hold that.
    pub fn from_epoch_ms(ms: i64) -> Option<Self> {
        use chrono::{Datelike, Timelike};
        let at = chrono::DateTime::from_timestamp_millis(ms)?.naive_utc();
        Some(Self {
            year: at.year(),
            month: at.month0(),
            day: at.day(),
            dow: at.weekday().num_days_from_sunday(),
            hours: at.hour(),
            minutes: at.minute(),
            seconds: at.second(),
            epoch_ms: ms,
        })
    }
}

/// The most elements an array gets.
const MAX_ITEMS: usize = 16_384;

/// What an array holds: its elements, which `Deref` gives, and the
/// properties that a script sets on it by name (`a["home"] = ...`).
#[derive(Debug)]
struct Items {
    list: Vec<Val>,
    named: HashMap<String, Val>,
}

impl Items {
    /// Everything in the array, which is empty afterwards.
    fn take_all(&mut self) -> Vec<Val> {
        let mut all = std::mem::take(&mut self.list);
        all.extend(self.named.drain().map(|(_, v)| v));
        all
    }
}

impl std::ops::Deref for Items {
    type Target = Vec<Val>;
    fn deref(&self) -> &Vec<Val> {
        &self.list
    }
}

impl std::ops::DerefMut for Items {
    fn deref_mut(&mut self) -> &mut Vec<Val> {
        &mut self.list
    }
}

/// Shared array container with iterative `Drop` so arbitrarily deep chains
/// (`b = [0]; b[0] = c; c = b` or `b.push(c)`) never overflow the host stack.
#[derive(Clone, Debug)]
struct ArrayRef(Rc<RefCell<Items>>);

impl ArrayRef {
    /// `a[key]`.
    fn get(&self, key: &Val) -> Val {
        let Ok(items) = self.0.try_borrow() else {
            return Val::Undefined;
        };
        let found = match Key::of(key) {
            Key::Item(i) => items.list.get(i).cloned(),
            Key::Name(name) if name == "length" => Some(Val::Num(items.list.len() as f64)),
            Key::Name(name) => items.named.get(&name).cloned(),
        };
        found.unwrap_or(Val::Undefined)
    }

    /// `a[key] = val`. Returns the elements that this adds to the array.
    fn set(&self, key: &Val, val: Val) -> usize {
        let Ok(mut items) = self.0.try_borrow_mut() else {
            return 0;
        };
        let before = items.list.len();
        match Key::of(key) {
            Key::Item(i) if i <= MAX_ITEMS => {
                if i >= items.list.len() {
                    items.list.resize(i + 1, Val::Undefined);
                }
                items.list[i] = val;
            }
            Key::Item(_) => {}
            Key::Name(name) if name == "length" => {
                let len = val.to_num();
                if len >= 0.0 {
                    let len = (len as usize).min(MAX_ITEMS);
                    items.list.resize(len, Val::Undefined);
                }
            }
            Key::Name(name) => {
                items.named.insert(name, val);
            }
        }
        items.list.len().saturating_sub(before)
    }
}

/// What the index of an array names: an element, or a property.
enum Key {
    Item(usize),
    Name(String),
}

impl Key {
    fn of(key: &Val) -> Self {
        if let Val::Num(n) = key
            && *n >= 0.0
            && n.fract() == 0.0
        {
            return Key::Item(*n as usize);
        }
        let name = key.to_str();
        match name.parse::<usize>() {
            Ok(i) if i.to_string() == name => Key::Item(i),
            _ => Key::Name(name),
        }
    }
}

impl Drop for ArrayRef {
    fn drop(&mut self) {
        if Rc::strong_count(&self.0) != 1 {
            return;
        }
        let mut work = Vec::new();
        if let Ok(mut guard) = self.0.try_borrow_mut() {
            work = guard.take_all();
        }
        drain_val_worklist(work);
    }
}

/// Shared object container with iterative `Drop`.
#[derive(Clone, Debug)]
struct ObjectRef(Rc<RefCell<HashMap<String, Val>>>);

impl Drop for ObjectRef {
    fn drop(&mut self) {
        if Rc::strong_count(&self.0) != 1 {
            return;
        }
        let mut work = Vec::new();
        if let Ok(mut guard) = self.0.try_borrow_mut() {
            work.extend(guard.drain().map(|(_, v)| v));
        }
        drain_val_worklist(work);
    }
}

fn drain_val_worklist(mut work: Vec<Val>) {
    while let Some(v) = work.pop() {
        match v {
            Val::Array(a, _) if Rc::strong_count(&a.0) == 1 => {
                if let Ok(mut guard) = a.0.try_borrow_mut() {
                    work.extend(guard.take_all());
                }
            }
            Val::Object(o, _) if Rc::strong_count(&o.0) == 1 => {
                if let Ok(mut guard) = o.0.try_borrow_mut() {
                    work.extend(guard.drain().map(|(_, val)| val));
                }
            }
            _ => {}
        }
    }
}

/// A runtime value in the script engine.
#[derive(Clone, Debug)]
enum Val {
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    Str(Rc<str>),
    Array(ArrayRef, u8),
    Object(ObjectRef, u8),
    Func(Rc<FuncDef>),
}

impl Val {
    fn from_str(s: impl Into<Rc<str>>) -> Self {
        Val::Str(s.into())
    }

    fn nesting_depth(&self) -> u8 {
        match self {
            Val::Array(_, d) | Val::Object(_, d) => *d,
            _ => 0,
        }
    }

    fn new_array(items: Vec<Val>) -> Self {
        let child_max = items.iter().map(Val::nesting_depth).max().unwrap_or(0);
        if child_max >= MAX_VAL_DEPTH {
            return Val::Undefined;
        }
        let items = Items {
            list: items,
            named: HashMap::new(),
        };
        Val::Array(ArrayRef(Rc::new(RefCell::new(items))), child_max + 1)
    }

    fn new_object(map: HashMap<String, Val>) -> Self {
        let child_max = map.values().map(Val::nesting_depth).max().unwrap_or(0);
        if child_max >= MAX_VAL_DEPTH {
            return Val::Undefined;
        }
        Val::Object(ObjectRef(Rc::new(RefCell::new(map))), child_max + 1)
    }

    fn to_str(&self) -> String {
        self.to_str_depth(0)
    }

    fn to_str_depth(&self, depth: usize) -> String {
        if depth > 8 {
            return String::new();
        }
        match self {
            Val::Undefined => "undefined".to_string(),
            Val::Null => "null".to_string(),
            Val::Bool(b) => if *b { "true" } else { "false" }.to_string(),
            Val::Num(n) => {
                if n.is_nan() {
                    "NaN".to_string()
                } else if n.is_infinite() {
                    if n.is_sign_negative() {
                        "-Infinity".to_string()
                    } else {
                        "Infinity".to_string()
                    }
                } else if n.fract() == 0.0 && n.abs() < 1e15 {
                    format!("{}", *n as i64)
                } else {
                    format!("{n}")
                }
            }
            Val::Str(s) => s.to_string(),
            Val::Array(a, _) => {
                let Ok(items) = a.0.try_borrow() else {
                    return String::new();
                };
                let mut out = String::new();
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    let piece = match item {
                        Val::Undefined | Val::Null => String::new(),
                        other => other.to_str_depth(depth + 1),
                    };
                    if out.len().saturating_add(piece.len()) > MAX_STR_LEN {
                        break;
                    }
                    out.push_str(&piece);
                }
                out
            }
            Val::Object(_, _) => "[object Object]".to_string(),
            Val::Func(_) => "function() {}".to_string(),
        }
    }

    fn to_num(&self) -> f64 {
        match self {
            Val::Undefined => f64::NAN,
            Val::Null => 0.0,
            Val::Bool(b) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            Val::Num(n) => *n,
            Val::Str(s) => {
                let t = s.trim();
                if t.is_empty() {
                    0.0
                } else {
                    t.parse::<f64>().unwrap_or(f64::NAN)
                }
            }
            // A date's number is its time, which dates are compared by.
            Val::Object(o, _) => match o.0.try_borrow() {
                Ok(m) if m.contains_key("__date__") => match m.get("epoch_ms") {
                    Some(Val::Num(ms)) => *ms,
                    _ => f64::NAN,
                },
                _ => f64::NAN,
            },
            Val::Array(_, _) | Val::Func(_) => f64::NAN,
        }
    }

    fn to_bool(&self) -> bool {
        match self {
            Val::Undefined | Val::Null => false,
            Val::Bool(b) => *b,
            Val::Num(n) => *n != 0.0 && !n.is_nan(),
            Val::Str(s) => !s.is_empty(),
            Val::Array(_, _) | Val::Object(_, _) | Val::Func(_) => true,
        }
    }

    fn type_of(&self) -> &'static str {
        match self {
            Val::Undefined => "undefined",
            Val::Null => "object",
            Val::Bool(_) => "boolean",
            Val::Num(_) => "number",
            Val::Str(_) => "string",
            Val::Array(_, _) | Val::Object(_, _) => "object",
            Val::Func(_) => "function",
        }
    }

    fn eq_strict(&self, other: &Val) -> bool {
        match (self, other) {
            (Val::Undefined, Val::Undefined) | (Val::Null, Val::Null) => true,
            (Val::Bool(a), Val::Bool(b)) => a == b,
            (Val::Num(a), Val::Num(b)) => a == b,
            (Val::Str(a), Val::Str(b)) => a == b,
            (Val::Array(a, _), Val::Array(b, _)) => Rc::ptr_eq(&a.0, &b.0),
            (Val::Object(a, _), Val::Object(b, _)) => Rc::ptr_eq(&a.0, &b.0),
            (Val::Func(a), Val::Func(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }

    fn eq_loose(&self, other: &Val) -> bool {
        match (self, other) {
            (Val::Undefined, Val::Undefined)
            | (Val::Null, Val::Null)
            | (Val::Undefined, Val::Null)
            | (Val::Null, Val::Undefined) => true,
            (Val::Bool(a), Val::Bool(b)) => a == b,
            (Val::Num(a), Val::Num(b)) => a == b,
            (Val::Str(a), Val::Str(b)) => a == b,
            (Val::Num(_), Val::Str(_))
            | (Val::Str(_), Val::Num(_))
            | (Val::Bool(_), _)
            | (_, Val::Bool(_)) => self.to_num() == other.to_num(),
            (Val::Array(a, _), Val::Array(b, _)) => Rc::ptr_eq(&a.0, &b.0),
            (Val::Object(a, _), Val::Object(b, _)) => Rc::ptr_eq(&a.0, &b.0),
            (Val::Func(a), Val::Func(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// Persistent script environment across `<script>` tags in one document.
pub struct Engine {
    globals: HashMap<String, Val>,
    functions: HashMap<String, Rc<FuncDef>>,
    steps: usize,
    rng_state: u32,
    clock: Clock,
    /// What a called function threw, until the statement that called it
    /// ends with it (`exec_stmt`).
    thrown: Option<Val>,
    pub warnings: Vec<String>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // Iteratively drain globals so cyclic Rc<RefCell<..>> containers are
        // broken on drop without leaking or overflowing the host stack.
        let mut work: Vec<Val> = self.globals.drain().map(|(_, v)| v).collect();
        while let Some(v) = work.pop() {
            match v {
                Val::Array(a, _) => {
                    if let Ok(mut guard) = a.0.try_borrow_mut() {
                        work.extend(guard.take_all());
                    }
                }
                Val::Object(o, _) => {
                    if let Ok(mut guard) = o.0.try_borrow_mut() {
                        work.extend(guard.drain().map(|(_, val)| val));
                    }
                }
                _ => {}
            }
        }
    }
}

#[derive(Clone, Debug)]
struct FuncDef {
    params: Vec<String>,
    body: Vec<Stmt>,
}

impl Engine {
    pub fn new() -> Self {
        Self::with_clock(Clock::default())
    }

    pub fn with_clock(clock: Clock) -> Self {
        let mut globals = HashMap::new();

        let mut nav = HashMap::new();
        nav.insert(
            "appName".to_string(),
            Val::from_str("Microsoft Internet Explorer"),
        );
        nav.insert(
            "appVersion".to_string(),
            Val::from_str("4.0 (compatible; MSIE 5.0; Windows 98)"),
        );
        nav.insert(
            "userAgent".to_string(),
            Val::from_str("Mozilla/4.0 (compatible; MSIE 5.0; Windows 98)"),
        );
        nav.insert("appCodeName".to_string(), Val::from_str("Mozilla"));
        nav.insert("platform".to_string(), Val::from_str("Win32"));
        let nav_val = Val::new_object(nav);

        let doc_all = Val::new_object(HashMap::new());
        let mut doc = HashMap::new();
        doc.insert("all".to_string(), doc_all);
        doc.insert("title".to_string(), Val::from_str(""));
        doc.insert("location".to_string(), Val::from_str(""));
        let doc_val = Val::new_object(doc);

        let mut math = HashMap::new();
        math.insert("PI".to_string(), Val::Num(std::f64::consts::PI));
        math.insert("E".to_string(), Val::Num(std::f64::consts::E));
        let math_val = Val::new_object(math);

        let mut win = HashMap::new();
        win.insert("navigator".to_string(), nav_val.clone());
        win.insert("document".to_string(), doc_val.clone());
        let win_val = Val::new_object(win);

        globals.insert("navigator".to_string(), nav_val);
        globals.insert("document".to_string(), doc_val);
        globals.insert("window".to_string(), win_val.clone());
        globals.insert("self".to_string(), win_val);
        globals.insert("Math".to_string(), math_val);
        globals.insert("undefined".to_string(), Val::Undefined);
        globals.insert("NaN".to_string(), Val::Num(f64::NAN));
        globals.insert("Infinity".to_string(), Val::Num(f64::INFINITY));

        Self {
            globals,
            functions: HashMap::new(),
            steps: 0,
            rng_state: 0x1234_5678,
            clock,
            thrown: None,
            warnings: Vec::new(),
        }
    }

    fn warn(&mut self, msg: String) {
        if self.warnings.len() < 32 {
            self.warnings.push(msg);
        }
    }

    /// Execute `source` and return everything written to `document.write`.
    pub fn eval(&mut self, source: &str) -> String {
        let tokens = match tokenize(source) {
            Ok(t) => t,
            Err(ch) => {
                self.warn(format!(
                    "shdocvw/script: stopping at unsupported token '{ch}'"
                ));
                return String::new();
            }
        };
        let mut parser = Parser::new(&tokens);
        let stmts = parser.parse_program();
        if parser.aborted {
            self.warn("shdocvw/script: stopping due to unsupported syntax".to_string());
            return String::new();
        }
        // Hoist top-level function declarations before running statements.
        for s in &stmts {
            if let Stmt::FuncDecl(name, def) = s {
                let rc = Rc::new(def.clone());
                self.functions.insert(name.clone(), rc.clone());
                self.globals.insert(name.clone(), Val::Func(rc));
            }
        }
        let mut out = String::new();
        let mut locals = Vec::new();
        let _ = self.exec_block(&stmts, &mut locals, &mut out, 0);
        out
    }

    fn get_var(&self, name: &str, locals: &[HashMap<String, Val>]) -> Val {
        if let Some(frame) = locals.last()
            && let Some(v) = frame.get(name)
        {
            return v.clone();
        }
        self.globals.get(name).cloned().unwrap_or(Val::Undefined)
    }

    fn set_var(
        &mut self,
        name: &str,
        val: Val,
        locals: &mut [HashMap<String, Val>],
        declare: bool,
    ) {
        if let Some(frame) = locals.last_mut()
            && (declare || frame.contains_key(name))
        {
            frame.insert(name.to_string(), val);
            return;
        }
        self.globals.insert(name.to_string(), val);
    }

    fn exec_block(
        &mut self,
        stmts: &[Stmt],
        locals: &mut Vec<HashMap<String, Val>>,
        out: &mut String,
        depth: usize,
    ) -> Flow {
        for s in stmts {
            let flow = self.exec_stmt(s, locals, out, depth);
            if !matches!(flow, Flow::Next) {
                return flow;
            }
        }
        Flow::Next
    }

    /// Run one statement. An expression has no way to leave a statement, so
    /// a throw in a function it calls waits in `thrown`, while expressions
    /// do nothing, and ends the statement here.
    fn exec_stmt(
        &mut self,
        stmt: &Stmt,
        locals: &mut Vec<HashMap<String, Val>>,
        out: &mut String,
        depth: usize,
    ) -> Flow {
        if let Some(v) = self.thrown.take() {
            return Flow::Throw(v);
        }
        let flow = self.run_stmt(stmt, locals, out, depth);
        match self.thrown.take() {
            Some(v) if !matches!(flow, Flow::Abort) => Flow::Throw(v),
            _ => flow,
        }
    }

    fn run_stmt(
        &mut self,
        stmt: &Stmt,
        locals: &mut Vec<HashMap<String, Val>>,
        out: &mut String,
        depth: usize,
    ) -> Flow {
        self.steps += 1;
        if self.steps > MAX_STEPS || depth > MAX_DEPTH {
            return Flow::Abort;
        }
        match stmt {
            Stmt::Empty | Stmt::FuncDecl(_, _) => Flow::Next,
            Stmt::Block(list) => self.exec_block(list, locals, out, depth + 1),
            Stmt::Var(decls) => {
                for (name, init) in decls {
                    match init {
                        Some(e) => {
                            let val = self.eval_expr(e, locals, out, depth);
                            self.set_var(name, val, locals, true);
                        }
                        None => {
                            let exists = locals
                                .last()
                                .map_or(self.globals.contains_key(name), |f| f.contains_key(name));
                            if !exists {
                                self.set_var(name, Val::Undefined, locals, true);
                            }
                        }
                    }
                }
                Flow::Next
            }
            Stmt::Expr(e) => {
                let _ = self.eval_expr(e, locals, out, depth);
                Flow::Next
            }
            Stmt::If(cond, then_s, else_s) => {
                if self.eval_expr(cond, locals, out, depth).to_bool() {
                    self.exec_stmt(then_s, locals, out, depth + 1)
                } else if let Some(es) = else_s {
                    self.exec_stmt(es, locals, out, depth + 1)
                } else {
                    Flow::Next
                }
            }
            Stmt::Switch(disc, cases) => {
                let val = self.eval_expr(disc, locals, out, depth);
                let mut start_idx = None;
                let mut default_idx = None;
                for (i, (test, _)) in cases.iter().enumerate() {
                    match test {
                        Some(expr) => {
                            let cv = self.eval_expr(expr, locals, out, depth);
                            if val.eq_strict(&cv) {
                                start_idx = Some(i);
                                break;
                            }
                        }
                        None => default_idx = Some(i),
                    }
                }
                if let Some(idx) = start_idx.or(default_idx) {
                    for (_, body) in &cases[idx..] {
                        match self.exec_block(body, locals, out, depth + 1) {
                            Flow::Next => {}
                            Flow::Break => break,
                            Flow::Continue => return Flow::Continue,
                            Flow::Return(v) => return Flow::Return(v),
                            Flow::Throw(v) => return Flow::Throw(v),
                            Flow::Abort => return Flow::Abort,
                        }
                    }
                }
                Flow::Next
            }
            Stmt::For(init, cond, update, body) => {
                if let Some(i) = init {
                    let flow = self.exec_stmt(i, locals, out, depth + 1);
                    if !matches!(flow, Flow::Next) {
                        return flow;
                    }
                }
                loop {
                    self.steps += 1;
                    if self.steps > MAX_STEPS {
                        return Flow::Abort;
                    }
                    if let Some(c) = cond
                        && !self.eval_expr(c, locals, out, depth).to_bool()
                    {
                        break;
                    }
                    match self.exec_stmt(body, locals, out, depth + 1) {
                        Flow::Next | Flow::Continue => {}
                        Flow::Break => break,
                        Flow::Return(v) => return Flow::Return(v),
                        Flow::Throw(v) => return Flow::Throw(v),
                        Flow::Abort => return Flow::Abort,
                    }
                    if let Some(u) = update {
                        let _ = self.eval_expr(u, locals, out, depth);
                    }
                }
                Flow::Next
            }
            Stmt::While(cond, body) => {
                loop {
                    self.steps += 1;
                    if self.steps > MAX_STEPS {
                        return Flow::Abort;
                    }
                    if !self.eval_expr(cond, locals, out, depth).to_bool() {
                        break;
                    }
                    match self.exec_stmt(body, locals, out, depth + 1) {
                        Flow::Next | Flow::Continue => {}
                        Flow::Break => break,
                        Flow::Return(v) => return Flow::Return(v),
                        Flow::Throw(v) => return Flow::Throw(v),
                        Flow::Abort => return Flow::Abort,
                    }
                }
                Flow::Next
            }
            Stmt::DoWhile(body, cond) => {
                loop {
                    self.steps += 1;
                    if self.steps > MAX_STEPS {
                        return Flow::Abort;
                    }
                    match self.exec_stmt(body, locals, out, depth + 1) {
                        Flow::Next | Flow::Continue => {}
                        Flow::Break => break,
                        Flow::Return(v) => return Flow::Return(v),
                        Flow::Throw(v) => return Flow::Throw(v),
                        Flow::Abort => return Flow::Abort,
                    }
                    if !self.eval_expr(cond, locals, out, depth).to_bool() {
                        break;
                    }
                }
                Flow::Next
            }
            Stmt::Try(try_body, catch, finally_body) => {
                let mut flow = self.exec_block(try_body, locals, out, depth + 1);
                if let Flow::Throw(ref err_val) = flow
                    && let Some((err_name, catch_body)) = catch
                {
                    if !err_name.is_empty() {
                        self.set_var(err_name, err_val.clone(), locals, true);
                    }
                    flow = self.exec_block(catch_body, locals, out, depth + 1);
                }
                if let Some(fin) = finally_body {
                    let fflow = self.exec_block(fin, locals, out, depth + 1);
                    if !matches!(fflow, Flow::Next) {
                        return fflow;
                    }
                }
                flow
            }
            Stmt::Throw(expr) => {
                let v = self.eval_expr(expr, locals, out, depth);
                Flow::Throw(v)
            }
            Stmt::Return(expr) => {
                let v = expr
                    .as_ref()
                    .map_or(Val::Undefined, |e| self.eval_expr(e, locals, out, depth));
                Flow::Return(v)
            }
            Stmt::Break => Flow::Break,
            Stmt::Continue => Flow::Continue,
        }
    }

    fn eval_expr(
        &mut self,
        expr: &Expr,
        locals: &mut Vec<HashMap<String, Val>>,
        out: &mut String,
        depth: usize,
    ) -> Val {
        self.steps += 1;
        if self.steps > MAX_STEPS || depth > MAX_DEPTH || self.thrown.is_some() {
            return Val::Undefined;
        }
        match expr {
            Expr::Num(n) => Val::Num(*n),
            Expr::Str(s) => Val::Str(s.clone()),
            Expr::Bool(b) => Val::Bool(*b),
            Expr::Null => Val::Null,
            Expr::Ident(name) => self.get_var(name, locals),
            Expr::Function(def) => Val::Func(def.clone()),
            Expr::ArrayLit(items) => {
                let vals = items
                    .iter()
                    .map(|e| self.eval_expr(e, locals, out, depth + 1))
                    .collect();
                Val::new_array(vals)
            }
            Expr::New(ctor, args) => {
                let vals: Vec<Val> = args
                    .iter()
                    .map(|e| self.eval_expr(e, locals, out, depth + 1))
                    .collect();
                match ctor.as_str() {
                    "Array" => {
                        if vals.len() == 1
                            && let Val::Num(n) = vals[0]
                            && n >= 0.0
                        {
                            let len = (n as usize).min(MAX_ITEMS);
                            let array = Val::new_array(vec![Val::Undefined; len]);
                            self.charge(&array);
                            return array;
                        }
                        Val::new_array(vals)
                    }
                    "Date" => make_date_object(date_of(self.clock, &vals)),
                    "Object" => Val::new_object(HashMap::new()),
                    _ => self.construct(ctor, &vals, locals, out, depth),
                }
            }
            Expr::Member(obj, prop) => {
                let v = self.eval_expr(obj, locals, out, depth + 1);
                self.get_member(&v, prop)
            }
            Expr::Index(obj, idx) => {
                let v = self.eval_expr(obj, locals, out, depth + 1);
                let iv = self.eval_expr(idx, locals, out, depth + 1);
                match v {
                    Val::Array(a, _) => a.get(&iv),
                    Val::Object(o, _) => {
                        let key = iv.to_str();
                        o.0.try_borrow()
                            .ok()
                            .and_then(|m| m.get(&key).cloned())
                            .unwrap_or(Val::Undefined)
                    }
                    Val::Str(s) => {
                        let i = iv.to_num();
                        if i >= 0.0 {
                            s.chars()
                                .nth(i as usize)
                                .map_or(Val::Undefined, |c| Val::from_str(c.to_string()))
                        } else {
                            Val::Undefined
                        }
                    }
                    _ => Val::Undefined,
                }
            }
            Expr::Unary(op, e) => match op {
                UnOp::Typeof => {
                    let v = self.eval_expr(e, locals, out, depth + 1);
                    Val::from_str(v.type_of())
                }
                UnOp::Void => {
                    let _ = self.eval_expr(e, locals, out, depth + 1);
                    Val::Undefined
                }
                UnOp::Pos => Val::Num(self.eval_expr(e, locals, out, depth + 1).to_num()),
                UnOp::Neg => Val::Num(-self.eval_expr(e, locals, out, depth + 1).to_num()),
                UnOp::Not => Val::Bool(!self.eval_expr(e, locals, out, depth + 1).to_bool()),
            },
            Expr::Update(op, target, prefix) => {
                let cur = self.eval_expr(target, locals, out, depth + 1).to_num();
                let next = match op {
                    UpOp::Inc => cur + 1.0,
                    UpOp::Dec => cur - 1.0,
                };
                self.assign(target, Val::Num(next), locals, out, depth + 1);
                Val::Num(if *prefix { next } else { cur })
            }
            Expr::Ternary(cond, then_e, else_e) => {
                if self.eval_expr(cond, locals, out, depth + 1).to_bool() {
                    self.eval_expr(then_e, locals, out, depth + 1)
                } else {
                    self.eval_expr(else_e, locals, out, depth + 1)
                }
            }
            Expr::BinChain(first, rest) => {
                let mut acc = self.eval_expr(first, locals, out, depth + 1);
                for (op, rhs) in rest {
                    self.steps += 1;
                    if self.steps > MAX_STEPS {
                        return Val::Undefined;
                    }
                    match op {
                        BinOp::And => {
                            if !acc.to_bool() {
                                continue;
                            }
                            acc = self.eval_expr(rhs, locals, out, depth + 1);
                        }
                        BinOp::Or => {
                            if acc.to_bool() {
                                continue;
                            }
                            acc = self.eval_expr(rhs, locals, out, depth + 1);
                        }
                        _ => {
                            let rv = self.eval_expr(rhs, locals, out, depth + 1);
                            acc = eval_binop(*op, acc, rv);
                            self.charge(&acc);
                        }
                    }
                }
                acc
            }
            Expr::Seq(exprs) => {
                let mut last = Val::Undefined;
                for e in exprs {
                    last = self.eval_expr(e, locals, out, depth + 1);
                }
                last
            }
            Expr::Assign(lhs, rhs) => {
                let v = self.eval_expr(rhs, locals, out, depth + 1);
                self.assign(lhs, v.clone(), locals, out, depth + 1);
                v
            }
            Expr::Compound(lhs, op, rhs) => {
                let cur = self.eval_expr(lhs, locals, out, depth + 1);
                let rv = self.eval_expr(rhs, locals, out, depth + 1);
                let v = eval_binop(*op, cur, rv);
                self.charge(&v);
                self.assign(lhs, v.clone(), locals, out, depth + 1);
                v
            }
            Expr::Call(callee, args) => {
                if is_document_write(callee) {
                    let eval_args: Vec<Val> = args
                        .iter()
                        .map(|a| self.eval_expr(a, locals, out, depth + 1))
                        .collect();
                    if self.thrown.is_some() {
                        return Val::Undefined;
                    }
                    for a in &eval_args {
                        let s = a.to_str();
                        if out.len().saturating_add(s.len()) <= MAX_STR_LEN {
                            out.push_str(&s);
                        }
                    }
                    if matches!(callee.as_ref(), Expr::Member(_, m) if m == "writeln")
                        && out.len() < MAX_STR_LEN
                    {
                        out.push('\n');
                    }
                    return Val::Undefined;
                }
                if let Expr::Member(obj_expr, method) = callee.as_ref() {
                    let recv = self.eval_expr(obj_expr, locals, out, depth + 1);
                    let eval_args: Vec<Val> = args
                        .iter()
                        .map(|a| self.eval_expr(a, locals, out, depth + 1))
                        .collect();
                    if self.thrown.is_some() {
                        return Val::Undefined;
                    }
                    return self.call_method(recv, method, &eval_args, locals, out, depth);
                }
                let eval_args: Vec<Val> = args
                    .iter()
                    .map(|a| self.eval_expr(a, locals, out, depth + 1))
                    .collect();
                if let Expr::Ident(name) = callee.as_ref() {
                    if let Some(res) = eval_global_builtin(name, &eval_args) {
                        self.charge(&res);
                        return res;
                    }
                    if let Some(func) = self.functions.get(name).cloned() {
                        return self.invoke_func(&func, None, &eval_args, locals, out, depth);
                    }
                }
                let callee_val = self.eval_expr(callee, locals, out, depth + 1);
                if let Val::Func(func) = callee_val {
                    return self.invoke_func(&func, None, &eval_args, locals, out, depth);
                }
                self.warn(format!("shdocvw/script: unknown call `{callee:?}`"));
                Val::Undefined
            }
        }
    }

    /// `new ctor(...)` for a constructor of the page: the function fills in
    /// the object that it gets as `this`.
    fn construct(
        &mut self,
        ctor: &str,
        args: &[Val],
        locals: &mut Vec<HashMap<String, Val>>,
        out: &mut String,
        depth: usize,
    ) -> Val {
        let made = Val::new_object(HashMap::new());
        let Val::Func(func) = self.get_var(ctor, locals) else {
            self.warn(format!("shdocvw/script: unknown constructor `new {ctor}`"));
            return made;
        };
        match self.invoke_func(&func, Some(made.clone()), args, locals, out, depth) {
            returned @ (Val::Object(..) | Val::Array(..)) => returned,
            _ => made,
        }
    }

    /// Call `func`, with `this` in it if it is a method or a constructor.
    fn invoke_func(
        &mut self,
        func: &FuncDef,
        this: Option<Val>,
        eval_args: &[Val],
        locals: &mut Vec<HashMap<String, Val>>,
        out: &mut String,
        depth: usize,
    ) -> Val {
        if depth >= MAX_DEPTH {
            return Val::Undefined;
        }
        let mut frame = HashMap::new();
        if let Some(this) = this {
            frame.insert("this".to_string(), this);
        }
        for (i, p) in func.params.iter().enumerate() {
            frame.insert(
                p.clone(),
                eval_args.get(i).cloned().unwrap_or(Val::Undefined),
            );
        }
        locals.push(frame);
        let flow = self.exec_block(&func.body, locals, out, depth + 1);
        locals.pop();
        match flow {
            Flow::Return(v) => v,
            Flow::Throw(v) => {
                self.thrown = Some(v);
                Val::Undefined
            }
            _ => Val::Undefined,
        }
    }

    fn get_member(&self, v: &Val, prop: &str) -> Val {
        match v {
            Val::Array(a, _) => a.get(&Val::from_str(prop)),
            Val::Str(s) if prop == "length" => Val::Num(s.chars().count() as f64),
            Val::Object(o, _) => {
                o.0.try_borrow()
                    .ok()
                    .and_then(|m| m.get(prop).cloned())
                    .unwrap_or(Val::Undefined)
            }
            _ => Val::Undefined,
        }
    }

    fn call_method(
        &mut self,
        recv: Val,
        method: &str,
        args: &[Val],
        locals: &mut Vec<HashMap<String, Val>>,
        out: &mut String,
        depth: usize,
    ) -> Val {
        match recv {
            Val::Str(s) => {
                self.steps = self.steps.saturating_add(s.len() / 64);
                match eval_string_method(&s, method, args) {
                    Some(v) => {
                        self.charge(&v);
                        v
                    }
                    None => {
                        self.warn(format!("shdocvw/script: unknown String.{method}()"));
                        Val::Undefined
                    }
                }
            }
            Val::Array(a, d) => {
                if let Some(v) = eval_array_method(&a, d, method, args) {
                    self.charge(&v);
                    return v;
                }
                if let Val::Func(func) = a.get(&Val::from_str(method)) {
                    let this = Some(Val::Array(a, d));
                    return self.invoke_func(&func, this, args, locals, out, depth);
                }
                self.warn(format!("shdocvw/script: unknown Array.{method}()"));
                Val::Undefined
            }
            Val::Object(o, d) => {
                // Check if it is Math or a Date object or has a stored function.
                let is_math = self
                    .globals
                    .get("Math")
                    .is_some_and(|m| matches!(m, Val::Object(mo, _) if Rc::ptr_eq(&mo.0, &o.0)));
                if is_math {
                    return self.eval_math_method(method, args);
                }
                if o.0.try_borrow().is_ok_and(|m| m.contains_key("__date__")) {
                    return match eval_date_method(&o, method) {
                        Some(v) => v,
                        None => {
                            self.warn(format!("shdocvw/script: unknown Date.{method}()"));
                            Val::Undefined
                        }
                    };
                }
                if let Some(Val::Func(func)) =
                    o.0.try_borrow().ok().and_then(|m| m.get(method).cloned())
                {
                    let this = Some(Val::Object(o, d));
                    return self.invoke_func(&func, this, args, locals, out, depth);
                }
                self.warn(format!("shdocvw/script: unknown method `.{method}()`"));
                Val::Undefined
            }
            _ => {
                self.warn(format!("shdocvw/script: unknown method `.{method}()`"));
                Val::Undefined
            }
        }
    }

    fn eval_math_method(&mut self, method: &str, args: &[Val]) -> Val {
        let a0 = args.first().map_or(f64::NAN, Val::to_num);
        let a1 = args.get(1).map_or(f64::NAN, Val::to_num);
        match method {
            "floor" => Val::Num(a0.floor()),
            "ceil" => Val::Num(a0.ceil()),
            "round" => Val::Num(a0.round()),
            "abs" => Val::Num(a0.abs()),
            "sqrt" => Val::Num(a0.sqrt()),
            "sin" => Val::Num(a0.sin()),
            "cos" => Val::Num(a0.cos()),
            "pow" => Val::Num(a0.powf(a1)),
            "min" => Val::Num(args.iter().map(Val::to_num).fold(f64::INFINITY, f64::min)),
            "max" => Val::Num(
                args.iter()
                    .map(Val::to_num)
                    .fold(f64::NEG_INFINITY, f64::max),
            ),
            "random" => {
                self.rng_state = self
                    .rng_state
                    .wrapping_mul(1_664_525)
                    .wrapping_add(1_013_904_223);
                Val::Num((self.rng_state as f64) / (u32::MAX as f64 + 1.0))
            }
            _ => {
                self.warn(format!("shdocvw/script: unknown Math.{method}()"));
                Val::Undefined
            }
        }
    }

    fn assign(
        &mut self,
        lhs: &Expr,
        val: Val,
        locals: &mut Vec<HashMap<String, Val>>,
        out: &mut String,
        depth: usize,
    ) {
        if self.thrown.is_some() {
            return;
        }
        match lhs {
            Expr::Ident(name) => self.set_var(name, val, locals, false),
            Expr::Member(obj, prop) => match self.eval_expr(obj, locals, out, depth + 1) {
                Val::Object(o, _) => {
                    if let Ok(mut map) = o.0.try_borrow_mut() {
                        map.insert(prop.clone(), val);
                    }
                }
                Val::Array(a, _) => {
                    let added = a.set(&Val::from_str(prop.as_str()), val);
                    self.steps = self.steps.saturating_add(added / 4);
                }
                _ => {}
            },
            Expr::Index(base, idx) => {
                let target = self.eval_expr(base, locals, out, depth + 1);
                let iv = self.eval_expr(idx, locals, out, depth + 1);
                match target {
                    Val::Array(a, _) => {
                        let added = a.set(&iv, val);
                        self.steps = self.steps.saturating_add(added / 4);
                    }
                    Val::Object(o, _) => {
                        if let Ok(mut map) = o.0.try_borrow_mut() {
                            map.insert(iv.to_str(), val);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// Count the steps for making `v`, by its length, so that the limit on
    /// steps also limits the memory that a script takes.
    fn charge(&mut self, v: &Val) {
        let steps = match v {
            Val::Str(s) => s.len() / 64,
            Val::Array(a, _) => a.0.try_borrow().map_or(0, |items| items.list.len() / 4),
            _ => 0,
        };
        self.steps = self.steps.saturating_add(steps);
    }
}

fn eval_binop(op: BinOp, lv: Val, rv: Val) -> Val {
    match op {
        BinOp::Add => match (&lv, &rv) {
            (Val::Str(_), _) | (_, Val::Str(_)) => {
                let mut s = lv.to_str();
                let r = rv.to_str();
                if s.len().saturating_add(r.len()) <= MAX_STR_LEN {
                    s.push_str(&r);
                }
                Val::from_str(s)
            }
            _ => Val::Num(lv.to_num() + rv.to_num()),
        },
        BinOp::Sub => Val::Num(lv.to_num() - rv.to_num()),
        BinOp::Mul => Val::Num(lv.to_num() * rv.to_num()),
        BinOp::Div => Val::Num(lv.to_num() / rv.to_num()),
        BinOp::Mod => Val::Num(lv.to_num() % rv.to_num()),
        BinOp::Eq => Val::Bool(lv.eq_loose(&rv)),
        BinOp::Ne => Val::Bool(!lv.eq_loose(&rv)),
        BinOp::StrictEq => Val::Bool(lv.eq_strict(&rv)),
        BinOp::StrictNe => Val::Bool(!lv.eq_strict(&rv)),
        BinOp::Lt => match (&lv, &rv) {
            (Val::Str(a), Val::Str(b)) => Val::Bool(a.as_ref() < b.as_ref()),
            _ => Val::Bool(lv.to_num() < rv.to_num()),
        },
        BinOp::Le => match (&lv, &rv) {
            (Val::Str(a), Val::Str(b)) => Val::Bool(a.as_ref() <= b.as_ref()),
            _ => Val::Bool(lv.to_num() <= rv.to_num()),
        },
        BinOp::Gt => match (&lv, &rv) {
            (Val::Str(a), Val::Str(b)) => Val::Bool(a.as_ref() > b.as_ref()),
            _ => Val::Bool(lv.to_num() > rv.to_num()),
        },
        BinOp::Ge => match (&lv, &rv) {
            (Val::Str(a), Val::Str(b)) => Val::Bool(a.as_ref() >= b.as_ref()),
            _ => Val::Bool(lv.to_num() >= rv.to_num()),
        },
        BinOp::And | BinOp::Or => unreachable!(),
    }
}

fn eval_global_builtin(name: &str, args: &[Val]) -> Option<Val> {
    match name {
        "parseInt" => {
            let s = args.first().map_or(String::new(), Val::to_str);
            let t = s.trim_start();
            let (neg, rest) = if let Some(r) = t.strip_prefix('-') {
                (true, r)
            } else if let Some(r) = t.strip_prefix('+') {
                (false, r)
            } else {
                (false, t)
            };
            let radix_arg = args.get(1).map_or(0, |v| v.to_num() as i32);
            let (radix, digits_src) = if radix_arg == 0 {
                if let Some(hex) = rest.strip_prefix("0x").or_else(|| rest.strip_prefix("0X")) {
                    (16u32, hex)
                } else {
                    (10u32, rest)
                }
            } else if (2..=36).contains(&radix_arg) {
                let r = radix_arg as u32;
                let src = if r == 16 {
                    rest.strip_prefix("0x")
                        .or_else(|| rest.strip_prefix("0X"))
                        .unwrap_or(rest)
                } else {
                    rest
                };
                (r, src)
            } else {
                return Some(Val::Num(f64::NAN));
            };
            let mut acc = 0.0f64;
            let mut count = 0usize;
            for ch in digits_src.chars() {
                let Some(d) = ch.to_digit(radix) else {
                    break;
                };
                acc = acc * (radix as f64) + (d as f64);
                count += 1;
            }
            if count == 0 {
                Some(Val::Num(f64::NAN))
            } else {
                Some(Val::Num(if neg { -acc } else { acc }))
            }
        }
        "parseFloat" => {
            let s = args.first().map_or(String::new(), Val::to_str);
            let t = s.trim_start();
            let mut end = 0;
            let bytes = t.as_bytes();
            if end < bytes.len() && (bytes[end] == b'+' || bytes[end] == b'-') {
                end += 1;
            }
            let mut saw_dot = false;
            while end < bytes.len() {
                if bytes[end].is_ascii_digit() {
                    end += 1;
                } else if bytes[end] == b'.' && !saw_dot {
                    saw_dot = true;
                    end += 1;
                } else {
                    break;
                }
            }
            let n = t[..end].parse::<f64>().unwrap_or(f64::NAN);
            Some(Val::Num(n))
        }
        "isNaN" => Some(Val::Bool(args.first().is_none_or(|v| v.to_num().is_nan()))),
        "isFinite" => Some(Val::Bool(
            args.first().is_some_and(|v| v.to_num().is_finite()),
        )),
        "Number" => Some(Val::Num(args.first().map_or(0.0, Val::to_num))),
        "String" => Some(Val::from_str(
            args.first().map_or(String::new(), Val::to_str),
        )),
        "Boolean" => Some(Val::Bool(args.first().is_some_and(Val::to_bool))),
        "escape" => {
            let s = args.first().map_or(String::new(), Val::to_str);
            let mut out = String::new();
            for ch in s.chars() {
                if ch.is_ascii_alphanumeric()
                    || matches!(ch, '@' | '*' | '_' | '+' | '-' | '.' | '/')
                {
                    out.push(ch);
                } else if (ch as u32) < 0x100 {
                    out.push_str(&format!("%{:02X}", ch as u32));
                } else {
                    out.push_str(&format!("%u{:04X}", ch as u32));
                }
            }
            Some(Val::from_str(out))
        }
        "unescape" => {
            let s = args.first().map_or(String::new(), Val::to_str);
            let mut out = String::with_capacity(s.len());
            let bytes = s.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                if bytes[i] == b'%'
                    && i + 5 < bytes.len()
                    && matches!(bytes[i + 1], b'u' | b'U')
                    && let (Some(h0), Some(h1), Some(h2), Some(h3)) = (
                        hex_digit(bytes[i + 2]),
                        hex_digit(bytes[i + 3]),
                        hex_digit(bytes[i + 4]),
                        hex_digit(bytes[i + 5]),
                    )
                {
                    let code =
                        ((h0 as u32) << 12) | ((h1 as u32) << 8) | ((h2 as u32) << 4) | (h3 as u32);
                    if let Some(ch) = char::from_u32(code) {
                        out.push(ch);
                        i += 6;
                        continue;
                    }
                }
                if bytes[i] == b'%'
                    && i + 2 < bytes.len()
                    && let (Some(hi), Some(lo)) = (hex_digit(bytes[i + 1]), hex_digit(bytes[i + 2]))
                {
                    out.push(((hi << 4) | lo) as char);
                    i += 3;
                } else {
                    let ch = s[i..].chars().next().unwrap();
                    out.push(ch);
                    i += ch.len_utf8();
                }
            }
            Some(Val::from_str(out))
        }
        _ => None,
    }
}

fn hex_digit(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// The number that `digits` write in hexadecimal, if all of them are digits.
fn hex_number(digits: &[u8]) -> Option<u32> {
    digits
        .iter()
        .try_fold(0u32, |n, &b| Some((n << 4) | u32::from(hex_digit(b)?)))
}

fn char_to_byte_index(s: &str, char_idx: usize) -> usize {
    if s.is_ascii() {
        return char_idx.min(s.len());
    }
    s.char_indices().nth(char_idx).map_or(s.len(), |(b, _)| b)
}

fn eval_string_method(s: &str, method: &str, args: &[Val]) -> Option<Val> {
    let char_len = if s.is_ascii() {
        s.len()
    } else {
        s.chars().count()
    };
    Some(match method {
        "substring" => {
            let mut a = args
                .first()
                .map_or(0, |v| (v.to_num().max(0.0) as usize).min(char_len));
            let mut b = args
                .get(1)
                .map_or(char_len, |v| (v.to_num().max(0.0) as usize).min(char_len));
            if a > b {
                std::mem::swap(&mut a, &mut b);
            }
            let ba = char_to_byte_index(s, a);
            let bb = char_to_byte_index(s, b);
            Val::from_str(&s[ba..bb])
        }
        "substr" => {
            let start_f = args.first().map_or(0.0, Val::to_num);
            let start = if start_f < 0.0 {
                (char_len as isize + start_f as isize).max(0) as usize
            } else {
                (start_f as usize).min(char_len)
            };
            let count = args.get(1).map_or(char_len - start, |v| {
                (v.to_num().max(0.0) as usize).min(char_len - start)
            });
            let ba = char_to_byte_index(s, start);
            let bb = char_to_byte_index(s, start + count);
            Val::from_str(&s[ba..bb])
        }
        "slice" => {
            let resolve = |n: f64, default: usize| -> usize {
                if n.is_nan() {
                    return default;
                }
                if n < 0.0 {
                    (char_len as isize + n as isize).max(0) as usize
                } else {
                    (n as usize).min(char_len)
                }
            };
            let start = args.first().map_or(0, |v| resolve(v.to_num(), 0));
            let end = args
                .get(1)
                .map_or(char_len, |v| resolve(v.to_num(), char_len));
            if start >= end {
                Val::from_str("")
            } else {
                let ba = char_to_byte_index(s, start);
                let bb = char_to_byte_index(s, end);
                Val::from_str(&s[ba..bb])
            }
        }
        "indexOf" => {
            let needle = args.first().map_or(String::new(), Val::to_str);
            let from = args
                .get(1)
                .map_or(0, |v| (v.to_num().max(0.0) as usize).min(char_len));
            let byte_from = char_to_byte_index(s, from);
            match s[byte_from..].find(&needle) {
                Some(bpos) => {
                    let cpos = if s.is_ascii() {
                        byte_from + bpos
                    } else {
                        s[..byte_from + bpos].chars().count()
                    };
                    Val::Num(cpos as f64)
                }
                None => Val::Num(-1.0),
            }
        }
        "lastIndexOf" => {
            let needle = args.first().map_or(String::new(), Val::to_str);
            match s.rfind(&needle) {
                Some(bpos) => {
                    let cpos = if s.is_ascii() {
                        bpos
                    } else {
                        s[..bpos].chars().count()
                    };
                    Val::Num(cpos as f64)
                }
                None => Val::Num(-1.0),
            }
        }
        "charAt" => {
            let idx = args.first().map_or(0.0, Val::to_num);
            if idx < 0.0 || idx.is_nan() {
                return Some(Val::from_str(""));
            }
            let ui = idx as usize;
            if s.is_ascii() {
                s.as_bytes().get(ui).map_or(Val::from_str(""), |&b| {
                    Val::from_str((b as char).to_string())
                })
            } else {
                s.chars()
                    .nth(ui)
                    .map_or(Val::from_str(""), |c| Val::from_str(c.to_string()))
            }
        }
        "charCodeAt" => {
            let idx = args.first().map_or(0.0, Val::to_num);
            if idx < 0.0 || idx.is_nan() {
                return Some(Val::Num(f64::NAN));
            }
            let ui = idx as usize;
            if s.is_ascii() {
                s.as_bytes()
                    .get(ui)
                    .map_or(Val::Num(f64::NAN), |&b| Val::Num(b as f64))
            } else {
                s.chars()
                    .nth(ui)
                    .map_or(Val::Num(f64::NAN), |c| Val::Num(c as u32 as f64))
            }
        }
        "toLowerCase" => Val::from_str(s.to_lowercase()),
        "toUpperCase" => Val::from_str(s.to_uppercase()),
        "split" => {
            let sep = args.first().map(Val::to_str);
            let parts: Vec<Val> = match sep {
                None => vec![Val::from_str(s)],
                Some(ref sp) if sp.is_empty() => {
                    s.chars().map(|c| Val::from_str(c.to_string())).collect()
                }
                Some(ref sp) => s.split(sp.as_str()).map(Val::from_str).collect(),
            };
            Val::new_array(parts)
        }
        "replace" => {
            let from = args.first().map_or(String::new(), Val::to_str);
            let to = args.get(1).map_or(String::new(), Val::to_str);
            Val::from_str(s.replacen(&from, &to, 1))
        }
        _ => return None,
    })
}

fn eval_array_method(a: &ArrayRef, depth: u8, method: &str, args: &[Val]) -> Option<Val> {
    Some(match method {
        "join" => {
            let sep = args.first().map_or(",".to_string(), Val::to_str);
            let Ok(items) = a.0.try_borrow() else {
                return Some(Val::from_str(""));
            };
            let mut out = String::new();
            for (i, item) in items.iter().enumerate() {
                let sep = if i > 0 { sep.as_str() } else { "" };
                let piece = match item {
                    Val::Undefined | Val::Null => String::new(),
                    other => other.to_str(),
                };
                if out.len() + sep.len() + piece.len() > MAX_STR_LEN {
                    break;
                }
                out.push_str(sep);
                out.push_str(&piece);
            }
            Val::from_str(out)
        }
        "push" => {
            if let Ok(mut items) = a.0.try_borrow_mut() {
                for v in args {
                    if items.len() < MAX_ITEMS {
                        items.push(v.clone());
                    }
                }
                return Some(Val::Num(items.len() as f64));
            }
            Val::Undefined
        }
        "pop" => {
            a.0.try_borrow_mut()
                .ok()
                .and_then(|mut items| items.pop())
                .unwrap_or(Val::Undefined)
        }
        "reverse" => {
            if let Ok(mut items) = a.0.try_borrow_mut() {
                items.reverse();
            }
            Val::Array(a.clone(), depth)
        }
        "slice" => {
            let Ok(items) = a.0.try_borrow() else {
                return Some(Val::new_array(Vec::new()));
            };
            let len = items.len();
            let resolve = |n: f64, default: usize| -> usize {
                if n.is_nan() {
                    return default;
                }
                if n < 0.0 {
                    (len as isize + n as isize).max(0) as usize
                } else {
                    (n as usize).min(len)
                }
            };
            let start = args.first().map_or(0, |v| resolve(v.to_num(), 0));
            let end = args.get(1).map_or(len, |v| resolve(v.to_num(), len));
            if start >= end {
                Val::new_array(Vec::new())
            } else {
                Val::new_array(items[start..end].to_vec())
            }
        }
        "concat" => {
            let mut out = a.0.try_borrow().map_or(Vec::new(), |v| v.list.clone());
            for arg in args {
                match arg {
                    Val::Array(other, _) => {
                        if let Ok(ov) = other.0.try_borrow() {
                            for item in ov.iter() {
                                if out.len() < MAX_ITEMS {
                                    out.push(item.clone());
                                }
                            }
                        }
                    }
                    other => {
                        if out.len() < MAX_ITEMS {
                            out.push(other.clone());
                        }
                    }
                }
            }
            Val::new_array(out)
        }
        _ => return None,
    })
}

/// The date that `new Date(...)` makes of `args`, with the clock at `now`:
/// now, a time in milliseconds, a date as text, or the numbers of a year, a
/// month from 0 and so on.
fn date_of(now: Clock, args: &[Val]) -> Option<Clock> {
    let ms = match args {
        [] => return Some(now),
        [Val::Str(text)] => parse_date(text)?,
        [time] => time.to_num(),
        _ => {
            let part = |i: usize, missing: f64| args.get(i).map_or(missing, Val::to_num).trunc();
            let time = [part(3, 0.0), part(4, 0.0), part(5, 0.0)];
            date_ms(part(0, 0.0), part(1, 0.0), part(2, 1.0), time)? + part(6, 0.0)
        }
    };
    // The furthest time from 1970 that a date holds (ECMA-262, 15.9.1.1).
    if ms.is_nan() || ms.abs() > 8.64e15 {
        return None;
    }
    Clock::from_epoch_ms(ms as i64)
}

/// The milliseconds from 1970 to a date and its hours, minutes and seconds.
/// A part outside its range counts on from there: day 0 is the last one of
/// the month before. A year below 100 is in the 20th century (ECMA-262,
/// 15.9.3.1).
fn date_ms(year: f64, month: f64, day: f64, time: [f64; 3]) -> Option<f64> {
    let century = if (0.0..100.0).contains(&year) {
        1900.0
    } else {
        0.0
    };
    let months = (century + year) * 12.0 + month;
    if months.is_nan() || months.abs() > 3e6 {
        return None;
    }
    let months = months as i64;
    let first = chrono::NaiveDate::from_ymd_opt(
        months.div_euclid(12) as i32,
        months.rem_euclid(12) as u32 + 1,
        1,
    )?;
    let first = first.and_hms_opt(0, 0, 0)?.and_utc().timestamp() as f64;
    let [hours, minutes, seconds] = time;
    let hours = (day - 1.0) * 24.0 + hours;
    Some((first + (hours * 60.0 + minutes) * 60.0 + seconds) * 1000.0)
}

/// Read a date written as "December 24, 2001 18:30:00", "24 Dec 2001" or
/// "12/24/2001 6:30 PM". The name of the day and the time zone don't count.
/// JScript takes "2001/12/24" and "12-24-2001", but not "2001-12-24"
/// (fixtures/probe-webbrowser/jscript-dates.js).
fn parse_date(text: &str) -> Option<f64> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let mut named_month = None;
    let mut numbers = Vec::new();
    let mut dashes = false;
    let mut time = [0.0f64; 3];
    let words = text.split(|c: char| c.is_ascii_whitespace() || c == ',');
    for word in words.filter(|w| !w.is_empty()) {
        if word.contains(':') {
            for (slot, part) in time.iter_mut().zip(word.split(':')) {
                *slot = part.parse().ok()?;
            }
        } else if word.starts_with(|c: char| c.is_ascii_digit()) {
            dashes |= word.contains('-');
            for part in word.split(['/', '-']) {
                numbers.push(part.parse::<f64>().ok()?);
            }
        } else {
            let name = word.to_ascii_lowercase();
            match name.as_str() {
                "am" if time[0] == 12.0 => time[0] = 0.0,
                "pm" if time[0] < 12.0 => time[0] += 12.0,
                _ => {}
            }
            if let Some(month) = MONTHS.iter().position(|m| name.starts_with(m)) {
                named_month = Some(month as f64);
            }
        }
    }
    let (year, month, day) = match (named_month, numbers.as_slice()) {
        (Some(month), &[day, year]) if day < 32.0 => (year, month, day),
        (Some(month), &[year, day]) => (year, month, day),
        (None, &[month, day, year]) if month < 13.0 => (year, month - 1.0, day),
        (None, &[year, month, day]) if year > 31.0 && !dashes => (year, month - 1.0, day),
        _ => return None,
    };
    date_ms(year, month, day, time)
}

/// A date's object, whose numbers are all NaN without a `clock`.
fn make_date_object(clock: Option<Clock>) -> Val {
    let mut map = HashMap::new();
    map.insert("__date__".to_string(), Val::Bool(true));
    let Some(clock) = clock else {
        return Val::new_object(map);
    };
    map.insert("year".to_string(), Val::Num(clock.year as f64));
    map.insert("month".to_string(), Val::Num(clock.month as f64));
    map.insert("day".to_string(), Val::Num(clock.day as f64));
    map.insert("dow".to_string(), Val::Num(clock.dow as f64));
    map.insert("hours".to_string(), Val::Num(clock.hours as f64));
    map.insert("minutes".to_string(), Val::Num(clock.minutes as f64));
    map.insert("seconds".to_string(), Val::Num(clock.seconds as f64));
    map.insert("epoch_ms".to_string(), Val::Num(clock.epoch_ms as f64));
    Val::new_object(map)
}

fn eval_date_method(o: &ObjectRef, method: &str) -> Option<Val> {
    let Ok(m) = o.0.try_borrow() else {
        return Some(Val::Undefined);
    };
    let get = |k: &str| m.get(k).map_or(f64::NAN, Val::to_num);
    Some(match method {
        "getFullYear" => Val::Num(get("year")),
        // JScript gives the years 1900 to 1999 less 1900, and all others in
        // full, as fixtures/probe-webbrowser/jscript-dates.js shows on the
        // real engine. Microsoft's [MS-ES3], 2.1.163, says otherwise: that
        // JScript 5.x's getYear is the same as getFullYear, which would
        // make 1998 of 98. ECMA-262, B.2.4, subtracts 1900 from every year.
        "getYear" => Val::Num(match get("year") {
            year if (1900.0..2000.0).contains(&year) => year - 1900.0,
            year => year,
        }),
        "getMonth" => Val::Num(get("month")),
        "getDate" => Val::Num(get("day")),
        "getDay" => Val::Num(get("dow")),
        "getHours" => Val::Num(get("hours")),
        "getMinutes" => Val::Num(get("minutes")),
        "getSeconds" => Val::Num(get("seconds")),
        "getTime" => Val::Num(get("epoch_ms")),
        _ => return None,
    })
}

fn is_document_write(callee: &Expr) -> bool {
    let Expr::Member(obj, method) = callee else {
        return false;
    };
    if method != "write" && method != "writeln" {
        return false;
    }
    match obj.as_ref() {
        Expr::Ident(n) => n == "document",
        Expr::Member(w, d) => {
            matches!(w.as_ref(), Expr::Ident(n) if n == "window") && d == "document"
        }
        _ => false,
    }
}

enum Flow {
    Next,
    Break,
    Continue,
    Return(Val),
    Throw(Val),
    Abort,
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Ident(String),
    Num(f64),
    Str(String),
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Semi,
    Comma,
    Dot,
    Question,
    Colon,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    PlusPlus,
    MinusMinus,
    Eq,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    EqEq,
    BangEq,
    StrictEq,
    StrictNe,
    Bang,
    Lt,
    Le,
    Gt,
    Ge,
    AndAnd,
    OrOr,
    Eof,
}

fn tokenize(src: &str) -> Result<Vec<Tok>, char> {
    let bytes = src.as_bytes();
    let mut i = 0;
    let mut at_line_start = true;
    let mut out = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' || b == b'\r' {
            at_line_start = true;
            i += 1;
            continue;
        }
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // HTML comment markers inside `<script>`: `<!--` anywhere, `-->` only
        // at start of line so `while (n-->0)` still parses as `--` and `>`.
        if bytes[i..].starts_with(b"<!--") || (at_line_start && bytes[i..].starts_with(b"-->")) {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        at_line_start = false;
        if bytes[i..].starts_with(b"//") {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if bytes[i..].starts_with(b"/*") {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        if b == b'"' || b == b'\'' {
            let q = b;
            i += 1;
            let mut s = String::new();
            while i < bytes.len() && bytes[i] != q {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 1;
                    let ch = src[i..].chars().next().unwrap();
                    i += ch.len_utf8();
                    match ch {
                        'n' => s.push('\n'),
                        'r' => s.push('\r'),
                        't' => s.push('\t'),
                        'b' => s.push('\u{8}'),
                        'f' => s.push('\u{c}'),
                        'x' | 'u' => {
                            let digits = if ch == 'x' { 2 } else { 4 };
                            match bytes.get(i..i + digits).and_then(hex_number) {
                                Some(code) => {
                                    s.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                                    i += digits;
                                }
                                None => s.push(ch),
                            }
                        }
                        other => s.push(other),
                    }
                } else {
                    let ch = src[i..].chars().next().unwrap();
                    s.push(ch);
                    i += ch.len_utf8();
                }
            }
            if i < bytes.len() {
                i += 1;
            }
            out.push(Tok::Str(s));
            continue;
        }
        let digit_at = |i: usize| bytes.get(i).is_some_and(u8::is_ascii_digit);
        if b.is_ascii_digit() || (b == b'.' && digit_at(i + 1)) {
            let start = i;
            if b == b'0' && i + 1 < bytes.len() && matches!(bytes[i + 1], b'x' | b'X') {
                i += 2;
                let hex_start = i;
                while i < bytes.len() && bytes[i].is_ascii_hexdigit() {
                    i += 1;
                }
                let n = u64::from_str_radix(&src[hex_start..i], 16).unwrap_or(0) as f64;
                out.push(Tok::Num(n));
                continue;
            }
            while digit_at(i) {
                i += 1;
            }
            if bytes.get(i) == Some(&b'.') {
                i += 1;
                while digit_at(i) {
                    i += 1;
                }
            }
            if matches!(bytes.get(i), Some(b'e' | b'E')) {
                let sign = usize::from(matches!(bytes.get(i + 1), Some(b'+' | b'-')));
                if digit_at(i + 1 + sign) {
                    i += 1 + sign;
                    while digit_at(i) {
                        i += 1;
                    }
                }
            }
            let n = src[start..i].parse::<f64>().unwrap_or(0.0);
            out.push(Tok::Num(n));
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' || b == b'$' {
            let start = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'$')
            {
                i += 1;
            }
            out.push(Tok::Ident(src[start..i].to_string()));
            continue;
        }
        let three = if i + 2 < bytes.len() {
            &bytes[i..i + 3]
        } else {
            &[]
        };
        if three == b"===" {
            out.push(Tok::StrictEq);
            i += 3;
            continue;
        }
        if three == b"!==" {
            out.push(Tok::StrictNe);
            i += 3;
            continue;
        }
        let two = if i + 1 < bytes.len() {
            &bytes[i..i + 2]
        } else {
            &[]
        };
        if let Some(tok) = match two {
            b"++" => Some(Tok::PlusPlus),
            b"--" => Some(Tok::MinusMinus),
            b"+=" => Some(Tok::PlusEq),
            b"-=" => Some(Tok::MinusEq),
            b"*=" => Some(Tok::StarEq),
            b"/=" => Some(Tok::SlashEq),
            b"==" => Some(Tok::EqEq),
            b"!=" => Some(Tok::BangEq),
            b"<=" => Some(Tok::Le),
            b">=" => Some(Tok::Ge),
            b"&&" => Some(Tok::AndAnd),
            b"||" => Some(Tok::OrOr),
            _ => None,
        } {
            out.push(tok);
            i += 2;
            continue;
        }
        let one = match b {
            b'(' => Some(Tok::LParen),
            b')' => Some(Tok::RParen),
            b'{' => Some(Tok::LBrace),
            b'}' => Some(Tok::RBrace),
            b'[' => Some(Tok::LBracket),
            b']' => Some(Tok::RBracket),
            b';' => Some(Tok::Semi),
            b',' => Some(Tok::Comma),
            b'.' => Some(Tok::Dot),
            b'?' => Some(Tok::Question),
            b':' => Some(Tok::Colon),
            b'+' => Some(Tok::Plus),
            b'-' => Some(Tok::Minus),
            b'*' => Some(Tok::Star),
            b'/' => Some(Tok::Slash),
            b'%' => Some(Tok::Percent),
            b'=' => Some(Tok::Eq),
            b'!' => Some(Tok::Bang),
            b'<' => Some(Tok::Lt),
            b'>' => Some(Tok::Gt),
            _ => None,
        };
        if let Some(tok) = one {
            out.push(tok);
            i += 1;
        } else {
            let ch = src[i..].chars().next().unwrap_or('?');
            return Err(ch);
        }
    }
    out.push(Tok::Eof);
    Ok(out)
}

#[derive(Clone, Debug)]
enum Stmt {
    Empty,
    Block(Vec<Stmt>),
    Var(Vec<(String, Option<Expr>)>),
    Expr(Expr),
    If(Expr, Box<Stmt>, Option<Box<Stmt>>),
    Switch(Expr, Vec<(Option<Expr>, Vec<Stmt>)>),
    For(Option<Box<Stmt>>, Option<Expr>, Option<Expr>, Box<Stmt>),
    While(Expr, Box<Stmt>),
    DoWhile(Box<Stmt>, Expr),
    Try(Vec<Stmt>, Option<(String, Vec<Stmt>)>, Option<Vec<Stmt>>),
    Throw(Expr),
    FuncDecl(String, FuncDef),
    Return(Option<Expr>),
    Break,
    Continue,
}

#[derive(Clone, Debug)]
enum Expr {
    Num(f64),
    Str(Rc<str>),
    Bool(bool),
    Null,
    Ident(String),
    Function(Rc<FuncDef>),
    ArrayLit(Vec<Expr>),
    New(String, Vec<Expr>),
    Member(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    Unary(UnOp, Box<Expr>),
    Update(UpOp, Box<Expr>, bool),
    Ternary(Box<Expr>, Box<Expr>, Box<Expr>),
    BinChain(Box<Expr>, Vec<(BinOp, Expr)>),
    Assign(Box<Expr>, Box<Expr>),
    /// `target op= value`.
    Compound(Box<Expr>, BinOp, Box<Expr>),
    Seq(Vec<Expr>),
    Call(Box<Expr>, Vec<Expr>),
}

#[derive(Clone, Copy, Debug)]
enum UnOp {
    Pos,
    Neg,
    Not,
    Typeof,
    Void,
}

#[derive(Clone, Copy, Debug)]
enum UpOp {
    Inc,
    Dec,
}

#[derive(Clone, Copy, Debug)]
enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Ne,
    StrictEq,
    StrictNe,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

struct Parser<'a> {
    toks: &'a [Tok],
    pos: usize,
    depth: usize,
    aborted: bool,
}

impl<'a> Parser<'a> {
    fn new(toks: &'a [Tok]) -> Self {
        Self {
            toks,
            pos: 0,
            depth: 0,
            aborted: false,
        }
    }

    fn peek(&self) -> &Tok {
        self.toks.get(self.pos).unwrap_or(&Tok::Eof)
    }

    fn bump(&mut self) -> Tok {
        let t = self.peek().clone();
        if self.pos < self.toks.len() {
            self.pos += 1;
        }
        t
    }

    fn eat(&mut self, expected: &Tok) -> bool {
        if self.peek() == expected {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, expected: &Tok) {
        if !self.eat(expected) {
            self.aborted = true;
        }
    }

    fn parse_expr_seq(&mut self) -> Expr {
        let first = self.parse_expr();
        if !self.eat(&Tok::Comma) {
            return first;
        }
        let mut list = vec![first];
        loop {
            list.push(self.parse_expr());
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        Expr::Seq(list)
    }

    fn is_kw(&self, kw: &str) -> bool {
        matches!(self.peek(), Tok::Ident(s) if s == kw)
    }

    fn parse_program(&mut self) -> Vec<Stmt> {
        let mut out = Vec::new();
        while !matches!(self.peek(), Tok::Eof) && !self.aborted {
            let before = self.pos;
            out.push(self.parse_stmt());
            if self.pos == before {
                self.aborted = true;
                break;
            }
        }
        out
    }

    fn parse_stmt(&mut self) -> Stmt {
        if self.depth >= MAX_PARSE_DEPTH {
            self.aborted = true;
            return Stmt::Empty;
        }
        self.depth += 1;
        let res = self.parse_stmt_inner();
        self.depth -= 1;
        res
    }

    fn parse_block_stmts(&mut self) -> Vec<Stmt> {
        let mut body = Vec::new();
        if self.eat(&Tok::LBrace) {
            while !matches!(self.peek(), Tok::RBrace | Tok::Eof) && !self.aborted {
                let before = self.pos;
                body.push(self.parse_stmt());
                if self.pos == before {
                    self.aborted = true;
                    break;
                }
            }
            self.eat(&Tok::RBrace);
        }
        body
    }

    fn parse_func_def(&mut self) -> FuncDef {
        let mut params = Vec::new();
        self.eat(&Tok::LParen);
        while !matches!(self.peek(), Tok::RParen | Tok::Eof) {
            if let Tok::Ident(p) = self.bump() {
                params.push(p);
            }
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.eat(&Tok::RParen);
        let body = match self.parse_stmt() {
            Stmt::Block(b) => b,
            other => vec![other],
        };
        FuncDef { params, body }
    }

    fn parse_stmt_inner(&mut self) -> Stmt {
        if self.eat(&Tok::Semi) {
            return Stmt::Empty;
        }
        if matches!(self.peek(), Tok::LBrace) {
            return Stmt::Block(self.parse_block_stmts());
        }
        if self.is_kw("var") {
            self.bump();
            let decls = self.parse_var_decls();
            self.eat(&Tok::Semi);
            return Stmt::Var(decls);
        }
        if self.is_kw("function") {
            self.bump();
            let name = match self.peek().clone() {
                Tok::Ident(s) => {
                    self.bump();
                    s
                }
                _ => String::new(),
            };
            let def = self.parse_func_def();
            return Stmt::FuncDecl(name, def);
        }
        if self.is_kw("if") {
            self.bump();
            self.eat(&Tok::LParen);
            let cond = self.parse_expr();
            self.eat(&Tok::RParen);
            let then_s = Box::new(self.parse_stmt());
            let else_s = if self.is_kw("else") {
                self.bump();
                Some(Box::new(self.parse_stmt()))
            } else {
                None
            };
            return Stmt::If(cond, then_s, else_s);
        }
        if self.is_kw("switch") {
            self.bump();
            self.eat(&Tok::LParen);
            let disc = self.parse_expr();
            self.eat(&Tok::RParen);
            self.eat(&Tok::LBrace);
            let mut cases = Vec::new();
            while !matches!(self.peek(), Tok::RBrace | Tok::Eof) && !self.aborted {
                let test = if self.is_kw("case") {
                    self.bump();
                    let e = self.parse_expr();
                    self.eat(&Tok::Colon);
                    Some(e)
                } else if self.is_kw("default") {
                    self.bump();
                    self.eat(&Tok::Colon);
                    None
                } else {
                    self.aborted = true;
                    break;
                };
                let mut body = Vec::new();
                while !matches!(self.peek(), Tok::RBrace | Tok::Eof)
                    && !self.is_kw("case")
                    && !self.is_kw("default")
                    && !self.aborted
                {
                    let before = self.pos;
                    body.push(self.parse_stmt());
                    if self.pos == before {
                        self.aborted = true;
                        break;
                    }
                }
                cases.push((test, body));
            }
            self.eat(&Tok::RBrace);
            return Stmt::Switch(disc, cases);
        }
        if self.is_kw("for") {
            self.bump();
            self.expect(&Tok::LParen);
            let init = if self.eat(&Tok::Semi) {
                None
            } else if self.is_kw("var") {
                self.bump();
                let d = self.parse_var_decls();
                if self.is_kw("in") {
                    self.aborted = true;
                    return Stmt::Empty;
                }
                self.expect(&Tok::Semi);
                Some(Box::new(Stmt::Var(d)))
            } else {
                let e = self.parse_expr_seq();
                if self.is_kw("in") {
                    self.aborted = true;
                    return Stmt::Empty;
                }
                self.expect(&Tok::Semi);
                Some(Box::new(Stmt::Expr(e)))
            };
            let cond = if self.eat(&Tok::Semi) {
                None
            } else {
                let e = self.parse_expr();
                self.expect(&Tok::Semi);
                Some(e)
            };
            let update = if self.eat(&Tok::RParen) {
                None
            } else {
                let e = self.parse_expr_seq();
                self.expect(&Tok::RParen);
                Some(e)
            };
            let body = Box::new(self.parse_stmt());
            return Stmt::For(init, cond, update, body);
        }
        if self.is_kw("while") {
            self.bump();
            self.eat(&Tok::LParen);
            let cond = self.parse_expr();
            self.eat(&Tok::RParen);
            let body = Box::new(self.parse_stmt());
            return Stmt::While(cond, body);
        }
        if self.is_kw("do") {
            self.bump();
            let body = Box::new(self.parse_stmt());
            if self.is_kw("while") {
                self.bump();
            }
            self.eat(&Tok::LParen);
            let cond = self.parse_expr();
            self.eat(&Tok::RParen);
            self.eat(&Tok::Semi);
            return Stmt::DoWhile(body, cond);
        }
        if self.is_kw("try") {
            self.bump();
            let try_body = self.parse_block_stmts();
            let catch_clause = if self.is_kw("catch") {
                self.bump();
                let mut err_name = String::new();
                if self.eat(&Tok::LParen) {
                    if let Tok::Ident(n) = self.bump() {
                        err_name = n;
                    }
                    self.eat(&Tok::RParen);
                }
                Some((err_name, self.parse_block_stmts()))
            } else {
                None
            };
            let finally_body = if self.is_kw("finally") {
                self.bump();
                Some(self.parse_block_stmts())
            } else {
                None
            };
            return Stmt::Try(try_body, catch_clause, finally_body);
        }
        if self.is_kw("throw") {
            self.bump();
            let e = self.parse_expr();
            self.eat(&Tok::Semi);
            return Stmt::Throw(e);
        }
        if self.is_kw("return") {
            self.bump();
            let val = if matches!(self.peek(), Tok::Semi | Tok::RBrace | Tok::Eof) {
                None
            } else {
                Some(self.parse_expr())
            };
            self.eat(&Tok::Semi);
            return Stmt::Return(val);
        }
        if self.is_kw("break") {
            self.bump();
            self.eat(&Tok::Semi);
            return Stmt::Break;
        }
        if self.is_kw("continue") {
            self.bump();
            self.eat(&Tok::Semi);
            return Stmt::Continue;
        }
        let expr = self.parse_expr_seq();
        self.eat(&Tok::Semi);
        Stmt::Expr(expr)
    }

    fn parse_var_decls(&mut self) -> Vec<(String, Option<Expr>)> {
        let mut decls = Vec::new();
        while let Tok::Ident(s) = self.peek().clone() {
            self.bump();
            let init = if self.eat(&Tok::Eq) {
                Some(self.parse_expr())
            } else {
                None
            };
            decls.push((s, init));
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        decls
    }

    fn parse_expr(&mut self) -> Expr {
        if self.depth >= MAX_PARSE_DEPTH {
            self.aborted = true;
            return Expr::Null;
        }
        self.depth += 1;
        let lhs = self.parse_ternary();
        let res = if self.eat(&Tok::Eq) {
            let rhs = self.parse_expr();
            Expr::Assign(Box::new(lhs), Box::new(rhs))
        } else if let Some(op) = match self.peek() {
            Tok::PlusEq => Some(BinOp::Add),
            Tok::MinusEq => Some(BinOp::Sub),
            Tok::StarEq => Some(BinOp::Mul),
            Tok::SlashEq => Some(BinOp::Div),
            _ => None,
        } {
            self.bump();
            let rhs = self.parse_expr();
            Expr::Compound(Box::new(lhs), op, Box::new(rhs))
        } else {
            lhs
        };
        self.depth -= 1;
        res
    }

    fn parse_ternary(&mut self) -> Expr {
        let cond = self.parse_or();
        if self.eat(&Tok::Question) {
            let then_e = self.parse_expr();
            self.eat(&Tok::Colon);
            let else_e = self.parse_expr();
            Expr::Ternary(Box::new(cond), Box::new(then_e), Box::new(else_e))
        } else {
            cond
        }
    }

    fn parse_or(&mut self) -> Expr {
        let first = self.parse_and();
        let mut rest = Vec::new();
        while self.eat(&Tok::OrOr) {
            rest.push((BinOp::Or, self.parse_and()));
        }
        if rest.is_empty() {
            first
        } else {
            Expr::BinChain(Box::new(first), rest)
        }
    }

    fn parse_and(&mut self) -> Expr {
        let first = self.parse_eq();
        let mut rest = Vec::new();
        while self.eat(&Tok::AndAnd) {
            rest.push((BinOp::And, self.parse_eq()));
        }
        if rest.is_empty() {
            first
        } else {
            Expr::BinChain(Box::new(first), rest)
        }
    }

    fn parse_eq(&mut self) -> Expr {
        let first = self.parse_rel();
        let mut rest = Vec::new();
        loop {
            let op = match self.peek() {
                Tok::EqEq => BinOp::Eq,
                Tok::BangEq => BinOp::Ne,
                Tok::StrictEq => BinOp::StrictEq,
                Tok::StrictNe => BinOp::StrictNe,
                _ => break,
            };
            self.bump();
            rest.push((op, self.parse_rel()));
        }
        if rest.is_empty() {
            first
        } else {
            Expr::BinChain(Box::new(first), rest)
        }
    }

    fn parse_rel(&mut self) -> Expr {
        let first = self.parse_add();
        let mut rest = Vec::new();
        loop {
            let op = match self.peek() {
                Tok::Lt => BinOp::Lt,
                Tok::Le => BinOp::Le,
                Tok::Gt => BinOp::Gt,
                Tok::Ge => BinOp::Ge,
                _ => break,
            };
            self.bump();
            rest.push((op, self.parse_add()));
        }
        if rest.is_empty() {
            first
        } else {
            Expr::BinChain(Box::new(first), rest)
        }
    }

    fn parse_add(&mut self) -> Expr {
        let first = self.parse_mul();
        let mut rest = Vec::new();
        loop {
            let op = match self.peek() {
                Tok::Plus => BinOp::Add,
                Tok::Minus => BinOp::Sub,
                _ => break,
            };
            self.bump();
            rest.push((op, self.parse_mul()));
        }
        if rest.is_empty() {
            first
        } else {
            Expr::BinChain(Box::new(first), rest)
        }
    }

    fn parse_mul(&mut self) -> Expr {
        let first = self.parse_unary();
        let mut rest = Vec::new();
        loop {
            let op = match self.peek() {
                Tok::Star => BinOp::Mul,
                Tok::Slash => BinOp::Div,
                Tok::Percent => BinOp::Mod,
                _ => break,
            };
            self.bump();
            rest.push((op, self.parse_unary()));
        }
        if rest.is_empty() {
            first
        } else {
            Expr::BinChain(Box::new(first), rest)
        }
    }

    fn parse_unary(&mut self) -> Expr {
        if self.depth >= MAX_PARSE_DEPTH {
            self.aborted = true;
            return Expr::Null;
        }
        self.depth += 1;
        let res = if self.is_kw("typeof") {
            self.bump();
            Expr::Unary(UnOp::Typeof, Box::new(self.parse_unary()))
        } else if self.is_kw("void") {
            self.bump();
            Expr::Unary(UnOp::Void, Box::new(self.parse_unary()))
        } else {
            match self.peek() {
                Tok::Plus => {
                    self.bump();
                    Expr::Unary(UnOp::Pos, Box::new(self.parse_unary()))
                }
                Tok::Minus => {
                    self.bump();
                    Expr::Unary(UnOp::Neg, Box::new(self.parse_unary()))
                }
                Tok::Bang => {
                    self.bump();
                    Expr::Unary(UnOp::Not, Box::new(self.parse_unary()))
                }
                Tok::PlusPlus => {
                    self.bump();
                    Expr::Update(UpOp::Inc, Box::new(self.parse_unary()), true)
                }
                Tok::MinusMinus => {
                    self.bump();
                    Expr::Update(UpOp::Dec, Box::new(self.parse_unary()), true)
                }
                _ => self.parse_postfix(),
            }
        };
        self.depth -= 1;
        res
    }

    fn parse_postfix(&mut self) -> Expr {
        let mut e = self.parse_primary();
        let mut links = 0;
        loop {
            // Each link nests the tree one deeper, and dropping the tree
            // recurses into it: a long chain would overflow the host stack.
            if links > MAX_PARSE_DEPTH {
                self.aborted = true;
                break;
            }
            links += 1;
            if self.eat(&Tok::Dot) {
                let prop = match self.bump() {
                    Tok::Ident(s) => s,
                    _ => String::new(),
                };
                e = Expr::Member(Box::new(e), prop);
            } else if self.eat(&Tok::LBracket) {
                let idx = self.parse_expr();
                self.eat(&Tok::RBracket);
                e = Expr::Index(Box::new(e), Box::new(idx));
            } else if self.eat(&Tok::LParen) {
                let mut args = Vec::new();
                while !matches!(self.peek(), Tok::RParen | Tok::Eof) && !self.aborted {
                    args.push(self.parse_expr());
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.eat(&Tok::RParen);
                e = Expr::Call(Box::new(e), args);
            } else if self.eat(&Tok::PlusPlus) {
                e = Expr::Update(UpOp::Inc, Box::new(e), false);
            } else if self.eat(&Tok::MinusMinus) {
                e = Expr::Update(UpOp::Dec, Box::new(e), false);
            } else {
                break;
            }
        }
        e
    }

    fn parse_primary(&mut self) -> Expr {
        if self.is_kw("function") {
            self.bump();
            if let Tok::Ident(_) = self.peek() {
                self.bump();
            }
            return Expr::Function(Rc::new(self.parse_func_def()));
        }
        if self.is_kw("new") {
            self.bump();
            let ctor = match self.bump() {
                Tok::Ident(s) => s,
                _ => String::new(),
            };
            let mut args = Vec::new();
            if self.eat(&Tok::LParen) {
                while !matches!(self.peek(), Tok::RParen | Tok::Eof) && !self.aborted {
                    args.push(self.parse_expr());
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.eat(&Tok::RParen);
            }
            return Expr::New(ctor, args);
        }
        match self.bump() {
            Tok::Num(n) => Expr::Num(n),
            Tok::Str(s) => Expr::Str(Rc::from(s)),
            Tok::Ident(s) if s == "true" => Expr::Bool(true),
            Tok::Ident(s) if s == "false" => Expr::Bool(false),
            Tok::Ident(s) if s == "null" => Expr::Null,
            Tok::Ident(s) => Expr::Ident(s),
            Tok::LParen => {
                let e = self.parse_expr_seq();
                self.eat(&Tok::RParen);
                e
            }
            Tok::LBracket => {
                let mut items = Vec::new();
                while !matches!(self.peek(), Tok::RBracket | Tok::Eof) && !self.aborted {
                    items.push(self.parse_expr());
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.eat(&Tok::RBracket);
                Expr::ArrayLit(items)
            }
            _ => {
                self.aborted = true;
                Expr::Null
            }
        }
    }
}
