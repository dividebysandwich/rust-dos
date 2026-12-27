//! The document tree of MSXML's DOM, its parser and what it gives as
//! text and as XML, as Windows 98 SE's MSXML.DLL (Internet Explorer 5,
//! MSXML 2) does (fixtures/probe-msxml-dom).
//!
//! xmlparser cuts the text into tokens; the tree, the checks that it
//! doesn't make (end tags that match, one top-level element, attributes
//! named once, entities) and MSXML's error codes, reasons and positions
//! are here.
//!
//! With preserveWhiteSpace off, as a new document has it, MSXML drops
//! the text nodes that hold only white space, but remembers where they
//! were: the text of an element has one space there, and its XML a line
//! break and a tab for each level. They stay in the tree here as hidden
//! nodes, which the DOM's methods skip.

use xmlparser::{ElementEnd, Error as TokenError, StreamError, Token, Tokenizer};

pub const ELEMENT: u8 = 1;
pub const ATTRIBUTE: u8 = 2;
pub const TEXT: u8 = 3;
pub const CDATA: u8 = 4;
pub const ENTITY_REFERENCE: u8 = 5;
pub const PI: u8 = 7;
pub const COMMENT: u8 = 8;
pub const DOCUMENT: u8 = 9;
pub const DOCTYPE: u8 = 10;
pub const FRAGMENT: u8 = 11;

/// The document's own node.
pub const ROOT: usize = 0;

#[derive(Clone, Debug, Default)]
pub struct Node {
    /// Its DOMNodeType.
    pub kind: u8,
    /// An element's, attribute's or entity reference's name, a processing
    /// instruction's target, a document type's name.
    pub name: String,
    /// A text, CDATA or comment node's text, an attribute's value, a
    /// processing instruction's data, a document type's markup.
    pub value: String,
    pub parent: Option<usize>,
    /// Hidden white space included (`hidden`).
    pub children: Vec<usize>,
    /// An element's attributes, in their order.
    pub attributes: Vec<usize>,
    /// White space that preserveWhiteSpace off dropped, which only text
    /// and XML see.
    pub hidden: bool,
    /// The object (mod.rs) that is this node for the program, plus one,
    /// or 0 while it has none.
    pub object: u32,
}

crate::state_fields!(Node {
    kind,
    name,
    value,
    parent,
    children,
    attributes,
    hidden,
    object
});

#[derive(Clone, Debug)]
pub struct Tree {
    pub nodes: Vec<Node>,
}

impl Default for Tree {
    fn default() -> Self {
        Tree {
            nodes: vec![Node {
                kind: DOCUMENT,
                ..Node::default()
            }],
        }
    }
}

crate::state_fields!(Tree { nodes });

/// What IXMLDOMParseError gives after a load or loadXML that failed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Failure {
    pub code: u32,
    pub reason: String,
    pub line: u32,
    pub linepos: u32,
    pub filepos: u32,
    pub src_text: Option<String>,
    pub url: Option<String>,
}

crate::state_fields!(Failure {
    code,
    reason,
    line,
    linepos,
    filepos,
    src_text,
    url
});

// MSXML's error codes and reasons.
const XML_E_UNDECLAREDENTITY: u32 = 0xC00C_E002;
const XML_E_ELEMENT_UNDECLARED: u32 = 0xC00C_E00D;
const XML_E_MISSINGQUOTE: u32 = 0xC00C_E502;
const XML_E_BADSTARTNAMECHAR: u32 = 0xC00C_E504;
const XML_E_BADCHARINSTRING: u32 = 0xC00C_E506;
const XML_E_UNCLOSEDTAG: u32 = 0xC00C_E553;
const XML_E_DUPLICATEATTRIBUTE: u32 = 0xC00C_E554;
const XML_E_MULTIPLEROOTS: u32 = 0xC00C_E555;
const XML_E_INVALIDATROOTLEVEL: u32 = 0xC00C_E556;
const XML_E_MISSINGROOT: u32 = 0xC00C_E558;
const XML_E_ENDTAGMISMATCH: u32 = 0xC00C_E56D;
/// What the tokenizer finds wrong that none of the above names, as
/// "Invalid syntax".
const XML_E_INVALID_SYNTAX: u32 = 0xC00C_E50D;

impl Tree {
    pub fn add(&mut self, kind: u8, name: &str, value: &str) -> usize {
        self.nodes.push(Node {
            kind,
            name: name.to_string(),
            value: value.to_string(),
            ..Node::default()
        });
        let node = self.nodes.len() - 1;
        if kind == ATTRIBUTE {
            // An attribute's value is a text node, its one child.
            let text = self.add(TEXT, "", value);
            self.link(node, text, None);
        }
        node
    }

