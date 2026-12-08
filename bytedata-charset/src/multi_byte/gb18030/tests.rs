#![allow(
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::string_slice,
    clippy::wildcard_enum_match_arm,
    clippy::shadow_unrelated,
    clippy::min_ident_chars,
    clippy::let_underscore_untyped,
    clippy::semicolon_outside_block,
    reason = "tests"
)]

// the tests use `alloc` for their own data in every feature configuration, without exposing it to the
// library code (which must only use it behind the `alloc` feature)
extern crate alloc;

use super::*;
use crate::{CharsetDecoding, CharsetEncoding, DecodeResult, EncodeResult};

#[test]
fn index_has_no_surrogates() {
    assert!(
        gb18030_cp::GB18030_PTR_TO_CP
            .iter()
            .all(|&cp| !(0xD800..=0xDFFF).contains(&cp))
    );
}

/// Encode `text` completely with the single-step encoder, and with the bulk encoder when there is one.
fn encode(charset: &dyn CharsetEncoding, text: &str) -> Option<alloc::vec::Vec<u8>> {
    let mut single = alloc::vec::Vec::new();
    let mut rest = text;
    let single = loop {
        match charset.encode(rest) {
            EncodeResult::Chunk(chunk, len) => {
                single.extend_from_slice(chunk.as_slice());
                rest = &rest[usize::from(len)..];
            }
            EncodeResult::Utf8(len) => {
                single.extend_from_slice(&rest.as_bytes()[..len as usize]);
                rest = &rest[len as usize..];
            }
            EncodeResult::Empty => break Some(single),
            EncodeResult::InvalidChar(..) | EncodeResult::Incomplete => break None,
        }
    };
    #[cfg(feature = "alloc")]
    {
        let mut bytes = bytedata::SharedBytesBuilder::new();
        let bulk = match charset.encode_into(text, &mut bytes) {
            crate::ExhaustiveEncodeResult::Encoded((len, _)) if len as usize == text.len() => {
                Some(bytes.as_slice().to_vec())
            }
            _ => None,
        };
        assert_eq!(bulk, single, "{text:?}");
    }
    single
}

#[test]
fn known_vectors() {
    for (text, gb18030, gbk_bytes) in [
        ("a", &b"a"[..], Some(&b"a"[..])),
        ("\u{80}", b"\x81\x30\x81\x30", None),
        ("€", b"\xA2\xE3", Some(b"\x80")),
        ("\u{3000}", b"\xA1\xA1", Some(b"\xA1\xA1")),
        ("中文", b"\xD6\xD0\xCE\xC4", Some(b"\xD6\xD0\xCE\xC4")),
        ("\u{E7C7}", b"\x81\x35\xF4\x37", None),
        ("\u{FFFF}", b"\x84\x31\xA4\x39", None),
        ("\u{10000}", b"\x90\x30\x81\x30", None),
        ("\u{1F437}", b"\x94\x39\xCE\x39", None),
        ("\u{10FFFF}", b"\xE3\x32\x9A\x35", None),
    ] {
        assert_eq!(encode(&GB18030, text).as_deref(), Some(gb18030), "{text:?}");
        #[cfg(feature = "gbk")]
        assert_eq!(
            encode(&crate::multi_byte::GBK, text).as_deref(),
            gbk_bytes,
            "{text:?}"
        );
        #[cfg(not(feature = "gbk"))]
        let _ = gbk_bytes;
        #[cfg(feature = "alloc")]
        {
            let mut chars = bytedata::SharedStrBuilder::new();
            assert!(matches!(
                GB18030.decode_into(gb18030, &mut chars),
                crate::ExhaustiveDecodeResult::Decoded((len, _)) if len as usize == gb18030.len()
            ));
            assert_eq!(chars.as_str(), text);
        }
    }
    // not encodable
    assert_eq!(encode(&GB18030, "\u{E5E5}"), None);
    // `0x80` and a second pointer of U+3000 decode, but are not encoded that way
    assert_eq!(GB18030.decode(b"\x80"), DecodeResult::Char('€', 1));
    assert_eq!(
        GB18030.decode(b"\xA3\xA0"),
        DecodeResult::Char('\u{3000}', 2)
    );
}

