//! Core RFC 9218 types: [`Urgency`], [`Priority`], and [`PriorityDelta`].

use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

use crate::error::{ErrorKind, ParseError};
use crate::sfv::{BareValue, parse_dictionary};

/// HTTP request/response urgency level (RFC 9218 Section 4.1).
///
/// Valid values are `0..=7`, where `0` is the highest urgency, `3` is the
/// RFC 9218 default, and `7` is the lowest urgency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Urgency(u8);

impl Urgency {
    /// Highest urgency (`u=0`).
    pub const HIGHEST: Self = Self(0);
    /// Default urgency (`u=3`, RFC 9218 Section 4.1).
    pub const DEFAULT: Self = Self(3);
    /// Lowest urgency (`u=7`).
    pub const LOWEST: Self = Self(7);

    /// Creates an `Urgency` if `level` is within `0..=7`.
    #[must_use]
    pub const fn new(level: u8) -> Option<Self> {
        if level <= 7 { Some(Self(level)) } else { None }
    }

    /// Creates an `Urgency`, clamping any value above `7` to [`Urgency::LOWEST`].
    #[must_use]
    pub const fn clamped(level: u8) -> Self {
        if level <= 7 {
            Self(level)
        } else {
            Self::LOWEST
        }
    }

    /// Returns the raw urgency integer (`0..=7`).
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

impl Default for Urgency {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl fmt::Display for Urgency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Partial RFC 9218 priority signal representing only the parameters explicitly
/// present in a `Priority` header field.
///
/// Useful for RFC 9218 Section 7 signal merging where an origin server or CDN
/// overrides only `u` or only `i` while preserving the client's other parameter.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct PriorityDelta {
    /// Explicitly specified urgency (`u`), if present and valid.
    pub urgency: Option<Urgency>,
    /// Explicitly specified incremental flag (`i`), if present and valid.
    pub incremental: Option<bool>,
}

impl PriorityDelta {
    /// Creates an empty delta (neither `u` nor `i` specified).
    #[must_use]
    pub const fn new() -> Self {
        Self {
            urgency: None,
            incremental: None,
        }
    }

    /// Returns `true` if neither `u` nor `i` was specified.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.urgency.is_none() && self.incremental.is_none()
    }

    /// Resolves this delta against RFC 9218 defaults (`u=3, i=?0`).
    #[must_use]
    pub const fn resolve(self) -> Priority {
        Priority {
            urgency: match self.urgency {
                Some(u) => u,
                None => Urgency::DEFAULT,
            },
            incremental: match self.incremental {
                Some(i) => i,
                None => false,
            },
        }
    }

    /// Applies another delta on top of `self` (later explicit fields override earlier ones).
    #[must_use]
    pub const fn merge(self, other: Self) -> Self {
        Self {
            urgency: match other.urgency {
                Some(u) => Some(u),
                None => self.urgency,
            },
            incremental: match other.incremental {
                Some(i) => Some(i),
                None => self.incremental,
            },
        }
    }

    /// Formats only the explicitly present parameters as an RFC 9651 Dictionary string.
    #[must_use]
    pub fn to_header_value(self) -> String {
        let mut parts = Vec::with_capacity(2);
        if let Some(u) = self.urgency {
            parts.push(format!("u={}", u.get()));
        }
        if let Some(i) = self.incremental {
            parts.push(if i { "i".to_owned() } else { "i=?0".to_owned() });
        }
        parts.join(", ")
    }
}

impl fmt::Display for PriorityDelta {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_header_value())
    }
}

/// Resolved RFC 9218 HTTP Priority (`urgency` and `incremental`).
///
/// Default value per RFC 9218 Section 4 is `u=3, i=?0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Priority {
    urgency: Urgency,
    incremental: bool,
}

impl Default for Priority {
    fn default() -> Self {
        Self {
            urgency: Urgency::DEFAULT,
            incremental: false,
        }
    }
}

impl Priority {
    /// Creates a new `Priority` with the given [`Urgency`] and `incremental` flag.
    #[must_use]
    pub const fn new(urgency: Urgency, incremental: bool) -> Self {
        Self {
            urgency,
            incremental,
        }
    }

    /// Creates a `Priority` with the given urgency and `incremental = false`.
    #[must_use]
    pub const fn with_urgency(urgency: Urgency) -> Self {
        Self {
            urgency,
            incremental: false,
        }
    }

    /// Returns a copy with `urgency` updated.
    #[must_use]
    pub const fn urgency_level(mut self, urgency: Urgency) -> Self {
        self.urgency = urgency;
        self
    }