    /// Make `child` the last child of `parent`, or the one before
    /// `before`, taking it from where it was.
    pub fn link(&mut self, parent: usize, child: usize, before: Option<usize>) {
        self.unlink(child);
        let at = before
            .and_then(|b| self.nodes[parent].children.iter().position(|&c| c == b))
            .unwrap_or(self.nodes[parent].children.len());
        self.nodes[parent].children.insert(at, child);
        self.nodes[child].parent = Some(parent);
    }

    /// Take `child` from its parent, if it has one.
    pub fn unlink(&mut self, child: usize) {
        if let Some(parent) = self.nodes[child].parent.take() {
            let node = &mut self.nodes[parent];
            node.children.retain(|&c| c != child);
            node.attributes.retain(|&c| c != child);
        }
    }

    /// The children the DOM shows: the hidden white space left out.
    pub fn children(&self, node: usize) -> Vec<usize> {
        self.nodes[node]
            .children
            .iter()
            .copied()
            .filter(|&c| !self.nodes[c].hidden)
            .collect()
    }

    /// The node's shown sibling `step` places on (-1 or 1).
    pub fn sibling(&self, node: usize, step: isize) -> Option<usize> {
        let parent = self.nodes[node].parent?;
        if self.nodes[node].kind == ATTRIBUTE {
            return None;
        }
        let siblings = self.children(parent);
        let at = siblings.iter().position(|&c| c == node)?;
        siblings.get(at.checked_add_signed(step)?).copied()
    }

    /// The document element.
    pub fn document_element(&self) -> Option<usize> {
        self.children(ROOT)
            .into_iter()
            .find(|&c| self.nodes[c].kind == ELEMENT)
    }

    /// nodeName.
    pub fn node_name(&self, node: usize) -> &str {
        let node = &self.nodes[node];
        match node.kind {
            TEXT => "#text",
            CDATA => "#cdata-section",
            COMMENT => "#comment",
            DOCUMENT => "#document",
            FRAGMENT => "#document-fragment",
            _ => &node.name,
        }
    }

    /// The attribute `name` of the element `element`.
    pub fn attribute(&self, element: usize, name: &str) -> Option<usize> {
        self.nodes[element]
            .attributes
            .iter()
            .copied()
            .find(|&a| self.nodes[a].name == name)
    }

    /// Give the attribute or character node `node` the value `value`.
    pub fn set_value(&mut self, node: usize, value: &str) {
        self.nodes[node].value = value.to_string();
        if self.nodes[node].kind == ATTRIBUTE {
            for child in self.nodes[node].children.clone() {
                self.nodes[child].parent = None;
            }
            self.nodes[node].children.clear();
            let text = self.add(TEXT, "", value);
            self.link(node, text, None);
        }
    }

    /// Set the attribute `name` of `element` to `value`, making it if it
    /// isn't there.
    pub fn set_attribute(&mut self, element: usize, name: &str, value: &str) -> usize {
        if let Some(a) = self.attribute(element, name) {
            self.set_value(a, value);
            return a;
        }
        let a = self.add(ATTRIBUTE, name, value);
        self.nodes[element].attributes.push(a);
        self.nodes[a].parent = Some(element);
        a
    }

    /// The elements under `node` named `name` ("*" for all), in document
    /// order.
    pub fn elements_named(&self, node: usize, name: &str) -> Vec<usize> {
        let mut out = Vec::new();
        self.collect_elements(node, name, &mut out);
        out
    }

    fn collect_elements(&self, node: usize, name: &str, out: &mut Vec<usize>) {
        for c in self.children(node) {
            let n = &self.nodes[c];
            if n.kind == ELEMENT {
                if name == "*" || n.name == name {
                    out.push(c);
                }
                self.collect_elements(c, name, out);
            }
        }
    }

    /// Whether `node` is `ancestor` or under it.
    pub fn is_within(&self, mut node: usize, ancestor: usize) -> bool {
        loop {
            if node == ancestor {
                return true;
            }
            match self.nodes[node].parent {
                Some(p) => node = p,
                None => return false,
            }
        }
    }

    /// The text property: with preserveWhiteSpace off, the text of the
    /// nodes under `node` with hidden white space as one space, the ends
    /// trimmed; with it on, their text as it is.
    pub fn text(&self, node: usize, preserve: bool) -> String {
        let n = &self.nodes[node];
        let text = match n.kind {
            TEXT | CDATA | COMMENT | PI | ATTRIBUTE => n.value.clone(),
            DOCTYPE => String::new(),
            _ => {
                let mut out = String::new();
                let mut space = false;
                self.collect_text(node, &mut out, &mut space);
                out
            }
        };
        if preserve || matches!(n.kind, COMMENT | PI | ATTRIBUTE) {
            text
        } else {
            text.trim_matches(is_space).to_string()
        }
    }

