#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::wildcard_enum_match_arm,
    clippy::missing_asserts_for_indexing,
    reason = "tests"
)]

use super::*;
use crate::detect::{CharsetDetector, CharsetSelector};
use crate::{CharsetDecoding, CharsetEncoding, CharsetRef, DecodeResult, EncodeResult};

#[test]
fn labels_are_sorted_lower_case_and_unique() {
    for pair in LABELS.windows(2) {
        assert!(pair[0].0 < pair[1].0, "{} before {}", pair[0].0, pair[1].0);
    }
    for (label, _) in LABELS {
        assert_eq!(label, label.to_ascii_lowercase());
        assert_eq!(label, label.trim_ascii());
    }
}

#[test]
fn every_label_is_found() {
    for (label, charset) in LABELS {
        assert_eq!(WebCharset::from_label(label), Some(charset), "{label}");
    }
}

#[test]
fn labels_are_trimmed_and_case_insensitive() {
    for (label, expected) in [
        (" \t\n\x0C\rUTF8\r\n ", Some(WebCharset::Utf8)),
        ("Unicode-1-1-UTF-8", Some(WebCharset::Utf8)),
        ("latin1", Some(WebCharset::Windows1252)),
        ("ISO-8859-1", Some(WebCharset::Windows1252)),
        ("ascii", Some(WebCharset::Windows1252)),
        ("iso-8859-9", Some(WebCharset::Windows1254)),
        ("tis-620", Some(WebCharset::Windows874)),
        ("visual", Some(WebCharset::Iso8859_8)),
        ("logical", Some(WebCharset::Iso8859_8I)),
        ("x-sjis", Some(WebCharset::ShiftJis)),
        ("Windows-31J", Some(WebCharset::ShiftJis)),
        ("x-euc-jp", Some(WebCharset::EucJp)),
        ("ks_c_5601-1987", Some(WebCharset::EucKr)),
        ("big5-hkscs", Some(WebCharset::Big5)),
        ("gb2312", Some(WebCharset::Gbk)),
        ("hz-gb-2312", Some(WebCharset::Replacement)),
        ("iso-2022-kr", Some(WebCharset::Replacement)),
        ("utf-16", Some(WebCharset::Utf16Le)),
        ("unicodefffe", Some(WebCharset::Utf16Be)),
        ("x-user-defined", Some(WebCharset::XUserDefined)),
        // ISO-2022-JP is not supported
        ("iso-2022-jp", None),
        ("csiso2022jp", None),
        ("replacement", Some(WebCharset::Replacement)),
        ("", None),
        ("   ", None),
        ("utf-8 x", None),
        ("utf-", None),
        ("utf-8-", None),
        // vertical tab and non-breaking space are not ASCII whitespace
        ("\x0Butf-8", None),
        ("\u{A0}utf-8", None),
        ("ｕｔｆ-8", None),
    ] {
        assert_eq!(WebCharset::from_label(label), expected, "{label:?}");
        assert_eq!(
            WebCharsetSelector.select_label(label),
            expected,
            "{label:?}"
        );
    }
}

#[test]
fn names_are_labels() {
    for charset in WebCharset::ALL {
        assert_eq!(WebCharset::from_label(charset.name()), Some(charset));
        assert_eq!(
            charset.charset_name(),
            charset.decoder().charset_name(),
            "{charset:?}"
        );
    }
}

#[test]
fn charset_aliases_agree_with_the_standard() {
    for charset in WebCharset::ALL {
        for alias in charset.charset_alias() {
            if let Some(found) = WebCharset::from_label(alias) {
                assert_eq!(found, charset, "{alias} of {charset:?}");
            }
        }
    }
}

#[test]
fn output_encoding() {
    assert_eq!(WebCharset::Replacement.output_encoding(), WebCharset::Utf8);
    assert_eq!(WebCharset::Utf16Le.output_encoding(), WebCharset::Utf8);
    assert_eq!(WebCharset::Utf16Be.output_encoding(), WebCharset::Utf8);
    assert_eq!(WebCharset::ShiftJis.output_encoding(), WebCharset::ShiftJis);
}

#[test]
fn decodes_and_encodes_through_the_charset() {
    assert_eq!(
        WebCharset::Windows1252.decode(b"\x80"),
        DecodeResult::Char('€', 1)
    );
    assert_eq!(
        WebCharset::ShiftJis.decode(b"\x93\xFA"),
        DecodeResult::Char('日', 2)
    );
    assert_eq!(
        WebCharset::Replacement.decode(b"abc"),
        DecodeResult::InvalidChar(u32::from(b'a'), 3)
    );
    match WebCharset::EucKr.encode("한") {
        EncodeResult::Chunk(chunk, 3) => assert_eq!(chunk.as_slice(), b"\xC7\xD1"),
        other => panic!("{other:?}"),
    }
    // replacement encodes as UTF-8
    assert_eq!(WebCharset::Replacement.encode("ab"), EncodeResult::Utf8(2));
    assert_eq!(WebCharset::Replacement.encode("é"), crate::UTF8.encode("é"));
}

