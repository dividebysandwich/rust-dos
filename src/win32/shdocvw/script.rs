//! Minimal JScript interpreter for `<script>` blocks in local HTML pages
//! hosted by the built-in WebBrowser control (such as `links.js` in Das
//! Geheimnis der Ringe, which populates tables via `window.document.write`).
//!
//! Only the synchronous script subset needed to generate HTML during page
//! load is implemented: `var` bindings, numbers, strings, booleans, arrays
//! (`new Array(...)`, `.length`, nested indexing), `function` declarations,
//! `if`/`else`, `for`, `while`, `return`, basic arithmetic/comparison/logic
//! operators, and `document.write`/`document.writeln` (with or without
//! `window.`). Execution is bounded by a step limit so a malformed script
//! cannot stall the emulator.

use std::collections::HashMap;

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
    Str(String),
    Array(Vec<Val>),
}

impl Val {
    fn to_str(&self) -> String {
        match self {
            Val::Undefined => "undefined".to_string(),
            Val::Null => "null".to_string(),
            Val::Bool(b) => if *b { "true" } else { "false" }.to_string(),
            Val::Num(n) => {
                if n.is_nan() {
                    "NaN".to_string()
                } else if n.fract() == 0.0 && n.abs() < 1e15 {
                    format!("{}", *n as i64)
                } else {
                    format!("{n}")
                }
            }
            Val::Str(s) => s.clone(),
            Val::Array(a) => a.iter().map(Val::to_str).collect::<Vec<_>>().join(","),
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
            Val::Str(s) => s.trim().parse::<f64>().unwrap_or(f64::NAN),
            Val::Array(_) => f64::NAN,
        }
    }

    fn to_bool(&self) -> bool {
        match self {
            Val::Undefined | Val::Null => false,
            Val::Bool(b) => *b,
            Val::Num(n) => *n != 0.0 && !n.is_nan(),
            Val::Str(s) => !s.is_empty(),
            Val::Array(_) => true,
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
            _ => false,
        }
    }
}

/// Persistent script environment across `<script>` tags in one document.
#[derive(Default)]
pub struct Engine {
    globals: HashMap<String, Val>,
    functions: HashMap<String, FuncDef>,
    steps: usize,
}

#[derive(Clone, Debug)]
struct FuncDef {
    params: Vec<String>,
    body: Vec<Stmt>,
}