#[test]
fn invalid_and_incomplete() {
    assert_eq!(GB18030.decode(b"\xFF"), DecodeResult::InvalidChar(0xFF, 1));
    assert_eq!(GB18030.decode(b"\x81"), DecodeResult::Incomplete);
    assert_eq!(GB18030.decode(b"\x81\x30"), DecodeResult::Incomplete);
    assert_eq!(GB18030.decode(b"\x81\x30\x81"), DecodeResult::Incomplete);
    // ASCII second bytes are not consumed, others are
    assert_eq!(
        GB18030.decode(b"\x81\x3A"),
        DecodeResult::InvalidChar(0x81, 1)
    );
    assert_eq!(
        GB18030.decode(b"\x81\x7F"),
        DecodeResult::InvalidChar(0x81, 1)
    );
    assert_eq!(
        GB18030.decode(b"\x81\xFF"),
        DecodeResult::InvalidChar(0x81FF, 2)
    );
    // the last trail byte
    assert_eq!(
        GB18030.decode(b"\x81\xFE"),
        DecodeResult::Char('\u{4FA2}', 2)
    );
    // a broken four byte sequence only consumes its first byte
    assert_eq!(
        GB18030.decode(b"\x81\x30\x7F\x30"),
        DecodeResult::InvalidChar(0x81, 1)
    );
    assert_eq!(
        GB18030.decode(b"\x81\x30\x81\x7F"),
        DecodeResult::InvalidChar(0x81, 1)
    );
    // pointers outside the ranges
    assert_eq!(
        GB18030.decode(b"\x84\x31\xA5\x30"),
        DecodeResult::InvalidChar(0x8431_A530, 4)
    );
    assert_eq!(
        GB18030.decode(b"\xE3\x32\x9A\x36"),
        DecodeResult::InvalidChar(0xE332_9A36, 4)
    );
}

#[test]
fn names() {
    use crate::Charset;
    assert_eq!(GB18030.charset_name(), "gb18030");
    assert!(!GB18030.charset_alias().contains(&"utf-8"));
}

#[cfg(feature = "alloc")]
#[test]
fn ascii_runs_around_other_characters() {
    fn check<C: CharsetEncoding + CharsetDecoding>(
        charset: &C,
        gbk: bool,
        text: &str,
        other: &str,
    ) {
        let Some(bytes) = encode(charset, text) else {
            assert!(
                other == "\u{E5E5}" || (gbk && other != "中" && other != "€"),
                "{text:?}"
            );
            return;
        };
        let mut decoded = alloc::string::String::new();
        let result = charset.decode_into_string(&bytes, &mut decoded);
        assert_eq!(
            result,
            crate::ExhaustiveDecodeResult::Decoded((bytes.len() as u32, text.len() as u32)),
            "{text:?}"
        );
        assert_eq!(decoded, text);
        // cut at every position: whole characters before it
        for cut in 0..bytes.len() {
            let mut decoded = alloc::string::String::new();
            let _ = charset.decode_into_string(&bytes[..cut], &mut decoded);
            assert!(text.starts_with(&decoded), "{text:?} {cut}");
        }
    }
    // runs of every length around the word of 8 bytes, between characters of every length
    for run in 0..20 {
        for other in ["\u{80}", "中", "€", "🐷", "\u{E5E5}"] {
            let mut text = alloc::string::String::new();
            for k in 0..3 {
                text.extend(core::iter::repeat_n('a', run + k));
                text.push_str(other);
            }
            check(&GB18030, false, &text, other);
            #[cfg(feature = "gbk")]
            check(&crate::multi_byte::GBK, true, &text, other);
        }
    }
}
