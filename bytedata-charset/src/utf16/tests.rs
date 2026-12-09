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

#[cfg(feature = "alloc")]
#[test]
fn test_encode_units_into() {
    use crate::ExhaustiveEncodeResult::{Empty, Encoded, Incomplete, InvalidChar};
    use alloc::vec::Vec;

    fn native(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    let mut units = Vec::new();
    assert_eq!(UTF16_LE.encode_units_into(b"", &mut units), Empty);
    assert_eq!(
        Utf16Encoding::UTF16_NATIVE.encode_units_into("a🐷b".as_bytes(), &mut units),
        Encoded((6, 4))
    );
    assert_eq!(units, native("a🐷b"));

    // the units are appended in the byte order of the encoding
    let mut units = alloc::vec![0x1234];
    assert_eq!(
        UTF16_BE.encode_units_into("é🐷".as_bytes(), &mut units),
        Encoded((6, 3))
    );
    assert_eq!(
        units,
        [
            0x1234,
            0x00E9_u16.to_be(),
            0xD83D_u16.to_be(),
            0xDC37_u16.to_be()
        ]
    );
    let mut units = Vec::new();
    assert_eq!(
        UTF16_LE.encode_units_into("é".as_bytes(), &mut units),
        Encoded((2, 1))
    );
    assert_eq!(units, [0x00E9_u16.to_le()]);

    // errors are only reported when nothing could be encoded
    let mut units = Vec::new();
    assert_eq!(
        UTF16_LE.encode_units_into(b"ab\xFFc", &mut units),
        Encoded((2, 2))
    );
    assert_eq!(
        UTF16_LE.encode_units_into(b"\xFFc", &mut units),
        InvalidChar('\u{FF}', 1)
    );
    assert_eq!(
        UTF16_LE.encode_units_into(b"\xE2\x82", &mut units),
        Incomplete
    );
    assert_eq!(
        UTF16_LE.encode_units_into(b"\xF0\x9F\x90", &mut units),
        Incomplete
    );
    assert_eq!(
        UTF16_LE.encode_units_into(b"\xE2\x82x", &mut units),
        InvalidChar('\u{E2}', 2)
    );
    assert_eq!(
        UTF16_LE.encode_units_into(b"\xC0\x80", &mut units),
        InvalidChar('\u{C0}', 1)
    );
    assert_eq!(
        UTF16_LE.encode_units_into(b"\xED\xA0\x80", &mut units),
        InvalidChar('\u{ED}', 1)
    );
    assert_eq!(
        UTF16_LE.encode_units_into(b"\x80", &mut units),
        InvalidChar('\u{80}', 1)
    );
    assert_eq!(units, native("ab"));
}

#[cfg(feature = "alloc")]
#[test]
fn test_encode_units_into_random() {
    use alloc::string::String;
    use alloc::vec::Vec;

    let mut state = 0x5EED_0016_u64;
    let mut next = move |n: usize| {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % n
    };
    const PIECES: [&str; 9] = [
        "plain ascii text that is long enough to fill a few vector blocks ",
        "a",
        "Räksmörgås ",
        "€",
        "日本語",
        "\u{FFFF}",
        "🐷",
        "🫶 ",
        "\u{10FFFF}",
    ];
    const BAD: [&[u8]; 7] = [
        b"\xFF",
        b"\x80",
        b"\xC0\xAF",
        b"\xE2\x82",
        b"\xED\xA0\x80",
        b"\xF4\x90\x80\x80",
        b"\xF0\x9F\x90",
    ];
    for round in 0..400 {
        let mut text = String::new();
        // some inputs cross the validation chunks of 8 KiB, several times
        let pieces = if round % 10 == 0 { 2_000 } else { next(80) };
        for _ in 0..pieces {
            text.push_str(PIECES[next(PIECES.len())]);
        }
        let mut input = text.clone().into_bytes();
        if round % 3 != 0 && !input.is_empty() {
            let mut at = next(input.len());
            while !text.is_char_boundary(at) {
                at -= 1;
            }
            let bad = BAD[next(BAD.len())];
            input.splice(at..at, bad.iter().copied());
        }
        if round % 7 == 0 {
            // cut the input, possibly in the middle of a character
            input.truncate(next(input.len() + 1));
        }
        for encoding in [UTF16_LE, UTF16_BE, Utf16Encoding::UTF16_NATIVE] {
            let mut units = alloc::vec![0xABCD_u16];
            let mut rest: &[u8] = &input;
            loop {
                let valid = match core::str::from_utf8(rest) {
                    Ok(_) => rest.len(),
                    Err(err) => err.valid_up_to(),
                };
                let before = units.len();
                let result = encoding.encode_units_into(rest, &mut units);
                if valid != 0 {
                    // SAFETY: `rest[..valid]` is valid UTF-8.
                    let expected: Vec<u16> =
                        unsafe { core::str::from_utf8_unchecked(&rest[..valid]) }
                            .encode_utf16()
                            .map(|unit| match encoding {
                                Utf16Encoding(CharsetEndian::Big) => unit.to_be(),
                                Utf16Encoding(CharsetEndian::Little) => unit.to_le(),
                            })
                            .collect();
                    assert_eq!(
                        result,
                        crate::ExhaustiveEncodeResult::Encoded((
                            valid as u32,
                            expected.len() as u32
                        )),
                        "round {round}"
                    );
                    assert_eq!(&units[before..], expected, "round {round}");
                    rest = &rest[valid..];
                    continue;
                }
                assert_eq!(units.len(), before, "round {round}");
                let expected = match core::str::from_utf8(rest) {
                    Ok(_) => crate::ExhaustiveEncodeResult::Empty,
                    Err(err) => {
                        err.error_len()
                            .map_or(crate::ExhaustiveEncodeResult::Incomplete, |len| {
                                crate::ExhaustiveEncodeResult::InvalidChar(
                                    char::from(rest[0]),
                                    len as u16,
                                )
                            })
                    }
                };
                assert_eq!(
                    result,
                    expected,
                    "round {round} {:02X?}",
                    &rest[..rest.len().min(4)]
                );
                match expected {
                    crate::ExhaustiveEncodeResult::InvalidChar(_, len) => {
                        rest = &rest[usize::from(len)..];
                    }
                    _ => break,
                }
            }
            assert_eq!(units[0], 0xABCD, "round {round}");
        }
    }
}

#[cfg(feature = "alloc")]
#[test]
fn test_decode_into_vec() {
    use alloc::vec::Vec;

    let text = "plain ascii, Räksmörgås, 日本語 and 🐷🫶 \u{10FFFF}";
    let units: Vec<u16> = text.encode_utf16().collect();
    // the vector keeps what it holds, which does not have to be UTF-8
    let mut out = alloc::vec![0xFF_u8, 0x00];
    assert_eq!(
        Utf16Encoding::decode_native_into_vec(&units, &mut out),
        crate::ExhaustiveDecodeResult::Decoded((units.len(), text.len()))
    );
    assert_eq!(&out[..2], &[0xFF, 0x00]);
    assert_eq!(&out[2..], text.as_bytes());

    for (encoding, big) in [(UTF16_LE, false), (UTF16_BE, true)] {
        let bytes: Vec<u8> = units
            .iter()
            .flat_map(|unit| if big { unit.to_be_bytes() } else { unit.to_le_bytes() })
            .collect();
        let mut out = alloc::vec![0x80_u8];
        assert_eq!(
            encoding.decode_bytes_into_vec(&bytes, &mut out),
            crate::ExhaustiveDecodeResult::Decoded((bytes.len() as u32, text.len() as u32))
        );
        assert_eq!(&out[1..], text.as_bytes());
        // an odd byte at the end is left, and with it the cut pair of U+10FFFF
        let mut out = Vec::new();
        assert_eq!(
            encoding.decode_bytes_into_vec(&bytes[..bytes.len() - 1], &mut out),
            crate::ExhaustiveDecodeResult::Decoded((bytes.len() as u32 - 4, text.len() as u32 - 4))
        );
    }

    let mut out = Vec::new();
    assert_eq!(
        Utf16Encoding::decode_native_into_vec(&[], &mut out),
        crate::ExhaustiveDecodeResult::Empty
    );
    assert_eq!(
        Utf16Encoding::decode_native_into_vec(&[0xD83D], &mut out),
        crate::ExhaustiveDecodeResult::Incomplete
    );
    assert_eq!(
        Utf16Encoding::decode_native_into_vec(&[0xD83D, 0x41], &mut out),
        crate::ExhaustiveDecodeResult::InvalidChar(0xD83D, 2)
    );
    assert_eq!(
        Utf16Encoding::decode_native_into_vec(&[0xDC00, 0xD83D, 0xDC37], &mut out),
        crate::ExhaustiveDecodeResult::InvalidChar(0xDC00, 2)
    );
    assert_eq!(
        Utf16Encoding::decode_native_into_vec(&[0x41, 0xD83D], &mut out),
        crate::ExhaustiveDecodeResult::Decoded((1, 1))
    );
    assert!(out.is_empty() || out == b"A");
}

#[cfg(feature = "alloc")]
#[test]
fn test_decode_into_vec_random() {
    use alloc::vec::Vec;

    let mut state = 0x5EED_1601_u64;
    let mut next = move |n: usize| {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % n
    };
    const PIECES: [&str; 10] = [
        "plain ascii text that is long enough to fill a few vector blocks of any width ",
        "a",
        "Räksmörgås ",
        "€",
        "日本語",
        "\u{FFFF}",
        "🐷",
        "🫶 ",
        "\u{10FFFF}",
        "\u{7FF}\u{800}\u{D7FF}\u{E000}",
    ];
    for round in 0..600 {
        let mut units: Vec<u16> = Vec::new();
        let pieces = if round % 10 == 0 { 1_500 } else { next(120) };
        for _ in 0..pieces {
            if next(40) == 0 {
                // a lone surrogate, high or low
                units.push(0xD800 + next(0x800) as u16);
            } else {
                units.extend(PIECES[next(PIECES.len())].encode_utf16());
            }
        }
        if round % 7 == 0 {
            // cut the input, possibly between the units of a pair
            units.truncate(next(units.len() + 1));
        }
        let expected: Vec<u8> = char::decode_utf16(units.iter().copied())
            .filter_map(Result::ok)
            .collect::<alloc::string::String>()
            .into_bytes();

        let mut out = alloc::vec![0xC3_u8];
        let mut rest: &[u16] = &units;
        while !rest.is_empty() {
            let before = out.len();
            match Utf16Encoding::decode_native_into_vec(rest, &mut out) {
                crate::ExhaustiveDecodeResult::Decoded((consumed, written)) => {
                    assert!(consumed > 0 && consumed <= rest.len(), "round {round}");
                    assert_eq!(out.len() - before, written, "round {round}");
                    let decoded: alloc::string::String =
                        char::decode_utf16(rest[..consumed].iter().copied())
                            .map(|ch| ch.expect("only valid characters are consumed"))
                            .collect();
                    assert_eq!(&out[before..], decoded.as_bytes(), "round {round}");
                    rest = &rest[consumed..];
                }
                crate::ExhaustiveDecodeResult::InvalidChar(base, 2) => {
                    assert_eq!(base, u32::from(rest[0]), "round {round}");
                    assert_eq!(out.len(), before, "round {round}");
                    rest = &rest[1..];
                }
                crate::ExhaustiveDecodeResult::Incomplete => {
                    assert_eq!(rest.len(), 1, "round {round}");
                    break;
                }
                other => panic!("round {round}: unexpected {other:?}"),
            }
        }
        assert_eq!(out[0], 0xC3);
        assert_eq!(&out[1..], &expected[..], "round {round}");

        // the same through the byte sequences, starting at an odd address
        for (encoding, big) in [(UTF16_LE, false), (UTF16_BE, true)] {
            let mut bytes = alloc::vec![0_u8];
            bytes.extend(
                units
                    .iter()
                    .flat_map(|unit| if big { unit.to_be_bytes() } else { unit.to_le_bytes() }),
            );
            let mut out = Vec::new();
            let mut rest = &bytes[1..];
            while !rest.is_empty() {
                match encoding.decode_bytes_into_vec(rest, &mut out) {
                    crate::ExhaustiveDecodeResult::Decoded((consumed, _)) => {
                        rest = &rest[consumed as usize..];
                    }
                    crate::ExhaustiveDecodeResult::InvalidChar(_, len) => {
                        assert_eq!(len, 2, "round {round}");
                        rest = &rest[2..];
                    }
                    crate::ExhaustiveDecodeResult::Incomplete => break,
                    crate::ExhaustiveDecodeResult::Empty => panic!("round {round}: unexpected Empty"),
                }
            }
            assert_eq!(out, expected, "round {round} big endian {big}");
        }
    }
}
