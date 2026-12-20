🌐 **English** | [Türkçe](README.tr.md)

# httpprio

[![CI](https://github.com/yilmazmurad/httpprio/actions/workflows/ci.yml/badge.svg)](https://github.com/yilmazmurad/httpprio/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

Zero-dependency Rust implementation of [RFC 9218](https://www.rfc-editor.org/rfc/rfc9218) (**Extensible Prioritization Scheme for HTTP**): spec-compliant RFC 9651 Structured Field Dictionary parsing for the `Priority` header, canonical & minimal override serialization, client-server signal merging, an RFC 9218 Section 10 stream scheduler, and an optional Tower/Axum middleware layer.

## Why httpprio?

Modern HTTP/2 and HTTP/3 stacks (Cloudflare, Fastly, Nginx, Caddy, Envoy, browsers) use the RFC 9218 `Priority` header (`u=0..7` urgency, `i` incremental) to schedule responses and reprioritize critical assets like HTML, CSS, and LCP images. Despite HTTP/3's widespread adoption, crates.io has no dedicated, low-dependency RFC 9218 crate for Rust services.

`httpprio` fills that gap with **zero external dependencies** in its core, `#![forbid(unsafe_code)]`, an embedded RFC 9651 Dictionary parser, a ready-to-use RFC 9218 §10 stream scheduler, and an optional Tower/Axum layer.

## Features

- **Zero-dependency core** (MSRV 1.85, Rust 2024 edition, `#![forbid(unsafe_code)]`)
- **RFC 9651 Structured Field Dictionary parser**: handles `u` (`0..=7`), `i` (boolean), member parameters, duplicate key last-wins semantics, and safely skips unknown extension members (strings, tokens, decimals, byte sequences, inner lists)
- **Lenient & strict modes**: RFC 9218 §5/§7 lenient parsing (`Priority::parse`) and byte-offset strict validation (`Priority::parse_strict`)
- **Client-server signal merging (RFC 9218 §7)**: `PriorityDelta` tracks explicitly present parameters so origin/CDN overrides only replace what changed; `to_override_header_value` emits the minimal response diff
- **Resource & MIME presets**: `document()`, `stylesheet()`, `script()`, `font()`, `api()`, `image()`, `media()`, `background()`, `lowest()`, and `Priority::for_content_type("text/html; charset=utf-8")`
- **RFC 9218 §10 stream scheduler**: `ScheduleQueue<T>` serves lower urgency numbers first, non-incremental streams sequentially to completion, and incremental streams round-robin
- **Optional `tower` feature**: `PriorityLayer` / `PriorityService` parses incoming `Priority` into request extensions and optionally emits response `Priority` hints by `Content-Type`

## Installation

Add from GitHub using Cargo:

```bash
# Zero-dependency core
cargo add --git https://github.com/yilmazmurad/httpprio

# With Tower / Axum middleware support
cargo add --git https://github.com/yilmazmurad/httpprio --features tower
```

Or in `Cargo.toml`:

```toml
[dependencies]
httpprio = { git = "https://github.com/yilmazmurad/httpprio", tag = "v0.1.0" }
# Or with Tower/Axum middleware:
# httpprio = { git = "https://github.com/yilmazmurad/httpprio", tag = "v0.1.0", features = ["tower"] }
```

## Usage

### Parsing and merging `Priority` signals

```rust
use httpprio::{Priority, Urgency};

let client = Priority::parse("u=5, i");
assert_eq!(client.urgency(), Urgency::new(5).unwrap());
assert!(client.incremental());

// Origin overrides only urgency; client's incremental flag is preserved (RFC 9218 §7)
let server_override = Priority::parse_delta("u=1");
let effective = client.merge(server_override);
assert_eq!(effective.to_header_value(), "u=1, i");
```

### Minimal response override headers

```rust
use httpprio::Priority;

let client = Priority::parse("u=4, i");
let html = Priority::for_content_type("text/html; charset=utf-8"); // u=0, i

// Only urgency differs -> emits "u=0"
assert_eq!(html.to_override_header_value(client), Some("u=0".to_owned()));
```

### RFC 9218 Section 10 stream scheduling

```rust
use httpprio::{Priority, ScheduleQueue};

let mut queue = ScheduleQueue::new();
queue.push(Priority::image(), ("hero.webp", 2));
queue.push(Priority::stylesheet(), ("app.css", 2));
queue.push(Priority::document(), ("index.html", 1));

// Serves u=0 first, then u=1 non-incremental to completion, then u=4 incremental round-robin
while queue.step(|_prio, (name, left)| {
    println!("serving chunk of {name}");
    (left > 1).then_some((name, left - 1))
}) {}
```

### Tower / Axum middleware (`--features tower`)

```rust
use httpprio::tower::{PriorityLayer, ResponsePriorityPolicy};

let layer = PriorityLayer::new()
    .response_policy(ResponsePriorityPolicy::ByContentTypeOverride);
// Handlers read parsed Priority from req.extensions().get::<httpprio::Priority>()
// and PriorityDelta from req.extensions().get::<httpprio::PriorityDelta>().
```

## Testing & Linting

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo test --all-features
```

## License

MIT — see [LICENSE](LICENSE).
