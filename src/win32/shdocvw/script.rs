//! Minimal JScript interpreter for `<script>` blocks in local HTML pages
//! hosted by the built-in WebBrowser control (such as `links.js` in Das
//! Geheimnis der Ringe, which populates tables via `window.document.write`).
//!
//! Only the synchronous script subset needed to generate HTML during page
//! load is implemented: `var` bindings, numbers, strings, booleans, arrays
//! (`new Array(...)`, `.length`, nested indexing, reference semantics),
//! objects, `function` declarations and expressions, `if`/`else`, `switch`,
//! `for`, `while`, `do..while`, `try`/`catch`/`finally`, `return`, ternary
//! `?:`, `typeof`, common built-ins (`navigator`, `document.all`, `Math`,
//! `Date`, `parseInt`, `String`/`Array` methods), and
//! `document.write`/`document.writeln` (with or without `window.`).
//! Execution is bounded by a step limit so a malformed script cannot stall
//! the emulator.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const MAX_STEPS: usize = 500_000;
const MAX_DEPTH: usize = 64;
const MAX_STR_LEN: usize = 1_048_576;
const MAX_PARSE_DEPTH: usize = 64;

/// A runtime value in the script engine.
#[derive(Clone, Debug)]
enum Val {
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    Str(Rc<str>),
    Array(Rc<RefCell<Vec<Val>>>),
    Object(Rc<RefCell<HashMap<String, Val>>>),
    Func(Rc<FuncDef>),
}

impl Val {
    fn from_str(s: impl Into<Rc<str>>) -> Self {
        Val::Str(s.into())
    }

    fn new_array(items: Vec<Val>) -> Self {
        Val::Array(Rc::new(RefCell::new(items)))
    }

    fn new_object(map: HashMap<String, Val>) -> Self {
        Val::Object(Rc::new(RefCell::new(map)))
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
            Val::Array(a) => {
                let Ok(items) = a.try_borrow() else {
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
            Val::Object(_) => "[object Object]".to_string(),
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
            Val::Array(_) | Val::Object(_) | Val::Func(_) => f64::NAN,
        }
    }

    fn to_bool(&self) -> bool {
        match self {
            Val::Undefined | Val::Null => false,
            Val::Bool(b) => *b,
            Val::Num(n) => *n != 0.0 && !n.is_nan(),
            Val::Str(s) => !s.is_empty(),
            Val::Array(_) | Val::Object(_) | Val::Func(_) => true,
        }
    }

    fn type_of(&self) -> &'static str {
        match self {
            Val::Undefined => "undefined",
            Val::Null => "object",
            Val::Bool(_) => "boolean",
            Val::Num(_) => "number",
            Val::Str(_) => "string",
            Val::Array(_) | Val::Object(_) => "object",
            Val::Func(_) => "function",
        }
    }

