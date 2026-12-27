//! The patterns of selectNodes and selectSingleNode. MSXML 2 takes XSL
//! Patterns, the language of the XSL working draft that came before
//! XPath; this is the part of it that games use: paths of element names,
//! `*`, `.`, `..`, `@name`, `text()`, `/` and `//` from the document or
//! the node, and filters of an index (from 0) or of conditions: an
//! attribute or a child alone, or compared with a string, a number or
//! another node, joined by `and`, `or` and `$not$`. Names match with
//! case, as on Windows 98 SE (fixtures/probe-msxml-dom). A pattern that
//! uses anything else fails, as one Windows can't read does, with a log
//! line that names it.

use super::dom::{ATTRIBUTE, CDATA, ELEMENT, ROOT, TEXT, Tree};
use crate::win32::nls::{CodePage, Encoded};
use std::cmp::Ordering;

#[derive(Clone, Debug, PartialEq)]
enum Test {
    /// An element of this name, or any for `*`.
    Element(String),
    /// An attribute of this name, or any for `*`.
    Attribute(String),
    Text,
    Node,
    Itself,
    Parent,
}

#[derive(Clone, Debug, PartialEq)]
enum Filter {
    Index(usize),
    /// A condition the node has to meet.
    Is(Condition),
}

/// What a filter asks of a node. Windows 98 SE's results follow
/// three-valued logic: a comparison with a node that isn't there, or of a
/// text that isn't a number with a number, is neither true nor false, so
/// neither it nor `$not$` of it selects the node, and `and` and `or` take
/// it as unknown (fixtures/probe-msxml-dom, "join").
#[derive(Clone, Debug, PartialEq)]
enum Condition {
    /// A relative path that takes a node (`[@v]`, `[s/t]`, `[.]`).
    Has(Vec<Step>),
    /// A comparison of the nodes a relative path takes with a value. A
    /// path of one step ends with an index of 0 (`as_operand`).
    Compare(Vec<Step>, Compare),
    Not(Box<Condition>),
    /// Conditions joined by `and`, two or more.
    And(Vec<Condition>),
    /// Conditions joined by `or`, two or more.
    Or(Vec<Condition>),
}

#[derive(Clone, Debug, PartialEq)]
struct Compare {
    op: Op,
    /// `$ieq$` and the other `$i..$` operators: strings compare without
    /// case.
    ignore_case: bool,
    value: Value,
    /// The value stands on the left (`[2<@id]`): it is compared with
    /// the node's text, and so takes the margin of `compare_numbers`.
    value_first: bool,
}

/// The comparisons: `=` and `$eq$`, `!=` and `$ne$`, `<` and `$lt$`,
/// `<=` and `$le$`, `>` and `$gt$`, `>=` and `$ge$`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// What a filter compares a node's text with.
#[derive(Clone, Debug, PartialEq)]
enum Value {
    /// A quoted string, compared with the text as CompareString orders
    /// them.
    Text(String),
    /// A number written without quotes (`pattern_number`), compared
    /// with the number the text reads as (`text_number`).
    Number(f64),
    /// The first node a relative path takes, whose text is compared as a
    /// string (`Eval::meets`).
    Node(Vec<Step>),
}

/// The operators, longest first where one starts another.
const OPERATORS: [(&str, Op, bool); 18] = [
    ("!=", Op::Ne, false),
    ("<=", Op::Le, false),
    (">=", Op::Ge, false),
    ("=", Op::Eq, false),
    ("<", Op::Lt, false),
    (">", Op::Gt, false),
    ("$eq$", Op::Eq, false),
    ("$ne$", Op::Ne, false),
    ("$lt$", Op::Lt, false),
    ("$le$", Op::Le, false),
    ("$gt$", Op::Gt, false),
    ("$ge$", Op::Ge, false),
    ("$ieq$", Op::Eq, true),
    ("$ine$", Op::Ne, true),
    ("$ilt$", Op::Lt, true),
    ("$ile$", Op::Le, true),
    ("$igt$", Op::Gt, true),
    ("$ige$", Op::Ge, true),
];

#[derive(Clone, Debug, PartialEq)]
struct Step {
    /// `//` before it: the step looks at every node under the ones
    /// before.
    descendants: bool,
    test: Test,
    filters: Vec<Filter>,
}

#[derive(Clone, Debug, PartialEq)]
struct Path {
    absolute: bool,
    steps: Vec<Step>,
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
    /// How many parentheses, `not(`s and filters are open, which
    /// `MAX_DEPTH` limits.
    depth: usize,
}

/// The most groups and filters a filter may nest, so that a pattern of
/// thousands of `(` can't exhaust the stack: past it the pattern fails,
/// as one this can't read does. This is rust-dos's own limit: Windows 98
/// SE reads 1000 parentheses and 40 nested filters
/// (fixtures/probe-msxml-dom, "shapes3" and "depth"; #4007).
const MAX_DEPTH: usize = 128;

