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

/// Small deterministic PRNG (xorshift64*).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// The SIMD-dispatching decoder must agree with the plain `core::str::from_utf8` based one.
fn check(bytes: &[u8]) {
    assert_eq!(
        UTF8.decode(bytes),
        UTF8.decode_const(bytes),
        "input {bytes:02X?}"
    );
}

#[test]
fn decode_pairs_at_every_block_offset() {
    // every lead byte followed by every second byte, followed by bytes that can complete
    // or break longer sequences, placed across 32 and 64 byte block boundaries
    let fills: [&[u8]; 4] = [b"\x80\x80", b"\xBF\x80", b"\x80A", b"AA"];
    for pos in [
        0_usize, 1, 29, 30, 31, 32, 33, 61, 62, 63, 64, 65, 94, 95, 125, 127,
    ] {
        let mut buf = alloc::vec![b'a'; 160];
        for lead in 0x80..=0xFF_u8 {
            for second in 0..=0xFF_u8 {
                for fill in fills {
                    buf[pos] = lead;
                    buf[pos + 1] = second;
                    buf[pos + 2] = fill[0];
                    buf[pos + 3] = fill[1];
                    check(&buf);
                    check(&buf[..pos + 2]);
                }
            }
        }
    }
}

#[test]
fn decode_random_mutations() {
    let text = "ascii Räksmörgås €uro 日本語 🐷🫶 \u{7FF}\u{800}\u{FFFF}\u{10000}\u{10FFFF} end";
    let base = text.repeat(8).into_bytes();
    let mut rng = Rng(0x1234_5678_9ABC_DEF0);
    for _ in 0..20_000 {
        let start = rng.below(base.len());
        let end = start + rng.below(base.len() - start);
        let mut buf = base[start..end].to_vec();
        for _ in 0..rng.below(3) {
            if buf.is_empty() {
                break;
            }
            let at = rng.below(buf.len());
            #[expect(clippy::cast_possible_truncation)]
            let byte = rng.next() as u8;
            buf[at] = byte;
        }
        check(&buf);
    }
}

#[test]
fn decode_valid_text() {
    let text = "ascii Räksmörgås €uro 日本語 🐷🫶 \u{7FF}\u{800}\u{FFFF}\u{10000}\u{10FFFF} end"
        .repeat(20);
    for start in 0..8 {
        let bytes = &text.as_bytes()[start..];
        check(bytes);
    }
    assert_eq!(
        UTF8.decode(text.as_bytes()),
        crate::DecodeResult::Utf8(text.len() as u64)
    );
}