    fn collect_text(&self, node: usize, out: &mut String, space: &mut bool) {
        for &c in &self.nodes[node].children {
            let n = &self.nodes[c];
            match n.kind {
                TEXT | CDATA if n.hidden => *space = true,
                TEXT | CDATA => {
                    if std::mem::take(space) {
                        out.push(' ');
                    }
                    out.push_str(&n.value);
                }
                ELEMENT | ENTITY_REFERENCE | FRAGMENT => self.collect_text(c, out, space),
                _ => {}
            }
        }
    }

    /// The xml property.
    pub fn xml(&self, node: usize) -> String {
        let mut out = String::new();
        self.write(node, &mut out);
        out
    }

    /// How many elements `node` is in.
    fn depth(&self, node: usize) -> usize {
        let mut depth = 0;
        let mut at = self.nodes[node].parent;
        while let Some(p) = at {
            if self.nodes[p].kind == ELEMENT {
                depth += 1;
            }
            at = self.nodes[p].parent;
        }
        depth
    }

    fn write(&self, node: usize, out: &mut String) {
        let n = &self.nodes[node];
        match n.kind {
            DOCUMENT | FRAGMENT => {
                // Each node at the top is on a line of its own.
                for c in self.children(node) {
                    if matches!(self.nodes[c].kind, TEXT | CDATA) && n.kind == DOCUMENT {
                        continue;
                    }
                    self.write(c, out);
                    if n.kind == DOCUMENT {
                        out.push_str("\r\n");
                    }
                }
            }
            ELEMENT => {
                out.push('<');
                out.push_str(&n.name);
                for &a in &n.attributes {
                    out.push(' ');
                    self.write(a, out);
                }
                if n.children.is_empty() {
                    out.push_str("/>");
                    return;
                }
                out.push('>');
                let depth = self.depth(node);
                for (i, &c) in n.children.iter().enumerate() {
                    if self.nodes[c].hidden {
                        // A line break, and a tab for each level of the
                        // node that follows: none for the end tag's.
                        let last = n.children[i + 1..].iter().all(|&s| self.nodes[s].hidden);
                        out.push_str("\r\n");
                        let level = if last { depth } else { depth + 1 };
                        out.extend(std::iter::repeat_n('\t', level));
                    } else {
                        self.write(c, out);
                    }
                }
                out.push_str("</");
                out.push_str(&n.name);
                out.push('>');
            }
            ATTRIBUTE => {
                out.push_str(&n.name);
                out.push_str("=\"");
                escape(&n.value, true, out);
                out.push('"');
            }
            TEXT => escape(&n.value, false, out),
            CDATA => {
                out.push_str("<![CDATA[");
                out.push_str(&n.value);
                out.push_str("]]>");
            }
            COMMENT => {
                out.push_str("<!--");
                out.push_str(&n.value);
                out.push_str("-->");
            }
            PI => {
                out.push_str("<?");
                out.push_str(&n.name);
                if !n.value.is_empty() {
                    out.push(' ');
                    out.push_str(&n.value);
                }
                out.push_str("?>");
            }
            ENTITY_REFERENCE => {
                out.push('&');
                out.push_str(&n.name);
                out.push(';');
            }
            DOCTYPE => out.push_str(&n.value),
            _ => {}
        }
    }

    /// A copy of `node`, and with `deep` of the nodes under it, outside
    /// the tree.
    pub fn clone_node(&mut self, node: usize, deep: bool) -> usize {
        let n = &self.nodes[node];
        let (kind, name, value, hidden) = (n.kind, n.name.clone(), n.value.clone(), n.hidden);
        let attributes = n.attributes.clone();
        let children = n.children.clone();
        let copy = if kind == ATTRIBUTE {
            self.add(ATTRIBUTE, &name, &value)
        } else {
            let copy = self.add(kind, &name, &value);
            self.nodes[copy].hidden = hidden;
            copy
        };
        if kind == ELEMENT {
            for a in attributes {
                let (name, value) = (self.nodes[a].name.clone(), self.nodes[a].value.clone());
                self.set_attribute(copy, &name, &value);
            }
        }
        if deep && kind != ATTRIBUTE {
            for c in children {
                let child = self.clone_node(c, true);
                self.link(copy, child, None);
            }
        }
        copy
    }