#[cfg(feature = "alloc")]
#[test]
fn decodes_in_bulk() {
    let mut chars = bytedata::SharedStrBuilder::new();
    assert_eq!(
        WebCharset::EucJp.decode_into(b"a\xC6\xFC\xCB\xDCb", &mut chars),
        crate::ExhaustiveDecodeResult::Decoded((6, 8))
    );
    assert_eq!(chars.as_str(), "a日本b");
    let mut bytes = alloc::vec::Vec::new();
    assert_eq!(
        WebCharset::Big5.encode_into_vec("中", &mut bytes),
        crate::ExhaustiveEncodeResult::Encoded((3, 2))
    );
    assert_eq!(bytes, b"\xA4\xA4");
}

#[test]
fn byte_order_marks_are_certain() {
    for (bytes, expected) in [
        (b"\xEF\xBB\xBF\x80".as_slice(), WebCharset::Utf8),
        (b"\xFE\xFF\x00a", WebCharset::Utf16Be),
        (b"\xFF\xFEa\x00", WebCharset::Utf16Le),
        (b"\xFF\xFE", WebCharset::Utf16Le),
    ] {
        assert_eq!(
            WebCharsetSelector.select(bytes),
            (expected, DetectionResult::Certain),
            "{bytes:02X?}"
        );
        assert!(WebCharsetSelector.detect(bytes).is_certain());
    }
}

#[test]
fn detection_prefers_in_order() {
    // UTF-8 first
    assert_eq!(
        WebCharsetSelector::select_const("plain text, Räksmörgås".as_bytes()),
        (WebCharset::Utf8, DetectionResult::Tentative)
    );
    // Shift_JIS before the other multi-byte encodings
    assert_eq!(
        WebCharsetSelector::select_const(b"SJIS \x93\xFA\x96\x7B\x8C\xEA"),
        (WebCharset::ShiftJis, DetectionResult::Tentative)
    );
    // `0x81 0xAD` is invalid in Shift_JIS and EUC-JP, but valid in EUC-KR
    assert!(WebCharset::ShiftJis.detect(b"ab\x81\xADcd").is_irrelevant());
    assert!(WebCharset::EucJp.detect(b"ab\x81\xADcd").is_irrelevant());
    assert_eq!(
        WebCharsetSelector::select_const(b"ab\x81\xADcd"),
        (WebCharset::EucKr, DetectionResult::Tentative)
    );
    // windows-1252 decodes everything that no multi-byte encoding does
    assert_eq!(
        WebCharsetSelector::select_const(b"\xFF\xFF\xFF\xFF"),
        (WebCharset::Windows1252, DetectionResult::Tentative)
    );
    // nothing is known about empty input
    assert_eq!(
        WebCharsetSelector::select_const(b""),
        (WebCharset::Utf8, DetectionResult::Incomplete)
    );
}

#[test]
fn every_charset_detects() {
    for charset in WebCharset::ALL {
        let result = charset.detect(b"");
        if charset == WebCharset::Replacement {
            assert!(result.is_irrelevant());
        } else {
            assert!(result.is_incomplete(), "{charset:?}: {result:?}");
        }
        assert_eq!(result, charset.detect_const(b""));
    }
    // an unmapped byte
    assert!(WebCharset::Iso8859_8.detect(b"\xA1").is_irrelevant());
    assert!(WebCharset::Iso8859_8I.detect(b"\xE0").is_tentative());
    assert!(WebCharset::XUserDefined.detect(b"\xFF").is_tentative());
}

#[cfg(feature = "std")]
#[test]
fn decode_stream_of_a_selected_charset() {
    let charset = WebCharset::from_label("shift_jis").unwrap();
    let chunks: [&[u8]; 3] = [b"ab \x93", b"\xFA\x96\x7B", b" cd"];
    let source = chunks.into_iter().map(bytedata::ByteData::from_borrowed);
    let mut stream = crate::DecodeStream::new(charset, source);
    let mut text = alloc::string::String::new();
    // the end of the stream is signalled as an error
    let end = loop {
        match stream.iter_next() {
            Some(Ok(piece)) => text.push_str(piece.as_str()),
            other => break other,
        }
    };
    assert_eq!(text, "ab 日本 cd");
    assert_eq!(
        end,
        Some(Err("got to end of stream while decoding characters"))
    );
}
