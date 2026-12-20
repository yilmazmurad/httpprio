use std::cmp::Ordering;

use httpprio::{ErrorKind, Priority, PriorityDelta, ScheduleQueue, Urgency};

#[test]
fn rfc9218_defaults_and_basic_examples() {
    let d = Priority::default();
    assert_eq!(d.urgency(), Urgency::DEFAULT);
    assert_eq!(d.urgency().get(), 3);
    assert!(!d.incremental());
    assert_eq!(d.to_header_value(), "");
    assert_eq!(d.to_explicit_header_value(), "u=3, i=?0");

    // Empty header -> default
    assert_eq!(Priority::parse(""), d);
    assert_eq!(Priority::parse_strict("").unwrap(), d);

    // u=0
    let p = Priority::parse_strict("u=0").unwrap();
    assert_eq!(p.urgency(), Urgency::HIGHEST);
    assert!(!p.incremental());
    assert_eq!(p.to_header_value(), "u=0");

    // i (shorthand for i=?1 per RFC 9651)
    let p = Priority::parse_strict("i").unwrap();
    assert_eq!(p.urgency(), Urgency::DEFAULT);
    assert!(p.incremental());
    assert_eq!(p.to_header_value(), "i");

    // u=5, i
    let p = Priority::parse_strict("u=5, i").unwrap();
    assert_eq!(p.urgency().get(), 5);
    assert!(p.incremental());
    assert_eq!(p.to_header_value(), "u=5, i");

    // i=?0, u=7
    let p = Priority::parse_strict("i=?0, u=7").unwrap();
    assert_eq!(p.urgency(), Urgency::LOWEST);
    assert!(!p.incremental());
    assert_eq!(p.to_header_value(), "u=7");
}

#[test]
fn unknown_extensions_parameters_and_duplicate_last_wins() {
    // Unknown SFV dictionary members (strings, tokens, decimals, byte sequences, inner lists)
    // and parameters on u/i are ignored cleanly per RFC 9218 §7 & RFC 9651.
    let header =
        r#"u=1;foo=bar, ext="hello \"world\"", list=(a b;k=1), bytes=:YWJj:, dec=1.25, i;baz=?0"#;
    let p = Priority::parse_strict(header).unwrap();
    assert_eq!(p.urgency().get(), 1);
    assert!(p.incremental());

    // RFC 9651 §4.2.2: duplicate dictionary keys -> last wins
    let dup = Priority::parse_strict("u=0, i, u=6, i=?0").unwrap();
    assert_eq!(dup.urgency().get(), 6);
    assert!(!dup.incremental());

    // Multiple Priority headers combined in order
    let combined = Priority::parse_headers(["u=1, i", "u=4"]);
    assert_eq!(combined.urgency().get(), 4);
    assert!(combined.incremental());
}

#[test]
fn lenient_vs_strict_error_handling() {
    // Out-of-range u -> ignored in lenient, InvalidUrgency in strict
    assert_eq!(
        Priority::parse("u=8, i"),
        Priority::new(Urgency::DEFAULT, true)
    );
    assert_eq!(Priority::parse("u=-1"), Priority::default());
    assert_eq!(
        Priority::parse_strict("u=8").unwrap_err().kind(),
        &ErrorKind::InvalidUrgency
    );
    assert_eq!(
        Priority::parse_strict("u=-1").unwrap_err().kind(),
        &ErrorKind::InvalidUrgency
    );
    assert_eq!(
        Priority::parse_strict("u=\"3\"").unwrap_err().kind(),
        &ErrorKind::InvalidUrgency
    );

    // Non-boolean i -> ignored in lenient, InvalidIncremental in strict
    assert_eq!(
        Priority::parse("u=2, i=1"),
        Priority::new(Urgency::new(2).unwrap(), false)
    );
    assert_eq!(
        Priority::parse_strict("i=1").unwrap_err().kind(),
        &ErrorKind::InvalidIncremental
    );

    // Malformed SFV syntax -> fallback to default in lenient, error in strict
    assert_eq!(Priority::parse("U=1"), Priority::default()); // uppercase key invalid in SFV
    assert_eq!(
        Priority::parse_strict("U=1").unwrap_err().kind(),
        &ErrorKind::InvalidKey
    );
    assert_eq!(
        Priority::parse_strict("u=1,").unwrap_err().kind(),
        &ErrorKind::InvalidKey
    );
    assert_eq!(
        Priority::parse_strict("ext=\"unterminated")
            .unwrap_err()
            .kind(),
        &ErrorKind::UnterminatedValue
    );
    assert!(Priority::parse_strict("u=1").is_ok());
}

