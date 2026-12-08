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

#[cfg(feature = "alloc")]
const COMPLEX: &str = "test-€𐍈-🐷🫶";
#[cfg(feature = "alloc")]
const COMPLEX_LEN: usize = COMPLEX.len();
#[cfg(feature = "alloc")]
const COMPLEX_EXPECTED: &[u8] =
    b"test-\xe2\x82\xac\xed\xa0\x80\xed\xbd\x88-\xed\xa0\xbd\xed\xb0\xb7\xed\xa0\xbe\xed\xbb\xb6";

#[test]
#[cfg_attr(feature = "alloc", expect(clippy::cast_possible_truncation))]
fn test_java_mutf8() {
    {
        // SAFETY: real cstr
        let res = unsafe { JavaModifiedUtf8Encoding::decode_cstr(c"a simple ascii test".as_ptr()) };
        assert_eq!(res, crate::DecodeResult::Utf8(19));
    };
    {
        let res = JAVA_MUTF_8.decode_const(b"\0\0\0\0");
        assert_eq!(res, crate::DecodeResult::Utf8(4));
    };
    // the bulk encoder and decoder
    #[cfg(feature = "alloc")]
    {
        let mut buff = bytedata::SharedBytesBuilder::with_capacity(32);
        #[expect(clippy::cast_possible_truncation)]
        {
            let res = JavaModifiedUtf8Encoding::encode_into(COMPLEX, &mut buff);
            assert_eq!(
                res,
                crate::result::ExhaustiveEncodeResult::Encoded((
                    COMPLEX_LEN as u32,
                    COMPLEX_EXPECTED.len() as u32
                ))
            );
            assert!(
                buff.as_ref() == COMPLEX_EXPECTED,
                "Encoding failed: {:?}",
                buff.as_ref()
            );
            assert_eq!(buff.len(), COMPLEX_EXPECTED.len());
            buff.extend_from_slice(b"\0");
        };
        let mut strbuff = bytedata::SharedStrBuilder::with_capacity(32);
        {
            // SAFETY: The pointer is valid cstr.
            let res = unsafe {
                JavaModifiedUtf8Encoding::decode_cstr_into(
                    buff.as_ptr().cast::<core::ffi::c_char>(),
                    &mut strbuff,
                )
            };
            assert_eq!(
                res,
                crate::result::ExhaustiveDecodeResult::Decoded((
                    (buff.len() - 1) as u32,
                    COMPLEX_LEN as u32
                ))
            );
            assert_eq!(strbuff.as_str(), COMPLEX);
        }
    }
}

#[test]
fn decode_cstr_inplace_shifts_correctly() {
    // a surrogate pair (6 bytes -> 4 bytes) followed by a long ASCII run that overlaps when shifted
    let text = "🐷abcdefghij€k\0x";
    let mut raw = reference_encode(text);
    raw.push(0);
    // SAFETY: `raw` is null-terminated.
    let res = unsafe {
        JavaModifiedUtf8Encoding::decode_cstr_inplace(raw.as_mut_ptr().cast::<core::ffi::c_char>())
    };
    let crate::result::ExhaustiveDecodeResult::Decoded((_, written)) = res else {
        panic!("unexpected result {res:?}");
    };
    assert_eq!(&raw[..written as usize], text.as_bytes());
}

#[test]
fn decode_cstr_does_not_read_past_terminator() {
    // a truncated 3-byte sequence right before the terminator
    let raw = [0xE2_u8, 0x82, 0x00];
    // SAFETY: `raw` is null-terminated.
    let res = unsafe { JavaModifiedUtf8Encoding::decode_cstr(raw.as_ptr().cast()) };
    assert_eq!(res, crate::DecodeResult::InvalidChar(0xE2, 1));
    // a high surrogate right before the terminator
    let raw = [0xED_u8, 0xA0, 0xBD, 0x00];
    // SAFETY: `raw` is null-terminated.
    let res = unsafe { JavaModifiedUtf8Encoding::decode_cstr(raw.as_ptr().cast()) };
    assert!(
        matches!(res, crate::DecodeResult::InvalidChar(_, 3)),
        "{res:?}"
    );
}

