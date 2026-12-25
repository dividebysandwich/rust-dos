//! The required fields of an X file object describe a contiguous data
//! buffer. Optional child objects and references are separate records.

use super::super::com::Guid;
use super::tokens::{Error, Lexer, Token};
use std::collections::BTreeMap;

const MAX_NESTING: usize = 128;
const MAX_ARRAY_ELEMENTS: usize = 1_048_576;
const MAX_PAYLOAD_BYTES: usize = 64 * 1024 * 1024;

type Name = Vec<u8>;
pub(super) type Templates = BTreeMap<Name, Template>;

#[derive(Clone, Debug)]
pub(super) struct Template {
    guid: Guid,
    fields: Vec<Field>,
    children: Children,
}

#[derive(Clone, Debug)]
struct Field {
    kind: Kind,
    name: Option<Name>,
    dimensions: Vec<Dimension>,
}

#[derive(Clone, Debug)]
enum Kind {
    Integer(u8),
    Float(u8),
    String,
    Template(Name),
}

#[derive(Clone, Debug)]
enum Dimension {
    Count(u32),
    Field(Name),
}

#[derive(Clone, Debug)]
enum Children {
    None,
    Any,
    Types(Vec<(Name, Option<Guid>)>),
}

#[derive(Debug)]
pub(super) struct Object {
    pub(super) name: Option<Name>,
    pub(super) id: Option<Guid>,
    pub(super) guid: Guid,
    pub(super) payload: Payload,
    pub(super) children: Vec<Child>,
}

#[derive(Debug)]
pub(super) enum Child {
    Data(Object),
    Reference {
        name: Option<Name>,
        id: Option<Guid>,
    },
}

#[derive(Debug, Default)]
pub(super) struct Payload {
    pub(super) bytes: Vec<u8>,
    pub(super) fields: BTreeMap<Name, (usize, usize)>,
    pub(super) strings: Vec<(usize, Vec<u8>)>,
}

impl Payload {
    fn append(&mut self, data: &[u8]) -> Result<(), Error> {
        if data.len() > MAX_PAYLOAD_BYTES - self.bytes.len() {
            return Err(Error::Parse);
        }
        self.bytes.extend_from_slice(data);
        Ok(())
    }

    fn append_string(&mut self, data: &[u8]) -> Result<(), Error> {
        let offset = self.bytes.len();
        self.append(&[0; 4])?;
        self.strings.push((offset, data.to_vec()));
        Ok(())
    }
}

pub(super) struct Parser<'a> {
    lexer: Lexer<'a>,
    pending: Option<Token<'a>>,
}

impl<'a> Parser<'a> {
    pub(super) fn new(file: &'a [u8]) -> Result<Self, Error> {
        Ok(Self {
            lexer: Lexer::new(file)?,
            pending: None,
        })
    }

