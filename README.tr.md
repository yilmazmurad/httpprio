🌐 [English](README.md) | **Türkçe**

# httpprio

[![CI](https://github.com/yilmazmurad/httpprio/actions/workflows/ci.yml/badge.svg)](https://github.com/yilmazmurad/httpprio/actions/workflows/ci.yml)
[![Lisans: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

[RFC 9218](https://www.rfc-editor.org/rfc/rfc9218) (**Extensible Prioritization Scheme for HTTP**) standardının sıfır bağımlılıklı Rust implementasyonu: `Priority` başlığı için RFC 9651 Structured Field Dictionary ayrıştırıcısı, kanonik ve minimal fark (override) serileştirmesi, istemci-sunucu sinyal birleştirme, RFC 9218 Bölüm 10 akış zamanlayıcısı ve isteğe bağlı Tower/Axum ara katmanı.

## Neden httpprio?

Modern HTTP/2 ve HTTP/3 altyapıları (Cloudflare, Fastly, Nginx, Caddy, Envoy ve tarayıcılar), HTML, CSS ve LCP görselleri gibi kritik kaynakları önceliklendirmek için RFC 9218 `Priority` başlığını (`u=0..7` aciliyet, `i` artımlı iletim) kullanır. Buna rağmen crates.io'da bu standarda odaklanan genel amaçlı, az bağımlılıklı bir Rust crate'i bulunmamaktadır.

`httpprio` bu boşluğu çekirdekte **sıfır dış bağımlılık**, `#![forbid(unsafe_code)]`, gömülü RFC 9651 Dictionary ayrıştırıcısı, kullanıma hazır RFC 9218 §10 akış zamanlayıcısı ve isteğe bağlı Tower/Axum katmanıyla kapatır.

## Özellikler

- **Sıfır bağımlılıklı çekirdek** (MSRV 1.85, Rust 2024 edition, `#![forbid(unsafe_code)]`)
- **RFC 9651 Structured Field Dictionary ayrıştırıcısı**: `u` (`0..=7`), `i` (boolean), üye parametreleri, tekrar eden anahtarlarda son değerin geçerli olması ve bilinmeyen uzantı üyelerinin (string, token, decimal, byte sequence, inner list) güvenle atlanması
- **Esnek ve katı ayrıştırma**: RFC 9218 §5/§7 uyumlu esnek ayrıştırma (`Priority::parse`) ve bayt konumlu katı doğrulama (`Priority::parse_strict`)
- **İstemci-sunucu sinyal birleştirme (RFC 9218 §7)**: `PriorityDelta` yalnızca açıkça belirtilen parametreleri takip eder; `to_override_header_value` yalnızca değişen alanları içeren en kısa yanıt başlığını üretir
- **Kaynak ve MIME ön tanımları**: `document()`, `stylesheet()`, `script()`, `font()`, `api()`, `image()`, `media()`, `background()`, `lowest()` ve `Priority::for_content_type("text/html; charset=utf-8")`
- **RFC 9218 §10 akış zamanlayıcısı**: `ScheduleQueue<T>` önce düşük aciliyet numaralarını (0→7), aynı aciliyette artımlı olmayan akışları sırayla bitene kadar, artımlı akışları ise round-robin adaletle servis eder
- **İsteğe bağlı `tower` özelliği**: `PriorityLayer` / `PriorityService` gelen `Priority` başlıklarını istek eklentilerine yazar ve isteğe bağlı olarak `Content-Type`'a göre yanıt `Priority` başlığı ekler

## Kurulum

Cargo ile doğrudan GitHub üzerinden ekleyin:

```bash
# Sıfır bağımlılıklı çekirdek
cargo add --git https://github.com/yilmazmurad/httpprio

# Tower / Axum ara katmanı ile birlikte
cargo add --git https://github.com/yilmazmurad/httpprio --features tower
```

Veya `Cargo.toml` dosyanıza ekleyin:

```toml
[dependencies]
httpprio = { git = "https://github.com/yilmazmurad/httpprio", tag = "v0.1.0" }
# Tower/Axum ara katmanı ile:
# httpprio = { git = "https://github.com/yilmazmurad/httpprio", tag = "v0.1.0", features = ["tower"] }
```

## Kullanım

### `Priority` sinyallerini ayrıştırma ve birleştirme

```rust
use httpprio::{Priority, Urgency};

let client = Priority::parse("u=5, i");
assert_eq!(client.urgency(), Urgency::new(5).unwrap());
assert!(client.incremental());

// Sunucu yalnızca aciliyeti günceller; istemcinin artımlı (i) bayrağı korunur (RFC 9218 §7)
let server_override = Priority::parse_delta("u=1");
let effective = client.merge(server_override);
assert_eq!(effective.to_header_value(), "u=1, i");
```

### Minimal yanıt geçersiz kılma (override) başlıkları

```rust
use httpprio::Priority;

let client = Priority::parse("u=4, i");
let html = Priority::for_content_type("text/html; charset=utf-8"); // u=0, i

// Yalnızca aciliyet değiştiği için "u=0" üretir
assert_eq!(html.to_override_header_value(client), Some("u=0".to_owned()));
```

### RFC 9218 Bölüm 10 akış zamanlayıcısı

```rust
use httpprio::{Priority, ScheduleQueue};

let mut queue = ScheduleQueue::new();
queue.push(Priority::image(), ("hero.webp", 2));
queue.push(Priority::stylesheet(), ("app.css", 2));
queue.push(Priority::document(), ("index.html", 1));

// Önce u=0, sonra u=1 artımlı olmayanlar bitene kadar, ardından u=4 artımlılar round-robin
while queue.step(|_prio, (name, left)| {
    println!("{name} parçası gönderiliyor");
    (left > 1).then_some((name, left - 1))
}) {}
```

### Tower / Axum ara katmanı (`--features tower`)

```rust
use httpprio::tower::{PriorityLayer, ResponsePriorityPolicy};

let layer = PriorityLayer::new()
    .response_policy(ResponsePriorityPolicy::ByContentTypeOverride);
// İşleyiciler req.extensions().get::<httpprio::Priority>() ve
// req.extensions().get::<httpprio::PriorityDelta>() üzerinden ayrıştırılmış değeri okur.
```

## Test ve Denetim Komutları

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo test --all-features
```

## Lisans

MIT — ayrıntılar için [LICENSE](LICENSE) dosyasına bakın.