/// Small deterministic PRNG (xorshift64*).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    #[expect(clippy::cast_possible_truncation)]
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Straightforward char-by-char MUTF-8 encoder used as the reference.
fn reference_encode(text: &str) -> alloc::vec::Vec<u8> {
    let mut out = alloc::vec::Vec::new();
    for ch in text.chars() {
        if ch == '\0' {
            out.extend_from_slice(&[0xC0, 0x80]);
        } else if (ch as u32) >= 0x1_0000 {
            let mut units = [0_u16; 2];
            for unit in ch.encode_utf16(&mut units) {
                let mut buf = [0_u8; 3];
                let unit = char::from_u32(u32::from(*unit)).map_or_else(
                    || {
                        // surrogates are not `char`s, so encode them by hand
                        let unit = u32::from(*unit);
                        #[expect(clippy::cast_possible_truncation)]
                        let bytes = [
                            0xE0 | (unit >> 12) as u8,
                            0x80 | ((unit >> 6) & 0x3F) as u8,
                            0x80 | (unit & 0x3F) as u8,
                        ];
                        bytes
                    },
                    |ch| {
                        ch.encode_utf8(&mut buf);
                        buf
                    },
                );
                out.extend_from_slice(&unit);
            }
        } else {
            let mut buf = [0_u8; 4];
            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
        }
    }
    out
}

fn random_text(rng: &mut Rng) -> alloc::string::String {
    const PIECES: [&str; 9] = [
        "abc ",
        "\0",
        "å",
        "€",
        "日本",
        "🐷",
        "🫶",
        "\u{10FFFF}",
        "plain ascii text ",
    ];
    let mut text = alloc::string::String::new();
    for _ in 0..rng.below(80) {
        text.push_str(PIECES[rng.below(PIECES.len())]);
    }
    text
}

#[cfg(feature = "alloc")]
#[test]
fn encode_into_matches_reference() {
    let mut rng = Rng(0x0BAD_5EED_1234_5678);
    for _ in 0..3_000 {
        let text = random_text(&mut rng);
        let expected = reference_encode(&text);
        let mut buff = bytedata::SharedBytesBuilder::new();
        let res = JavaModifiedUtf8Encoding::encode_into(&text, &mut buff);
        if text.is_empty() {
            assert_eq!(res, crate::result::ExhaustiveEncodeResult::Empty);
            continue;
        }
        assert_eq!(buff.as_ref(), expected.as_slice(), "text {text:?}");
        #[expect(clippy::cast_possible_truncation)]
        let counts = (text.len() as u32, expected.len() as u32);
        assert_eq!(res, crate::result::ExhaustiveEncodeResult::Encoded(counts));

        // the chunked single-step encoder must produce the same bytes
        let mut stepped = alloc::vec::Vec::new();
        let mut rest = text.as_str();
        while !rest.is_empty() {
            match JAVA_MUTF_8.encode(rest) {
                crate::EncodeResult::Utf8(len) => {
                    #[expect(clippy::cast_possible_truncation)]
                    let len = len as usize;
                    stepped.extend_from_slice(&rest.as_bytes()[..len]);
                    rest = &rest[len..];
                }
                crate::EncodeResult::Chunk(chunk, len) => {
                    stepped.extend_from_slice(chunk.as_slice());
                    rest = &rest[len as usize..];
                }
                other => panic!("unexpected {other:?}"),
            }
        }
        assert_eq!(stepped, expected, "text {text:?}");
    }
}

