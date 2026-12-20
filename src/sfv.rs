//! Minimal RFC 9651 Structured Field Dictionary parser tailored for RFC 9218 `Priority`.
//!
//! Parses SFV dictionary members including integers, booleans, strings, tokens, decimals,
//! byte sequences, inner lists, and member parameters so unknown extension members and
//! parameters are handled strictly according to RFC 9651 Section 4.2.2.

use crate::error::{ErrorKind, ParseError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BareValue {
    Integer(i64),
    Boolean(bool),
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Member<'a> {
    pub(crate) key: &'a str,
    pub(crate) value: BareValue,
    pub(crate) value_pos: usize,
}

struct Cursor<'a> {
    input: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            input,
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    #[inline]
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    #[inline]
    fn bump(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        Some(b)
    }

    fn skip_sp(&mut self) {
        while self.peek() == Some(b' ') {
            self.pos += 1;
        }
    }

    fn skip_ows(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t')) {
            self.pos += 1;
        }
    }

    fn read_key(&mut self) -> Result<&'a str, ParseError> {
        let start = self.pos;
        let Some(first) = self.peek() else {
            return Err(ParseError::new(ErrorKind::InvalidKey, start));
        };
        if !(first.is_ascii_lowercase() || first == b'*') {
            return Err(ParseError::new(ErrorKind::InvalidKey, start));
        }
        self.pos += 1;
        while let Some(b) = self.peek() {
            if b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(b, b'_' | b'-' | b'.' | b'*')
            {
                self.pos += 1;
            } else {
                break;
            }
        }
        Ok(&self.input[start..self.pos])
    }

    fn read_bare_item(&mut self) -> Result<BareValue, ParseError> {
        let start = self.pos;
        match self.peek() {
            Some(b'?') => self.read_boolean(),
            Some(b'-' | b'0'..=b'9') => self.read_number(),
            Some(b'"') => {
                self.read_string()?;
                Ok(BareValue::Other)
            }
            Some(b':') => {
                self.read_byte_sequence()?;
                Ok(BareValue::Other)
            }
            Some(b) if b.is_ascii_alphabetic() || b == b'*' => {
                self.read_token()?;
                Ok(BareValue::Other)
            }
            Some(_) => {
                let ch = self.input[self.pos..].chars().next().unwrap_or('?');
                Err(ParseError::new(ErrorKind::UnexpectedChar(ch), start))
            }
            None => Err(ParseError::new(ErrorKind::InvalidItem, start)),
        }
    }

    fn read_boolean(&mut self) -> Result<BareValue, ParseError> {
        let start = self.pos;
        self.pos += 1; // '?'
        match self.bump() {
            Some(b'1') => Ok(BareValue::Boolean(true)),
            Some(b'0') => Ok(BareValue::Boolean(false)),
            _ => Err(ParseError::new(ErrorKind::InvalidItem, start)),
        }
    }

    fn read_number(&mut self) -> Result<BareValue, ParseError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let int_start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == int_start {
            return Err(ParseError::new(ErrorKind::InvalidItem, start));
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            let frac_start = self.pos;
            while let Some(b) = self.peek() {
                if b.is_ascii_digit() {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            let frac_len = self.pos - frac_start;
            let int_len = (frac_start - 1) - int_start;
            if frac_len == 0 || frac_len > 3 || int_len > 12 {
                return Err(ParseError::new(ErrorKind::InvalidItem, start));
            }
            return Ok(BareValue::Other);
        }

        let int_len = self.pos - int_start;
        if int_len > 15 {
            return Err(ParseError::new(ErrorKind::InvalidItem, start));
        }
        let raw = &self.input[start..self.pos];
        let val = raw
            .parse::<i64>()
            .map_err(|_| ParseError::new(ErrorKind::InvalidItem, start))?;
        Ok(BareValue::Integer(val))
    }

    fn read_string(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        self.pos += 1; // '"'
        while let Some(b) = self.bump() {
            if b == b'"' {
                return Ok(());
            }
            if b == b'\\' {
                match self.bump() {
                    Some(b'"' | b'\\') => {}
                    _ => return Err(ParseError::new(ErrorKind::InvalidItem, self.pos)),
                }
            } else if !(0x20..=0x7E).contains(&b) {
                return Err(ParseError::new(ErrorKind::InvalidItem, self.pos - 1));
            }
        }
        Err(ParseError::new(ErrorKind::UnterminatedValue, start))
    }

    fn read_byte_sequence(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        self.pos += 1; // ':'
        while let Some(b) = self.bump() {
            if b == b':' {
                return Ok(());
            }
            if !(b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=')) {
                return Err(ParseError::new(ErrorKind::InvalidItem, self.pos - 1));
            }
        }
        Err(ParseError::new(ErrorKind::UnterminatedValue, start))
    }

    fn read_token(&mut self) -> Result<(), ParseError> {
        self.pos += 1;
        while let Some(b) = self.peek() {
            if is_sfv_tchar(b) || b == b':' || b == b'/' {
                self.pos += 1;
            } else {
                break;
            }
        }
        Ok(())
    }

    fn read_inner_list(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        self.pos += 1; // '('
        loop {
            self.skip_sp();
            match self.peek() {
                Some(b')') => {
                    self.pos += 1;
                    return Ok(());
                }
                None => return Err(ParseError::new(ErrorKind::UnterminatedValue, start)),
                _ => {
                    let _ = self.read_bare_item()?;
                    self.skip_parameters()?;
                    match self.peek() {
                        Some(b' ') => self.skip_sp(),
                        Some(b')') => {}
                        _ => return Err(ParseError::new(ErrorKind::InvalidItem, self.pos)),
                    }
                }
            }
        }
    }

    fn skip_parameters(&mut self) -> Result<(), ParseError> {
        while self.peek() == Some(b';') {
            self.pos += 1;
            self.skip_sp();
            let _ = self.read_key()?;
            if self.peek() == Some(b'=') {
                self.pos += 1;
                let _ = self.read_bare_item()?;
            }
        }
        Ok(())
    }
}