    /// Add the nodes of `other` to this tree, under the document node in
    /// place of its children. With `held`, the old ones leave the tree
    /// but stay in it for the objects that hold them; without, nothing
    /// refers to them and they go.
    pub fn replace_content(&mut self, other: Tree, held: bool) {
        if held {
            for c in std::mem::take(&mut self.nodes[ROOT].children) {
                self.nodes[c].parent = None;
            }
        } else {
            self.nodes.truncate(1);
            self.nodes[ROOT].children.clear();
        }
        let base = self.nodes.len();
        let top = other.nodes[ROOT].children.clone();
        let shift = |i: usize| if i == ROOT { ROOT } else { i - 1 + base };
        for node in other.nodes.into_iter().skip(1) {
            self.nodes.push(Node {
                parent: node.parent.map(shift),
                children: node.children.into_iter().map(shift).collect(),
                attributes: node.attributes.into_iter().map(shift).collect(),
                object: 0,
                ..node
            });
        }
        self.nodes[ROOT].children = top.into_iter().map(shift).collect();
    }
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n')
}

fn escape(text: &str, attribute: bool, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' if !attribute => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
}

/// Where in the text a byte offset is, as the parse error gives it.
fn failure_at(source: &str, at: usize, code: u32, reason: String) -> Failure {
    let at = at.min(source.len());
    let before = &source[..at];
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let line_end = source[at..]
        .find(['\r', '\n'])
        .map_or(source.len(), |i| at + i);
    Failure {
        code,
        reason,
        line: before.matches('\n').count() as u32 + 1,
        linepos: source[line_start..at].chars().count() as u32 + 1,
        filepos: before.chars().count() as u32,
        src_text: Some(source[line_start..line_end].to_string()),
        url: None,
    }
}

/// A failure with no place in the text, as MSXML gives a missing top
/// level element or tags left open.
pub fn failure(code: u32, reason: String) -> Failure {
    Failure {
        code,
        reason,
        ..Failure::default()
    }
}

/// The text of `value` with its references replaced, or the byte offset
/// in it of the name of an entity that isn't defined, and the name.
fn unescape(value: &str) -> Result<String, (usize, String)> {
    if !value.contains('&') {
        return Ok(value.to_string());
    }
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    let mut at = 0;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let end = after.find(';');
        let name = end.map_or(after, |e| &after[..e]);
        let resolved = match name {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => {
                let number = if let Some(hex) = name.strip_prefix("#x") {
                    u32::from_str_radix(hex, 16).ok()
                } else if let Some(dec) = name.strip_prefix('#') {
                    dec.parse().ok()
                } else {
                    None
                };
                number.and_then(char::from_u32)
            }
        };
        match (resolved, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                at += i + 1 + e + 1;
                rest = &after[e + 1..];
            }
            _ => return Err((at + i + 1, name.to_string())),
        }
    }
    out.push_str(rest);
    Ok(out)
}

/// The byte offset in `text` of the tokenizer's row and column (from 1,
/// in characters).
fn offset_of(text: &str, row: u32, col: u32) -> usize {
    let mut line_start = 0;
    for _ in 1..row {
        match text[line_start..].find('\n') {
            Some(i) => line_start += i + 1,
            None => return text.len(),
        }
    }
    text[line_start..]
        .char_indices()
        .nth(col.saturating_sub(1) as usize)
        .map_or(text.len(), |(i, _)| line_start + i)
}

/// The parse error for what the tokenizer refused, at `skip` bytes into
/// `source` where it started.
fn token_failure(source: &str, skip: usize, error: TokenError, after_root: bool) -> Failure {
    let text = &source[skip..];
    let at = |pos: xmlparser::TextPos| skip + offset_of(text, pos.row, pos.col);
    let token_at = at(error.pos());
    let (code, reason, place) = match &error {
        TokenError::InvalidAttribute(StreamError::InvalidQuote(_, pos), _) => (
            XML_E_MISSINGQUOTE,
            "A string literal was expected, but no opening quote character was found.".to_string(),
            at(*pos),
        ),
        TokenError::InvalidAttribute(StreamError::InvalidChar(b'<', _, pos), _) => (
            XML_E_BADCHARINSTRING,
            "The character '<' cannot be used in an attribute value.".to_string(),
            at(*pos),
        ),
        TokenError::InvalidElement(StreamError::InvalidName, _)
        | TokenError::InvalidAttribute(StreamError::InvalidName, _) => {
            // The name starts after the '<' or '</' of the tag, or the
            // space before the attribute.
            let start = source[token_at..]
                .find(|c: char| c != '<' && c != '/' && !is_space(c))
                .map_or(source.len(), |i| token_at + i);
            (
                XML_E_BADSTARTNAMECHAR,
                "A name was started with an invalid character.".to_string(),
                start,
            )
        }
        TokenError::UnknownToken(_) if after_root && source[token_at..].starts_with('<') => (
            XML_E_MULTIPLEROOTS,
            "Only one top level element is allowed in an XML document.".to_string(),
            token_at + 1,
        ),
        TokenError::UnknownToken(_) => (
            XML_E_INVALIDATROOTLEVEL,
            "Invalid at the top level of the document.".to_string(),
            token_at,
        ),
        _ => (
            XML_E_INVALID_SYNTAX,
            "Invalid syntax.".to_string(),
            token_at,
        ),
    };
    failure_at(source, place, code, reason + "\r\n")
}