#[cfg(feature = "alloc")]
#[test]
fn decode_roundtrip() {
    let mut rng = Rng(0x5EED_0000_FEED_BEEF);
    for _ in 0..3_000 {
        let text = random_text(&mut rng);
        let encoded = reference_encode(&text);

        let mut out = bytedata::SharedStrBuilder::new();
        let res = JavaModifiedUtf8Encoding::decode_into(&encoded, &mut out);
        #[expect(clippy::cast_possible_truncation)]
        let counts = (encoded.len() as u32, text.len() as u32);
        assert_eq!(res, crate::result::ExhaustiveDecodeResult::Decoded(counts));
        assert_eq!(out.as_str(), text);

        let mut cstr = encoded.clone();
        cstr.push(0);
        let mut out = bytedata::SharedStrBuilder::new();
        // SAFETY: `cstr` is null-terminated.
        let res =
            unsafe { JavaModifiedUtf8Encoding::decode_cstr_into(cstr.as_ptr().cast(), &mut out) };
        if encoded.is_empty() {
            assert_eq!(res, crate::result::ExhaustiveDecodeResult::Empty);
            continue;
        }
        assert_eq!(res, crate::result::ExhaustiveDecodeResult::Decoded(counts));
        assert_eq!(out.as_str(), text);

        // SAFETY: `cstr` is null-terminated.
        let res =
            unsafe { JavaModifiedUtf8Encoding::decode_cstr_inplace(cstr.as_mut_ptr().cast()) };
        assert_eq!(res, crate::result::ExhaustiveDecodeResult::Decoded(counts));
        assert_eq!(&cstr[..text.len()], text.as_bytes());
        if text.len() < encoded.len() {
            assert_eq!(cstr[text.len()], 0, "terminator after the decoded text");
        }
    }
}

#[test]
fn decode_matches_scalar() {
    // the SIMD-accelerated `decode` must agree with the scalar `decode_const`
    fn check(bytes: &[u8]) {
        assert_eq!(
            JAVA_MUTF_8.decode(bytes),
            JAVA_MUTF_8.decode_const(bytes),
            "input {bytes:02X?}"
        );
    }
    let mut rng = Rng(0xDEAD_BEEF_0BAD_F00D);
    for _ in 0..20_000 {
        let mut bytes = reference_encode(&random_text(&mut rng));
        for _ in 0..rng.below(3) {
            if bytes.is_empty() {
                break;
            }
            let at = rng.below(bytes.len());
            #[expect(clippy::cast_possible_truncation)]
            let byte = rng.next() as u8;
            bytes[at] = byte;
        }
        let cut = rng.below(bytes.len() + 1);
        check(&bytes);
        check(&bytes[..cut]);
        check(&bytes[cut..]);
    }
    for pos in [0_usize, 1, 31, 32, 63, 64, 95] {
        let mut buf = alloc::vec![b'a'; 104];
        for lead in 0x80..=0xFF_u8 {
            for second in 0..=0xFF_u8 {
                buf[pos] = lead;
                buf[pos + 1] = second;
                buf[pos + 2] = 0x80;
                buf[pos + 3] = 0xED;
                buf[pos + 4] = 0xB0;
                buf[pos + 5] = 0x80;
                check(&buf);
                check(&buf[..pos + 2]);
            }
        }
    }
}

#[test]
fn decode_edge_cases() {
    use crate::DecodeResult::{Char, Incomplete, InvalidChar, Utf8};
    let cases: [(&[u8], crate::DecodeResult); 9] = [
        (b"\xFF", InvalidChar(0xFF, 1)),
        (b"\xE2\x82", Incomplete),
        (b"ab\xE2\x82", Utf8(2)),
        (b"\xED\xA0\xBD", Incomplete),
        (b"\xED\xA0\xBD\xED", Incomplete),
        (b"\xED\xA0\xBD\xED\xB0", Incomplete),
        (b"\xED\xA0\xBD\x41", InvalidChar(0xD83D, 3)),
        (b"\xF7\xBF\xBF\xBF", InvalidChar(0xF7, 1)),
        (b"\xC0\x80", Char('\0', 2)),
    ];
    for (bytes, expected) in cases {
        assert_eq!(JAVA_MUTF_8.decode(bytes), expected, "input {bytes:02X?}");
        assert_eq!(
            JAVA_MUTF_8.decode_const(bytes),
            expected,
            "const input {bytes:02X?}"
        );
    }
    // a high surrogate cut off by the terminator of a cstr cannot be completed
    #[cfg(feature = "alloc")]
    {
        let mut out = bytedata::SharedStrBuilder::new();
        // SAFETY: null-terminated.
        let res = unsafe {
            JavaModifiedUtf8Encoding::decode_cstr_into(b"\xED\xA0\xBD\0".as_ptr().cast(), &mut out)
        };
        assert_eq!(
            res,
            crate::result::ExhaustiveDecodeResult::InvalidChar(0xD83D, 3)
        );
    }
}