impl Reader<'_> {
    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn skip_spaces(&mut self) {
        let rest = self.rest();
        self.at += rest.len() - rest.trim_start().len();
    }

    fn eat(&mut self, s: &str) -> bool {
        self.skip_spaces();
        if self.rest().starts_with(s) {
            self.at += s.len();
            true
        } else {
            false
        }
    }

    fn name(&mut self) -> Option<String> {
        self.skip_spaces();
        // A slice, not a copy: a long chain of terms reads many names.
        let text = self.text;
        let rest = &text[self.at..];
        if rest.starts_with('*') {
            self.at += 1;
            return Some("*".to_string());
        }
        let len = rest
            .char_indices()
            .find(|&(i, c)| {
                !(c.is_alphanumeric() || c == '_' || c == ':' || (i > 0 && (c == '-' || c == '.')))
            })
            .map_or(rest.len(), |(i, _)| i);
        if len == 0 || rest.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        self.at += len;
        Some(rest[..len].to_string())
    }

    /// A quoted string or a number such as `2`, `-1` or `2.5e1`.
    fn constant(&mut self) -> Option<Option<Value>> {
        self.skip_spaces();
        if let Some(text) = self.literal() {
            return Some(Some(Value::Text(text)));
        }
        if self
            .rest()
            .starts_with(|c: char| c == '-' || c.is_ascii_digit())
        {
            let (value, len) = pattern_number(self.rest())?;
            self.at += len;
            return Some(Some(Value::Number(value)));
        }
        Some(None)
    }

    /// What a comparison takes on its right: a constant or a path, of
    /// which the first node counts (`Eval::meets`).
    fn value(&mut self) -> Option<Value> {
        match self.constant()? {
            Some(value) => Some(value),
            None => Some(Value::Node(self.steps(false)?)),
        }
    }

    fn operator(&mut self) -> Option<(Op, bool)> {
        self.skip_spaces();
        let &(text, op, ignore_case) = OPERATORS
            .iter()
            .find(|(text, ..)| self.rest().starts_with(text))?;
        self.at += text.len();
        Some((op, ignore_case))
    }

    /// `word`, lower case, as a word of its own: `and` but not `andy`.
    fn keyword(&mut self, word: &str) -> bool {
        self.skip_spaces();
        let rest = self.rest();
        let ends = rest.strip_prefix(word).is_some_and(|after| {
            !after.starts_with(|c: char| c.is_alphanumeric() || "_:-.".contains(c))
        });
        if ends {
            self.at += word.len();
        }
        ends
    }

    /// Conditions joined by `or` or `$or$`. `and` binds closer, and
    /// parentheses group (fixtures/probe-msxml-dom, "join").
    fn condition(&mut self) -> Option<Condition> {
        let mut terms = vec![self.conjunction()?];
        while self.keyword("or") || self.eat("$or$") {
            terms.push(self.conjunction()?);
        }
        Some(match terms.len() {
            1 => terms.pop()?,
            _ => Condition::Or(terms),
        })
    }

    fn conjunction(&mut self) -> Option<Condition> {
        let mut terms = vec![self.negation()?];
        while self.keyword("and") || self.eat("$and$") {
            terms.push(self.negation()?);
        }
        Some(match terms.len() {
            1 => terms.pop()?,
            _ => Condition::And(terms),
        })
    }

    /// `$not$` before a comparison or a group. Windows 98 SE fails a
    /// second `$not$` or a `not(` right after the first, and reads `AND`
    /// as no keyword (fixtures/probe-msxml-dom, "join" and "shapes2").
    fn negation(&mut self) -> Option<Condition> {
        if self.eat("$not$") {
            // `$not$ not(...)` fails too ("shapes2").
            let at = self.at;
            if self.keyword("not") && self.eat("(") {
                return None;
            }
            self.at = at;
            return Some(Condition::Not(Box::new(self.primary()?)));
        }
        self.primary()
    }

    fn primary(&mut self) -> Option<Condition> {
        self.skip_spaces();
        let group = |reader: &mut Self| {
            if reader.depth == MAX_DEPTH {
                return None;
            }
            reader.depth += 1;
            let inner = reader.condition()?;
            reader.depth -= 1;
            reader.eat(")").then_some(inner)
        };
        if self.eat("(") {
            return group(self);
        }
        let at = self.at;
        if self.keyword("not") && self.eat("(") {
            return Some(Condition::Not(Box::new(group(self)?)));
        }
        self.at = at;
        self.comparison()
    }

    /// A comparison, or a path alone that has to take a node. A constant
    /// may stand on the left of any operator, and is then compared with
    /// the first node the path takes, as a path on the right is:
    /// `[2<@id]` selects id 3, `[1=@id]` doesn't select id "1e400" where
    /// `[@id=1]` does, and `[2=s/t]` doesn't select `<c><s><t>1</t>
    /// <t>2</t></s></c>` ("shapes", "shapes2", "margin2", "paths4").
    fn comparison(&mut self) -> Option<Condition> {
        if let Some(value) = self.constant()? {
            let (op, ignore_case) = self.operator()?;
            return Some(Condition::Compare(
                self.steps(false)?,
                Compare {
                    op,
                    ignore_case,
                    value,
                    value_first: true,
                },
            ));
        }
        let path = self.steps(false)?;
        match self.operator() {
            Some((op, ignore_case)) => Some(Condition::Compare(
                as_operand(path),
                Compare {
                    op,
                    ignore_case,
                    value: self.value()?,
                    value_first: false,
                },
            )),
            None => Some(Condition::Has(path)),
        }
    }

    fn literal(&mut self) -> Option<String> {
        self.skip_spaces();
        let quote = self
            .rest()
            .chars()
            .next()
            .filter(|&c| c == '\'' || c == '"')?;
        let body = &self.rest()[1..];
        let end = body.find(quote)?;
        let value = body[..end].to_string();
        self.at += end + 2;
        Some(value)
    }

    fn test(&mut self) -> Option<Test> {
        if self.eat("..") {
            return Some(Test::Parent);
        }
        if self.eat(".") {
            return Some(Test::Itself);
        }
        if self.eat("@") {
            return Some(Test::Attribute(self.name()?));
        }
        let name = self.name()?;
        if self.eat("(") {
            if !self.eat(")") {
                return None;
            }
            return match name.as_str() {
                "text" => Some(Test::Text),
                "node" => Some(Test::Node),
                _ => None,
            };
        }
        Some(Test::Element(name))
    }

    fn filter(&mut self) -> Option<Filter> {
        if self.depth == MAX_DEPTH {
            return None;
        }
        self.depth += 1;
        let filter = self.filter_body();
        self.depth -= 1;
        filter
    }

    fn filter_body(&mut self) -> Option<Filter> {
        self.skip_spaces();
        let rest = self.rest();
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let at = self.at;
        if digits > 0 {
            let index = rest[..digits].parse().ok();
            self.at += digits;
            if let Some(index) = index
                && self.eat("]")
            {
                return Some(Filter::Index(index));
            }
            // A number that starts a comparison, as in `[2=@id]`.
            self.at = at;
        }
        let condition = self.condition()?;
        self.eat("]").then_some(Filter::Is(condition))
    }

    /// Steps from the first test on, each with its filters, joined by
    /// `/` or `//`; `descendants` for a `//` before the first.
    fn steps(&mut self, descendants: bool) -> Option<Vec<Step>> {
        let mut descendants = descendants;
        let mut steps = Vec::new();
        loop {
            let test = self.test()?;
            let mut filters = Vec::new();
            while self.eat("[") {
                filters.push(self.filter()?);
            }
            steps.push(Step {
                descendants,
                test,
                filters,
            });
            if self.eat("//") {
                descendants = true;
            } else if self.eat("/") {
                descendants = false;
            } else {
                return Some(steps);
            }
        }
    }

    fn path(&mut self) -> Option<Path> {
        self.skip_spaces();
        let (absolute, descendants) = if self.eat("//") {
            (true, true)
        } else {
            (self.eat("/"), false)
        };
        let steps = self.steps(descendants)?;
        self.skip_spaces();
        self.rest().is_empty().then_some(Path { absolute, steps })
    }
}

/// `steps` as the left side of a comparison. One child step, with or
/// without `.` steps around it, takes only its first node, so `*[v=3]`
/// and `*[./v=3]` don't select `<b><v>2</v><v>3</v></b>`; a longer path
/// or a `//` step takes every node, and the comparison holds if it holds
/// for one, so `*[s/t='z']` and `*[.//t='z']` select
/// `<c><s><t>y</t><t>z</t></s></c>` (fixtures/probe-msxml-dom, "sets",
/// "paths2", "paths3" and "paths4"). On the right, only the first node
/// of a path counts (`Eval::meets`).
fn as_operand(mut steps: Vec<Step>) -> Vec<Step> {
    let mut real = steps
        .iter_mut()
        .filter(|s| s.test != Test::Itself || s.descendants);
    if let (Some(step), None) = (real.next(), real.next())
        && !step.descendants
    {
        step.filters.push(Filter::Index(0));
    }
    steps
}

