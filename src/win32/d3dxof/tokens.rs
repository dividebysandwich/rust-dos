//! Text and binary tokens from Microsoft's X File Format Reference.

use super::super::com::Guid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Error {
    FileType,
    FileVersion,
    FloatSize,
    Parse,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Token<'a> {
    Name(&'a [u8]),
    String(&'a [u8]),
    Guid(Guid),
    Integer(u32),
    Float(f64),
    Punctuation(u8),
}

#[derive(Clone, Copy)]
enum List {
    Integers,
    Floats32,
    Floats64,
}

impl List {
    fn width(self) -> usize {
        match self {
            Self::Integers | Self::Floats32 => 4,
            Self::Floats64 => 8,
        }
    }

    fn read(self, record: &[u8]) -> Token<'_> {
        match self {
            Self::Integers => Token::Integer(u32::from_le_bytes(record.try_into().unwrap())),
            Self::Floats32 => Token::Float(f32::from_le_bytes(record.try_into().unwrap()).into()),
            Self::Floats64 => Token::Float(f64::from_le_bytes(record.try_into().unwrap())),
        }
    }
}

/// Read a list one scalar at a time. Binary lists may span several
/// template members and contain no comma or semicolon tokens.
pub(super) struct Lexer<'a> {
    rest: &'a [u8],
    binary: bool,
    wide_floats: bool,
    list: Option<(List, usize)>,
    short_template_close: bool,
}

impl<'a> Lexer<'a> {
    pub(super) fn new(file: &'a [u8]) -> Result<Self, Error> {
        let Some((header, rest)) = file.split_at_checked(16) else {
            return Err(Error::FileType);
        };
        if &header[..4] != b"xof " {
            return Err(Error::FileType);
        }
        if !matches!(&header[4..8], b"0302" | b"0303") {
            return Err(Error::FileVersion);
        }
        let binary = match &header[8..12] {
            b"txt " => false,
            b"bin " => true,
            _ => return Err(Error::FileType),
        };
        let wide_floats = match &header[12..] {
            b"0032" => false,
            b"0064" => true,
            _ => return Err(Error::FloatSize),
        };
        Ok(Self {
            rest,
            binary,
            wide_floats,
            list: None,
            short_template_close: false,
        })
    }

    pub(super) fn is_binary(&self) -> bool {
        self.binary
    }

    pub(super) fn allow_short_template_close(&mut self) {
        self.short_template_close = true;
    }