    /// Returns a copy with `incremental` updated.
    #[must_use]
    pub const fn with_incremental(mut self, incremental: bool) -> Self {
        self.incremental = incremental;
        self
    }

    /// Returns the resolved [`Urgency`] (`0..=7`).
    #[must_use]
    pub const fn urgency(self) -> Urgency {
        self.urgency
    }

    /// Returns whether the response can be processed incrementally (`i`).
    #[must_use]
    pub const fn incremental(self) -> bool {
        self.incremental
    }

    // --- Resource presets ---

    /// Preset for HTML documents (`u=0, i`).
    #[must_use]
    pub const fn document() -> Self {
        Self::new(Urgency(0), true)
    }

    /// Preset for render-blocking CSS stylesheets (`u=1`).
    #[must_use]
    pub const fn stylesheet() -> Self {
        Self::new(Urgency(1), false)
    }

    /// Preset for JavaScript bundles (`u=2`).
    #[must_use]
    pub const fn script() -> Self {
        Self::new(Urgency(2), false)
    }

    /// Preset for web fonts (`u=2`).
    #[must_use]
    pub const fn font() -> Self {
        Self::new(Urgency(2), false)
    }

    /// Preset for API / XHR / fetch JSON responses (`u=3`).
    #[must_use]
    pub const fn api() -> Self {
        Self::new(Urgency(3), false)
    }

    /// Preset for progressive images (`u=4, i`).
    #[must_use]
    pub const fn image() -> Self {
        Self::new(Urgency(4), true)
    }

    /// Preset for streaming audio/video media (`u=5, i`).
    #[must_use]
    pub const fn media() -> Self {
        Self::new(Urgency(5), true)
    }

    /// Preset for background sync / prefetch resources (`u=6, i`).
    #[must_use]
    pub const fn background() -> Self {
        Self::new(Urgency(6), true)
    }

    /// Preset for lowest-urgency idle work (`u=7`).
    #[must_use]
    pub const fn lowest() -> Self {
        Self::new(Urgency(7), false)
    }

    /// Maps an HTTP `Content-Type` media type (ignoring parameters like `; charset=utf-8`)
    /// to a sensible RFC 9218 resource priority preset.
    #[must_use]
    pub fn for_content_type(content_type: &str) -> Self {
        let mime = content_type
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();

        match mime.as_str() {
            "text/html" | "application/xhtml+xml" => Self::document(),
            "text/css" => Self::stylesheet(),
            "text/javascript" | "application/javascript" | "application/ecmascript" => {
                Self::script()
            }
            "application/wasm" => Self::script(),
            "application/json" | "application/problem+json" | "application/graphql+json" => {
                Self::api()
            }
            m if m.starts_with("font/")
                || m == "application/font-woff"
                || m == "application/font-woff2" =>
            {
                Self::font()
            }
            m if m.starts_with("image/") => Self::image(),
            m if m.starts_with("video/") || m.starts_with("audio/") => Self::media(),
            _ => Self::default(),
        }
    }

    // --- Parsing ---

    /// Parses a `Priority` header leniently per RFC 9218 Section 5 & Section 7.
    ///
    /// Invalid syntax or out-of-range values are ignored and fall back to RFC 9218
    /// defaults (`u=3, i=?0`).
    #[must_use]
    pub fn parse(input: &str) -> Self {
        Self::parse_delta(input).resolve()
    }

    /// Parses a `Priority` header strictly, returning a [`ParseError`] on any
    /// RFC 9651 syntax violation or invalid `u`/`i` value.
    pub fn parse_strict(input: &str) -> Result<Self, ParseError> {
        Self::parse_delta_strict(input).map(PriorityDelta::resolve)
    }

    /// Parses a `Priority` header leniently into a [`PriorityDelta`], preserving
    /// which parameters were explicitly present.
    #[must_use]
    pub fn parse_delta(input: &str) -> PriorityDelta {
        let Ok(members) = parse_dictionary(input) else {
            return PriorityDelta::new();
        };
        let mut delta = PriorityDelta::new();
        for m in members {
            match m.key {
                "u" => {
                    if let BareValue::Integer(n) = m.value {
                        if let Ok(u) = u8::try_from(n) {
                            if let Some(urg) = Urgency::new(u) {
                                delta.urgency = Some(urg);
                            }
                        }
                    }
                }
                "i" => {
                    if let BareValue::Boolean(b) = m.value {
                        delta.incremental = Some(b);
                    }
                }
                _ => {}
            }
        }
        delta
    }