/// The number at the start of `s` and its length, as Windows 98 SE
/// reads one in a pattern (fixtures/probe-msxml-dom, "numbers", "patnum",
/// "precision", "tokens" and "shapes"): an optional `-` followed by
/// spaces or tabs if any, digits, then a `.` and digits if any, then an
/// exponent if any: `e`, `E`, `d` or `D`, a sign if any, and digits.
/// `2`, `- 2`, `2.`, `2.5e-1` and `2D1` are numbers; `+2`, `.5`, `--2`,
/// `0x2` and `2,0` aren't, and nor is the rest of `2x` or `2e`, so a
/// filter with one fails.
fn pattern_number(s: &str) -> Option<(f64, usize)> {
    let bytes = s.as_bytes();
    let digits = |from: usize| {
        from + bytes[from..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count()
    };
    let mut at = 0;
    let negative = bytes.first() == Some(&b'-');
    if negative {
        at = 1 + bytes[1..]
            .iter()
            .take_while(|&&b| b == b' ' || b == b'\t')
            .count();
    }
    let whole = digits(at);
    if whole == at {
        return None;
    }
    let mut number = format!("{}{}", if negative { "-" } else { "" }, &s[at..whole]);
    at = whole;
    if bytes.get(at) == Some(&b'.') {
        let fraction = digits(at + 1);
        number.push('.');
        number.push_str(&s[at + 1..fraction]);
        number.push('0');
        at = fraction;
    }
    if matches!(bytes.get(at), Some(b'e' | b'E' | b'd' | b'D')) {
        let sign = usize::from(matches!(bytes.get(at + 1), Some(b'+' | b'-')));
        let end = digits(at + 1 + sign);
        if end > at + 1 + sign {
            number.push('e');
            number.push_str(&s[at + 1..end]);
            at = end;
        }
    }
    Some((number.parse().ok()?, at))
}

/// The number a node's text reads as: VarR8FromStr's, in English
/// (United States). Windows 98 SE's MSXML.DLL takes the same texts as it
/// and gives them the same values: white space around, a sign before or
/// after, parentheses, "$", thousands' commas, "&H" and "&O", and "e" or
/// "d" exponents, with "1e400" infinity; "2x", "2 3", "0x2", "inf" and
/// "" aren't numbers (fixtures/probe-msxml-dom, "texts" and
/// "VarR8FromStr").
fn text_number(text: &str) -> Option<f64> {
    let units: Vec<u16> = text.encode_utf16().collect();
    crate::win32::oleaut32::variant::r8_from_str(&units).ok()
}

/// How the left side's number `t` compares with the right side's `p`:
/// the text's with the pattern's, or the pattern's with the text's where
/// the pattern's stands on the left. They are equal when `t` is less
/// than a millionth of `t` from `p`, so 1.000001 equals 1 and 0.999999
/// doesn't, and with `t` 1000000, neither 999999 nor 1000001 does,
/// and an infinite `t` equals every number. A difference that isn't a
/// number (infinity less infinity) counts as within. Windows 98 SE's
/// results show all of this (fixtures/probe-msxml-dom, "margin",
/// "margin2", "paths4", "precision", "texts" and "tokens").
fn compare_numbers(t: f64, p: f64) -> Ordering {
    let (gap, margin) = ((t - p).abs(), 1e-6 * t.abs());
    if gap.is_nan() || margin.is_nan() || gap == 0.0 || gap < margin || margin.is_infinite() {
        Ordering::Equal
    } else if t < p {
        Ordering::Less
    } else {
        Ordering::Greater
    }
}

/// How the text `a` compares with `b`, as Windows 98 SE's MSXML.DLL
/// compares them: in the ANSI code page, a character it lacks taking its
/// best fit or '?', in CompareStringA's order, with case or without
/// (fixtures/probe-msxml-dom, "allops", "order", "pathorder", "equal" and
/// "marks"). So "\u{e6}" equals "ae", and two Cyrillic words of three
/// letters, which code page 1252 has none of, are equal.
fn compare_strings(page: CodePage, a: &str, b: &str, ignore_case: bool) -> Ordering {
    let ansi = |s: &str| {
        let mut bytes = Vec::new();
        for c in s.encode_utf16() {
            page.best_fit_encoded(c)
                .unwrap_or(Encoded::One(b'?'))
                .push_to(&mut bytes);
        }
        page.decode(&bytes)
    };
    crate::win32::kernel32::compare_units(ignore_case, &ansi(a), &ansi(b))
}

fn parse(pattern: &str) -> Option<Path> {
    Reader {
        text: pattern,
        at: 0,
        depth: 0,
    }
    .path()
}

/// The nodes `test` takes from `node`: its children, attributes, itself
/// or its parent.
fn take(tree: &Tree, node: usize, test: &Test, out: &mut Vec<usize>) {
    let n = &tree.nodes[node];
    match test {
        Test::Itself => out.push(node),
        Test::Parent => out.extend(n.parent.filter(|_| n.kind != ATTRIBUTE)),
        Test::Attribute(name) => out.extend(
            n.attributes
                .iter()
                .copied()
                .filter(|&a| name == "*" || tree.nodes[a].name == *name),
        ),
        _ => out.extend(tree.children(node).into_iter().filter(|&c| {
            let c = &tree.nodes[c];
            match test {
                Test::Element(name) => c.kind == ELEMENT && (name == "*" || c.name == *name),
                Test::Text => matches!(c.kind, TEXT | CDATA),
                _ => true,
            }
        })),
    }
}

/// `node` and every node under it, in document order.
fn subtree(tree: &Tree, node: usize, out: &mut Vec<usize>) {
    out.push(node);
    for c in tree.children(node) {
        subtree(tree, c, out);
    }
}

/// What a pattern is evaluated in: the document, its
/// preserveWhiteSpace and the ANSI code page strings are compared in.
struct Eval<'a> {
    tree: &'a Tree,
    preserve: bool,
    page: CodePage,
    /// Each node's place in document order, made when first needed.
    places: std::cell::OnceCell<Vec<usize>>,
}