    fn peek(&mut self) -> Result<Option<Token<'a>>, Error> {
        if self.pending.is_none() {
            self.pending = self.lexer.next()?;
        }
        Ok(self.pending)
    }

    fn next(&mut self) -> Result<Option<Token<'a>>, Error> {
        match self.pending.take() {
            Some(token) => Ok(Some(token)),
            None => self.lexer.next(),
        }
    }

    fn eat(&mut self, expected: u8) -> Result<bool, Error> {
        if self.peek()? == Some(Token::Punctuation(expected)) {
            self.next()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn expect(&mut self, expected: u8) -> Result<(), Error> {
        self.eat(expected)?.then_some(()).ok_or(Error::Parse)
    }

    fn name(&mut self) -> Result<&'a [u8], Error> {
        match self.next()? {
            Some(Token::Name(name)) => Ok(name),
            _ => Err(Error::Parse),
        }
    }

    fn optional_name(&mut self) -> Result<Option<Name>, Error> {
        match self.peek()? {
            Some(Token::Name(_)) => Ok(Some(self.name()?.to_vec())),
            _ => Ok(None),
        }
    }

    fn optional_guid(&mut self) -> Result<Option<Guid>, Error> {
        match self.peek()? {
            Some(Token::Guid(guid)) => {
                self.next()?;
                Ok(Some(guid))
            }
            _ => Ok(None),
        }
    }

    pub(super) fn register(&mut self, templates: &mut Templates) -> Result<(), Error> {
        self.lexer.allow_short_template_close();
        self.templates(templates)?;
        if self.peek()?.is_some() {
            return Err(Error::Parse);
        }
        Ok(())
    }

    fn templates(&mut self, templates: &mut Templates) -> Result<(), Error> {
        while let Some(Token::Name(word)) = self.peek()? {
            if !word.eq_ignore_ascii_case(b"template") {
                break;
            }
            self.next()?;
            let name = self.name()?.to_vec();
            let template = self.template(templates)?;
            templates.entry(name).or_insert(template);
        }
        Ok(())
    }

    fn template(&mut self, templates: &Templates) -> Result<Template, Error> {
        self.expect(b'{')?;
        let guid = self.optional_guid()?.ok_or(Error::Parse)?;
        let mut fields = Vec::new();
        while matches!(self.peek()?, Some(Token::Name(_))) {
            fields.push(self.field(templates)?);
        }
        let children = self.child_types()?;
        self.expect(b'}')?;
        Ok(Template {
            guid,
            fields,
            children,
        })
    }

    fn field(&mut self, templates: &Templates) -> Result<Field, Error> {
        let mut kind = self.name()?;
        let array = kind.eq_ignore_ascii_case(b"array");
        if array {
            kind = self.name()?;
        }
        let kind = match kind.to_ascii_uppercase().as_slice() {
            b"BYTE" | b"CHAR" | b"UCHAR" => Kind::Integer(1),
            b"WORD" | b"SWORD" => Kind::Integer(2),
            b"DWORD" | b"SDWORD" => Kind::Integer(4),
            b"FLOAT" => Kind::Float(4),
            b"DOUBLE" => Kind::Float(8),
            b"STRING" => Kind::String,
            _ if templates.contains_key(kind) => Kind::Template(kind.to_vec()),
            _ => return Err(Error::Parse),
        };
        let name = self.optional_name()?;
        let mut dimensions = Vec::new();
        if array {
            if name.is_none() {
                return Err(Error::Parse);
            }
            self.expect(b'[')?;
            loop {
                let dimension = match self.next()? {
                    Some(Token::Integer(count)) => Dimension::Count(count),
                    Some(Token::Name(name)) => Dimension::Field(name.to_ascii_uppercase()),
                    _ => return Err(Error::Parse),
                };
                dimensions.push(dimension);
                self.expect(b']')?;
                if !self.eat(b'[')? {
                    break;
                }
            }
        }
        self.expect(b';')?;
        Ok(Field {
            kind,
            name,
            dimensions,
        })
    }

    fn child_types(&mut self) -> Result<Children, Error> {
        if !self.eat(b'[')? {
            return Ok(Children::None);
        }
        if self.eat(b'.')? {
            self.expect(b'.')?;
            self.expect(b'.')?;
            self.expect(b']')?;
            return Ok(Children::Any);
        }
        let mut allowed = Vec::new();
        while !self.eat(b']')? {
            allowed.push((self.name()?.to_vec(), self.optional_guid()?));
            self.eat(b',')?;
        }
        Ok(Children::Types(allowed))
    }

    pub(super) fn next_object(
        &mut self,
        templates: &mut Templates,
    ) -> Result<Option<Object>, Error> {
        self.templates(templates)?;
        self.skip_separators()?;
        if self.peek()?.is_none() {
            return Ok(None);
        }
        let kind = self.name()?;
        self.object(templates, kind, 0).map(Some)
    }

    fn object(
        &mut self,
        templates: &Templates,
        kind: &[u8],
        depth: usize,
    ) -> Result<Object, Error> {
        if depth >= MAX_NESTING {
            return Err(Error::Parse);
        }
        let template = templates.get(kind).ok_or(Error::Parse)?;
        let name = self.optional_name()?;
        self.expect(b'{')?;
        let id = self.optional_guid()?;
        let mut payload = Payload::default();
        self.values(templates, template, &mut payload, depth, true)?;
        let mut children = Vec::new();
        loop {
            self.skip_separators()?;
            if self.eat(b'}')? {
                break;
            }
            if matches!(template.children, Children::None) {
                return Err(Error::Parse);
            }
            if self.eat(b'{')? {
                let name = self.optional_name()?;
                let id = self.optional_guid()?;
                if name.is_none() && id.is_none() {
                    return Err(Error::Parse);
                }
                self.expect(b'}')?;
                children.push(Child::Reference { name, id });
            } else {
                let kind = self.name()?;
                let child = self.object(templates, kind, depth + 1)?;
                if let Children::Types(allowed) = &template.children
                    && !allowed.iter().any(|(name, guid)| {
                        name == kind && guid.is_none_or(|guid| guid == child.guid)
                    })
                {
                    return Err(Error::Parse);
                }
                children.push(Child::Data(child));
            }
        }
        Ok(Object {
            name,
            id,
            guid: template.guid,
            payload,
            children,
        })
    }

    fn skip_separators(&mut self) -> Result<(), Error> {
        while matches!(self.peek()?, Some(Token::Punctuation(b',' | b';'))) {
            self.next()?;
        }
        Ok(())
    }

    fn values(
        &mut self,
        templates: &Templates,
        template: &Template,
        payload: &mut Payload,
        depth: usize,
        top_level: bool,
    ) -> Result<(), Error> {
        if depth >= MAX_NESTING {
            return Err(Error::Parse);
        }
        let mut counts = BTreeMap::new();
        for field in &template.fields {
            let start = payload.bytes.len();
            let count = field
                .dimensions
                .iter()
                .try_fold(1usize, |total, dimension| {
                    let dimension = match dimension {
                        Dimension::Count(count) => *count,
                        Dimension::Field(name) => *counts.get(name).ok_or(Error::Parse)?,
                    };
                    total
                        .checked_mul(dimension as usize)
                        .filter(|&count| count <= MAX_ARRAY_ELEMENTS)
                        .ok_or(Error::Parse)
                })?;
            for index in 0..count {
                if index > 0 && !self.lexer.is_binary() {
                    self.expect(b',')?;
                }
                let value = self.value(templates, &field.kind, payload, depth)?;
                if field.dimensions.is_empty()
                    && let (Some(name), Some(value)) = (&field.name, value)
                {
                    counts.insert(name.to_ascii_uppercase(), value);
                }
                // A binary array of an empty template has no tokens or
                // payload per item. One iteration checks its definition.
                if self.lexer.is_binary() && payload.bytes.len() == start {
                    break;
                }
            }
            // The value of another template ends with a semicolon of its
            // own, and does without the field's. In MeshFaceWraps that goes
            // for the Booleans of a Boolean2d, as in "1;0;,", and for the
            // whole list (flags-win98se.txt in fixtures/probe-d3drm-builder,
            // "semicolons"). For other templates Windows loads such a file,
            // and that it takes the values the same way is assumed.
            if !self.lexer.is_binary()
                && !self.eat(b';')?
                && !matches!(field.kind, Kind::Template(_))
            {
                return Err(Error::Parse);
            }
            if top_level && let Some(name) = &field.name {
                payload.fields.insert(
                    name.to_ascii_uppercase(),
                    (start, payload.bytes.len() - start),
                );
            }
        }
        Ok(())
    }

    fn value(
        &mut self,
        templates: &Templates,
        kind: &Kind,
        payload: &mut Payload,
        depth: usize,
    ) -> Result<Option<u32>, Error> {
        if let Kind::Template(name) = kind {
            let template = templates.get(name).ok_or(Error::Parse)?;
            self.values(templates, template, payload, depth + 1, false)?;
            return Ok(None);
        }
        match (kind, self.next()?) {
            (Kind::Integer(width), Some(Token::Integer(value))) => {
                payload.append(&value.to_le_bytes()[..*width as usize])?;
                Ok(Some(value))
            }
            (Kind::Float(width), Some(Token::Float(value))) => {
                payload.append_float(*width, value)?;
                Ok(None)
            }
            (Kind::Float(width), Some(Token::Integer(value))) => {
                payload.append_float(*width, f64::from(value as i32))?;
                Ok(None)
            }
            (Kind::String, Some(Token::String(value))) => {
                payload.append_string(value)?;
                if self.lexer.is_binary() {
                    let _ = self.eat(b';')? || self.eat(b',')?;
                }
                Ok(None)
            }
            _ => Err(Error::Parse),
        }
    }
}

