//! The patterns of selectNodes and selectSingleNode. MSXML 2 takes XSL
//! Patterns, the language of the XSL working draft that came before
//! XPath; this is the part of it that games use: paths of element names,
//! `*`, `.`, `..`, `@name`, `text()`, `/` and `//` from the document or
//! the node, and filters of an index (from 0) or of an attribute or a
//! child, alone or compared with a string or a number. Names match with
//! case, as on Windows 98 SE (fixtures/probe-msxml-dom). A pattern that
//! uses anything else fails, as one Windows can't read does, with a log
//! line that names it.

use super::dom::{ATTRIBUTE, CDATA, ELEMENT, ROOT, TEXT, Tree};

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
    /// A child element or an attribute (`@` first) that is there, or
    /// whose text equals the value (`=`) or doesn't (`!=`).
    Has(Test, Option<(bool, Value)>),
}

/// What a filter compares a node's text with.
#[derive(Clone, Debug, PartialEq)]
enum Value {
    /// A quoted string, which the text matches as it is.
    Text(String),
    /// A number written without quotes (`pattern_number`). A text that
    /// reads as a number (`text_number`) is equal to it or not, and one
    /// that doesn't is neither, so `!=` doesn't select it either, as on
    /// Windows 98 SE (fixtures/probe-msxml-dom).
    Number(f64),
}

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
}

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
        let rest = self.text[self.at..].to_string();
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

    /// A quoted string, or a number such as `2`, `-1` or `2.5`.
    fn value(&mut self) -> Option<Value> {
        self.skip_spaces();
        if let Some(text) = self.literal() {
            return Some(Value::Text(text));
        }
        let (value, len) = pattern_number(self.rest())?;
        self.at += len;
        Some(Value::Number(value))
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
        self.skip_spaces();
        let rest = self.rest();
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let filter = if digits > 0 {
            let index = rest[..digits].parse().ok()?;
            self.at += digits;
            Filter::Index(index)
        } else {
            let test = self.test()?;
            if !matches!(test, Test::Element(_) | Test::Attribute(_) | Test::Text) {
                return None;
            }
            let compare = if self.eat("!=") {
                Some((false, self.value()?))
            } else if self.eat("=") {
                Some((true, self.value()?))
            } else {
                None
            };
            Filter::Has(test, compare)
        };
        if !self.eat("]") {
            return None;
        }
        Some(filter)
    }

    fn path(&mut self) -> Option<Path> {
        self.skip_spaces();
        let mut descendants = false;
        let absolute = if self.eat("//") {
            descendants = true;
            true
        } else {
            self.eat("/")
        };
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
                break;
            }
        }
        self.skip_spaces();
        self.rest().is_empty().then_some(Path { absolute, steps })
    }
}

/// The number at the start of `s` and its length: an optional `-`, then
/// digits, then a `.` and more digits if there are any, as in `2`, `-1`,
/// `2.5` or `2.`. Windows 98 SE refuses a pattern whose number starts
/// with `+` or `.`.
fn pattern_number(s: &str) -> Option<(f64, usize)> {
    let sign = usize::from(s.starts_with('-'));
    let digits = |from: usize| {
        s[from..]
            .find(|c: char| !c.is_ascii_digit())
            .map_or(s.len(), |i| from + i)
    };
    let whole = digits(sign);
    if whole == sign {
        return None;
    }
    let len = if s[whole..].starts_with('.') {
        digits(whole + 1)
    } else {
        whole
    };
    Some((s[..len].parse().ok()?, len))
}

/// The number a node's text reads as, between XML's white space, as
/// Windows 98 SE reads it: a sign, digits with a `.` among them or
/// around them, and an exponent, so "+2", "2e0", "02", "2." and ".5"
/// are numbers, and "x" or "inf" isn't.
fn text_number(text: &str) -> Option<f64> {
    let text = text.trim_matches(&[' ', '\t', '\r', '\n'][..]);
    let bytes = text.as_bytes();
    let mut at = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let digits = |at: &mut usize| {
        let from = *at;
        while bytes.get(*at).is_some_and(u8::is_ascii_digit) {
            *at += 1;
        }
        *at - from
    };
    let mut mantissa = digits(&mut at);
    if bytes.get(at) == Some(&b'.') {
        at += 1;
        mantissa += digits(&mut at);
    }
    if mantissa == 0 {
        return None;
    }
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        at += 1;
        if matches!(bytes.get(at), Some(b'+' | b'-')) {
            at += 1;
        }
        if digits(&mut at) == 0 {
            return None;
        }
    }
    if at != bytes.len() {
        return None;
    }
    text.parse().ok()
}