impl Eval<'_> {
    /// `n`'s place in document order: the order of a walk of the whole
    /// tree. A node out of it, such as one made and not put in, comes
    /// first; an attribute comes right after its element.
    fn place(&self, n: usize) -> usize {
        let places = self.places.get_or_init(|| {
            let mut order = Vec::new();
            subtree(self.tree, ROOT, &mut order);
            let mut place = vec![0; self.tree.nodes.len()];
            for (i, &n) in order.iter().enumerate() {
                place[n] = i + 1;
            }
            place
        });
        match places[n] {
            0 => self.tree.nodes[n].parent.map_or(0, |owner| places[owner]),
            at => at,
        }
    }

    /// The first of `nodes` in document order.
    fn first(&self, nodes: Vec<usize>) -> Option<usize> {
        nodes.into_iter().min_by_key(|&n| self.place(n))
    }

    /// The nodes `steps` take from the nodes `from`, each once. Each
    /// step's filters apply in the order written to what one node gave,
    /// as XSL Patterns' index counts among siblings: under `//`, each
    /// node's children are counted by themselves, and `*[0][@id=2]`
    /// selects nothing where the first child's id is 1 ("mixed").
    fn walk(&self, from: Vec<usize>, steps: &[Step]) -> Vec<usize> {
        let tree = self.tree;
        let mut current = from;
        for step in steps {
            let mut next = Vec::new();
            // The nodes a step takes from one node are all different, so
            // only more than one node needs `seen`. A condition walks
            // from each node it tests, and a table of the whole document
            // for each would make a filter over a large document take
            // time in its size squared.
            let single = current.len() <= 1 && !step.descendants;
            let mut seen = if single {
                Vec::new()
            } else {
                vec![false; tree.nodes.len()]
            };
            for &node in &current {
                let mut from = Vec::new();
                if step.descendants {
                    subtree(tree, node, &mut from);
                } else {
                    from.push(node);
                }
                for f in from {
                    let mut kept = Vec::new();
                    take(tree, f, &step.test, &mut kept);
                    for filter in &step.filters {
                        kept = match filter {
                            Filter::Index(i) => kept.get(*i).copied().into_iter().collect(),
                            Filter::Is(condition) => kept
                                .into_iter()
                                .filter(|&t| self.meets(t, condition) == Some(true))
                                .collect(),
                        };
                    }
                    for k in kept {
                        if single || !std::mem::replace(&mut seen[k], true) {
                            next.push(k);
                        }
                    }
                }
            }
            current = next;
        }
        current
    }

    /// The text a comparison takes from the node `n`. On Windows 98 SE
    /// it has its white space trimmed whether preserveWhiteSpace is on or
    /// off, an attribute's too, on either side (fixtures/probe-msxml-dom,
    /// "sets", "strings", "child", "equal" and "marks").
    fn text_of(&self, n: usize) -> String {
        let text = self.tree.text(n, self.preserve);
        text.trim_matches(&[' ', '\t', '\r', '\n'][..]).to_string()
    }

    /// Whether `node` meets `condition`: Some(true) or Some(false), or
    /// None for unknown (`Condition`).
    fn meets(&self, node: usize, condition: &Condition) -> Option<bool> {
        let (path, compare) = match condition {
            Condition::Has(path) => return Some(!self.walk(vec![node], path).is_empty()),
            Condition::Not(c) => return self.meets(node, c).map(|b| !b),
            // A false term makes `and` false and a true one makes `or`
            // true; otherwise an unknown term leaves it unknown.
            Condition::And(terms) | Condition::Or(terms) => {
                let decides = matches!(condition, Condition::Or(_));
                let mut result = Some(!decides);
                for term in terms {
                    match self.meets(node, term) {
                        Some(b) if b == decides => return Some(decides),
                        Some(_) => {}
                        None => result = None,
                    }
                }
                return result;
            }
            Condition::Compare(path, compare) => (path, compare),
        };
        // On the right, only a path's first node in document order
        // counts ("paths3", "paths4": `*[@id=s/t]` and `*[@id=.//t]`
        // compare with the first t only). With none, the comparison is
        // unknown.
        let other = match &compare.value {
            Value::Node(other) => Some(self.text_of(self.first(self.walk(vec![node], other))?)),
            _ => None,
        };
        // True if one of the left side's nodes meets it, false if none
        // does but one is in order; unknown with no node or no number.
        // A path after a constant is on the right, and so gives its
        // first node.
        let mut nodes = self.walk(vec![node], path);
        if compare.value_first {
            nodes = self.first(nodes).into_iter().collect();
        }
        let mut result = None;
        for n in nodes {
            let text = self.text_of(n);
            let ordered = |a: &str, b: &str| {
                let (a, b) = if compare.value_first { (b, a) } else { (a, b) };
                compare_strings(self.page, a, b, compare.ignore_case)
            };
            let order = match (&compare.value, &other) {
                (Value::Text(value), _) => ordered(&text, value),
                (Value::Number(value), _) => match text_number(&text) {
                    Some(t) if compare.value_first => compare_numbers(*value, t),
                    Some(t) => compare_numbers(t, *value),
                    None => continue,
                },
                (_, Some(other)) => ordered(&text, other),
                (Value::Node(_), None) => continue,
            };
            let met = match compare.op {
                Op::Eq => order.is_eq(),
                Op::Ne => order.is_ne(),
                Op::Lt => order.is_lt(),
                Op::Le => order.is_le(),
                Op::Gt => order.is_gt(),
                Op::Ge => order.is_ge(),
            };
            if met {
                return Some(true);
            }
            result = Some(false);
        }
        result
    }
}

/// The nodes `pattern` selects from `context`, in document order, or None
/// for a pattern this can't read. Strings compare in the ANSI code page
/// `page`.
pub fn select(
    tree: &Tree,
    context: usize,
    pattern: &str,
    preserve: bool,
    page: CodePage,
) -> Option<Vec<usize>> {
    let path = parse(pattern)?;
    let from = if path.absolute { ROOT } else { context };
    let eval = Eval {
        tree,
        preserve,
        page,
        places: std::cell::OnceCell::new(),
    };
    let mut current = eval.walk(vec![from], &path.steps);
    if current.len() > 1 {
        current.sort_by_cached_key(|&n| eval.place(n));
    }
    Some(current)
}

#[cfg(test)]
mod tests {
    use super::super::dom;
    use super::*;

    fn page() -> CodePage {
        CodePage::by_number(1252).unwrap()
    }

    const GOOD: &str = "<?xml version=\"1.0\"?>\r\n<root a=\"1\" b='x &amp; y'>\r\n  \
        <point name=\"Target\" teg_name=\"\"> 0 </point>\r\n  <e/>\r\n  \
        <t>  hi  <b>there</b>  x </t>\r\n  \
        <nodes><node id=\"1\"/><node id=\"2\"><b/></node></nodes>\r\n  <x>y</x>\r\n</root>";

    fn names(tree: &Tree, context: usize, pattern: &str) -> Option<Vec<String>> {
        select(tree, context, pattern, false, page()).map(|nodes| {
            nodes
                .into_iter()
                .map(|n| tree.node_name(n).to_string())
                .collect()
        })
    }

