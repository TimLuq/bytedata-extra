#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::integer_division,
    clippy::missing_asserts_for_indexing,
    clippy::min_ident_chars,
    clippy::default_numeric_fallback,
    clippy::tuple_array_conversions,
    clippy::deref_by_slicing,
    clippy::single_match_else,
    clippy::shadow_unrelated,
    clippy::wildcard_enum_match_arm,
    reason = "tests"
)]

// the tests use `alloc` for their own data in every feature configuration, without exposing it to the
// library code (which must only use it behind the `alloc` feature)
extern crate alloc;

use super::*;
use crate::{CharsetDecoding, CharsetEncoding, DecodeResult, EncodeResult};
use alloc::vec::Vec;

/// The entries of `index.big5.txt` as `(pointer, code point)`.
fn index() -> Vec<(usize, u32)> {
    include_str!("index.big5.txt")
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
    let (lead, trail) = pointer_bytes(pointer as u16);
    [lead, trail]
}

#[test]
fn table_matches_index() {
    let mut expected = alloc::vec!['\0'; BIG5_CP.len()];
    for (pointer, cp) in index() {
        expected[pointer - FIRST_POINTER] = char::from_u32(cp).unwrap();
    }
    assert_eq!(&BIG5_CP[..], &expected[..]);
}

#[test]
fn decode_every_pointer() {
    let index = index();
    for &(pointer, cp) in &index {
        let bytes = bytes_of(pointer);
        assert_eq!(
            BIG5.decode(&bytes),
            DecodeResult::Char(char::from_u32(cp).unwrap(), 2),
            "{bytes:02X?}"
        );
    }
}

#[test]
fn encode_uses_the_right_pointer() {
    let mut expected = alloc::collections::BTreeMap::new();
    for (pointer, cp) in index() {
        if pointer < FIRST_ENCODE_POINTER {
            continue;
        }
        if encode_with_last_pointer(cp) {
            expected.insert(cp, pointer);
        } else {
            expected.entry(cp).or_insert(pointer);
        }
    }
    let mut decode_only = 0;
    for (pointer, cp) in index() {
        let ch = char::from_u32(cp).unwrap();
        let mut buf = [0; 4];
        let text = ch.encode_utf8(&mut buf);
        match expected.get(&cp) {
            Some(&pointer) => match BIG5.encode(text) {
                EncodeResult::Chunk(chunk, len) => {
                    assert_eq!(chunk.as_slice(), &bytes_of(pointer), "{ch:?}");
                    assert_eq!(usize::from(len), text.len());
                }
                other => panic!("{ch:?}: {other:?}"),
            },
            None => {
                assert!(pointer < FIRST_ENCODE_POINTER);
                assert_eq!(
                    BIG5.encode(text),
                    EncodeResult::InvalidChar(ch, text.len() as u16)
                );
                decode_only += 1;
            }
        }
    }
    assert!(decode_only > 0);
}

#[cfg(feature = "alloc")]
#[test]
fn known_text() {
    let text = "Big5 中文字 ok";
    let bytes = b"Big5 \xA4\xA4\xA4\xE5\xA6\x72 ok";
    let mut out = bytedata::SharedBytesBuilder::new();
    assert_eq!(
        BIG5.encode_into(text, &mut out),
        crate::ExhaustiveEncodeResult::Encoded((text.len() as u32, bytes.len() as u32))
    );
    assert_eq!(out.as_slice(), bytes);
    let mut chars = bytedata::SharedStrBuilder::new();
    assert_eq!(
        BIG5.decode_into(bytes, &mut chars),
        crate::ExhaustiveDecodeResult::Decoded((bytes.len() as u32, text.len() as u32))
    );
    assert_eq!(chars.as_str(), text);
}

#[test]
fn two_character_sequences() {
    for (bytes, text) in [
        (b"\x88\x62", "\u{CA}\u{304}"),
        (b"\x88\x64", "\u{CA}\u{30C}"),
        (b"\x88\xA3", "\u{EA}\u{304}"),
        (b"\x88\xA5", "\u{EA}\u{30C}"),
    ] {
        let mut expected = text.chars();
        let (first, second) = (expected.next().unwrap(), expected.next().unwrap());
        assert_eq!(
            BIG5.decode(bytes),
            DecodeResult::MultiChar(first, second, 2)
        );
        #[cfg(feature = "alloc")]
        {
            let mut chars = bytedata::SharedStrBuilder::new();
            let input = [b"a".as_slice(), bytes, b"b"].concat();
            assert_eq!(
                BIG5.decode_into(&input, &mut chars),
                crate::ExhaustiveDecodeResult::Decoded((4, text.len() as u32 + 2))
            );
            assert_eq!(chars.as_str(), alloc::format!("a{text}b"));
        }
    }
}