fn parse(pattern: &str) -> Option<Path> {
    Reader {
        text: pattern,
        at: 0,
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

fn passes(tree: &Tree, node: usize, filter: &Filter, preserve: bool) -> bool {
    let Filter::Has(test, compare) = filter else {
        return true;
    };
    let mut found = Vec::new();
    take(tree, node, test, &mut found);
    match compare {
        None => !found.is_empty(),
        Some((equal, value)) => found.iter().any(|&f| {
            let text = tree.text(f, preserve);
            let same = match value {
                Value::Text(value) => Some(text == *value),
                Value::Number(value) => text_number(&text).map(|n| n == *value),
            };
            same == Some(*equal)
        }),
    }
}

/// The nodes `pattern` selects from `context`, in document order, or None
/// for a pattern this can't read.
pub fn select(tree: &Tree, context: usize, pattern: &str, preserve: bool) -> Option<Vec<usize>> {
    let path = parse(pattern)?;
    let mut current = if path.absolute {
        vec![ROOT]
    } else {
        vec![context]
    };
    for step in &path.steps {
        let mut next = Vec::new();
        let mut seen = vec![false; tree.nodes.len()];
        for &node in &current {
            let mut from = Vec::new();
            if step.descendants {
                subtree(tree, node, &mut from);
            } else {
                from.push(node);
            }
            // Filters apply to what one node gave, as XSL Patterns'
            // index counts among siblings: under `//`, each node's
            // children are counted by themselves.
            for f in from {
                let mut taken = Vec::new();
                take(tree, f, &step.test, &mut taken);
                let mut kept: Vec<usize> = Vec::new();
                for &t in &taken {
                    if step
                        .filters
                        .iter()
                        .all(|f| matches!(f, Filter::Index(_)) || passes(tree, t, f, preserve))
                    {
                        kept.push(t);
                    }
                }
                for filter in &step.filters {
                    if let Filter::Index(i) = filter {
                        kept = kept.get(*i).copied().into_iter().collect();
                    }
                }
                for k in kept {
                    if !std::mem::replace(&mut seen[k], true) {
                        next.push(k);
                    }
                }
            }
        }
        current = next;
    }
    if current.len() < 2 {
        return Some(current);
    }
    // Document order: the order of a walk of the whole tree. A node out
    // of it, such as one made and not put in, keeps its place among the
    // others out of it, first; an attribute comes right after its
    // element.
    let mut order = Vec::new();
    subtree(tree, ROOT, &mut order);
    let mut place = vec![0; tree.nodes.len()];
    for (i, &n) in order.iter().enumerate() {
        place[n] = i + 1;
    }
    let mut placed: Vec<(usize, usize)> = current
        .into_iter()
        .map(|n| {
            let at = match place[n] {
                0 => tree.nodes[n].parent.map_or(0, |owner| place[owner]),
                at => at,
            };
            (at, n)
        })
        .collect();
    placed.sort_by_key(|&(at, _)| at);
    Some(placed.into_iter().map(|(_, n)| n).collect())
}

#[cfg(test)]
mod tests {
    use super::super::dom;
    use super::*;

    const GOOD: &str = "<?xml version=\"1.0\"?>\r\n<root a=\"1\" b='x &amp; y'>\r\n  \
        <point name=\"Target\" teg_name=\"\"> 0 </point>\r\n  <e/>\r\n  \
        <t>  hi  <b>there</b>  x </t>\r\n  \
        <nodes><node id=\"1\"/><node id=\"2\"><b/></node></nodes>\r\n  <x>y</x>\r\n</root>";

    fn names(tree: &Tree, context: usize, pattern: &str) -> Option<Vec<String>> {
        select(tree, context, pattern, false).map(|nodes| {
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
        let second = select(&tree, root, "nodes/node[1]", false).unwrap()[0];
        assert_eq!(tree.nodes[tree.attribute(second, "id").unwrap()].value, "2");
    }

    /// Texts compared with a number, and the numbers a pattern can
    /// have, as on Windows 98 SE (fixtures/probe-msxml-dom, "numbers").
    #[test]
    fn numbers_compare_as_windows_98_se() {
        let tree = dom::parse(
            "<r><a id='02'/><b id=' 2 '/><c id='2.0'/><d id='+2'/><e id='2e0'/>\
             <f id='x'/><g id='2'/><h id='-.5'/><i id='.5'/><j id='2.'/>\
             <k id='\t2\n'/></r>",
            false,
            true,
        )
        .unwrap();
        let root = tree.document_element().unwrap();
        let list = |p: &str| names(&tree, root, p).map(|v| v.join(" "));
        assert_eq!(list("*[@id=2]").unwrap(), "a b c d e g j k");
        assert_eq!(list("*[@id!=2]").unwrap(), "h i");
        assert_eq!(list("*[@id=-0.5]").unwrap(), "h");
        assert_eq!(list("*[@id=2.]").unwrap(), "a b c d e g j k");
        assert_eq!(list("*[@id=.5]"), None);
        assert_eq!(list("*[@id=+2]"), None);
        assert_eq!(list("*[@id=1.2.3]"), None);
        assert_eq!(list("*[@id=-]"), None);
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
            select(&tree, ROOT, p, false)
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