    /// What Windows 98 SE selects (fixtures/probe-msxml-dom).
    #[test]
    fn selects_as_windows_98_se() {
        let tree = dom::parse(GOOD, false, true).unwrap();
        let root = tree.document_element().unwrap();
        let list = |p: &str| names(&tree, root, p).map(|v| v.join(" "));
        assert_eq!(list("point").unwrap(), "point");
        assert_eq!(list("nodes/node").unwrap(), "node node");
        assert_eq!(list("nosuch").unwrap(), "");
        assert_eq!(list("*").unwrap(), "point e t nodes x");
        assert_eq!(list("//b").unwrap(), "b b");
        assert_eq!(list(".//b").unwrap(), "b b");
        assert_eq!(list("@a").unwrap(), "a");
        assert_eq!(list("nodes/node[@id='2']").unwrap(), "node");
        assert_eq!(list("nodes/node[@id=2]").unwrap(), "node");
        assert_eq!(list("nodes/node[@id = 2]").unwrap(), "node");
        assert_eq!(list("nodes/node[@id=2.0]").unwrap(), "node");
        assert_eq!(list("nodes/node[@id=02]").unwrap(), "node");
        assert_eq!(list("nodes/node[@id!=2]").unwrap(), "node");
        assert_eq!(list("nodes/node[@id=-1]").unwrap(), "");
        assert_eq!(list("nodes/node[1]").unwrap(), "node");
        assert_eq!(list("nodes/node[0]").unwrap(), "node");
        assert_eq!(list("nodes/node/@id").unwrap(), "id id");
        assert_eq!(list("..").unwrap(), "#document");
        assert_eq!(list(".").unwrap(), "root");
        assert_eq!(list("/root/t").unwrap(), "t");
        assert_eq!(list("POINT").unwrap(), "");
        assert_eq!(list("t/text()").unwrap(), "#text #text");
        assert_eq!(list("nodes/node/b/ancestor(nodes)"), None);
        assert_eq!(list("["), None);
        let doc = |p: &str| names(&tree, ROOT, p).map(|v| v.join(" "));
        assert_eq!(doc("root/nodes/node").unwrap(), "node node");
        assert_eq!(doc("nodes").unwrap(), "");
        assert_eq!(doc("//node").unwrap(), "node node");
        // The probe logs each node's id, which tells the two nodes apart.
        let ids = |p: &str| {
            select(&tree, root, p, false, page())
                .unwrap()
                .into_iter()
                .map(|n| tree.nodes[tree.attribute(n, "id").unwrap()].value.clone())
                .collect::<Vec<_>>()
                .join(" ")
        };
        for (pattern, id) in [
            ("nodes/node[1]", "2"),
            ("nodes/node[0]", "1"),
            ("nodes/node[@id='2']", "2"),
            ("nodes/node[@id=2]", "2"),
            ("nodes/node[@id = 2]", "2"),
            ("nodes/node[@id=2.0]", "2"),
            ("nodes/node[@id=02]", "2"),
            ("nodes/node[@id!=2]", "1"),
        ] {
            assert_eq!(ids(pattern), id, "{pattern}");
        }
    }

    /// The names of what `pattern` selects from the document element of
    /// `xml`, or None where it fails.
    fn from_root(xml: &str, preserve: bool, pattern: &str) -> Option<String> {
        let tree = dom::parse(xml, preserve, true).unwrap();
        let root = tree.document_element().unwrap();
        names(&tree, root, pattern).map(|v| v.join(" "))
    }

    /// Each case: a pattern and what Windows 98 SE selects with it, the
    /// names of the elements, or None where selectNodes fails.
    fn check(xml: &str, preserve: bool, cases: &[(&str, Option<&str>)]) {
        for &(pattern, expected) in cases {
            assert_eq!(
                from_root(xml, preserve, pattern).as_deref(),
                expected,
                "{pattern} (preserveWhiteSpace {preserve})"
            );
        }
    }

    /// Texts compared with a number read as VarR8FromStr reads them, and
    /// equal within a millionth of the text (fixtures/probe-msxml-dom,
    /// "numbers", "texts", "space" and "margin").
    #[test]
    fn texts_read_as_numbers_as_windows_98_se() {
        check(
            "<r><a id='02'/><b id=' 2 '/><c id='2.0'/><d id='+2'/><e id='2e0'/>\
             <f id='x'/><g id='2'/><h id='-.5'/><i id='.5'/><j id='2.'/>\
             <k id='\t2\n'/></r>",
            false,
            &[
                ("*[@id=2]", Some("a b c d e g j k")),
                ("*[@id!=2]", Some("h i")),
                ("*[@id=-0.5]", Some("h")),
                ("*[@id=2.]", Some("a b c d e g j k")),
                ("*[@id=.5]", None),
                ("*[@id=+2]", None),
                ("*[@id=1.2.3]", None),
                ("*[@id=-]", None),
                ("*[@id=.]", Some("")),
                ("*[@id=inf]", Some("")),
            ],
        );
        let texts = "<r><a id='2e1'/><b id='2x'/><c id='2 3'/><d id='2d0'/><e id='1,000'/>\
            <f id='(2)'/><g id='&amp;H2'/><h id=''/><i id='inf'/><j id='1.#INF'/>\
            <k id='nan'/><l id='0.5'/><m id='.5'/><n id='-0'/><o id='0x2'/>\
            <p id='2.5e-1'/><q id=' '/><s id='1e400'/><t id='2E0'/><u id='$2'/>\
            <v id='2-'/><w id='- 2'/><x id='2.5.1'/><y id='1e'/></r>";
        check(
            texts,
            false,
            &[
                ("*[@id=2]", Some("d g s t u")),
                ("*[@id!=2]", Some("a e f l m n p v w")),
                ("*[@id=20]", Some("a s")),
                ("*[@id=1000]", Some("e s")),
                ("*[@id=-2]", Some("f s v w")),
                ("*[@id=0]", Some("n s")),
                ("*[@id=0.25]", Some("p s")),
                ("*[@id=2.5]", Some("s")),
            ],
        );
        // An attribute keeps a tab, a line end and a carriage return as
        // they are, and the number is read around them, but not around
        // a no-break space.
        let space = "<r><a id='&#9;2&#10;'/><b id='\t2\n'/><c id='&#13;2'/>\
            <d id='&#160;2'/><e id='\r\n2'/><f id='2&#32;'/></r>";
        check(
            space,
            false,
            &[("*[@id=2]", Some("a b c e f")), ("*[@id!=2]", Some(""))],
        );
        let margin = "<r><a id='1.0000002'/><b id='1.0000005'/><c id='1.000001'/>\
            <d id='1.000002'/><e id='1.00001'/><f id='1.0001'/><g id='1.001'/><h id='1.01'/>\
            <i id='0.9999999'/><j id='0.999999'/><k id='1.00000001'/>\
            <l id='0.99999999'/><m id='1e400'/><n id='-1e400'/><o id='1'/></r>";
        check(
            margin,
            false,
            &[
                ("*[@id=1]", Some("a b c i k l m n o")),
                ("*[@id!=1]", Some("d e f g h j")),
                ("*[@id>1]", Some("d e f g h")),
                ("*[@id<1]", Some("j")),
                ("*[@id>=1]", Some("a b c d e f g h i k l m n o")),
                ("*[@id<=1]", Some("a b c i j k l m n o")),
            ],
        );
    }

