#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::integer_division,
    clippy::missing_asserts_for_indexing,
    clippy::default_numeric_fallback,
    clippy::wildcard_enum_match_arm,
    clippy::shadow_unrelated,
    reason = "tests"
)]

// the tests use `alloc` for their own data in every feature configuration, without exposing it to the
// library code (which must only use it behind the `alloc` feature)
extern crate alloc;

use super::*;
use crate::{CharsetDecoding, CharsetEncoding, DecodeResult, EncodeResult};
use alloc::vec::Vec;

/// The entries of an index file as `(pointer, code point)`.
fn parse(text: &str) -> Vec<(usize, u32)> {
    text.lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let mut fields = line.split_whitespace();
            let pointer = fields.next().unwrap().parse().unwrap();
            let cp = fields.next().unwrap();
            (
                pointer,
                u32::from_str_radix(cp.strip_prefix("0x").unwrap(), 16).unwrap(),
            )
        })
        .collect()
}

/// The entries of `index.jis0208.txt`.
fn jis0208() -> Vec<(usize, u32)> {
    parse(include_str!("index.jis0208.txt"))
}

/// Check that `table` holds the entries of `index`.
fn check_table(table: &[u16], index: &[(usize, u32)]) {
    let mut expected = alloc::vec![0_u16; table.len()];
    for &(pointer, cp) in index {
        expected[pointer] = cp as u16;
    }
    assert_eq!(table, &*expected);
}

/// The encoding of `ch`, which must be a single chunk of the whole character.
fn encode_one(charset: &impl CharsetEncoding, ch: char) -> Vec<u8> {
    let mut buf = [0; 4];
    let text = ch.encode_utf8(&mut buf);
    match charset.encode(text) {
        EncodeResult::Chunk(chunk, len) => {
            assert_eq!(usize::from(len), text.len(), "{ch:?}");
            chunk.as_slice().to_vec()
        }
        EncodeResult::Utf8(1) => alloc::vec![ch as u8],
        other => panic!("{ch:?}: {other:?}"),
    }
}

#[test]
fn jis0208_table_matches_index() {
    check_table(&JIS0208_CP, &jis0208());
}

#[cfg(feature = "euc-jp")]
#[test]
fn jis0212_table_matches_index() {
    check_table(&JIS0212_CP, &parse(include_str!("index.jis0212.txt")));
}

#[test]
fn every_first_pointer_is_in_euc_range() {
    // EUC-JP can only encode pointers below 94 * 94
    let mut first = alloc::collections::BTreeMap::new();
    for (pointer, cp) in jis0208() {
        first.entry(cp).or_insert(pointer);
    }
    assert!(first.values().all(|&pointer| pointer < 94 * 94));
}

#[cfg(feature = "shift_jis")]
mod shift_jis {
    use super::*;
    use crate::multi_byte::SHIFT_JIS;

    /// The bytes of a `Shift_JIS` pointer.
    fn bytes_of(pointer: usize) -> [u8; 2] {
        let lead = pointer / 188;
        let trail = pointer % 188;
        [
            (lead + if lead < 0x1F { 0x81 } else { 0xC1 }) as u8,
            (trail + if trail < 0x3F { 0x40 } else { 0x41 }) as u8,
        ]
    }

    #[test]
    fn decode_every_pointer() {
        for (pointer, cp) in jis0208() {
            let bytes = bytes_of(pointer);
            assert_eq!(
                SHIFT_JIS.decode(&bytes),
                DecodeResult::Char(char::from_u32(cp).unwrap(), 2),
                "{bytes:02X?}"
            );
        }
    }

    #[test]
    fn decode_private_use_area() {
        for pointer in 8836..=10715 {
            let bytes = bytes_of(pointer);
            assert_eq!(
                SHIFT_JIS.decode(&bytes),
                DecodeResult::Char(char::from_u32(0xE000 - 8836 + pointer as u32).unwrap(), 2),
                "{bytes:02X?}"
            );
        }
        // the private use area is only decoded
        assert_eq!(
            SHIFT_JIS.encode("\u{E000}"),
            EncodeResult::InvalidChar('\u{E000}', 3)
        );
    }

    #[test]
    fn encode_skips_the_nec_selected_ibm_extensions() {
        // the index Shift_JIS pointer: the first pointer outside of 8272..=8835
        let mut expected = alloc::collections::BTreeMap::new();
        for (pointer, cp) in jis0208() {
            if !(8272..=8835).contains(&pointer) {
                expected.entry(cp).or_insert(pointer);
            }
        }
        for (&cp, &pointer) in &expected {
            let ch = char::from_u32(cp).unwrap();
            assert_eq!(encode_one(&SHIFT_JIS, ch), bytes_of(pointer), "{ch:?}");
        }
        // every code point of the index can be encoded
        for (_, cp) in jis0208() {
            assert!(expected.contains_key(&cp));
        }
    }