#[inline]
fn is_sfv_tchar(b: u8) -> bool {
    matches!(
        b,
        b'!' | b'#'
            | b'$'
            | b'%'
            | b'&'
            | b'\''
            | b'*'
            | b'+'
            | b'-'
            | b'.'
            | b'^'
            | b'_'
            | b'`'
            | b'|'
            | b'~'
            | b'0'..=b'9'
            | b'A'..=b'Z'
            | b'a'..=b'z'
    )
}

/// Parses an RFC 9651 Dictionary header string into its sequence of members.
pub(crate) fn parse_dictionary(input: &str) -> Result<Vec<Member<'_>>, ParseError> {
    let mut cur = Cursor::new(input);
    let mut members = Vec::new();

    cur.skip_sp();
    if cur.peek().is_none() {
        return Ok(members);
    }

    loop {
        let key = cur.read_key()?;
        let value_pos;
        let value = if cur.peek() == Some(b'=') {
            cur.pos += 1;
            value_pos = cur.pos;
            if cur.peek() == Some(b'(') {
                cur.read_inner_list()?;
                BareValue::Other
            } else {
                cur.read_bare_item()?
            }
        } else {
            value_pos = cur.pos;
            BareValue::Boolean(true)
        };

        cur.skip_parameters()?;
        members.push(Member {
            key,
            value,
            value_pos,
        });

        cur.skip_ows();
        match cur.peek() {
            None => break,
            Some(b',') => {
                cur.pos += 1;
                cur.skip_ows();
                if cur.peek().is_none() {
                    return Err(ParseError::new(ErrorKind::InvalidKey, cur.pos));
                }
            }
            Some(_) => {
                return Err(ParseError::new(ErrorKind::UnexpectedTrailing, cur.pos));
            }
        }
    }

    Ok(members)
}