    pub(super) fn next(&mut self) -> Result<Option<Token<'a>>, Error> {
        if self.binary {
            self.binary_token()
        } else {
            self.text_token()
        }
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], Error> {
        let (record, rest) = self.rest.split_at_checked(len).ok_or(Error::Parse)?;
        self.rest = rest;
        Ok(record)
    }

    fn u16(&mut self) -> Result<u16, Error> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }

    fn u32(&mut self) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn binary_token(&mut self) -> Result<Option<Token<'a>>, Error> {
        loop {
            if let Some((list, count)) = self.list {
                let record = self.take(list.width())?;
                self.list = (count > 1).then_some((list, count - 1));
                return Ok(Some(list.read(record)));
            }
            if self.rest.is_empty() {
                return Ok(None);
            }
            // Windows 98 SE accepts RegisterTemplates with the zero high
            // byte of the final binary close-brace token left off.
            if self.short_template_close && self.rest == [11] {
                self.take(1)?;
                return Ok(Some(Token::Punctuation(b'}')));
            }
            let token = match self.u16()? {
                1 => {
                    let len = self.u32()? as usize;
                    Token::Name(self.take(len)?)
                }
                2 => {
                    let len = self.u32()? as usize;
                    // The separator after the string is a separate
                    // grammatical token. Leave it for the parser.
                    Token::String(self.take(len)?)
                }
                3 => Token::Integer(self.u32()?),
                5 => Token::Guid(Guid(self.take(16)?.try_into().unwrap())),
                kind @ (6 | 7) => {
                    let count = self.u32()? as usize;
                    let list = match (kind, self.wide_floats) {
                        (6, _) => List::Integers,
                        (_, false) => List::Floats32,
                        (_, true) => List::Floats64,
                    };
                    if count > self.rest.len() / list.width() {
                        return Err(Error::Parse);
                    }
                    self.list = (count > 0).then_some((list, count));
                    continue;
                }
                code @ 10..=20 => Token::Punctuation(b"{}()[]<>.,;"[(code - 10) as usize]),
                31 => Token::Name(b"template"),
                code @ 40..=52 => Token::Name(
                    [
                        &b"WORD"[..],
                        b"DWORD",
                        b"FLOAT",
                        b"DOUBLE",
                        b"CHAR",
                        b"UCHAR",
                        b"SWORD",
                        b"SDWORD",
                        b"VOID",
                        b"STRING",
                        b"UNICODE",
                        b"CSTRING",
                        b"array",
                    ][(code - 40) as usize],
                ),
                _ => return Err(Error::Parse),
            };
            return Ok(Some(token));
        }
    }

    fn take_while(&mut self, matches: impl Fn(u8) -> bool) -> &'a [u8] {
        let end = self
            .rest
            .iter()
            .position(|&b| !matches(b))
            .unwrap_or(self.rest.len());
        let (token, rest) = self.rest.split_at(end);
        self.rest = rest;
        token
    }

    fn text_token(&mut self) -> Result<Option<Token<'a>>, Error> {
        loop {
            self.take_while(|b| b.is_ascii_whitespace());
            if self.rest.starts_with(b"//") || self.rest.starts_with(b"#") {
                self.take_while(|b| b != b'\n');
            } else {
                break;
            }
        }
        let Some(&first) = self.rest.first() else {
            return Ok(None);
        };
        let token = match first {
            b'{' | b'}' | b'[' | b']' | b',' | b';' => Token::Punctuation(self.take(1)?[0]),
            b'.' if !matches!(self.rest.get(1), Some(b'0'..=b'9')) => {
                Token::Punctuation(self.take(1)?[0])
            }
            b'<' => {
                self.take(1)?;
                let body = self.take_while(|b| b != b'>');
                self.take(1)?;
                let body = std::str::from_utf8(body).map_err(|_| Error::Parse)?;
                Token::Guid(Guid::parse(&format!("{{{body}}}")).ok_or(Error::Parse)?)
            }
            b'"' => {
                self.take(1)?;
                let string = self.take_while(|b| b != b'"');
                self.take(1)?;
                Token::String(string)
            }
            b'0'..=b'9' | b'+' | b'-' | b'.' => {
                let number = self
                    .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'));
                text_number(number)?
            }
            // Windows 98 SE reads a hyphen after the first character as part
            // of the name, as in `frm-Camera`, which exporters wrote.
            b'A'..=b'Z' | b'a'..=b'z' | b'_' => {
                let name = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-');
                Token::Name(self.take_while(name))
            }
            _ => return Err(Error::Parse),
        };
        Ok(Some(token))
    }
}

fn text_number(number: &[u8]) -> Result<Token<'_>, Error> {
    let number = std::str::from_utf8(number).map_err(|_| Error::Parse)?;
    let digits = number.strip_prefix(['-', '+']).unwrap_or(number);
    if let Some(hex) = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        let value = u32::from_str_radix(hex, 16).map_err(|_| Error::Parse)?;
        return Ok(Token::Integer(if number.starts_with('-') {
            value.wrapping_neg()
        } else {
            value
        }));
    }
    if digits.contains(['.', 'e', 'E']) {
        return number.parse().map(Token::Float).map_err(|_| Error::Parse);
    }
    let value: u32 = digits.parse().map_err(|_| Error::Parse)?;
    Ok(Token::Integer(if number.starts_with('-') {
        value.wrapping_neg()
    } else {
        value
    }))
}