    /// The numbers a pattern takes (fixtures/probe-msxml-dom, "patnum",
    /// "precision" and "tokens", each with the probe's document).
    #[test]
    fn pattern_numbers_as_windows_98_se() {
        let patnum = "<r><a id='2'/><b id='20'/><c id='-0.5'/><d id='0.5'/>\
            <e id='2147483648'/><f id='2147483649'/><g id='4294967298'/>\
            <h id='9007199254740992'/><i id='9007199254740993'/><j id='2.5'/><k id='0'/>\
            <l id='1'/></r>";
        check(
            patnum,
            false,
            &[
                ("*[@id=2e0]", Some("a")),
                ("*[@id=2E1]", Some("b")),
                ("*[@id=-.5]", None),
                ("*[@id=- 2]", Some("")),
                ("*[@id=2x]", None),
                ("*[@id=0.5]", Some("d")),
                ("*[@id=2.50]", Some("j")),
                ("*[@id=-0]", Some("k")),
                ("*[@id=00]", Some("k")),
                ("*[@id=2 ]", Some("a")),
                ("*[@id=2147483648]", Some("e f")),
                ("*[@id=4294967298]", Some("g")),
                ("*[@id=9007199254740993]", Some("h i")),
            ],
        );
        let precision = "<r><a id='16777217'/><b id='100000001'/><c id='1000000001'/>\
            <d id='1.0000001'/><e id='1.00000001'/><f id='123456789012'/>\
            <g id='2147483649'/><h id='-2'/><i id='2'/><j id='5'/><k id='x'/></r>";
        check(
            precision,
            false,
            &[
                ("*[@id=16777216]", Some("a")),
                ("*[@id=100000000]", Some("b")),
                ("*[@id=1000000000]", Some("c")),
                ("*[@id=1]", Some("d e")),
                ("*[@id=123456789000]", Some("f")),
                ("*[@id=2147483648]", Some("g")),
                ("*[@id=1e400]", Some("")),
                ("*[@id=1e308]", Some("")),
                ("*[@id=- 2]", Some("h")),
                ("*[@id=-2]", Some("h")),
                ("*[@id=2d0]", Some("i")),
                ("*[@id=.5e1]", None),
            ],
        );
        let tokens = "<r><a id='0.2'/><b id='20'/><c id='2'/><d id='-2'/><e id='1e400'/>\
            <f id='0x2'/><g id='0'/></r>";
        check(
            tokens,
            false,
            &[
                ("*[@id=2e-1]", Some("a e")),
                ("*[@id=2e+1]", Some("b e")),
                ("*[@id=2D1]", Some("b e")),
                ("*[@id=2e]", None),
                ("*[@id=2-]", None),
                ("*[@id=--2]", None),
                ("*[@id=- -2]", None),
                ("*[@id=2,0]", None),
                ("*[@id=1e400]", Some("e")),
                ("*[@id=2h]", None),
                ("*[@id=2.e1]", Some("b e")),
                ("*[@id=0x2]", None),
                ("*[@id=1e-400]", Some("e g")),
            ],
        );
    }

    /// Only the first node counts on either side, its text trimmed, and
    /// a node on the right compares as a string (fixtures/probe-msxml-dom,
    /// "child", "sets", "strings", "paths" and "pathorder").
    #[test]
    fn nodes_compare_as_windows_98_se() {
        let child = "<r><a id='2'><v>\t2\n</v></a><b id='3'><v> 2 </v></b><c><v>x</v></c>\
            <d><v>2</v><v>3</v></d><e/><f id=''/><g id='3'/><h>2</h><i> 2 </i>\
            <j>2<k/></j></r>";
        for preserve in [false, true] {
            check(
                child,
                preserve,
                &[
                    ("*[v=2]", Some("a b d")),
                    ("*[v!=2]", Some("")),
                    ("*[v='2']", Some("a b d")),
                    ("*[v=' 2 ']", Some("")),
                    ("*[text()=2]", Some("h i j")),
                    ("*[text()!=2]", Some("")),
                    ("*[.=2]", Some("a b h i j")),
                    ("*[.='2']", Some("a b h i j")),
                    ("*[@id!=2]", Some("b g")),
                    ("*[@id='']", Some("f")),
                    ("*[@id!='x']", Some("a b f g")),
                ],
            );
        }
        let sets = "<r><a id='z'><v>3</v><v>2</v><sub>z</sub><sub>y</sub><inf>02</inf></a>\
            <b id='y'><v>2</v><v>3</v><sub>z</sub><sub>y</sub></b>\
            <c id='2'><inf>02</inf></c><d id='02'><inf>2</inf></d></r>";
        check(
            sets,
            false,
            &[
                ("*[v=2]", Some("b")),
                ("*[v!=2]", Some("a")),
                ("*[v=3]", Some("a")),
                ("*[@id=sub]", Some("a")),
                ("*[@id!=sub]", Some("b")),
                ("*[@id=inf]", Some("")),
                ("*[@id!=inf]", Some("a c d")),
            ],
        );
        let strings = "<r><a id=' 2 '><v> 2 </v></a><b id='a  b'><v>a  b</v></b>\
            <c id='2'><v>2</v></c><d> 2 </d><e id='a b'/></r>";
        for preserve in [false, true] {
            check(
                strings,
                preserve,
                &[
                    ("*[@id='2']", Some("a c")),
                    ("*[@id=' 2 ']", Some("")),
                    ("*[@id!='2']", Some("b e")),
                    ("*[@id='a b']", Some("e")),
                    ("*[v='a b']", Some("")),
                    ("*[.='2']", Some("a c d")),
                ],
            );
        }
        let paths = "<r><n id='v'><inf>v</inf></n><m id='q'>q</m><o id='w' other='w'/>\
            <p id='1' other='2'/><s id='z'><sub>y</sub><sub>z</sub></s>\
            <t id='2'><inf>2</inf></t><u id='nan'><nan>nan</nan></u></r>";
        check(
            paths,
            false,
            &[
                ("*[@id=inf]", Some("n t")),
                ("*[@id!=inf]", Some("")),
                ("*[@id=.]", Some("n m t u")),
                ("*[@id!=.]", Some("o p s")),
                ("*[@id=@other]", Some("o")),
                ("*[@id!=@other]", Some("p")),
                ("*[@id=sub]", Some("")),
                ("*[@id=nan]", Some("u")),
                ("*[@id=text()]", Some("m")),
                ("*[@id=*]", Some("n t u")),
            ],
        );
        let order = "<r><a id='10'><inf>9</inf></a><b id='b'><inf>B</inf></b>\
            <c id='9'><inf>10</inf></c><d id='a'>a</d><e id='6'>6</e></r>";
        check(
            order,
            false,
            &[
                ("*[@id > inf]", Some("c")),
                ("*[@id < inf]", Some("a b")),
                ("*[@id $ge$ inf]", Some("c")),
                ("*[@id $ieq$ inf]", Some("b")),
                ("*[@id != inf]", Some("a b c")),
                ("*[. > 5]", Some("a c e")),
                ("*[. $lt$ 'b']", Some("a c d e")),
                ("*[.]", Some("a b c d e")),
            ],
        );
    }

