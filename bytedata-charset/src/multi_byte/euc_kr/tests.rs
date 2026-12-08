#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::integer_division,
    clippy::missing_asserts_for_indexing,
    clippy::default_numeric_fallback,
    clippy::wildcard_enum_match_arm,
    reason = "tests"
)]

// the tests use `alloc` for their own data in every feature configuration, without exposing it to the
// library code (which must only use it behind the `alloc` feature)
extern crate alloc;

use super::*;
use crate::{CharsetDecoding, CharsetEncoding, DecodeResult, EncodeResult};
use alloc::vec::Vec;

/// The entries of `index.euc-kr.txt` as `(pointer, code point)`.
fn index() -> Vec<(usize, u32)> {
    include_str!("index.euc-kr.txt")
        .lines()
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

/// The bytes of a pointer.
fn bytes_of(pointer: usize) -> [u8; 2] {
    [
        (pointer / TRAILS) as u8 + 0x81,
        (pointer % TRAILS) as u8 + 0x41,
    ]
}

#[test]
fn table_matches_index() {
    let mut expected = alloc::vec![0_u16; EUC_KR_CP.len()];
    for (pointer, cp) in index() {
        expected[pointer] = cp as u16;
    }
    assert_eq!(&EUC_KR_CP[..], &*expected);
}

#[test]
fn decode_every_pointer() {
    for (pointer, cp) in index() {
        let bytes = bytes_of(pointer);
        assert_eq!(
            EUC_KR.decode(&bytes),
            DecodeResult::Char(char::from_u32(cp).unwrap(), 2),
            "{bytes:02X?}"
        );
    }
}

#[test]
fn encode_uses_the_first_pointer() {
    let mut first = alloc::collections::BTreeMap::new();
    for (pointer, cp) in index() {
        first.entry(cp).or_insert(pointer);
    }
    for (cp, pointer) in first {
        let ch = char::from_u32(cp).unwrap();
        let mut buf = [0; 4];
        let text = ch.encode_utf8(&mut buf);
        match EUC_KR.encode(text) {
            EncodeResult::Chunk(chunk, len) => {
                assert_eq!(chunk.as_slice(), &bytes_of(pointer), "{ch:?}");
                assert_eq!(usize::from(len), text.len());
            }
            other => panic!("{ch:?}: {other:?}"),
        }
    }
}

#[test]
fn invalid_and_incomplete() {
    assert_eq!(EUC_KR.decode(b"\x80"), DecodeResult::InvalidChar(0x80, 1));
    assert_eq!(
        EUC_KR.decode(b"\xFF\xA1"),
        DecodeResult::InvalidChar(0xFF, 1)
    );
    assert_eq!(EUC_KR.decode(b"\xB0"), DecodeResult::Incomplete);
    // an ASCII trail byte is not consumed
    assert_eq!(
        EUC_KR.decode(b"\xB0\x30"),
        DecodeResult::InvalidChar(0xB0, 1)
    );
    assert_eq!(
        EUC_KR.decode(b"\xC9\x41"),
        DecodeResult::InvalidChar(0xC9, 1)
    );
    // a non-ASCII trail byte is
    assert_eq!(
        EUC_KR.decode(b"\xB0\xFF"),
        DecodeResult::InvalidChar(0xB0FF, 2)
    );
    assert_eq!(
        EUC_KR.encode("\u{E000}"),
        EncodeResult::InvalidChar('\u{E000}', 3)
    );
    assert_eq!(
        EUC_KR.encode("\u{1F600}"),
        EncodeResult::InvalidChar('\u{1F600}', 4)
    );

    #[cfg(feature = "alloc")]
    {
        let mut chars = bytedata::SharedStrBuilder::new();
        assert_eq!(
            EUC_KR.decode_into(b"\xB0\xA1\xB0", &mut chars),
            crate::ExhaustiveDecodeResult::Decoded((2, 3))
        );
        assert_eq!(chars.as_str(), "가");
        assert_eq!(
            EUC_KR.decode_into(b"\xB0", &mut chars),
            crate::ExhaustiveDecodeResult::Incomplete
        );
        assert_eq!(
            EUC_KR.decode_into(b"\x80", &mut chars),
            crate::ExhaustiveDecodeResult::InvalidChar(0x80, 1)
        );

        let mut bytes = bytedata::SharedBytesBuilder::new();
        assert_eq!(
            EUC_KR.encode_into("가\u{E000}", &mut bytes),
            crate::ExhaustiveEncodeResult::Encoded((3, 2))
        );
        assert_eq!(
            EUC_KR.encode_into("\u{E000}", &mut bytes),
            crate::ExhaustiveEncodeResult::InvalidChar('\u{E000}', 3)
        );
    }
}

#[cfg(feature = "alloc")]
#[test]
fn known_text() {
    let text = "EUC-KR 한국어 ok";
    let bytes = b"EUC-KR \xC7\xD1\xB1\xB9\xBE\xEE ok";
    let mut out = bytedata::SharedBytesBuilder::new();
    assert_eq!(
        EUC_KR.encode_into(text, &mut out),
        crate::ExhaustiveEncodeResult::Encoded((text.len() as u32, bytes.len() as u32))
    );
    assert_eq!(out.as_slice(), bytes);
    let mut chars = bytedata::SharedStrBuilder::new();
    assert_eq!(
        EUC_KR.decode_into(bytes, &mut chars),
        crate::ExhaustiveDecodeResult::Decoded((bytes.len() as u32, text.len() as u32))
    );
    assert_eq!(chars.as_str(), text);
}

#[cfg(feature = "alloc")]
#[test]
fn long_text_crosses_chunks() {
    let mut text = alloc::string::String::new();
    for i in 0..20_000 {
        text.push_str(if i % 3 == 0 { "한국 " } else { "어" });
    }
    let mut bytes = bytedata::SharedBytesBuilder::new();
    assert!(matches!(
        EUC_KR.encode_into(&text, &mut bytes),
        crate::ExhaustiveEncodeResult::Encoded((len, _)) if len as usize == text.len()
    ));
    let mut chars = bytedata::SharedStrBuilder::new();
    assert!(matches!(
        EUC_KR.decode_into(bytes.as_slice(), &mut chars),
        crate::ExhaustiveDecodeResult::Decoded((len, _)) if len as usize == bytes.len()
    ));
    assert_eq!(chars.as_str(), text);
}

#[test]
fn detect() {
    use crate::detect::DetectionResult;
    assert_eq!(
        EucKrEncoding::detect_const(b"\xC7\xD1\xB1\xB9"),
        DetectionResult::Tentative
    );
    assert_eq!(
        EucKrEncoding::detect_const(b"\xC7\xD1"),
        DetectionResult::Incomplete
    );
    assert_eq!(
        EucKrEncoding::detect_const(b"\xC7\xD1\x80\x80"),
        DetectionResult::Irrelevant
    );
}