    #[test]
    fn single_bytes() {
        assert_eq!(SHIFT_JIS.decode(b"\x80"), DecodeResult::Char('\u{80}', 1));
        assert_eq!(SHIFT_JIS.decode(b"\x5C"), DecodeResult::Utf8(1));
        for byte in 0xA1..=0xDF_u8 {
            let ch = char::from_u32(0xFF61 - 0xA1 + u32::from(byte)).unwrap();
            assert_eq!(SHIFT_JIS.decode(&[byte]), DecodeResult::Char(ch, 1));
            assert_eq!(encode_one(&SHIFT_JIS, ch), [byte]);
        }
        assert_eq!(encode_one(&SHIFT_JIS, '\u{80}'), [0x80]);
        assert_eq!(encode_one(&SHIFT_JIS, '¥'), [0x5C]);
        assert_eq!(encode_one(&SHIFT_JIS, '‾'), [0x7E]);
        assert_eq!(encode_one(&SHIFT_JIS, '−'), encode_one(&SHIFT_JIS, '－'));
    }

    #[test]
    fn invalid_and_incomplete() {
        for byte in [0xA0, 0xFD, 0xFE, 0xFF] {
            assert_eq!(
                SHIFT_JIS.decode(&[byte, 0x40]),
                DecodeResult::InvalidChar(u32::from(byte), 1)
            );
        }
        assert_eq!(SHIFT_JIS.decode(b"\x81"), DecodeResult::Incomplete);
        // an ASCII trail byte is not consumed
        assert_eq!(
            SHIFT_JIS.decode(b"\x81\x30"),
            DecodeResult::InvalidChar(0x81, 1)
        );
        // a non-ASCII trail byte is
        assert_eq!(
            SHIFT_JIS.decode(b"\x81\xFD"),
            DecodeResult::InvalidChar(0x81FD, 2)
        );
        // a gap in the index: the trail byte is only consumed when it is not ASCII
        assert_eq!(
            SHIFT_JIS.decode(b"\x85\x40"),
            DecodeResult::InvalidChar(0x85, 1)
        );
        assert_eq!(
            SHIFT_JIS.decode(b"\x85\x80"),
            DecodeResult::InvalidChar(0x8580, 2)
        );
    }

    #[cfg(feature = "alloc")]
    #[test]
    fn known_text() {
        let text = "SJIS 日本語 ｶﾅ ok";
        let bytes = b"SJIS \x93\xFA\x96\x7B\x8C\xEA \xB6\xC5 ok";
        let mut out = bytedata::SharedBytesBuilder::new();
        assert_eq!(
            SHIFT_JIS.encode_into(text, &mut out),
            crate::ExhaustiveEncodeResult::Encoded((text.len() as u32, bytes.len() as u32))
        );
        assert_eq!(out.as_slice(), bytes);
        let mut chars = bytedata::SharedStrBuilder::new();
        assert_eq!(
            SHIFT_JIS.decode_into(bytes, &mut chars),
            crate::ExhaustiveDecodeResult::Decoded((bytes.len() as u32, text.len() as u32))
        );
        assert_eq!(chars.as_str(), text);
    }

    #[test]
    fn detect() {
        use crate::detect::DetectionResult;
        use crate::multi_byte::ShiftJisEncoding;
        assert_eq!(
            ShiftJisEncoding::detect_const(b"\x93\xFA\x96\x7B"),
            DetectionResult::Tentative
        );
        assert_eq!(
            ShiftJisEncoding::detect_const(b"\x93\xFA"),
            DetectionResult::Incomplete
        );
        assert_eq!(
            ShiftJisEncoding::detect_const(b"\x93\xFA\xFD\xFD"),
            DetectionResult::Irrelevant
        );
    }
}

#[cfg(feature = "euc-jp")]
mod euc_jp {
    use super::*;
    use crate::multi_byte::EUC_JP;

    /// The bytes of an EUC-JP pointer.
    fn bytes_of(pointer: usize) -> [u8; 2] {
        [(pointer / 94) as u8 + 0xA1, (pointer % 94) as u8 + 0xA1]
    }

    #[test]
    fn decode_every_pointer() {
        for (pointer, cp) in jis0208() {
            if pointer >= 94 * 94 {
                continue;
            }
            let bytes = bytes_of(pointer);
            assert_eq!(
                EUC_JP.decode(&bytes),
                DecodeResult::Char(char::from_u32(cp).unwrap(), 2),
                "{bytes:02X?}"
            );
        }
        for (pointer, cp) in parse(include_str!("index.jis0212.txt")) {
            let [lead, trail] = bytes_of(pointer);
            let bytes = [0x8F, lead, trail];
            assert_eq!(
                EUC_JP.decode(&bytes),
                DecodeResult::Char(char::from_u32(cp).unwrap(), 3),
                "{bytes:02X?}"
            );
        }
    }

    #[test]
    fn encode_uses_the_first_pointer() {
        let mut first = alloc::collections::BTreeMap::new();
        for (pointer, cp) in jis0208() {
            first.entry(cp).or_insert(pointer);
        }
        for (cp, pointer) in first {
            let ch = char::from_u32(cp).unwrap();
            assert_eq!(encode_one(&EUC_JP, ch), bytes_of(pointer), "{ch:?}");
        }
        // JIS X 0212 is only decoded: U+4E02 is only there
        assert_eq!(
            EUC_JP.encode("\u{4E02}"),
            EncodeResult::InvalidChar('\u{4E02}', 3)
        );
    }