    fn eq_strict(&self, other: &Val) -> bool {
        match (self, other) {
            (Val::Undefined, Val::Undefined) | (Val::Null, Val::Null) => true,
            (Val::Bool(a), Val::Bool(b)) => a == b,
            (Val::Num(a), Val::Num(b)) => a == b,
            (Val::Str(a), Val::Str(b)) => a == b,
            (Val::Array(a), Val::Array(b)) => Rc::ptr_eq(a, b),
            (Val::Object(a), Val::Object(b)) => Rc::ptr_eq(a, b),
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
            (Val::Array(a), Val::Array(b)) => Rc::ptr_eq(a, b),
            (Val::Object(a), Val::Object(b)) => Rc::ptr_eq(a, b),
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
    pub warnings: Vec<String>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // Iteratively drain nested/cyclic Rc<RefCell<..>> containers so deep
        // chains like `a = [a]` never overflow the host stack or leak cycles.
        let mut work: Vec<Val> = self.globals.drain().map(|(_, v)| v).collect();
        while let Some(v) = work.pop() {
            match v {
                Val::Array(a) => {
                    if let Ok(mut guard) = a.try_borrow_mut() {
                        work.extend(guard.drain(..));
                    }
                }
                Val::Object(o) => {
                    if let Ok(mut guard) = o.try_borrow_mut() {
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

    fn exec_stmt(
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
                            if val.eq_strict(&cv) || val.eq_loose(&cv) {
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
                        Flow::Abort => return Flow::Abort,
                    }
                    if !self.eval_expr(cond, locals, out, depth).to_bool() {
                        break;
                    }
                }
                Flow::Next
            }
            Stmt::Try(try_body, _catch, finally_body) => {
                let flow = self.exec_block(try_body, locals, out, depth + 1);
                if let Some(fin) = finally_body {
                    let fflow = self.exec_block(fin, locals, out, depth + 1);
                    if !matches!(fflow, Flow::Next) {
                        return fflow;
                    }
                }
                flow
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
        if self.steps > MAX_STEPS || depth > MAX_DEPTH {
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
                            let len = (n as usize).min(16_384);
                            return Val::new_array(vec![Val::Undefined; len]);
                        }
                        Val::new_array(vals)
                    }
                    "Date" => make_date_object(),
                    "Object" => Val::new_object(HashMap::new()),
                    _ => {
                        self.warn(format!("shdocvw/script: unknown constructor `new {ctor}`"));
                        Val::new_object(HashMap::new())
                    }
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
                    Val::Array(a) => {
                        let i = iv.to_num();
                        if i >= 0.0 {
                            let ui = i as usize;
                            if let Ok(items) = a.try_borrow()
                                && ui < items.len()
                            {
                                return items[ui].clone();
                            }
                        }
                        Val::Undefined
                    }
                    Val::Object(o) => {
                        let key = iv.to_str();
                        o.try_borrow()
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
                        }
                    }
                }
                acc
            }
            Expr::Assign(lhs, rhs) => {
                let v = self.eval_expr(rhs, locals, out, depth + 1);
                self.assign(lhs, v.clone(), locals, out, depth + 1);
                v
            }
            Expr::Call(callee, args) => {
                if is_document_write(callee) {
                    let eval_args: Vec<Val> = args
                        .iter()
                        .map(|a| self.eval_expr(a, locals, out, depth + 1))
                        .collect();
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
                    return self.call_method(recv, method, &eval_args, locals, out, depth);
                }
                let eval_args: Vec<Val> = args
                    .iter()
                    .map(|a| self.eval_expr(a, locals, out, depth + 1))
                    .collect();
                if let Expr::Ident(name) = callee.as_ref() {
                    if let Some(res) = eval_global_builtin(name, &eval_args) {
                        return res;
                    }
                    if let Some(func) = self.functions.get(name).cloned() {
                        return self.invoke_func(&func, &eval_args, locals, out, depth);
                    }
                }
                let callee_val = self.eval_expr(callee, locals, out, depth + 1);
                if let Val::Func(func) = callee_val {
                    return self.invoke_func(&func, &eval_args, locals, out, depth);
                }
                self.warn(format!("shdocvw/script: unknown call `{callee:?}`"));
                Val::Undefined
            }
        }
    }