    /// The other operators, with numbers and with strings in
    /// CompareString's order (fixtures/probe-msxml-dom, "operators",
    /// "allops" and "order").
    #[test]
    fn operators_as_windows_98_se() {
        let allops = "<r><a id='2'/><b id='20'/><c id='1'/><d id='3'/><e id='x'/><f id='b'/>\
            <g id='B'/><h id='a'/><i id='c'/><j id='C'/></r>";
        check(
            allops,
            false,
            &[
                ("*[@id $eq$ 2]", Some("a")),
                ("*[@id $ne$ 2]", Some("b c d")),
                ("*[@id $lt$ 3]", Some("a c")),
                ("*[@id $le$ 2]", Some("a c")),
                ("*[@id $gt$ 2]", Some("b d")),
                ("*[@id $ge$ 3]", Some("b d")),
                ("*[@id < 3]", Some("a c")),
                ("*[@id <= 2]", Some("a c")),
                ("*[@id > 2]", Some("b d")),
                ("*[@id >= 3]", Some("b d")),
                ("*[@id $ieq$ 'b']", Some("f g")),
                ("*[@id $ine$ 'b']", Some("a b c d e h i j")),
                ("*[@id $ilt$ 'b']", Some("a b c d h")),
                ("*[@id $ile$ 'b']", Some("a b c d f g h")),
                ("*[@id $igt$ 'b']", Some("e i j")),
                ("*[@id $ige$ 'b']", Some("e f g i j")),
                ("*[@id $eq$ 'b']", Some("f")),
                ("*[@id $lt$ 'b']", Some("a b c d h")),
                ("*[@id > 'b']", Some("e g i j")),
                ("*[@id >= '20']", Some("b d e f g h i j")),
                ("*[@id < '3']", Some("a b c")),
                ("*[@id $ieq$ 2]", Some("a")),
                ("*[@id $ilt$ 3]", Some("a c")),
            ],
        );
        let order = "<r><a id='co-op'/><b id='coop'/><c id='cop'/><d id='co op'/>\
            <e id='Coop'/><f id='_a'/><g id='a'/><h id='-'/><i id='1a'/><j id='a1'/>\
            <k id='\u{e9}'/><l id='e'/><m id='f'/></r>";
        check(
            order,
            false,
            &[
                ("*[@id $lt$ 'coop']", Some("d f g h i j")),
                ("*[@id $gt$ 'coop']", Some("a c e k l m")),
                ("*[@id $eq$ 'coop']", Some("b")),
                ("*[@id $ieq$ 'COOP']", Some("b e")),
                ("*[@id $lt$ 'a']", Some("f h i")),
                ("*[@id $gt$ 'e']", Some("k m")),
                ("*[@id $ilt$ 'f']", Some("a b c d e f g h i j k l")),
            ],
        );
    }

    /// Equality of strings as CompareString finds it, a node on the right
    /// trimmed, and filters of a node alone (fixtures/probe-msxml-dom,
    /// "equal").
    #[test]
    fn equal_as_windows_98_se() {
        let equal = "<r><a id='\u{e6}'/><b id='\u{c6}'/><c id='\u{df}'/><d id='e&#x301;'/>\
            <e id='\u{e9}'/><f id='&amp;O7'/><g id='2'><inf> 2 </inf></g>\
            <h id='w' other=' w '/><i id='ae'/><j/><k> </k><l>t</l></r>";
        for preserve in [false, true] {
            check(
                equal,
                preserve,
                &[
                    ("*[@id='ae']", Some("a i")),
                    ("*[@id $ieq$ 'AE']", Some("a b i")),
                    ("*[@id='ss']", Some("c")),
                    ("*[@id='e']", Some("")),
                    ("*[@id $ieq$ 'E']", Some("")),
                    ("*[@id $lt$ 'af']", Some("a b f g i")),
                    ("*[@id=7]", Some("f")),
                    ("*[@id=inf]", Some("g")),
                    ("*[@id=@other]", Some("h")),
                    ("*[.]", Some("a b c d e f g h i j k l")),
                    ("*[text()]", Some(if preserve { "k l" } else { "l" })),
                    ("*[@id]", Some("a b c d e f g h i")),
                ],
            );
        }
    }

    /// Conditions joined by `and`, `or` and `$not$`, in three-valued
    /// logic (fixtures/probe-msxml-dom, "join").
    #[test]
    fn joins_as_windows_98_se() {
        let join = "<r><a id='2' v='y'/><b id='20'/><c id='x'/><d id='3' v='y'/><e/>\
            <f id='2'/></r>";
        check(
            join,
            false,
            &[
                ("*[@id=2 and @id=20]", Some("")),
                ("*[@id=2 or @id=3 and @id=20]", Some("a f")),
                ("*[@id=3 and @id=20 or @id=2]", Some("a f")),
                ("*[(@id=2 or @id=3) and @v='y']", Some("a d")),
                ("*[$not$ @id=2]", Some("b d")),
                ("*[$not$ @id='2']", Some("b c d")),
                ("*[not(@id=2)]", Some("b d")),
                ("*[@id=2 or @id!=2]", Some("a b d f")),
                ("*[$not$ (@id=2 or @id=20)]", Some("d")),
                ("*[@id $and$ @v]", Some("a d")),
                ("*[$not$ @v]", Some("b c e f")),
                ("*[@id=2 $or$ $not$ @v]", Some("a b c e f")),
                ("*[@id=2 AND @id=2]", None),
                ("*[@id=2 and]", None),
                ("*[@id=20 $and$ $not$ @id=2]", Some("b")),
                ("*[@id>1 and @id<5]", Some("a d f")),
                ("*[$not$ $not$ @id=2]", None),
            ],
        );
    }

    /// Other shapes of a comparison: a constant on the left, paths,
    /// `node()`, `..` and white space (fixtures/probe-msxml-dom,
    /// "shapes").
    #[test]
    fn shapes_as_windows_98_se() {
        let shapes = "<r><a id='2'><s><t>2</t></s></a><b id='-2'/><c id='3'/><d id='1'>2</d></r>";
        check(
            shapes,
            false,
            &[
                ("*[2=@id]", Some("a")),
                ("*['2'=@id]", Some("a")),
                ("*[@id $EQ$ 2]", None),
                ("*[@id$gt$1]", Some("a c")),
                ("*[@id=-  2]", Some("b")),
                ("*[@id=-\t2]", Some("b")),
                ("*[node()=2]", Some("a d")),
                ("*[s/t=2]", Some("a")),
                ("*[@id=s/t]", Some("a")),
                ("*[@id=..]", Some("")),
                ("*[..=2]", Some("")),
                ("*[@id = 2 ]", Some("a")),
                ("*[ @id=2]", Some("a")),
            ],
        );
    }

