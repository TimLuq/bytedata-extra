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
use crate::CharsetEncoding;

#[test]
fn test_utf16_le() {
    let utf16 = UTF16_LE;
    {
        let bytes = [0x61, 0x00, 0x62, 0x00, 0x63, 0x00];
        let res = utf16.decode(&bytes);
        assert_eq!(res, DecodeResult::Char('a', 2));
        assert_eq!(
            utf16.encode("abc"),
            crate::EncodeResult::Chunk(
                bytedata::ByteChunk::from_slice(&[0x61, 0x00, 0x62, 0x00, 0x63, 0x00]),
                3
            )
        );
    };
    {
        let bytes = [0x61];
        let res = utf16.decode(&bytes);
        assert_eq!(res, DecodeResult::Incomplete);
    };
    {
        let res = utf16.decode(&[]);
        assert_eq!(res, DecodeResult::Empty);
    };
    {
        let bytes = [0x00, 0xD8, 0x00, 0xDC];
        let res = utf16.decode(&bytes);
        assert_eq!(res, DecodeResult::Char('𐀀', 4));
    };
    {
        let bytes = [0x00, 0xD8];
        let res = utf16.decode(&bytes);
        assert_eq!(res, DecodeResult::Incomplete);
    };
    {
        let bytes = [0x00, 0xD8, 0x00, 0x00];
        let res = utf16.decode(&bytes);
        assert_eq!(res, DecodeResult::InvalidChar(0xD800, 2));
    };
}

#[test]
fn test_utf16_be() {
    let utf16 = UTF16_BE;
    {
        let bytes = [0x00, 0x61, 0x00, 0x62, 0x00, 0x63];
        let res = utf16.decode(&bytes);
        assert_eq!(res, DecodeResult::Char('a', 2));
        assert_eq!(
            utf16.encode("abc"),
            crate::EncodeResult::Chunk(
                bytedata::ByteChunk::from_slice(&[0x00, 0x61, 0x00, 0x62, 0x00, 0x63]),
                3
            )
        );
    };
    {
        let bytes = [0x61];
        let res = utf16.decode(&bytes);
        assert_eq!(res, DecodeResult::Incomplete);
    };
    {
        let res = utf16.decode(&[]);
        assert_eq!(res, DecodeResult::Empty);
    };
    {
        let bytes = [0xD8, 0x00, 0xDC, 0x00];
        let res = utf16.decode(&bytes);
        assert_eq!(res, DecodeResult::Char('𐀀', 4));
    };
    {
        let bytes = [0xD8, 0x00];
        let res = utf16.decode(&bytes);
        assert_eq!(res, DecodeResult::Incomplete);
    };
    {
        let bytes = [0xD8, 0x00, 0x00, 0x00];
        let res = utf16.decode(&bytes);
        assert_eq!(res, DecodeResult::InvalidChar(0xD800, 2));
    };
}

#[test]
fn test_utf16_native() {
    {
        let res = Utf16Encoding::decode_native_const(&[0x0061, 0x0062, 0x0063]);
        assert_eq!(res, DecodeResult::Char('a', 2));
    };
    {
        let res = Utf16Encoding::decode_native_const(&[0xD800, 0xDC00]);
        assert_eq!(res, DecodeResult::Char('𐀀', 4));
    };
    {
        let res = Utf16Encoding::decode_native_const(&[0xD800]);
        assert_eq!(res, DecodeResult::Incomplete);
    };
    {
        let res = Utf16Encoding::decode_native_const(&[0xD800, 0x0000]);
        assert_eq!(res, DecodeResult::InvalidChar(0xD800, 2));
    };
    #[cfg(feature = "alloc")]
    {
        let mut buff = bytedata::SharedStrBuilder::new();
        let res = Utf16Encoding::decode_native_into(
            &[0x0061, 0x0062, 0x0063, 0xD800, 0xDC00, 0x0064],
            &mut buff,
        );
        assert_eq!(res, crate::ExhaustiveDecodeResult::Decoded(6));
        assert_eq!(buff.as_str(), "abc𐀀d");
    };
    {
        static DATA: &[u8; 15] = b"this is a test\x9C";
        let mut utf16 = [MaybeUninit::uninit(); 32];
        let encoded = Utf16Encoding::from_latin1_uninit(DATA, &mut utf16);
        assert_eq!(encoded.len(), DATA.len());
        for i in 0..DATA.len() {
            assert_eq!(encoded[i], u16::from(DATA[i]));
        }
    }
}

#[test]
fn test_utf16_string_surrogates() {
    static LE: &[u8] = &[0x61, 0x00, 0x3D, 0xD8, 0x37, 0xDC, 0x62, 0x00];
    static BE: &[u8] = &[0x00, 0x61, 0xD8, 0x3D, 0xDC, 0x37, 0x00, 0x62];
    static LE_FIRST: &[u8] = &[0x3D, 0xD8, 0x37, 0xDC];
    for (bytes, endian) in [
        (LE, CharsetEndian::Little),
        (BE, CharsetEndian::Big),
        (LE_FIRST, CharsetEndian::Little),
    ] {
        let st = Utf16String::new(bytedata::ByteData::from_static(bytes), endian)
            .map_err(|err| err.1)
            .expect("valid UTF-16");
        let expected = if bytes.len() == 4 { "🐷" } else { "a🐷b" };
        assert_eq!(st.chars().collect::<alloc::string::String>(), expected);
    }
    let empty = Utf16String::new(bytedata::ByteData::empty(), CharsetEndian::Little);
    assert!(empty.is_ok_and(|st| st.is_empty()));
    static BAD: &[u8] = &[0x3D, 0xD8, 0x61, 0x00];
    let bad = Utf16String::new(bytedata::ByteData::from_static(BAD), CharsetEndian::Little);
    assert_eq!(
        bad.map(|_| ()).map_err(|err| err.1),
        Err(Utf16Error::ExpectedLow(0))
    );
    // unaligned input
    static UNALIGNED: &[u8] = &[0xFF, 0x3D, 0xD8, 0x37, 0xDC];
    let st = Utf16String::new(
        bytedata::ByteData::from_static(&UNALIGNED[1..]),
        CharsetEndian::Little,
    )
    .map_err(|err| err.1)
    .expect("valid UTF-16");
    assert_eq!(st.chars().collect::<alloc::string::String>(), "🐷");
}

#[test]
fn test_utf16_units_nth() {
    static DATA: &[u8] = &[1, 0, 2, 0, 3, 0, 4, 0];
    let st = Utf16String::new(bytedata::ByteData::from_static(DATA), CharsetEndian::Little)
        .map_err(|err| err.1)
        .expect("valid UTF-16");
    let mut it = st.code_units();
    assert_eq!(it.nth(0), Some(Utf16CodeUnit(1)));
    assert_eq!(it.next(), Some(Utf16CodeUnit(2)));
    assert_eq!(it.nth(1), Some(Utf16CodeUnit(4)));
    assert_eq!(it.next(), None);
    let mut it = st.code_units();
    assert_eq!(it.nth_back(1), Some(Utf16CodeUnit(3)));
    assert_eq!(it.next_back(), Some(Utf16CodeUnit(2)));
    assert_eq!(it.len(), 1);
}