#[cfg(feature = "alloc")]
#[test]
fn decode_into_matches_stepping() {
    /// Decode with the single-step decoder as far as it goes, returning the text and the consumed length.
    fn stepped(bytes: &[u8]) -> (alloc::string::String, usize, crate::DecodeResult) {
        let mut text = alloc::string::String::new();
        let mut at = 0;
        loop {
            let result = JAVA_MUTF_8.decode(&bytes[at..]);
            match result {
                crate::DecodeResult::Utf8(len) => {
                    let len = usize::try_from(len).unwrap();
                    text.push_str(core::str::from_utf8(&bytes[at..at + len]).unwrap());
                    at += len;
                }
                crate::DecodeResult::Char(ch, len) => {
                    text.push(ch);
                    at += len as usize;
                }
                crate::DecodeResult::MultiChar(first, second, len) => {
                    text.push(first);
                    text.push(second);
                    at += len as usize;
                }
                other => return (text, at, other),
            }
        }
    }
    const PIECES: [&str; 8] = [
        "a",
        "plain ascii text that is long enough to fill some vector blocks ",
        "\0",
        "한국어 ",
        "\u{D7FF}",
        "日本",
        "🐷",
        "\u{10000}\u{10FFFF}",
    ];
    // lone, reversed and cut surrogates
    const BAD: [&[u8]; 5] = [
        &[0xED, 0xA0, 0x80],
        &[0xED, 0xB0, 0x80],
        &[0xED, 0xB0, 0x80, 0xED, 0xA0, 0x80],
        &[0xED, 0xA0, 0x80, 0xED, 0xB0],
        &[0xED, 0xA0, 0x80, 0x41],
    ];
    let mut rng = Rng(0x0123_4567_89AB_CDEF);
    for round in 0..4_000 {
        let mut text = alloc::string::String::new();
        for _ in 0..rng.below(40) {
            text.push_str(PIECES[rng.below(PIECES.len())]);
        }
        let mut bytes = reference_encode(&text);
        if round % 2 == 0 {
            let at = rng.below(bytes.len() + 1);
            let bad = BAD[rng.below(BAD.len())];
            bytes.splice(at..at, bad.iter().copied());
        }
        let (expected, expected_len, end) = stepped(&bytes);
        let mut out = alloc::string::String::new();
        let result = crate::CharsetDecoding::decode_into_string(&JAVA_MUTF_8, &bytes, &mut out);
        if expected_len == 0 {
            let expected_result = match end {
                crate::DecodeResult::InvalidChar(ch, len) => {
                    crate::result::ExhaustiveDecodeResult::InvalidChar(ch, len)
                }
                crate::DecodeResult::Incomplete => {
                    crate::result::ExhaustiveDecodeResult::Incomplete
                }
                _ => crate::result::ExhaustiveDecodeResult::Empty,
            };
            assert_eq!(result, expected_result, "{bytes:02X?}");
            continue;
        }
        #[expect(clippy::cast_possible_truncation)]
        let counts = (expected_len as u32, expected.len() as u32);
        assert_eq!(
            result,
            crate::result::ExhaustiveDecodeResult::Decoded(counts),
            "{bytes:02X?}"
        );
        assert_eq!(out, expected, "{bytes:02X?}");
    }
}