/// Whether the document type's markup `dtd` has an element type
/// declaration for `name`: `<!ELEMENT`, white space, then that name,
/// ended by white space or what follows the name.
fn declares_element(dtd: &str, name: &str) -> bool {
    dtd.match_indices("<!ELEMENT").any(|(at, decl)| {
        let rest = &dtd[at + decl.len()..];
        let after = rest.trim_start_matches(is_space);
        after.len() < rest.len()
            && after.strip_prefix(name).is_some_and(|tail| {
                tail.starts_with(|c: char| is_space(c) || matches!(c, '(' | '>'))
            })
    })
}

fn qualified(prefix: &str, local: &str) -> String {
    if prefix.is_empty() {
        local.to_string()
    } else {
        format!("{prefix}:{local}")
    }
}

/// Parse `source` into a new tree, as load and loadXML do.
pub fn parse(source: &str, preserve: bool, validate: bool) -> Result<Tree, Failure> {
    // MSXML 2 takes white space before the XML declaration.
    let trimmed = source.trim_start_matches(is_space);
    let skip = if trimmed.starts_with("<?xml") {
        source.len() - trimmed.len()
    } else {
        0
    };
    let text = &source[skip..];
    let mut tree = Tree::default();
    let mut open = vec![ROOT];
    let mut root_seen = false;
    // The element whose start tag is being read.
    let mut started: Option<usize> = None;
    let mut doctype: Option<String> = None;
    let mut external_dtd = false;
    let mut entities: Vec<(String, String)> = Vec::new();
    for token in Tokenizer::from(text) {
        let after_root = root_seen && open.len() == 1;
        let token = token.map_err(|e| token_failure(source, skip, e, after_root))?;
        let span_at = |s: xmlparser::StrSpan| skip + s.start();
        let parent = *open.last().expect("the document is always open");
        match token {
            Token::Declaration { span, .. } => {
                let inner = span.as_str();
                let data = inner
                    .strip_prefix("<?xml")
                    .and_then(|s| s.strip_suffix("?>"))
                    .unwrap_or("")
                    .trim_matches(is_space);
                let node = tree.add(PI, "xml", data);
                tree.link(parent, node, None);
            }
            Token::ProcessingInstruction {
                target, content, ..
            } => {
                let data = content.map_or("", |c| c.as_str());
                let node = tree.add(PI, target.as_str(), data);
                tree.link(parent, node, None);
            }
            Token::Comment { text, .. } => {
                let node = tree.add(COMMENT, "", text.as_str());
                tree.link(parent, node, None);
            }
            Token::DtdStart {
                name,
                external_id,
                span,
            }
            | Token::EmptyDtd {
                name,
                external_id,
                span,
            } => {
                let node = tree.add(DOCTYPE, name.as_str(), span.as_str());
                tree.link(parent, node, None);
                // The declarations of an external subset aren't read,
                // so only a document type that is all inside the
                // document is checked against.
                external_dtd = external_id.is_some();
                doctype = Some(String::new());
            }
            Token::EntityDeclaration {
                name, definition, ..
            } => {
                if let xmlparser::EntityDefinition::EntityValue(value) = definition {
                    entities.push((name.as_str().to_string(), value.as_str().to_string()));
                }
            }
            Token::DtdEnd { span } => {
                // The whole document type declaration, for its XML and
                // for the elements it declares.
                if let Some(node) = tree.nodes[parent]
                    .children
                    .iter()
                    .rev()
                    .find(|&&c| tree.nodes[c].kind == DOCTYPE)
                    .copied()
                {
                    let start = text.find("<!DOCTYPE").unwrap_or(0);
                    let markup = &text[start..span.end()];
                    tree.nodes[node].value = markup.to_string();
                    doctype = Some(markup.to_string());
                }
            }
            Token::ElementStart { prefix, local, .. } => {
                if open.len() == 1 {
                    if root_seen {
                        return Err(failure_at(
                            source,
                            span_at(local),
                            XML_E_MULTIPLEROOTS,
                            "Only one top level element is allowed in an XML document.\r\n"
                                .to_string(),
                        ));
                    }
                    root_seen = true;
                }
                let node = tree.add(ELEMENT, &qualified(prefix.as_str(), local.as_str()), "");
                tree.link(parent, node, None);
                started = Some(node);
            }
            Token::Attribute {
                prefix,
                local,
                value,
                ..
            } => {
                let element = started.expect("attributes follow a start tag");
                let name = qualified(prefix.as_str(), local.as_str());
                if tree.attribute(element, &name).is_some() {
                    return Err(failure_at(
                        source,
                        span_at(local),
                        XML_E_DUPLICATEATTRIBUTE,
                        "Duplicate attribute.\r\n".to_string(),
                    ));
                }
                let resolved = resolve(source, span_at(value), value.as_str(), &entities)?;
                tree.set_attribute(element, &name, &resolved);
            }
            Token::ElementEnd { end, span } => match end {
                ElementEnd::Open | ElementEnd::Empty => {
                    let element = started.take().expect("an element's tag ends");
                    if let Some(dtd) = &doctype
                        && validate
                        && !external_dtd
                    {
                        let name = &tree.nodes[element].name;
                        if !declares_element(dtd, name) {
                            return Err(failure_at(
                                source,
                                skip + span.end(),
                                XML_E_ELEMENT_UNDECLARED,
                                format!(
                                    "The element '{name}' is used but not declared in the \
                                     DTD/Schema.\r\n"
                                ),
                            ));
                        }
                    }
                    if end == ElementEnd::Open {
                        open.push(element);
                    }
                }
                ElementEnd::Close(prefix, local) => {
                    let name = qualified(prefix.as_str(), local.as_str());
                    let element = open.pop().expect("an element is open");
                    let expected = &tree.nodes[element].name;
                    if element == ROOT || *expected != name {
                        return Err(failure_at(
                            source,
                            span_at(local),
                            XML_E_ENDTAGMISMATCH,
                            format!(
                                "End tag '{name}' does not match the start tag '{expected}'.\r\n"
                            ),
                        ));
                    }
                }
            },
            Token::Text { text: t } => {
                let raw = t.as_str();
                let blank = raw.chars().all(is_space);
                if open.len() == 1 {
                    if !blank {
                        let at = span_at(t) + (raw.len() - raw.trim_start_matches(is_space).len());
                        return Err(failure_at(
                            source,
                            at,
                            XML_E_INVALIDATROOTLEVEL,
                            "Invalid at the top level of the document.\r\n".to_string(),
                        ));
                    }
                    continue;
                }
                let value = resolve(source, span_at(t), raw, &entities)?;
                let node = tree.add(TEXT, "", &value);
                tree.nodes[node].hidden = blank && !preserve;
                tree.link(parent, node, None);
            }
            Token::Cdata { text: t, .. } => {
                let node = tree.add(CDATA, "", t.as_str());
                tree.link(parent, node, None);
            }
        }
    }
    if open.len() > 1 {
        let names: Vec<&str> = open[1..]
            .iter()
            .map(|&e| tree.nodes[e].name.as_str())
            .collect();
        return Err(failure(
            XML_E_UNCLOSEDTAG,
            format!(
                "The following tags were not closed: {}.\r\n",
                names.join(", ")
            ),
        ));
    }
    if !root_seen {
        return Err(failure(
            XML_E_MISSINGROOT,
            "XML document must have a top level element.\r\n".to_string(),
        ));
    }
    Ok(tree)
}