#[test]
fn rfc9218_section7_signal_merging_and_minimal_overrides() {
    let client = Priority::parse("u=4, i");

    // Server overrides only urgency -> client's i=true is preserved
    let server_delta = Priority::parse_delta("u=1");
    let merged = client.merge(server_delta);
    assert_eq!(merged, Priority::new(Urgency::new(1).unwrap(), true));

    // Server resets incremental to false without touching urgency
    let server_delta2 = Priority::parse_delta("i=?0");
    let merged2 = client.merge(server_delta2);
    assert_eq!(merged2, Priority::new(Urgency::new(4).unwrap(), false));

    // Minimal override header computation
    let target = Priority::new(Urgency::new(3).unwrap(), false);
    assert_eq!(
        target.to_override_header_value(client),
        Some("u=3, i=?0".to_owned())
    );
    assert_eq!(client.to_override_header_value(client), None);
    assert_eq!(
        Priority::new(Urgency::new(4).unwrap(), false).to_override_header_value(client),
        Some("i=?0".to_owned())
    );

    // PriorityDelta formatting
    let empty_delta = PriorityDelta::new();
    assert!(empty_delta.is_empty());
    assert_eq!(empty_delta.to_header_value(), "");
}

#[test]
fn presets_and_content_type_mapping() {
    assert_eq!(
        Priority::for_content_type("text/html; charset=utf-8"),
        Priority::document()
    );
    assert_eq!(
        Priority::for_content_type("text/css"),
        Priority::stylesheet()
    );
    assert_eq!(
        Priority::for_content_type("application/javascript"),
        Priority::script()
    );
    assert_eq!(Priority::for_content_type("font/woff2"), Priority::font());
    assert_eq!(
        Priority::for_content_type("application/json"),
        Priority::api()
    );
    assert_eq!(Priority::for_content_type("image/webp"), Priority::image());
    assert_eq!(Priority::for_content_type("video/mp4"), Priority::media());
    assert_eq!(
        Priority::for_content_type("application/octet-stream"),
        Priority::default()
    );

    assert_eq!(
        Priority::stylesheet().cmp_schedule(Priority::image()),
        Ordering::Less
    );
    // Same urgency: non-incremental before incremental
    let non_inc = Priority::new(Urgency::new(2).unwrap(), false);
    let inc = Priority::new(Urgency::new(2).unwrap(), true);
    assert_eq!(non_inc.cmp_schedule(inc), Ordering::Less);
}

#[test]
fn schedule_queue_respects_urgency_and_incremental_fairness() {
    let mut q: ScheduleQueue<(&str, u8)> = ScheduleQueue::new();
    assert!(q.is_empty());

    // Two incremental streams at u=4 (2 chunks each)
    q.push(Priority::image(), ("img_a", 2));
    q.push(Priority::image(), ("img_b", 2));
    // Two non-incremental streams at u=1 (2 chunks each)
    q.push(Priority::stylesheet(), ("css_1", 2));
    q.push(Priority::stylesheet(), ("css_2", 2));
    // One highest urgency document at u=0 (1 chunk)
    q.push(Priority::document(), ("doc", 1));

    let mut served = Vec::new();
    while q.step(|_prio, (name, remaining)| {
        served.push(name);
        (remaining > 1).then_some((name, remaining - 1))
    }) {}

    // u=0 first ("doc"),
    // then u=1 non-incremental sequentially to completion ("css_1", "css_1", "css_2", "css_2"),
    // then u=4 incremental round-robin ("img_a", "img_b", "img_a", "img_b")!
    assert_eq!(
        served,
        vec![
            "doc", "css_1", "css_1", "css_2", "css_2", "img_a", "img_b", "img_a", "img_b"
        ]
    );
    assert!(q.is_empty());
}