impl Payload {
    fn append_float(&mut self, width: u8, value: f64) -> Result<(), Error> {
        if width == 4 {
            self.append(&(value as f32).to_le_bytes())
        } else {
            self.append(&value.to_le_bytes())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(file: &mut Vec<u8>, code: u16) {
        file.extend(code.to_le_bytes());
    }

    fn name(file: &mut Vec<u8>, value: &[u8]) {
        token(file, 1);
        file.extend((value.len() as u32).to_le_bytes());
        file.extend(value);
    }

    #[test]
    fn binary_lists_and_text_members_have_the_same_payload() {
        let templates = br#"xof 0302txt 0064
            template Pair { <84cbf201-a0b1-42b9-9d0c-526a63a10001> FLOAT x; FLOAT y; }
            template Sample {
                <84cbf201-a0b1-42b9-9d0c-526a63a10002>
                DWORD count;
                array Pair values[count];
            }"#;
        let mut registry = Templates::new();
        Parser::new(templates)
            .unwrap()
            .register(&mut registry)
            .unwrap();
        let text = b"xof 0302txt 0064\nSample Demo { 2; 1.25;-2.5;,3.75;4.5;; }";
        let text = Parser::new(text)
            .unwrap()
            .next_object(&mut registry)
            .unwrap()
            .unwrap();
        let mut binary = b"xof 0302bin 0032".to_vec();
        name(&mut binary, b"Sample");
        name(&mut binary, b"Demo");
        token(&mut binary, 10);
        token(&mut binary, 6);
        binary.extend(1u32.to_le_bytes());
        binary.extend(2u32.to_le_bytes());
        token(&mut binary, 7);
        binary.extend(4u32.to_le_bytes());
        for value in [1.25f32, -2.5, 3.75, 4.5] {
            binary.extend(value.to_le_bytes());
        }
        token(&mut binary, 11);

        let binary = Parser::new(&binary)
            .unwrap()
            .next_object(&mut registry)
            .unwrap()
            .unwrap();
        let expected = [
            2, 0, 0, 0, 0, 0, 160, 63, 0, 0, 32, 192, 0, 0, 112, 64, 0, 0, 144, 64,
        ];
        assert_eq!(text.payload.bytes, expected);
        assert_eq!(binary.payload.bytes, expected);
        assert_eq!(text.payload.fields[b"VALUES".as_slice()], (4, 16));
        assert_eq!(binary.payload.fields, text.payload.fields);
    }

    #[test]
    fn names_and_references_may_hold_hyphens() {
        let file = br#"xof 0302txt 0064
            template Item { <84cbf201-a0b1-42b9-9d0c-526a63a10001> DWORD value; [...] }
            Item frm-Leaf { 5; }
            Item Holder { 6; { frm-Leaf } }"#;
        let mut parser = Parser::new(file).unwrap();
        let mut registry = Templates::new();
        let leaf = parser.next_object(&mut registry).unwrap().unwrap();
        assert_eq!(leaf.name.as_deref(), Some(b"frm-Leaf".as_slice()));
        let holder = parser.next_object(&mut registry).unwrap().unwrap();
        match holder.children.as_slice() {
            [Child::Reference { name, id: None }] => assert_eq!(name, &leaf.name),
            _ => panic!("expected one reference by name"),
        }
    }

    #[test]
    fn values_of_templates_do_without_the_fields_semicolon() {
        const TEMPLATES: &str = "xof 0302txt 0064
            template Pair { <84cbf201-a0b1-42b9-9d0c-526a63a10007> DWORD x; DWORD y; }
            template Pairs { <84cbf201-a0b1-42b9-9d0c-526a63a10008> Pair a; Pair b; }
            template Many { <84cbf201-a0b1-42b9-9d0c-526a63a10009> DWORD n; array Pair p[n]; }";
        for (body, values) in [
            ("Pairs { 1;2;;3;4;; }", vec![1, 2, 3, 4]),
            ("Pairs { 1;2;3;4;; }", vec![1, 2, 3, 4]),
            ("Pairs { 1;2;3;4; }", vec![1, 2, 3, 4]),
            ("Many { 2; 1;2;, 3;4;; }", vec![2, 1, 2, 3, 4]),
            ("Many { 2; 1;2;, 3;4; }", vec![2, 1, 2, 3, 4]),
        ] {
            let file = format!("{TEMPLATES}\n{body}");
            let mut parser = Parser::new(file.as_bytes()).unwrap();
            let object = parser.next_object(&mut Templates::new()).unwrap().unwrap();
            let expected: Vec<u8> = values.into_iter().flat_map(u32::to_le_bytes).collect();
            assert_eq!(object.payload.bytes, expected, "{body}");
        }
    }

    #[test]
    fn undefined_member_types_and_stray_values_are_parse_errors() {
        for body in [
            "template Odd { <84cbf201-a0b1-42b9-9d0c-526a63a10006> DWORD a; Missing b; }",
            "template Item { <84cbf201-a0b1-42b9-9d0c-526a63a10001> \
             DWORD n; array DWORD v[n]; }\nItem Stray { 2; 1,1\n 2; }",
        ] {
            let file = format!("xof 0302txt 0064\n{body}");
            let mut parser = Parser::new(file.as_bytes()).unwrap();
            let result = parser.next_object(&mut Templates::new());
            assert!(matches!(result, Err(Error::Parse)), "{body}");
        }
    }

    #[test]
    fn children_are_kept_separate_from_the_parent_payload() {
        let file = br#"xof 0302txt 0064
            template Item { <84cbf201-a0b1-42b9-9d0c-526a63a10001> DWORD value; [...] }
            Item Shared { 7; }
            Item Root { 42; Item Embedded { 90; } { Shared } }
            Item Unfinished { 1"#;
        let mut parser = Parser::new(file).unwrap();
        let mut registry = Templates::new();
        let shared = parser.next_object(&mut registry).unwrap().unwrap();
        let root = parser.next_object(&mut registry).unwrap().unwrap();
        assert_eq!(root.payload.bytes, 42u32.to_le_bytes());
        match root.children.as_slice() {
            [Child::Data(child), Child::Reference { name, id: None }] => {
                assert_eq!(child.payload.bytes, 90u32.to_le_bytes());
                assert_eq!(name, &shared.name);
            }
            _ => panic!("expected embedded data and a reference in source order"),
        }
        assert!(matches!(
            parser.next_object(&mut registry),
            Err(Error::Parse)
        ));
    }
}