    fn invoke_func(
        &mut self,
        func: &FuncDef,
        eval_args: &[Val],
        locals: &mut Vec<HashMap<String, Val>>,
        out: &mut String,
        depth: usize,
    ) -> Val {
        if depth >= MAX_DEPTH {
            return Val::Undefined;
        }
        let mut frame = HashMap::new();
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
            _ => Val::Undefined,
        }
    }

    fn get_member(&self, v: &Val, prop: &str) -> Val {
        match v {
            Val::Array(a) if prop == "length" => {
                Val::Num(a.try_borrow().map_or(0, |v| v.len()) as f64)
            }
            Val::Str(s) if prop == "length" => Val::Num(s.chars().count() as f64),
            Val::Object(o) => o
                .try_borrow()
                .ok()
                .and_then(|m| m.get(prop).cloned())
                .unwrap_or(Val::Undefined),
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
            Val::Str(s) => eval_string_method(&s, method, args),
            Val::Array(a) => eval_array_method(&a, method, args),
            Val::Object(o) => {
                // Check if it is Math or a Date object or has a stored function.
                let is_math = self
                    .globals
                    .get("Math")
                    .is_some_and(|m| matches!(m, Val::Object(mo) if Rc::ptr_eq(mo, &o)));
                if is_math {
                    return self.eval_math_method(method, args);
                }
                if o.try_borrow().is_ok_and(|m| m.contains_key("__date__")) {
                    return eval_date_method(&o, method);
                }
                if let Some(Val::Func(func)) =
                    o.try_borrow().ok().and_then(|m| m.get(method).cloned())
                {
                    return self.invoke_func(&func, args, locals, out, depth);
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
        match lhs {
            Expr::Ident(name) => self.set_var(name, val, locals, false),
            Expr::Member(obj, prop) => {
                let target = self.eval_expr(obj, locals, out, depth + 1);
                if let Val::Object(o) = target
                    && let Ok(mut map) = o.try_borrow_mut()
                {
                    map.insert(prop.clone(), val);
                }
            }
            Expr::Index(base, idx) => {
                let target = self.eval_expr(base, locals, out, depth + 1);
                let iv = self.eval_expr(idx, locals, out, depth + 1);
                match target {
                    Val::Array(a) => {
                        let i = iv.to_num();
                        if i < 0.0 || i > 16_384.0 || i.is_nan() {
                            return;
                        }
                        let ui = i as usize;
                        if let Ok(mut items) = a.try_borrow_mut() {
                            if ui >= items.len() {
                                items.resize(ui + 1, Val::Undefined);
                            }
                            items[ui] = val;
                        }
                    }
                    Val::Object(o) => {
                        if let Ok(mut map) = o.try_borrow_mut() {
                            map.insert(iv.to_str(), val);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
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
        BinOp::Lt => Val::Bool(lv.to_num() < rv.to_num()),
        BinOp::Le => Val::Bool(lv.to_num() <= rv.to_num()),
        BinOp::Gt => Val::Bool(lv.to_num() > rv.to_num()),
        BinOp::Ge => Val::Bool(lv.to_num() >= rv.to_num()),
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
            let mut out = String::new();
            let bytes = s.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                if bytes[i] == b'%'
                    && i + 2 < bytes.len()
                    && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
                {
                    out.push(v as char);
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

fn eval_string_method(s: &str, method: &str, args: &[Val]) -> Val {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    match method {
        "substring" => {
            let mut a = args
                .first()
                .map_or(0, |v| (v.to_num().max(0.0) as usize).min(len));
            let mut b = args
                .get(1)
                .map_or(len, |v| (v.to_num().max(0.0) as usize).min(len));
            if a > b {
                std::mem::swap(&mut a, &mut b);
            }
            Val::from_str(chars[a..b].iter().collect::<String>())
        }
        "substr" => {
            let start_f = args.first().map_or(0.0, Val::to_num);
            let start = if start_f < 0.0 {
                (len as isize + start_f as isize).max(0) as usize
            } else {
                (start_f as usize).min(len)
            };
            let count = args.get(1).map_or(len - start, |v| {
                (v.to_num().max(0.0) as usize).min(len - start)
            });
            Val::from_str(chars[start..start + count].iter().collect::<String>())
        }
        "slice" => {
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
                Val::from_str("")
            } else {
                Val::from_str(chars[start..end].iter().collect::<String>())
            }
        }
        "indexOf" => {
            let needle = args.first().map_or(String::new(), Val::to_str);
            let from = args
                .get(1)
                .map_or(0, |v| (v.to_num().max(0.0) as usize).min(len));
            let byte_from: usize = chars[..from].iter().map(|c| c.len_utf8()).sum();
            match s[byte_from..].find(&needle) {
                Some(bpos) => {
                    let cpos = s[..byte_from + bpos].chars().count();
                    Val::Num(cpos as f64)
                }
                None => Val::Num(-1.0),
            }
        }
        "lastIndexOf" => {
            let needle = args.first().map_or(String::new(), Val::to_str);
            match s.rfind(&needle) {
                Some(bpos) => Val::Num(s[..bpos].chars().count() as f64),
                None => Val::Num(-1.0),
            }
        }
        "charAt" => {
            let idx = args.first().map_or(0.0, Val::to_num);
            if idx < 0.0 || idx.is_nan() {
                return Val::from_str("");
            }
            chars
                .get(idx as usize)
                .map_or(Val::from_str(""), |c| Val::from_str(c.to_string()))
        }
        "charCodeAt" => {
            let idx = args.first().map_or(0.0, Val::to_num);
            if idx < 0.0 || idx.is_nan() {
                return Val::Num(f64::NAN);
            }
            chars
                .get(idx as usize)
                .map_or(Val::Num(f64::NAN), |c| Val::Num(*c as u32 as f64))
        }
        "toLowerCase" => Val::from_str(s.to_lowercase()),
        "toUpperCase" => Val::from_str(s.to_uppercase()),
        "split" => {
            let sep = args.first().map(Val::to_str);
            let parts: Vec<Val> = match sep {
                None => vec![Val::from_str(s)],
                Some(ref sp) if sp.is_empty() => {
                    chars.iter().map(|c| Val::from_str(c.to_string())).collect()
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
        _ => Val::Undefined,
    }
}

fn eval_array_method(a: &Rc<RefCell<Vec<Val>>>, method: &str, args: &[Val]) -> Val {
    match method {
        "join" => {
            let sep = args.first().map_or(",".to_string(), Val::to_str);
            let Ok(items) = a.try_borrow() else {
                return Val::from_str("");
            };
            let mut out = String::new();
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(&sep);
                }
                let piece = match item {
                    Val::Undefined | Val::Null => String::new(),
                    other => other.to_str(),
                };
                if out.len().saturating_add(piece.len()) > MAX_STR_LEN {
                    break;
                }
                out.push_str(&piece);
            }
            Val::from_str(out)
        }
        "push" => {
            if let Ok(mut items) = a.try_borrow_mut() {
                for v in args {
                    if items.len() < 16_384 {
                        items.push(v.clone());
                    }
                }
                return Val::Num(items.len() as f64);
            }
            Val::Undefined
        }
        "pop" => a
            .try_borrow_mut()
            .ok()
            .and_then(|mut items| items.pop())
            .unwrap_or(Val::Undefined),
        "reverse" => {
            if let Ok(mut items) = a.try_borrow_mut() {
                items.reverse();
            }
            Val::Array(a.clone())
        }
        "slice" => {
            let Ok(items) = a.try_borrow() else {
                return Val::new_array(Vec::new());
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
            let mut out = a.try_borrow().map_or(Vec::new(), |v| v.clone());
            for arg in args {
                match arg {
                    Val::Array(other) => {
                        if let Ok(ov) = other.try_borrow() {
                            for item in ov.iter() {
                                if out.len() < 16_384 {
                                    out.push(item.clone());
                                }
                            }
                        }
                    }
                    other => {
                        if out.len() < 16_384 {
                            out.push(other.clone());
                        }
                    }
                }
            }
            Val::new_array(out)
        }
        _ => Val::Undefined,
    }
}

fn make_date_object() -> Val {
    let mut map = HashMap::new();
    map.insert("__date__".to_string(), Val::Bool(true));
    map.insert("year".to_string(), Val::Num(2000.0));
    map.insert("month".to_string(), Val::Num(0.0));
    map.insert("day".to_string(), Val::Num(1.0));
    map.insert("dow".to_string(), Val::Num(6.0));
    map.insert("hours".to_string(), Val::Num(12.0));
    map.insert("minutes".to_string(), Val::Num(0.0));
    map.insert("seconds".to_string(), Val::Num(0.0));
    Val::new_object(map)
}

fn eval_date_method(o: &Rc<RefCell<HashMap<String, Val>>>, method: &str) -> Val {
    let Ok(m) = o.try_borrow() else {
        return Val::Undefined;
    };
    let get = |k: &str| m.get(k).map_or(0.0, Val::to_num);
    match method {
        "getFullYear" => Val::Num(get("year")),
        "getYear" => Val::Num(get("year")),
        "getMonth" => Val::Num(get("month")),
        "getDate" => Val::Num(get("day")),
        "getDay" => Val::Num(get("dow")),
        "getHours" => Val::Num(get("hours")),
        "getMinutes" => Val::Num(get("minutes")),
        "getSeconds" => Val::Num(get("seconds")),
        "getTime" => Val::Num(946_728_000_000.0),
        _ => Val::Undefined,
    }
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
                    match ch {
                        'n' => s.push('\n'),
                        'r' => s.push('\r'),
                        't' => s.push('\t'),
                        other => s.push(other),
                    }
                    i += ch.len_utf8();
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
        if b.is_ascii_digit() {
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
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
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
            self.eat(&Tok::LParen);
            let init = if self.eat(&Tok::Semi) {
                None
            } else if self.is_kw("var") {
                self.bump();
                let d = self.parse_var_decls();
                self.eat(&Tok::Semi);
                Some(Box::new(Stmt::Var(d)))
            } else {
                let e = self.parse_expr();
                self.eat(&Tok::Semi);
                Some(Box::new(Stmt::Expr(e)))
            };
            let cond = if self.eat(&Tok::Semi) {
                None
            } else {
                let e = self.parse_expr();
                self.eat(&Tok::Semi);
                Some(e)
            };
            let update = if self.eat(&Tok::RParen) {
                None
            } else {
                let e = self.parse_expr();
                self.eat(&Tok::RParen);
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
        let expr = self.parse_expr();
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
            Expr::Assign(
                Box::new(lhs.clone()),
                Box::new(Expr::BinChain(Box::new(lhs), vec![(op, rhs)])),
            )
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
        loop {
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
                let e = self.parse_expr();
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
            _ => Expr::Null,
        }
    }
}
