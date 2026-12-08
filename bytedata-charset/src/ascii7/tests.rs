#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::missing_asserts_for_indexing,
    clippy::default_numeric_fallback,
    clippy::shadow_unrelated,
    clippy::let_underscore_untyped,
    clippy::wildcard_enum_match_arm,
    clippy::min_ident_chars,
    clippy::tests_outside_test_module,
    clippy::type_complexity,
    clippy::manual_c_str_literals,
    clippy::deref_by_slicing,
    clippy::missing_const_for_fn,
    clippy::semicolon_inside_block,
    clippy::semicolon_outside_block,
    clippy::too_many_lines,
    clippy::items_after_statements,
    clippy::bool_assert_comparison,
    clippy::iter_nth_zero,
    reason = "tests"
)]

// the tests use `alloc` for their own data in every feature configuration, without exposing it to the
// library code (which must only use it behind the `alloc` feature)
extern crate alloc;

use super::*;

fn naive(bytes: &[u8]) -> usize {
    bytes.iter().position(|&b| b >= 0x80).unwrap_or(bytes.len())
}

#[test]
fn ascii_prefix_len_matches_naive() {
    for len in 0..200 {
        let mut buf = alloc::vec![b'a'; len];
        assert_eq!(ascii_prefix_len(&buf), len);
        assert_eq!(ascii_prefix_len_const(&buf), len);
        for pos in 0..len {
            buf[pos] = 0x80;
            assert_eq!(ascii_prefix_len(&buf), naive(&buf), "len {len} pos {pos}");
            assert_eq!(ascii_prefix_len_const(&buf), pos, "len {len} pos {pos}");
            if pos + 1 < len {
                // a later non-ASCII byte must not affect the result
                buf[len - 1] = 0xFF;
                assert_eq!(ascii_prefix_len(&buf), pos, "len {len} pos {pos} tail");
                buf[len - 1] = b'a';
            }
            buf[pos] = b'a';
        }
    }
}

#[test]
fn decode_rejects_non_ascii() {
    for len in [1_usize, 31, 32, 40, 63, 64, 80, 200] {
        for pos in [0_usize, 5, 31, 32, 40, 63, 64, 79] {
            if pos >= len {
                continue;
            }
            let mut buf = alloc::vec![b'a'; len];
            buf[pos] = 0xFF;
            let expected = if pos == 0 {
                crate::DecodeResult::InvalidChar(0xFF, 1)
            } else {
                crate::DecodeResult::Utf8(pos as u64)
            };
            assert_eq!(ASCII7.decode(&buf), expected, "len {len} pos {pos}");
            assert_eq!(ASCII7.decode_const(&buf), expected, "len {len} pos {pos}");
            assert_eq!(
                crate::UTF8.decode(&buf),
                if pos == 0 {
                    expected
                } else {
                    crate::DecodeResult::Utf8(pos as u64)
                },
                "utf8 len {len} pos {pos}"
            );
        }
    }
    // valid non-ASCII UTF-8 is still not ASCII
    assert_eq!(
        ASCII7.decode_const("é".as_bytes()),
        crate::DecodeResult::InvalidChar(0xC3, 1)
    );
}

#[test]
fn encode_stops_at_non_ascii() {
    let text = "aaaaaé".repeat(10);
    assert_eq!(ASCII7.encode(&text), crate::EncodeResult::Utf8(5));
    assert_eq!(ASCII7.encode_const(&text), crate::EncodeResult::Utf8(5));
    assert_eq!(ASCII7.encode("é"), crate::EncodeResult::InvalidChar('é', 2));
}

#[test]
fn detect() {
    let ascii = "a".repeat(80);
    assert_eq!(
        Ascii7Encoding::detect(ascii.as_bytes()),
        crate::detect::DetectionResult::Tentative
    );
    let mut buf = ascii.into_bytes();
    buf[70] = 0xC3;
    assert_eq!(
        Ascii7Encoding::detect(&buf),
        crate::detect::DetectionResult::Irrelevant
    );
}
