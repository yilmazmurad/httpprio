#![warn(missing_docs)]

//! # httpprio
//!
//! Zero-dependency Rust implementation of [RFC 9218](https://www.rfc-editor.org/rfc/rfc9218)
//! (**Extensible Prioritization Scheme for HTTP**): spec-compliant RFC 9651 Structured Field
//! Dictionary parsing for the `Priority` header, canonical/override serialization,
//! client-server signal merging, an RFC 9218 Section 10 stream scheduler, and an optional
//! Tower/Axum middleware layer.
//!
//! ## Quick Start
//!
//! ### Parsing and merging `Priority` signals
//!
//! ```rust
//! use httpprio::{Priority, Urgency};
//!
//! // Client sends a Priority request header
//! let client = Priority::parse("u=5, i");
//! assert_eq!(client.urgency(), Urgency::new(5).unwrap());
//! assert!(client.incremental());
//!
//! // Origin server overrides urgency only while preserving client's incremental flag (RFC 9218 §7)
//! let server_delta = Priority::parse_delta("u=1");
//! let effective = client.merge(server_delta);
//! assert_eq!(effective.urgency(), Urgency::new(1).unwrap());
//! assert!(effective.incremental());
//! assert_eq!(effective.to_header_value(), "u=1, i");
//! ```
//!
//! ### Computing minimal response overrides
//!
//! ```rust
//! use httpprio::Priority;
//!
//! let client = Priority::parse("u=4, i");
//! let server_target = Priority::document(); // u=0, i
//!
//! // Only urgency changed, so minimal override emits "u=0"
//! assert_eq!(
//!     server_target.to_override_header_value(client),
//!     Some("u=0".to_owned())
//! );
//! ```
//!
//! ### RFC 9218 Section 10 stream scheduling
//!
//! ```rust
//! use httpprio::{Priority, ScheduleQueue};
//!
//! let mut queue = ScheduleQueue::new();
//! queue.push(Priority::image(), "hero.webp");      // u=4, i
//! queue.push(Priority::stylesheet(), "app.css");   // u=1
//! queue.push(Priority::document(), "index.html");  // u=0, i
//!
//! assert_eq!(queue.pop_next().map(|(_, s)| s), Some("index.html"));
//! assert_eq!(queue.pop_next().map(|(_, s)| s), Some("app.css"));
//! assert_eq!(queue.pop_next().map(|(_, s)| s), Some("hero.webp"));
//! ```

mod error;
mod priority;
mod schedule;
mod sfv;

#[cfg(feature = "tower")]
pub mod tower;

/// Lowercase HTTP header name for `Priority` (RFC 9218 Section 5).
pub const PRIORITY_HEADER: &str = "priority";

pub use crate::error::{ErrorKind, ParseError};
pub use crate::priority::{Priority, PriorityDelta, Urgency};
pub use crate::schedule::ScheduleQueue;