#[test]
fn invalid_and_incomplete() {
    assert_eq!(BIG5.decode(b"\x80"), DecodeResult::InvalidChar(0x80, 1));
    assert_eq!(BIG5.decode(b"\xFF\xA4"), DecodeResult::InvalidChar(0xFF, 1));
    assert_eq!(BIG5.decode(b"\xA4"), DecodeResult::Incomplete);
    // an ASCII trail byte is not consumed
    assert_eq!(BIG5.decode(b"\xA4\x30"), DecodeResult::InvalidChar(0xA4, 1));
    // a non-ASCII trail byte is
    assert_eq!(
        BIG5.decode(b"\xA4\x80"),
        DecodeResult::InvalidChar(0xA480, 2)
    );
    // a gap in the index
    assert_eq!(
        BIG5.decode(b"\xA3\xE2"),
        DecodeResult::InvalidChar(0xA3E2, 2)
    );

    #[cfg(feature = "alloc")]
    {
        let mut chars = bytedata::SharedStrBuilder::new();
        assert_eq!(
            BIG5.decode_into(b"\xA4\xA4\xA4", &mut chars),
            crate::ExhaustiveDecodeResult::Decoded((2, 3))
        );
        assert_eq!(
            BIG5.decode_into(b"\xA4", &mut chars),
            crate::ExhaustiveDecodeResult::Incomplete
        );
        assert_eq!(
            BIG5.decode_into(b"\x80", &mut chars),
            crate::ExhaustiveDecodeResult::InvalidChar(0x80, 1)
        );

        let mut bytes = bytedata::SharedBytesBuilder::new();
        assert_eq!(
            BIG5.encode_into("中\u{E000}", &mut bytes),
            crate::ExhaustiveEncodeResult::Encoded((3, 2))
        );
        assert_eq!(
            BIG5.encode_into("\u{E000}", &mut bytes),
            crate::ExhaustiveEncodeResult::InvalidChar('\u{E000}', 3)
        );
    }
}

#[cfg(feature = "alloc")]
#[test]
fn long_text_crosses_chunks() {
    let mut text = alloc::string::String::new();
    for i in 0..20_000 {
        text.push_str(if i % 3 == 0 { "中文 " } else { "字" });
    }
    let mut bytes = bytedata::SharedBytesBuilder::new();
    assert!(matches!(
        BIG5.encode_into(&text, &mut bytes),
        crate::ExhaustiveEncodeResult::Encoded((len, _)) if len as usize == text.len()
    ));
    let mut chars = bytedata::SharedStrBuilder::new();
    assert!(matches!(
        BIG5.decode_into(bytes.as_slice(), &mut chars),
        crate::ExhaustiveDecodeResult::Decoded((len, _)) if len as usize == bytes.len()
    ));
    assert_eq!(chars.as_str(), text);
}

#[test]
fn detect() {
    use crate::detect::DetectionResult;
    assert_eq!(
        Big5Encoding::detect_const(b"\xA4\xA4\xA4\xE5"),
        DetectionResult::Tentative
    );
    assert_eq!(
        Big5Encoding::detect_const(b"\xA4\xA4"),
        DetectionResult::Incomplete
    );
    assert_eq!(
        Big5Encoding::detect_const(b"\xA4\xA4\x80\x80"),
        DetectionResult::Irrelevant
    );
}

/// Regenerate `big5_cp.rs` from `index.big5.txt`.
#[cfg(feature = "std")]
#[test]
#[ignore = "generates src/multi_byte/big5/big5_cp.rs from the index"]
fn gen_index() {
    use core::fmt::Write;
    // keep the documentation of the current file, which names the version of the index
    let mut out = alloc::string::String::new();
    for line in include_str!("big5_cp.rs")
        .lines()
        .take_while(|line| line.starts_with("///"))
    {
        writeln!(out, "{line}").unwrap();
    }
    let mut next = FIRST_POINTER;
    let index = index();
    writeln!(
        out,
        "pub(super) static BIG5_CP: [char; {}] = [",
        index.last().unwrap().0 + 1 - FIRST_POINTER
    )
    .unwrap();
    for (pointer, cp) in index {
        while next < pointer {
            out.push_str("    '\\0',\n");
            next += 1;
        }
        writeln!(out, "    '\\u{{{cp:04X}}}', // {pointer}").unwrap();
        next += 1;
    }
    out.push_str("];\n");
    std::fs::write("src/multi_byte/big5/big5_cp.rs", out).unwrap();
}