    #[test]
    fn single_and_special_characters() {
        for byte in 0xA1..=0xDF_u8 {
            let ch = char::from_u32(0xFF61 - 0xA1 + u32::from(byte)).unwrap();
            assert_eq!(EUC_JP.decode(&[0x8E, byte]), DecodeResult::Char(ch, 2));
            assert_eq!(encode_one(&EUC_JP, ch), [0x8E, byte]);
        }
        assert_eq!(encode_one(&EUC_JP, '¥'), [0x5C]);
        assert_eq!(encode_one(&EUC_JP, '‾'), [0x7E]);
        assert_eq!(encode_one(&EUC_JP, '−'), encode_one(&EUC_JP, '－'));
        assert_eq!(
            EUC_JP.encode("\u{80}"),
            EncodeResult::InvalidChar('\u{80}', 2)
        );
    }

    #[test]
    fn invalid_and_incomplete() {
        assert_eq!(EUC_JP.decode(b"\x80"), DecodeResult::InvalidChar(0x80, 1));
        assert_eq!(
            EUC_JP.decode(b"\xA0\xA1"),
            DecodeResult::InvalidChar(0xA0, 1)
        );
        assert_eq!(
            EUC_JP.decode(b"\xFF\xA1"),
            DecodeResult::InvalidChar(0xFF, 1)
        );
        assert_eq!(EUC_JP.decode(b"\xA4"), DecodeResult::Incomplete);
        assert_eq!(EUC_JP.decode(b"\x8E"), DecodeResult::Incomplete);
        assert_eq!(EUC_JP.decode(b"\x8F"), DecodeResult::Incomplete);
        assert_eq!(EUC_JP.decode(b"\x8F\xB0"), DecodeResult::Incomplete);
        // ASCII is not consumed after a lead byte
        assert_eq!(
            EUC_JP.decode(b"\xA4\x30"),
            DecodeResult::InvalidChar(0xA4, 1)
        );
        assert_eq!(
            EUC_JP.decode(b"\x8E\x30"),
            DecodeResult::InvalidChar(0x8E, 1)
        );
        assert_eq!(
            EUC_JP.decode(b"\x8F\x30"),
            DecodeResult::InvalidChar(0x8F, 1)
        );
        assert_eq!(
            EUC_JP.decode(b"\x8F\xB0\x30"),
            DecodeResult::InvalidChar(0x8FB0, 2)
        );
        // other bytes are
        assert_eq!(
            EUC_JP.decode(b"\x8E\xE0"),
            DecodeResult::InvalidChar(0x8EE0, 2)
        );
        assert_eq!(
            EUC_JP.decode(b"\x8F\xA1\xA1"),
            DecodeResult::InvalidChar(0x8F_A1A1, 3)
        );
        assert_eq!(
            EUC_JP.decode(b"\xA9\xA1"),
            DecodeResult::InvalidChar(0xA9A1, 2)
        );
    }

    #[cfg(feature = "alloc")]
    #[test]
    fn known_text() {
        let text = "EUC 日本語 ｶﾅ ok";
        let bytes = b"EUC \xC6\xFC\xCB\xDC\xB8\xEC \x8E\xB6\x8E\xC5 ok";
        let mut out = bytedata::SharedBytesBuilder::new();
        assert_eq!(
            EUC_JP.encode_into(text, &mut out),
            crate::ExhaustiveEncodeResult::Encoded((text.len() as u32, bytes.len() as u32))
        );
        assert_eq!(out.as_slice(), bytes);
        let mut chars = bytedata::SharedStrBuilder::new();
        assert_eq!(
            EUC_JP.decode_into(bytes, &mut chars),
            crate::ExhaustiveDecodeResult::Decoded((bytes.len() as u32, text.len() as u32))
        );
        assert_eq!(chars.as_str(), text);

        // JIS X 0212 in bulk, cut before its last byte
        let mut chars = bytedata::SharedStrBuilder::new();
        assert_eq!(
            EUC_JP.decode_into(b"a\x8F\xB0\xA1b\x8F\xB0", &mut chars),
            crate::ExhaustiveDecodeResult::Decoded((5, 5))
        );
        assert_eq!(chars.as_str(), "a\u{4E02}b");
    }

    #[test]
    fn detect() {
        use crate::detect::DetectionResult;
        use crate::multi_byte::EucJpEncoding;
        assert_eq!(
            EucJpEncoding::detect_const(b"\xC6\xFC\xCB\xDC"),
            DetectionResult::Tentative
        );
        assert_eq!(
            EucJpEncoding::detect_const(b"\xC6\xFC"),
            DetectionResult::Incomplete
        );
        assert_eq!(
            EucJpEncoding::detect_const(b"\xC6\xFC\x80\x80"),
            DetectionResult::Irrelevant
        );
    }
}