    /// Parses a `Priority` header strictly into a [`PriorityDelta`].
    ///
    /// Unknown dictionary members with valid RFC 9651 syntax are ignored per RFC 9218 §7,
    /// while invalid syntax or invalid `u`/`i` types/ranges return a [`ParseError`].
    pub fn parse_delta_strict(input: &str) -> Result<PriorityDelta, ParseError> {
        let members = parse_dictionary(input)?;
        let mut delta = PriorityDelta::new();
        for m in members {
            match m.key {
                "u" => match m.value {
                    BareValue::Integer(n) => {
                        let u = u8::try_from(n).ok().and_then(Urgency::new).ok_or_else(|| {
                            ParseError::new(ErrorKind::InvalidUrgency, m.value_pos)
                        })?;
                        delta.urgency = Some(u);
                    }
                    _ => return Err(ParseError::new(ErrorKind::InvalidUrgency, m.value_pos)),
                },
                "i" => match m.value {
                    BareValue::Boolean(b) => delta.incremental = Some(b),
                    _ => {
                        return Err(ParseError::new(ErrorKind::InvalidIncremental, m.value_pos));
                    }
                },
                _ => {}
            }
        }
        Ok(delta)
    }

    /// Parses multiple `Priority` header fields leniently in order (RFC 9651 dictionary
    /// combining: later headers' valid members override earlier ones).
    #[must_use]
    pub fn parse_headers<I, S>(headers: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        Self::parse_headers_delta(headers).resolve()
    }

    /// Parses multiple `Priority` header fields leniently into a combined [`PriorityDelta`].
    #[must_use]
    pub fn parse_headers_delta<I, S>(headers: I) -> PriorityDelta
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut combined = PriorityDelta::new();
        for h in headers {
            combined = combined.merge(Self::parse_delta(h.as_ref()));
        }
        combined
    }

    /// Parses multiple `Priority` header fields strictly in order.
    pub fn parse_headers_strict<I, S>(headers: I) -> Result<Self, ParseError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut combined = PriorityDelta::new();
        for h in headers {
            combined = combined.merge(Self::parse_delta_strict(h.as_ref())?);
        }
        Ok(combined.resolve())
    }

    // --- Signal merging (RFC 9218 Section 7) ---

    /// Merges a server or intermediary [`PriorityDelta`] onto this (client) priority.
    ///
    /// Any parameter explicitly present in `override_delta` replaces the corresponding
    /// parameter in `self`; omitted parameters keep `self`'s value.
    #[must_use]
    pub const fn merge(self, override_delta: PriorityDelta) -> Self {
        Self {
            urgency: match override_delta.urgency {
                Some(u) => u,
                None => self.urgency,
            },
            incremental: match override_delta.incremental {
                Some(i) => i,
                None => self.incremental,
            },
        }
    }

    // --- Serialization ---

    /// Formats in compact canonical RFC 9218 form, omitting default values (`u=3`, `i=?0`).
    ///
    /// Returns an empty string when equal to [`Priority::default`].
    #[must_use]
    pub fn to_header_value(self) -> String {
        let mut parts = Vec::with_capacity(2);
        if self.urgency != Urgency::DEFAULT {
            parts.push(format!("u={}", self.urgency.get()));
        }
        if self.incremental {
            parts.push("i".to_owned());
        }
        parts.join(", ")
    }

    /// Formats both `u` and `i` explicitly (e.g. `"u=3, i=?0"` or `"u=1, i"`).
    #[must_use]
    pub fn to_explicit_header_value(self) -> String {
        let inc = if self.incremental { "i" } else { "i=?0" };
        format!("u={}, {inc}", self.urgency.get())
    }

    /// Computes the minimal response `Priority` header needed to override a `client`
    /// signal to `self` (RFC 9218 Section 7).
    ///
    /// Returns `None` if `self == client`.
    #[must_use]
    pub fn to_override_header_value(self, client: Self) -> Option<String> {
        let delta = PriorityDelta {
            urgency: (self.urgency != client.urgency).then_some(self.urgency),
            incremental: (self.incremental != client.incremental).then_some(self.incremental),
        };
        if delta.is_empty() {
            None
        } else {
            Some(delta.to_header_value())
        }
    }

    /// Compares two priorities according to RFC 9218 Section 10 scheduling order:
    /// lower urgency number first (`0` before `7`), then non-incremental before incremental.
    #[must_use]
    pub fn cmp_schedule(self, other: Self) -> Ordering {
        self.urgency
            .cmp(&other.urgency)
            .then_with(|| self.incremental.cmp(&other.incremental))
    }
}

impl fmt::Display for Priority {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_header_value())
    }
}

impl FromStr for Priority {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse_strict(s)
    }
}