impl Engine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Execute `source` and return everything written to `document.write`.
    pub fn eval(&mut self, source: &str) -> String {
        let tokens = tokenize(source);
        let mut parser = Parser::new(&tokens);
        let stmts = parser.parse_program();
        // Hoist top-level function declarations before running statements.
        for s in &stmts {
            if let Stmt::FuncDecl(name, def) = s {
                self.functions.insert(name.clone(), def.clone());
            }
        }
        let mut out = String::new();
        let mut locals = Vec::new();
        let _ = self.exec_block(&stmts, &mut locals, &mut out, 0);
        out
    }

    fn get_var(&self, name: &str, locals: &[HashMap<String, Val>]) -> Val {
        for frame in locals.iter().rev() {
            if let Some(v) = frame.get(name) {
                return v.clone();
            }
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
        if declare && let Some(frame) = locals.last_mut() {
            frame.insert(name.to_string(), val);
            return;
        }
        for frame in locals.iter_mut().rev() {
            if frame.contains_key(name) {
                frame.insert(name.to_string(), val);
                return;
            }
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
            Expr::ArrayLit(items) => {
                let vals = items
                    .iter()
                    .map(|e| self.eval_expr(e, locals, out, depth + 1))
                    .collect();
                Val::Array(vals)
            }
            Expr::NewArray(args) => {
                let vals: Vec<Val> = args
                    .iter()
                    .map(|e| self.eval_expr(e, locals, out, depth + 1))
                    .collect();
                if vals.len() == 1
                    && let Val::Num(n) = vals[0]
                {
                    let len = (n as usize).min(16_384);
                    return Val::Array(vec![Val::Undefined; len]);
                }
                Val::Array(vals)
            }
            Expr::Member(obj, prop) => {
                let v = self.eval_expr(obj, locals, out, depth + 1);
                if prop == "length" {
                    return match v {
                        Val::Array(a) => Val::Num(a.len() as f64),
                        Val::Str(s) => Val::Num(s.chars().count() as f64),
                        _ => Val::Undefined,
                    };
                }
                Val::Undefined
            }
            Expr::Index(obj, idx) => {
                let v = self.eval_expr(obj, locals, out, depth + 1);
                let i = self.eval_expr(idx, locals, out, depth + 1).to_num();
                if let Val::Array(a) = v
                    && i >= 0.0
                    && (i as usize) < a.len()
                {
                    return a[i as usize].clone();
                }
                Val::Undefined
            }
            Expr::Unary(op, e) => {
                let v = self.eval_expr(e, locals, out, depth + 1);
                match op {
                    UnOp::Neg => Val::Num(-v.to_num()),
                    UnOp::Not => Val::Bool(!v.to_bool()),
                }
            }
            Expr::Update(op, target, prefix) => {
                let cur = self.eval_expr(target, locals, out, depth + 1).to_num();
                let next = match op {
                    UpOp::Inc => cur + 1.0,
                    UpOp::Dec => cur - 1.0,
                };
                self.assign(target, Val::Num(next), locals, out, depth + 1);
                Val::Num(if *prefix { next } else { cur })
            }
            Expr::Binary(op, l, r) => match op {
                BinOp::And => {
                    let lv = self.eval_expr(l, locals, out, depth + 1);
                    if !lv.to_bool() {
                        lv
                    } else {
                        self.eval_expr(r, locals, out, depth + 1)
                    }
                }
                BinOp::Or => {
                    let lv = self.eval_expr(l, locals, out, depth + 1);
                    if lv.to_bool() {
                        lv
                    } else {
                        self.eval_expr(r, locals, out, depth + 1)
                    }
                }
                _ => {
                    let lv = self.eval_expr(l, locals, out, depth + 1);
                    let rv = self.eval_expr(r, locals, out, depth + 1);
                    match op {
                        BinOp::Add => match (&lv, &rv) {
                            (Val::Str(_), _) | (_, Val::Str(_)) => {
                                let mut s = lv.to_str();
                                let r = rv.to_str();
                                if s.len().saturating_add(r.len()) <= MAX_STR_LEN {
                                    s.push_str(&r);
                                }
                                Val::Str(s)
                            }
                            _ => Val::Num(lv.to_num() + rv.to_num()),
                        },
                        BinOp::Sub => Val::Num(lv.to_num() - rv.to_num()),
                        BinOp::Mul => Val::Num(lv.to_num() * rv.to_num()),
                        BinOp::Div => Val::Num(lv.to_num() / rv.to_num()),
                        BinOp::Mod => Val::Num(lv.to_num() % rv.to_num()),
                        BinOp::Eq => Val::Bool(lv.eq_loose(&rv)),
                        BinOp::Ne => Val::Bool(!lv.eq_loose(&rv)),
                        BinOp::Lt => Val::Bool(lv.to_num() < rv.to_num()),
                        BinOp::Le => Val::Bool(lv.to_num() <= rv.to_num()),
                        BinOp::Gt => Val::Bool(lv.to_num() > rv.to_num()),
                        BinOp::Ge => Val::Bool(lv.to_num() >= rv.to_num()),
                        BinOp::And | BinOp::Or => unreachable!(),
                    }
                }
            },
            Expr::Assign(lhs, rhs) => {
                let v = self.eval_expr(rhs, locals, out, depth + 1);
                self.assign(lhs, v.clone(), locals, out, depth + 1);
                v
            }
            Expr::Call(callee, args) => {
                let eval_args: Vec<Val> = args
                    .iter()
                    .map(|a| self.eval_expr(a, locals, out, depth + 1))
                    .collect();
                if is_document_write(callee) {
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
                if let Expr::Ident(name) = callee.as_ref()
                    && let Some(func) = self.functions.get(name).cloned()
                {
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
                    return match flow {
                        Flow::Return(v) => v,
                        _ => Val::Undefined,
                    };
                }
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
            Expr::Index(base, idx) => {
                let i = self.eval_expr(idx, locals, out, depth + 1).to_num();
                if i < 0.0 || i > 16_384.0 || i.is_nan() {
                    return;
                }
                let ui = i as usize;
                match base.as_ref() {
                    Expr::Ident(name) => {
                        let mut arr = match self.get_var(name, locals) {
                            Val::Array(a) => a,
                            _ => Vec::new(),
                        };
                        if ui >= arr.len() {
                            arr.resize(ui + 1, Val::Undefined);
                        }
                        arr[ui] = val;
                        self.set_var(name, Val::Array(arr), locals, false);
                    }
                    Expr::Index(outer, outer_idx) => {
                        let oi = self.eval_expr(outer_idx, locals, out, depth + 1).to_num();
                        if oi < 0.0 || oi > 16_384.0 || oi.is_nan() {
                            return;
                        }
                        let uoi = oi as usize;
                        if let Expr::Ident(name) = outer.as_ref() {
                            let mut outer_arr = match self.get_var(name, locals) {
                                Val::Array(a) => a,
                                _ => Vec::new(),
                            };
                            if uoi >= outer_arr.len() {
                                outer_arr.resize(uoi + 1, Val::Undefined);
                            }
                            let mut inner_arr = match &outer_arr[uoi] {
                                Val::Array(a) => a.clone(),
                                _ => Vec::new(),
                            };
                            if ui >= inner_arr.len() {
                                inner_arr.resize(ui + 1, Val::Undefined);
                            }
                            inner_arr[ui] = val;
                            outer_arr[uoi] = Val::Array(inner_arr);
                            self.set_var(name, Val::Array(outer_arr), locals, false);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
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
    Bang,
    Lt,
    Le,
    Gt,
    Ge,
    AndAnd,
    OrOr,
    Eof,
}

fn tokenize(src: &str) -> Vec<Tok> {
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
            out.push(Tok::EqEq);
            i += 3;
            continue;
        }
        if three == b"!==" {
            out.push(Tok::BangEq);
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
        }
        i += 1;
    }
    out.push(Tok::Eof);
    out
}

#[derive(Clone, Debug)]
enum Stmt {
    Empty,
    Block(Vec<Stmt>),
    Var(Vec<(String, Option<Expr>)>),
    Expr(Expr),
    If(Expr, Box<Stmt>, Option<Box<Stmt>>),
    For(Option<Box<Stmt>>, Option<Expr>, Option<Expr>, Box<Stmt>),
    While(Expr, Box<Stmt>),
    FuncDecl(String, FuncDef),
    Return(Option<Expr>),
    Break,
    Continue,
}

#[derive(Clone, Debug)]
enum Expr {
    Num(f64),
    Str(String),
    Bool(bool),
    Null,
    Ident(String),
    ArrayLit(Vec<Expr>),
    NewArray(Vec<Expr>),
    Member(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    Unary(UnOp, Box<Expr>),
    Update(UpOp, Box<Expr>, bool),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Assign(Box<Expr>, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>),
}

#[derive(Clone, Copy, Debug)]
enum UnOp {
    Neg,
    Not,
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
}

impl<'a> Parser<'a> {
    fn new(toks: &'a [Tok]) -> Self {
        Self {
            toks,
            pos: 0,
            depth: 0,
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
        while !matches!(self.peek(), Tok::Eof) {
            let before = self.pos;
            out.push(self.parse_stmt());
            if self.pos == before {
                self.bump();
            }
        }
        out
    }

    fn parse_stmt(&mut self) -> Stmt {
        if self.depth >= MAX_PARSE_DEPTH {
            self.bump();
            return Stmt::Empty;
        }
        self.depth += 1;
        let res = self.parse_stmt_inner();
        self.depth -= 1;
        res
    }

    fn parse_stmt_inner(&mut self) -> Stmt {
        if self.eat(&Tok::Semi) {
            return Stmt::Empty;
        }
        if self.eat(&Tok::LBrace) {
            let mut body = Vec::new();
            while !matches!(self.peek(), Tok::RBrace | Tok::Eof) {
                let before = self.pos;
                body.push(self.parse_stmt());
                if self.pos == before {
                    self.bump();
                }
            }
            self.eat(&Tok::RBrace);
            return Stmt::Block(body);
        }
        if self.is_kw("var") {
            self.bump();
            let decls = self.parse_var_decls();
            self.eat(&Tok::Semi);
            return Stmt::Var(decls);
        }
        if self.is_kw("function") {
            self.bump();
            let name = match self.bump() {
                Tok::Ident(s) => s,
                _ => String::new(),
            };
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
            return Stmt::FuncDecl(name, FuncDef { params, body });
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
            self.bump();
            return Expr::Null;
        }
        self.depth += 1;
        let lhs = self.parse_or();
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
                Box::new(Expr::Binary(op, Box::new(lhs), Box::new(rhs))),
            )
        } else {
            lhs
        };
        self.depth -= 1;
        res
    }

    fn parse_or(&mut self) -> Expr {
        let mut e = self.parse_and();
        while self.eat(&Tok::OrOr) {
            let r = self.parse_and();
            e = Expr::Binary(BinOp::Or, Box::new(e), Box::new(r));
        }
        e
    }

    fn parse_and(&mut self) -> Expr {
        let mut e = self.parse_eq();
        while self.eat(&Tok::AndAnd) {
            let r = self.parse_eq();
            e = Expr::Binary(BinOp::And, Box::new(e), Box::new(r));
        }
        e
    }

    fn parse_eq(&mut self) -> Expr {
        let mut e = self.parse_rel();
        loop {
            let op = match self.peek() {
                Tok::EqEq => BinOp::Eq,
                Tok::BangEq => BinOp::Ne,
                _ => break,
            };
            self.bump();
            let r = self.parse_rel();
            e = Expr::Binary(op, Box::new(e), Box::new(r));
        }
        e
    }

    fn parse_rel(&mut self) -> Expr {
        let mut e = self.parse_add();
        loop {
            let op = match self.peek() {
                Tok::Lt => BinOp::Lt,
                Tok::Le => BinOp::Le,
                Tok::Gt => BinOp::Gt,
                Tok::Ge => BinOp::Ge,
                _ => break,
            };
            self.bump();
            let r = self.parse_add();
            e = Expr::Binary(op, Box::new(e), Box::new(r));
        }
        e
    }

    fn parse_add(&mut self) -> Expr {
        let mut e = self.parse_mul();
        loop {
            let op = match self.peek() {
                Tok::Plus => BinOp::Add,
                Tok::Minus => BinOp::Sub,
                _ => break,
            };
            self.bump();
            let r = self.parse_mul();
            e = Expr::Binary(op, Box::new(e), Box::new(r));
        }
        e
    }

    fn parse_mul(&mut self) -> Expr {
        let mut e = self.parse_unary();
        loop {
            let op = match self.peek() {
                Tok::Star => BinOp::Mul,
                Tok::Slash => BinOp::Div,
                Tok::Percent => BinOp::Mod,
                _ => break,
            };
            self.bump();
            let r = self.parse_unary();
            e = Expr::Binary(op, Box::new(e), Box::new(r));
        }
        e
    }

    fn parse_unary(&mut self) -> Expr {
        if self.depth >= MAX_PARSE_DEPTH {
            self.bump();
            return Expr::Null;
        }
        self.depth += 1;
        let res = match self.peek() {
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
                while !matches!(self.peek(), Tok::RParen | Tok::Eof) {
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
        if self.is_kw("new") {
            self.bump();
            let _ctor = self.bump();
            let mut args = Vec::new();
            if self.eat(&Tok::LParen) {
                while !matches!(self.peek(), Tok::RParen | Tok::Eof) {
                    args.push(self.parse_expr());
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.eat(&Tok::RParen);
            }
            return Expr::NewArray(args);
        }
        match self.bump() {
            Tok::Num(n) => Expr::Num(n),
            Tok::Str(s) => Expr::Str(s),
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
                while !matches!(self.peek(), Tok::RBracket | Tok::Eof) {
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