    /// Strings compared in the ANSI code page, `..`, paths of two steps,
    /// filters in the order written and more shapes
    /// (fixtures/probe-msxml-dom, "marks", "parent", "paths2", "mixed"
    /// and "shapes2").
    #[test]
    fn more_shapes_as_windows_98_se() {
        // The probe's elements d to h. Its a, b and c, an "e" with a
        // combining mark against another and "\u{3b1}" against "\u{3b2}",
        // take best fits the built-in code page 1252 doesn't have (#3982);
        // `g`, a no-break space and "2", equals '2' there (#3987).
        let marks = "<r><d id='&#x416;&#x443;&#x43A;' other='&#x417;&#x443;&#x431;'/>\
            <e id='e' other='e&#x301;'/><f id='&#13;2'/><h id='2&#13;'/></r>";
        check(
            marks,
            false,
            &[
                ("*[@id=@other]", Some("d")),
                ("*[@id $lt$ @other]", Some("e")),
                ("*[@id $gt$ @other]", Some("")),
                ("*[@id $ieq$ @other]", Some("d")),
                ("*[@id='2']", Some("f h")),
            ],
        );
        check(
            "<r><a id='x'/>x</r>",
            false,
            &[
                ("*[@id=..]", Some("a")),
                ("*[..='x']", Some("a")),
                ("*[..]", Some("a")),
            ],
        );
        let paths2 = "<r><a id='2'><s>x<t>2</t></s></a><b><s/><s><t>2</t></s></b>\
            <c id='y'><s><t>y</t></s><s><t>z</t></s></c></r>";
        check(
            paths2,
            false,
            &[
                ("*[s/t=2]", Some("a b")),
                ("*[@id=s/t]", Some("a c")),
                ("*[s/t='z']", Some("c")),
                ("*[s/t!='y']", Some("a b c")),
                ("*[s/t]", Some("a b c")),
            ],
        );
        check(
            "<r><a id='1'/><b id='2'/><c id='2'/></r>",
            false,
            &[
                ("*[0][@id=2]", Some("")),
                ("*[@id=2][0]", Some("b")),
                ("*[@id=2][1]", Some("c")),
                ("*[1][@id=2]", Some("b")),
            ],
        );
        check(
            "<r><a id='2' v='y'>2</a><b id='3'><s><t>3</t></s></b><c id='1'/></r>",
            false,
            &[
                ("*[2<@id]", Some("b")),
                ("*[2!=@id]", Some("b c")),
                ("*[2 $eq$ @id]", Some("a")),
                ("*['2' $ieq$ @id]", Some("a")),
                ("*[node()]", Some("a b")),
                ("*[@id=node()]", Some("a b")),
                ("*[@id=2and @v]", Some("a")),
                ("*[$not$ not(@id=2)]", None),
                ("*[not (@id=2)]", Some("b c")),
                ("*[@id=s[0]]", Some("b")),
                ("*[@id=.//t]", Some("b")),
                ("*[.//t]", Some("b")),
                ("*[2=s/t]", Some("")),
            ],
        );
    }

    /// Paths of two steps with two nodes under one, paths after a
    /// constant and with `.` and `//` steps, constants on the left with
    /// the margin taken from them, and deep parentheses
    /// (fixtures/probe-msxml-dom, "paths3", "paths4", "margin2" and
    /// "shapes3").
    #[test]
    fn left_and_right_sides_as_windows_98_se() {
        let paths3 = "<r><c id='z'><s><t>y</t><t>z</t></s></c>\
            <d id='z'><s><t>y</t></s><s><t>z</t></s></d>\
            <e id='y'><s><t>y</t></s><s><t>z</t></s></e>\
            <x id='2'><s v='0'>1</s><s v='1'>2</s></x></r>";
        check(
            paths3,
            false,
            &[
                ("*[s/t='z']", Some("c d e")),
                ("*[s/t!='y']", Some("c d e")),
                ("*[@id=.//t]", Some("e")),
                ("*[@id=s/t]", Some("e")),
                ("*[@id!=s/t]", Some("c d")),
                ("*[@id=s[@v='1']]", Some("x")),
            ],
        );
        let margin2 = "<r><a id='1e400'/><b id='-1e400'/><c id='1.0000005'/><d id='b'/>\
            <e id='a'/><f id='0.9999995'/><g id='2'/></r>";
        check(
            margin2,
            false,
            &[
                ("*[1<@id]", Some("a g")),
                ("*[1<=@id]", Some("a c f g")),
                ("*[1>=@id]", Some("b c f")),
                ("*[1>@id]", Some("b")),
                ("*[1=@id]", Some("c f")),
                ("*[0=@id]", Some("")),
                ("*['b'<@id]", Some("")),
                ("*['b'>@id]", Some("a b c e f g")),
                ("*[1 $gt$ @id]", Some("b")),
                ("*[1 $ge$ @id]", Some("b c f")),
                ("*['b' $ilt$ @id]", Some("")),
            ],
        );
        let paths4 = "<r><x id='1'><u><t>1</t></u><t>2</t></x>\
            <c><s><t>1</t><t>2</t></s></c><d><s><t>1</t></s><s><t>2</t></s></d>\
            <b><v>2</v><v>3</v></b><e><s><t>y</t><t>z</t></s></e>\
            <g id='999999'/><h id='1000001'/></r>";
        check(
            paths4,
            false,
            &[
                ("*[@id=.//t]", Some("x")),
                ("*[2=s/t]", Some("")),
                ("*[1=s/t]", Some("c d")),
                ("*[./v=3]", Some("")),
                ("*[.//t='z']", Some("e")),
                ("*[../q=7]", Some("")),
                ("*[1000000=@id]", Some("")),
                ("*[@id=1000000]", Some("h")),
            ],
        );
        let deep = |n: usize| format!("*[{}@id{}]", "(".repeat(n), ")".repeat(n));
        check(
            "<r><x id='5'><s><t>2</t></s></x><y id='3'/></r>",
            false,
            &[
                ("*[2=s/t]", Some("x")),
                ("*[$not$ not (@id=2)]", None),
                ("*[$not$ (not(@id=5))]", Some("x")),
                (&deep(33), Some("x y")),
                (&deep(64), Some("x y")),
            ],
        );
    }

    /// Deep nesting fails instead of exhausting the stack, and a long
    /// chain of terms is read.
    #[test]
    fn deep_patterns_fail_and_long_ones_read() {
        let tree = dom::parse("<r><a v='1'/></r>", false, true).unwrap();
        let root = tree.document_element().unwrap();
        let deep = format!("*[{}@v{}]", "(".repeat(3000), ")".repeat(3000));
        assert_eq!(names(&tree, root, &deep), None);
        let filters = format!("*{}", "[@v]".repeat(10)) + &"[.".repeat(3000);
        assert_eq!(names(&tree, root, &filters), None);
        let long = format!("*[@v{}]", " and @v".repeat(10_000));
        assert_eq!(names(&tree, root, &long).unwrap(), ["a"]);
        // Each filter is read once: reading a path alone a second time
        // would read these nested ones 2^30 times.
        let nested = format!("*{}{}", "[a".repeat(30), "]".repeat(30));
        assert_eq!(names(&tree, root, &nested), Some(Vec::new()));
    }

    /// Under `//`, an index counts each parent's children by themselves.
    #[test]
    fn descendant_indexes_count_among_siblings() {
        let tree = dom::parse(
            "<r><n><b i='1'/><b i='2'/></n><n><b i='3'/></n></r>",
            false,
            true,
        )
        .unwrap();
        let ids = |p: &str| {
            select(&tree, ROOT, p, false, page())
                .unwrap()
                .into_iter()
                .map(|n| tree.nodes[tree.attribute(n, "i").unwrap()].value.clone())
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(ids("//b[0]"), "1 3");
        assert_eq!(ids("//b[1]"), "2");
        assert_eq!(ids("//b"), "1 2 3");
    }
}
