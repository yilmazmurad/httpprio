//! Error types for strict RFC 9218 / RFC 9651 `Priority` parsing.

use std::fmt;

/// The category of error encountered while strictly parsing a `Priority` header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorKind {
    /// Expected a valid RFC 9651 Structured Field key (`( lcalpha / "*" ) *( lcalpha / DIGIT / "_" / "-" / "." / "*" )`).
    InvalidKey,
    /// Expected a valid RFC 9651 Structured Field item or inner list.
    InvalidItem,
    /// Encountered an unexpected character.
    UnexpectedChar(char),
    /// An RFC 9651 string or byte sequence or inner list was not terminated.
    UnterminatedValue,
    /// The `u` (urgency) parameter was not an integer in `0..=7`.
    InvalidUrgency,
    /// The `i` (incremental) parameter was not a boolean (`?0` / `?1`).
    InvalidIncremental,
    /// Unexpected trailing syntax after a dictionary member.
    UnexpectedTrailing,
}

/// An error returned by strict parsing functions (`parse_strict`, `parse_delta_strict`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    kind: ErrorKind,
    position: usize,
}

impl ParseError {
    pub(crate) fn new(kind: ErrorKind, position: usize) -> Self {
        Self { kind, position }
    }

    /// Returns the specific category of error.
    #[must_use]
    pub fn kind(&self) -> &ErrorKind {
        &self.kind
    }

    /// Returns the 0-based byte offset in the input where the error occurred.
    #[must_use]
    pub fn position(&self) -> usize {
        self.position
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::InvalidKey => {
                write!(f, "invalid SFV dictionary key at byte {}", self.position)
            }
            ErrorKind::InvalidItem => write!(f, "invalid SFV item at byte {}", self.position),
            ErrorKind::UnexpectedChar(ch) => {
                write!(f, "unexpected character {:?} at byte {}", ch, self.position)
            }
            ErrorKind::UnterminatedValue => {
                write!(
                    f,
                    "unterminated SFV value starting at byte {}",
                    self.position
                )
            }
            ErrorKind::InvalidUrgency => {
                write!(
                    f,
                    "invalid urgency 'u' (expected integer 0..=7) at byte {}",
                    self.position
                )
            }
            ErrorKind::InvalidIncremental => {
                write!(
                    f,
                    "invalid incremental 'i' (expected boolean) at byte {}",
                    self.position
                )
            }
            ErrorKind::UnexpectedTrailing => {
                write!(f, "unexpected trailing content at byte {}", self.position)
            }
        }
    }
}

impl std::error::Error for ParseError {}