/// `raw`, at `at` in `source`, with its references replaced by the
/// characters and the document type's entities they name.
fn resolve(
    source: &str,
    at: usize,
    raw: &str,
    entities: &[(String, String)],
) -> Result<String, Failure> {
    let mut expanded = raw.to_string();
    for (name, value) in entities {
        expanded = expanded.replace(&format!("&{name};"), value);
    }
    unescape(&expanded).map_err(|(offset, name)| {
        // The offset is in the text after the document type's entities
        // went in; it is the same in `raw` for a document without them.
        let offset = if expanded == raw {
            offset
        } else {
            raw.find(&format!("&{name}")).map_or(0, |i| i + 1)
        };
        failure_at(
            source,
            at + offset,
            XML_E_UNDECLAREDENTITY,
            format!("Reference to undefined entity '{name}'.\r\n"),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "<?xml version=\"1.0\"?>\r\n\
        <root a=\"1\" b='x &amp; y'>\r\n  \
        <point name=\"Target\" teg_name=\"\"> 0.000000 0.000000 0.000000 </point>\r\n  \
        <e/>\r\n  \
        <t>  hi  <b>there</b>  x </t>\r\n  \
        <nodes><node id=\"1\"/><node id=\"2\"><b/></node></nodes>\r\n  \
        <x>&lt;&#65;&#x42;&gt;&quot;&apos;</x>\r\n\
        </root>\r\n";

    fn child(tree: &Tree, node: usize, name: &str) -> usize {
        tree.children(node)
            .into_iter()
            .find(|&c| tree.nodes[c].name == name)
            .unwrap()
    }

    /// The text and XML Windows 98 SE gives for the probe's document
    /// (fixtures/probe-msxml-dom, "good" and "white").
    #[test]
    fn text_and_xml_as_windows_98_se() {
        let tree = parse(GOOD, false, true).unwrap();
        let root = tree.document_element().unwrap();
        assert_eq!(tree.children(ROOT).len(), 2);
        assert_eq!(tree.children(root).len(), 5);
        assert_eq!(
            tree.text(root, false),
            "0.000000 0.000000 0.000000    hi  there  x  <AB>\"'"
        );
        let point = child(&tree, root, "point");
        assert_eq!(tree.text(point, false), "0.000000 0.000000 0.000000");
        let t = child(&tree, root, "t");
        assert_eq!(tree.text(t, false), "hi  there  x");
        let first = tree.children(t)[0];
        assert_eq!(tree.nodes[first].value, "  hi  ");
        assert_eq!(tree.text(first, false), "hi");
        assert_eq!(
            tree.xml(ROOT),
            "<?xml version=\"1.0\"?>\r\n<root a=\"1\" b=\"x &amp; y\">\r\n\t<point \
             name=\"Target\" teg_name=\"\"> 0.000000 0.000000 0.000000 </point>\r\n\t<e/>\r\n\t\
             <t>  hi  <b>there</b>  x </t>\r\n\t<nodes><node id=\"1\"/><node id=\"2\"><b/>\
             </node></nodes>\r\n\t<x>&lt;AB&gt;\"'</x>\r\n</root>\r\n"
        );

        let tree = parse(GOOD, true, true).unwrap();
        let root = tree.document_element().unwrap();
        assert_eq!(tree.children(root).len(), 11);
        assert_eq!(
            tree.text(root, true),
            "\r\n   0.000000 0.000000 0.000000 \r\n  \r\n    hi  there  x \r\n  \r\n  \
             <AB>\"'\r\n"
        );
        assert_eq!(
            tree.xml(root),
            "<root a=\"1\" b=\"x &amp; y\">\r\n  <point name=\"Target\" teg_name=\"\"> \
             0.000000 0.000000 0.000000 </point>\r\n  <e/>\r\n  <t>  hi  <b>there</b>  x \
             </t>\r\n  <nodes><node id=\"1\"/><node id=\"2\"><b/></node></nodes>\r\n  \
             <x>&lt;AB&gt;\"'</x>\r\n</root>"
        );
    }

    fn error(source: &str) -> (u32, String, u32, u32, u32, Option<String>) {
        let f = parse(source, false, true).unwrap_err();
        (f.code, f.reason, f.line, f.linepos, f.filepos, f.src_text)
    }

    /// The parse errors Windows 98 SE gives (fixtures/probe-msxml-dom).
    #[test]
    fn errors_as_windows_98_se() {
        let some = |s: &str| Some(s.to_string());
        assert_eq!(
            error(""),
            (
                0xC00CE558,
                "XML document must have a top level element.\r\n".into(),
                0,
                0,
                0,
                None
            )
        );
        assert_eq!(error("  \r\n ").0, 0xC00CE558);
        assert_eq!(
            error("<a>"),
            (
                0xC00CE553,
                "The following tags were not closed: a.\r\n".into(),
                0,
                0,
                0,
                None
            )
        );
        assert_eq!(
            error("<a>\r\n  <b>\r\n</a>"),
            (
                0xC00CE56D,
                "End tag 'a' does not match the start tag 'b'.\r\n".into(),
                3,
                3,
                14,
                some("</a>")
            )
        );
        assert_eq!(
            error("<a></b>"),
            (
                0xC00CE56D,
                "End tag 'b' does not match the start tag 'a'.\r\n".into(),
                1,
                6,
                5,
                some("<a></b>")
            )
        );
        assert_eq!(
            error("<a b=1/>"),
            (
                0xC00CE502,
                "A string literal was expected, but no opening quote character was found.\r\n"
                    .into(),
                1,
                6,
                5,
                some("<a b=1/>")
            )
        );
        assert_eq!(
            error("<a>&foo;</a>"),
            (
                0xC00CE002,
                "Reference to undefined entity 'foo'.\r\n".into(),
                1,
                5,
                4,
                some("<a>&foo;</a>")
            )
        );
        assert_eq!(
            error("text"),
            (
                0xC00CE556,
                "Invalid at the top level of the document.\r\n".into(),
                1,
                1,
                0,
                some("text")
            )
        );
        assert_eq!(
            error("<a/><b/>"),
            (
                0xC00CE555,
                "Only one top level element is allowed in an XML document.\r\n".into(),
                1,
                6,
                5,
                some("<a/><b/>")
            )
        );
        assert_eq!(
            error("<?xml version=\"1.0\"?><a x='1' x='2'/>"),
            (
                0xC00CE554,
                "Duplicate attribute.\r\n".into(),
                1,
                31,
                30,
                some("<?xml version=\"1.0\"?><a x='1' x='2'/>")
            )
        );
        assert_eq!(
            error("<a><1/></a>"),
            (
                0xC00CE504,
                "A name was started with an invalid character.\r\n".into(),
                1,
                5,
                4,
                some("<a><1/></a>")
            )
        );
        assert_eq!(
            error("<a x='<'/>"),
            (
                0xC00CE506,
                "The character '<' cannot be used in an attribute value.\r\n".into(),
                1,
                7,
                6,
                some("<a x='<'/>")
            )
        );
        let after = error("<a/>x");
        assert_eq!((after.0, after.3, after.4), (0xC00CE556, 5, 4));
        let long = error("<root><first/><second/><third></fourth></root>");
        assert_eq!((long.0, long.3, long.4), (0xC00CE56D, 33, 32));
        let doctype = error("<!DOCTYPE a><a/>");
        assert_eq!(
            (doctype.0, doctype.1, doctype.3, doctype.4),
            (
                0xC00CE00D,
                "The element 'a' is used but not declared in the DTD/Schema.\r\n".into(),
                17,
                16
            )
        );
    }

    /// An element type declaration names the whole name, after any white
    /// space; an external subset, which isn't read, checks nothing.
    #[test]
    fn document_types_declare_whole_names() {
        assert!(parse("<!DOCTYPE a [<!ELEMENT\r\n\ta ANY>]><a/>", false, true).is_ok());
        assert!(parse("<!DOCTYPE a [<!ELEMENT a(#PCDATA)>]><a/>", false, true).is_ok());
        let f = parse("<!DOCTYPE a [<!ELEMENT ab ANY>]><a/>", false, true).unwrap_err();
        assert_eq!(f.code, XML_E_ELEMENT_UNDECLARED);
        assert!(parse("<!DOCTYPE a SYSTEM \"a.dtd\"><a/>", false, true).is_ok());
        assert!(
            parse(
                "<!DOCTYPE a SYSTEM \"a.dtd\" [<!ELEMENT b ANY>]><a/>",
                false,
                true
            )
            .is_ok()
        );
    }

    /// A load drops the old nodes when nothing holds them, and keeps
    /// them out of the tree when something does.
    #[test]
    fn replaced_content_goes_unless_held() {
        let mut tree = parse("<a><b/></a>", false, true).unwrap();
        let old = tree.document_element().unwrap();
        tree.replace_content(parse("<c/>", false, true).unwrap(), true);
        assert_eq!(tree.nodes[old].parent, None);
        assert_eq!(tree.node_name(tree.document_element().unwrap()), "c");
        let kept = tree.nodes.len();
        tree.replace_content(parse("<d/>", false, true).unwrap(), false);
        assert_eq!(tree.nodes.len(), 2);
        assert!(kept > 2);
        assert_eq!(tree.xml(ROOT), "<d/>\r\n");
    }

    /// What Windows 98 SE takes (fixtures/probe-msxml-dom).
    #[test]
    fn accepted_as_windows_98_se() {
        let xml = |s: &str| parse(s, false, true).map(|t| t.xml(ROOT)).unwrap();
        assert_eq!(
            xml(" <?xml version=\"1.0\"?><a/>"),
            "<?xml version=\"1.0\"?>\r\n<a/>\r\n"
        );
        assert_eq!(
            xml("<!-- c --><a><!--x--></a>"),
            "<!-- c -->\r\n<a><!--x--></a>\r\n"
        );
        assert_eq!(xml("<a><![CDATA[<x>]]></a>"), "<a><![CDATA[<x>]]></a>\r\n");
        assert_eq!(
            xml("<?xml version=\"1.0\"?><?pi data?><a/>"),
            "<?xml version=\"1.0\"?>\r\n<?pi data?>\r\n<a/>\r\n"
        );
    }
}
