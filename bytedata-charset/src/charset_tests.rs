//! Tests that apply to all charsets: the optimized bulk methods must behave exactly like the
//! default implementations built on the single-step methods, and single-byte code pages must round trip.

#![allow(
    unused_mut,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::cast_possible_truncation,
    clippy::integer_division,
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
    clippy::tuple_array_conversions,
    reason = "tests"
)]

// the tests use `alloc` for their own data in every feature configuration, without exposing it to the
// library code (which must only use it behind the `alloc` feature)
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

use crate::{CharsetDecoding, CharsetEncoding, ExhaustiveDecodeResult, ExhaustiveEncodeResult};

/// A charset that can decode and encode.
trait Codec: CharsetDecoding + CharsetEncoding + Sync {}
impl<T: CharsetDecoding + CharsetEncoding + Sync> Codec for T {}

/// Every charset with both directions, and whether it is an ASCII-compatible single-byte code page.
fn charsets() -> Vec<(&'static str, &'static dyn Codec, bool)> {
    let mut out: Vec<(&'static str, &'static dyn Codec, bool)> = alloc::vec![
        ("utf-8", &crate::UTF8, false),
        ("ascii", &crate::ASCII7, false),
        ("utf-16le", &crate::UTF16_LE, false),
        ("utf-16be", &crate::UTF16_BE, false),
    ];
    #[cfg(feature = "java")]
    out.push(("mutf-8", &crate::multi_byte::JAVA_MUTF_8, false));
    #[cfg(feature = "big5")]
    out.push(("big5", &crate::multi_byte::BIG5, false));
    #[cfg(feature = "gbk")]
    out.push(("gbk", &crate::multi_byte::GBK, false));
    #[cfg(feature = "gb18030")]
    out.push(("gb18030", &crate::multi_byte::GB18030, false));
    #[cfg(feature = "euc-kr")]
    out.push(("euc-kr", &crate::multi_byte::EUC_KR, false));
    #[cfg(feature = "shift_jis")]
    out.push(("shift_jis", &crate::multi_byte::SHIFT_JIS, false));
    #[cfg(feature = "euc-jp")]
    out.push(("euc-jp", &crate::multi_byte::EUC_JP, false));
    #[cfg(feature = "utf-32")]
    {
        out.push(("utf-32le", &crate::UTF32_LE, false));
        out.push(("utf-32be", &crate::UTF32_BE, false));
    }
    macro_rules! code_pages {
        ($($feature:literal => $path:path),* $(,)?) => {
            $(
                #[cfg(feature = $feature)]
                out.push(($feature, &$path, true));
            )*
        };
    }
    code_pages!(
        "iso-8859-1" => crate::iso_8859::ISO_8859_1,
        "iso-8859-2" => crate::iso_8859::ISO_8859_2,
        "iso-8859-3" => crate::iso_8859::ISO_8859_3,
        "iso-8859-4" => crate::iso_8859::ISO_8859_4,
        "iso-8859-5" => crate::iso_8859::ISO_8859_5,
        "iso-8859-6" => crate::iso_8859::ISO_8859_6,
        "iso-8859-7" => crate::iso_8859::ISO_8859_7,
        "iso-8859-8" => crate::iso_8859::ISO_8859_8,
        "iso-8859-8-i" => crate::iso_8859::ISO_8859_8_I,
        "iso-8859-9" => crate::iso_8859::ISO_8859_9,
        "iso-8859-10" => crate::iso_8859::ISO_8859_10,
        "iso-8859-11" => crate::iso_8859::ISO_8859_11,
        "iso-8859-13" => crate::iso_8859::ISO_8859_13,
        "iso-8859-14" => crate::iso_8859::ISO_8859_14,
        "iso-8859-15" => crate::iso_8859::ISO_8859_15,
        "iso-8859-16" => crate::iso_8859::ISO_8859_16,
        "windows-874" => crate::windows::WINDOWS_874,
        "windows-1250" => crate::windows::WINDOWS_1250,
        "windows-1251" => crate::windows::WINDOWS_1251,
        "windows-1252" => crate::windows::WINDOWS_1252,
        "windows-1253" => crate::windows::WINDOWS_1253,
        "windows-1254" => crate::windows::WINDOWS_1254,
        "windows-1255" => crate::windows::WINDOWS_1255,
        "windows-1256" => crate::windows::WINDOWS_1256,
        "windows-1257" => crate::windows::WINDOWS_1257,
        "windows-1258" => crate::windows::WINDOWS_1258,
        "koi8-r" => crate::single_byte::KOI8_R,
        "koi8-u" => crate::single_byte::KOI8_U,
        "macintosh" => crate::single_byte::MACINTOSH,
        "x-mac-cyrillic" => crate::single_byte::X_MAC_CYRILLIC,
        "x-user-defined" => crate::single_byte::X_USER_DEFINED,
        "ibm866" => crate::single_byte::IBM866,
    );
    out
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

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn text(&mut self) -> String {
        const PIECES: [&str; 18] = [
            "plain ascii text ",
            "\0",
            "å",
            "Räksmörgås ",
            "Съешь же ещё ",
            "Ελληνικά ",
            "עברית ",
            "ภาษาไทย ",
            "€‚ƒ„…†‡ˆ‰Š‹Œ",
            "\u{7FF}\u{800}",
            "日本語",
            "한국어 ",
            "ｶﾀｶﾅ ¥‾−\u{80}",
            "\u{FFFF}",
            "🐷",
            "\u{10FFFF}",
            "\u{F780}\u{F7FF}",
            "a",
        ];
        let mut text = String::new();
        for _ in 0..self.below(40) {
            text.push_str(PIECES[self.below(PIECES.len())]);
        }
        text
    }
}

/// The results of the bulk decoder into a `SharedStrBuilder`, the default implementation,
/// and the bulk decoder into a `String`.
fn decode_both(
    charset: &dyn Codec,
    bytes: &[u8],
) -> [(ExhaustiveDecodeResult<(u32, u32)>, String); 3] {
    let mut fast = bytedata::SharedStrBuilder::new();
    fast.push_str("prefix");
    let fast_result = charset.decode_into(bytes, &mut fast);
    let mut reference = bytedata::SharedStrBuilder::new();
    reference.push_str("prefix");
    let reference_result = crate::traits::default_decode_into(charset, bytes, &mut reference);
    let mut string = String::from("prefix");
    let string_result = charset.decode_into_string(bytes, &mut string);
    [
        (fast_result, String::from(fast.as_str())),
        (reference_result, String::from(reference.as_str())),
        (string_result, string),
    ]
}

/// The results of the bulk encoder into a `SharedBytesBuilder`, the default implementation,
/// the bulk encoder into a `Vec`, and (with `bytes_1`) into a `BytesMut`.
fn encode_both(
    charset: &dyn Codec,
    text: &str,
) -> Vec<(ExhaustiveEncodeResult<(u32, u32)>, Vec<u8>)> {
    let mut fast = bytedata::SharedBytesBuilder::new();
    fast.extend_from_slice(b"prefix");
    let fast_result = charset.encode_into(text, &mut fast);
    let mut reference = bytedata::SharedBytesBuilder::new();
    reference.extend_from_slice(b"prefix");
    let reference_result = crate::traits::default_encode_into(charset, text, &mut reference);
    let mut vec = b"prefix".to_vec();
    let vec_result = charset.encode_into_vec(text, &mut vec);
    #[cfg_attr(not(feature = "bytes_1"), expect(unused_mut))]
    let mut out = alloc::vec![
        (fast_result, fast.as_ref().to_vec()),
        (reference_result, reference.as_ref().to_vec()),
        (vec_result, vec),
    ];
    #[cfg(feature = "bytes_1")]
    {
        let mut buf = bytes_1::BytesMut::from(&b"prefix"[..]);
        let buf_result = charset.encode_into_bytes(text, &mut buf);
        out.push((buf_result, buf.to_vec()));
    }
    out
}

#[test]
fn decode_into_matches_default() {
    let mut rng = Rng(0xD3C0_DE00_1234_5678);
    for (name, charset, _) in charsets() {
        for round in 0..1_500 {
            // valid data in this charset, possibly corrupted and cut, or random bytes
            let mut bytes = if round % 4 == 3 {
                (0..rng.below(80)).map(|_| rng.next() as u8).collect()
            } else {
                let mut encoded = bytedata::SharedBytesBuilder::new();
                let text = rng.text();
                let _ = crate::traits::default_encode_into(charset, &text, &mut encoded);
                encoded.as_ref().to_vec()
            };
            if round % 2 == 1 && !bytes.is_empty() {
                let at = rng.below(bytes.len());
                bytes[at] = rng.next() as u8;
            }
            let cut = rng.below(bytes.len() + 1);
            for bytes in [&bytes[..], &bytes[..cut]] {
                let [fast, reference, string] = decode_both(charset, bytes);
                assert_eq!(fast, reference, "{name}: {bytes:02X?}");
                assert_eq!(string, reference, "{name} (String): {bytes:02X?}");
            }
        }
    }
}

#[test]
fn encode_into_matches_default() {
    let mut rng = Rng(0xE7C0_DE00_8765_4321);
    for (name, charset, _) in charsets() {
        for _ in 0..1_500 {
            let text = rng.text();
            let results = encode_both(charset, &text);
            for (i, result) in results.iter().enumerate() {
                assert_eq!(result, &results[1], "{name} (output {i}): {text:?}");
            }
        }
    }
}

#[test]
fn code_pages_round_trip() {
    for (name, charset, code_page) in charsets() {
        if !code_page {
            continue;
        }
        let mut first_byte_of = alloc::collections::BTreeMap::new();
        for byte in 0..=255_u8 {
            let decoded = match charset.decode(&[byte]) {
                crate::DecodeResult::Char(ch, 1) => ch,
                crate::DecodeResult::Utf8(1) => char::from(byte),
                crate::DecodeResult::InvalidChar(..) => {
                    assert!(byte >= 0x80, "{name}: ASCII byte {byte:02X} is invalid");
                    continue;
                }
                other => panic!("{name}: unexpected {other:?} for {byte:02X}"),
            };
            first_byte_of.entry(decoded).or_insert(byte);
        }
        for (ch, byte) in first_byte_of {
            let mut buf = [0; 4];
            let text = ch.encode_utf8(&mut buf);
            let mut out = bytedata::SharedBytesBuilder::new();
            let result = charset.encode_into(text, &mut out);
            assert_eq!(
                result,
                ExhaustiveEncodeResult::Encoded((text.len() as u32, 1)),
                "{name}: {ch:?}"
            );
            assert_eq!(out.as_ref(), &[byte], "{name}: {ch:?}");

            // the single-step encoder with the character last in the input, which is where
            // bytedata's `const_slice_str` used to panic (ASCII is reported as `Utf8` instead)
            let single_step = if ch.is_ascii() {
                Vec::new()
            } else {
                alloc::vec![
                    (String::from(&*text), alloc::vec![byte]),
                    (alloc::format!("{text}{text}"), alloc::vec![byte, byte]),
                ]
            };
            for (input, expected) in single_step {
                match charset.encode(&input) {
                    crate::EncodeResult::Chunk(chunk, len) => {
                        assert_eq!(usize::from(len), input.len(), "{name}: {input:?}");
                        assert_eq!(chunk.as_slice(), &expected[..], "{name}: {input:?}");
                    }
                    other => panic!("{name}: unexpected {other:?} for {input:?}"),
                }
            }

            let mut decoded = bytedata::SharedStrBuilder::new();
            let result = charset.decode_into(&[byte], &mut decoded);
            assert_eq!(
                result,
                ExhaustiveDecodeResult::Decoded((1, text.len() as u32)),
                "{name}: {byte:02X}"
            );
            assert_eq!(decoded.as_str(), text, "{name}: {byte:02X}");
        }
    }
}

#[test]
fn empty_input() {
    for (name, charset, _) in charsets() {
        let mut chars = bytedata::SharedStrBuilder::new();
        assert_eq!(
            charset.decode_into(&[], &mut chars),
            ExhaustiveDecodeResult::Empty,
            "{name}"
        );
        let mut bytes = bytedata::SharedBytesBuilder::new();
        assert_eq!(
            charset.encode_into("", &mut bytes),
            ExhaustiveEncodeResult::Empty,
            "{name}"
        );
        assert!(chars.is_empty() && bytes.is_empty(), "{name}");
        let mut string = String::new();
        assert_eq!(
            charset.decode_into_string(&[], &mut string),
            ExhaustiveDecodeResult::Empty,
            "{name}"
        );
        let mut vec = Vec::new();
        assert_eq!(
            charset.encode_into_vec("", &mut vec),
            ExhaustiveEncodeResult::Empty,
            "{name}"
        );
        assert!(string.is_empty() && vec.is_empty(), "{name}");
    }
}

#[test]
fn utf16_slice_and_vec_apis() {
    use crate::{CharsetEndian, Utf16Encoding};
    let text = "a€🐷b";
    let expected: Vec<u16> = text.encode_utf16().collect();

    // the vector is appended to
    let mut vec = alloc::vec![0x1234_u16];
    assert_eq!(
        Utf16Encoding::encode_native_into_vec(text, &mut vec),
        ExhaustiveEncodeResult::Encoded(text.len())
    );
    assert_eq!(vec[0], 0x1234);
    assert_eq!(&vec[1..], expected.as_slice());

    // slices only get whole characters
    for len in 0..=expected.len() {
        let mut slice = alloc::vec![0_u16; len];
        let result = Utf16Encoding::encode_native_into_slice(text, &mut slice);
        let fits = text
            .char_indices()
            .map(|(at, ch)| {
                (
                    at + ch.len_utf8(),
                    text[..at].encode_utf16().count() + ch.len_utf16(),
                )
            })
            .take_while(|&(_, units)| units <= len)
            .last();
        match fits {
            None => assert_eq!(result, ExhaustiveEncodeResult::Overflow, "len {len}"),
            Some((consumed, units)) => {
                assert_eq!(
                    result,
                    ExhaustiveEncodeResult::Encoded((consumed, units)),
                    "len {len}"
                );
                assert_eq!(&slice[..units], &expected[..units], "len {len}");
            }
        }
    }
    let mut big = [0_u8; 16];
    let result = Utf16Encoding::new(CharsetEndian::Big).encode_into_slice_u8("a€", &mut big);
    assert_eq!(result, ExhaustiveEncodeResult::Encoded((4, 4)));
    assert_eq!(&big[..4], &[0x00, 0x61, 0x20, 0xAC]);

    // decoding stops at a lone surrogate
    let mut chars = bytedata::SharedStrBuilder::new();
    let units = [0x61, 0xDC00, 0x62];
    assert_eq!(
        Utf16Encoding::decode_native_into(&units, &mut chars),
        ExhaustiveDecodeResult::Decoded(1)
    );
    assert_eq!(
        Utf16Encoding::decode_native_into(&units[1..], &mut chars),
        ExhaustiveDecodeResult::InvalidChar(0xDC00, 1)
    );
    assert_eq!(
        Utf16Encoding::decode_native_into(&[0xD800], &mut chars),
        ExhaustiveDecodeResult::Incomplete
    );
    assert_eq!(chars.as_str(), "a");
}

/// How a stream ended.
#[cfg(feature = "std")]
#[derive(Debug, PartialEq, Eq)]
enum StreamEnd {
    /// `iter_next` returned `None`: the stream ended with bytes that could not be decoded.
    None,
    /// `iter_next` returned an error, which is also how the end of the stream is signalled.
    Err(&'static str),
}

/// Collect everything a stream produces for the given chunks.
#[cfg(feature = "std")]
fn stream<C: CharsetDecoding>(
    charset: C,
    chunks: &[&[u8]],
    invalid: crate::DecodeInvalid,
) -> (String, StreamEnd) {
    let source = chunks
        .iter()
        .map(|chunk| bytedata::ByteData::from_borrowed(chunk));
    let mut stream = crate::DecodeStream::new(charset, source).with_invalid(invalid);
    let mut out = String::new();
    for _ in 0..100_000 {
        match stream.iter_next() {
            Some(Ok(text)) => out.push_str(text.as_str()),
            Some(Err(err)) => return (out, StreamEnd::Err(err)),
            None => return (out, StreamEnd::None),
        }
    }
    panic!("the stream does not end");
}

/// A charset trait object usable where a `CharsetDecoding` value is needed.
#[cfg(feature = "std")]
#[derive(Clone, Copy)]
struct Dyn(&'static dyn Codec);

#[cfg(feature = "std")]
impl crate::Charset for Dyn {
    const CHARSET_NAME: &'static str = "test";

    fn size_hint(&self) -> (u16, u16) {
        crate::CharsetRef::size_hint(self.0)
    }
}

#[cfg(feature = "std")]
impl CharsetDecoding for Dyn {
    fn decode(&self, bytes: &[u8]) -> crate::DecodeResult {
        self.0.decode(bytes)
    }

    fn decode_into(
        &self,
        bytes: &[u8],
        chars: &mut bytedata::SharedStrBuilder,
    ) -> ExhaustiveDecodeResult<(u32, u32)> {
        self.0.decode_into(bytes, chars)
    }
}

/// The error `iter_next` uses to signal the end of the stream.
#[cfg(feature = "std")]
const END_OF_STREAM: StreamEnd = StreamEnd::Err("got to end of stream while decoding characters");

#[cfg(feature = "std")]
#[test]
fn decode_stream_end_signals() {
    use crate::DecodeInvalid::Replace;
    // the end of the stream is an error, by design
    assert_eq!(
        stream(crate::UTF8, &[b"abc \xC3\xA5 def"], Replace),
        (String::from("abc å def"), END_OF_STREAM)
    );
    assert_eq!(
        stream(crate::UTF8, &[], Replace),
        (String::new(), END_OF_STREAM)
    );
    // bytes of an incomplete character left at the end give `None`
    assert_eq!(
        stream(crate::UTF8, &[b"abc \xC3"], Replace),
        (String::from("abc "), StreamEnd::None)
    );
    assert_eq!(
        stream(crate::UTF16_LE, &[b"a\0b"], Replace),
        (String::from("a"), StreamEnd::None)
    );
}

/// Charsets to stream, with text they can encode.
#[cfg(feature = "std")]
fn stream_cases() -> Vec<(&'static str, &'static dyn Codec, &'static str)> {
    let mut out: Vec<(&'static str, &'static dyn Codec, &'static str)> = alloc::vec![
        ("utf-8", &crate::UTF8, "ab å€日本語🐷 cd \u{10FFFF}"),
        ("utf-16le", &crate::UTF16_LE, "ab å€日本語🐷 cd \u{10FFFF}"),
        ("utf-16be", &crate::UTF16_BE, "ab å€日本語🐷 cd \u{10FFFF}"),
    ];
    #[cfg(feature = "java")]
    out.push((
        "mutf-8",
        &crate::multi_byte::JAVA_MUTF_8,
        "ab\0å€日本語🐷 cd \u{10FFFF}",
    ));
    #[cfg(feature = "windows-1252")]
    out.push((
        "windows-1252",
        &crate::windows::WINDOWS_1252,
        "Räksmörgås € ‰ œ",
    ));
    #[cfg(feature = "gb18030")]
    out.push((
        "gb18030",
        &crate::multi_byte::GB18030,
        "ab 日本語中文 cd € 🐷",
    ));
    #[cfg(feature = "gbk")]
    out.push(("gbk", &crate::multi_byte::GBK, "ab 日本語中文 cd €"));
    #[cfg(feature = "big5")]
    out.push(("big5", &crate::multi_byte::BIG5, "ab 中文字 cd"));
    #[cfg(feature = "euc-kr")]
    out.push(("euc-kr", &crate::multi_byte::EUC_KR, "ab 한국어 cd"));
    #[cfg(feature = "shift_jis")]
    out.push(("shift_jis", &crate::multi_byte::SHIFT_JIS, "ab 日本語ｶﾅ cd"));
    #[cfg(feature = "euc-jp")]
    out.push(("euc-jp", &crate::multi_byte::EUC_JP, "ab 日本語ｶﾅ cd"));
    #[cfg(feature = "ibm866")]
    out.push(("ibm866", &crate::single_byte::IBM866, "Съешь же ещё ░▒▓"));
    out
}

/// Decoding through a stream gives the same text however the input is split into chunks.
#[cfg(feature = "std")]
#[test]
fn decode_stream_joins_split_characters() {
    let mut rng = Rng(0x5713_EA11_0000_0001);
    for (name, charset, text) in stream_cases() {
        let mut encoded = bytedata::SharedBytesBuilder::new();
        let result = charset.encode_into(text, &mut encoded);
        assert!(
            matches!(result, ExhaustiveEncodeResult::Encoded((len, _)) if len as usize == text.len()),
            "{name}"
        );
        let encoded = encoded.as_ref().to_vec();
        let expected = (String::from(text), END_OF_STREAM);
        // every way of splitting in two
        for at in 0..=encoded.len() {
            let (first, second) = encoded.split_at(at);
            assert_eq!(
                stream(Dyn(charset), &[first, second], crate::DecodeInvalid::Error),
                expected,
                "{name} split at {at}"
            );
        }
        // random splits into many, possibly empty, chunks
        for _ in 0..300 {
            let mut chunks = Vec::new();
            let mut rest = &encoded[..];
            while !rest.is_empty() {
                let (chunk, tail) = rest.split_at(rng.below(rest.len().min(5) + 1));
                chunks.push(chunk);
                rest = tail;
            }
            assert_eq!(
                stream(Dyn(charset), &chunks, crate::DecodeInvalid::Error),
                expected,
                "{name} {chunks:02X?}"
            );
        }
    }
    // invalid bytes next to a split are still replaced
    let (text, end) = stream(
        crate::UTF8,
        &[b"a\xFF\xC3", b"\xA5\xFFb"],
        crate::DecodeInvalid::Replace,
    );
    assert_eq!((text.as_str(), end), ("a\u{FFFD}å\u{FFFD}b", END_OF_STREAM));
}

/// A reader that returns at most `step` bytes per read.
#[cfg(feature = "std")]
struct Trickle<'a> {
    data: &'a [u8],
    step: usize,
}

#[cfg(feature = "std")]
impl std::io::Read for Trickle<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let len = self.step.min(buf.len()).min(self.data.len());
        buf[..len].copy_from_slice(&self.data[..len]);
        self.data = &self.data[len..];
        Ok(len)
    }
}

/// The `std::io::Read` side of a stream joins split characters as well.
#[cfg(feature = "std")]
#[test]
fn decode_stream_read_joins_split_characters() {
    use crate::DecodeStreamRead;
    for (name, charset, text) in stream_cases() {
        let mut encoded = bytedata::SharedBytesBuilder::new();
        let _ = charset.encode_into(text, &mut encoded);
        let encoded = encoded.as_ref().to_vec();
        for step in 1..8 {
            for buf_len in [4, 7, 13, 64] {
                let source = Trickle {
                    data: &encoded,
                    step,
                };
                let mut stream = crate::DecodeStream::new(Dyn(charset), source)
                    .with_invalid(crate::DecodeInvalid::Error);
                let mut buf = alloc::vec![0_u8; buf_len];
                let mut out = String::new();
                for _ in 0..100_000 {
                    let read =
                        DecodeStreamRead::read(&mut stream, &mut buf).unwrap_or_else(|err| {
                            panic!("{name} step {step} buf {buf_len}: {err} after {out:?}")
                        });
                    if read.is_empty() {
                        break;
                    }
                    out.push_str(read);
                }
                assert_eq!(out, text, "{name} step {step} buf {buf_len}");
            }
        }
    }
}

/// With `DecodeInvalid::Error` the text before an invalid character is returned before the error.
#[cfg(all(feature = "std", feature = "iso-8859-3"))]
#[test]
fn decode_stream_error_after_pending_text() {
    // `A5` is not mapped in ISO-8859-3
    let source = core::iter::once(bytedata::ByteData::from_borrowed(b"ab\xE9\xE9\xA5cd"));
    let mut stream = crate::DecodeStream::new(crate::iso_8859::ISO_8859_3, source)
        .with_invalid(crate::DecodeInvalid::Error);
    let mut text = String::new();
    let error = loop {
        match stream.iter_next() {
            Some(Ok(chunk)) => text.push_str(chunk.as_str()),
            Some(Err(err)) => break err,
            None => panic!("no error"),
        }
    };
    assert_eq!(text, "abéé");
    assert_eq!(error, "invalid character");
}

/// Large inputs are decoded in large pieces.
#[cfg(all(feature = "std", feature = "windows-1251"))]
#[test]
fn decode_stream_returns_large_pieces() {
    let text = "Съешь же ещё этих мягких французских булок. ".repeat(4_000);
    let mut encoded = bytedata::SharedBytesBuilder::new();
    let _ = crate::windows::WINDOWS_1251.encode_into(&text, &mut encoded);
    let encoded = encoded.as_ref().to_vec();
    let source = encoded
        .chunks(10_000)
        .map(bytedata::ByteData::from_borrowed);
    let mut stream = crate::DecodeStream::new(crate::windows::WINDOWS_1251, source);
    let mut decoded = String::new();
    let mut pieces = 0;
    while let Some(Ok(chunk)) = stream.iter_next() {
        decoded.push_str(chunk.as_str());
        pieces += 1;
    }
    assert_eq!(decoded, text);
    assert!(pieces < encoded.len() / 5_000, "{pieces} pieces");

    let mut reader = crate::DecodeStream::new(crate::windows::WINDOWS_1251, encoded.as_slice());
    let mut buf = alloc::vec![0; 64 * 1024];
    let mut decoded = String::new();
    let mut reads = 0;
    loop {
        let read = crate::DecodeStreamRead::read(&mut reader, &mut buf).unwrap();
        if read.is_empty() {
            break;
        }
        decoded.push_str(read);
        reads += 1;
    }
    assert_eq!(decoded, text);
    assert!(reads < encoded.len() / 5_000, "{reads} reads");
}

/// Big5 sequences that decode into two characters are decoded by streams, also when split.
#[cfg(all(feature = "std", feature = "big5"))]
#[test]
fn decode_stream_big5_pairs() {
    let bytes = b"a\x88\x62\x88\xA5\xA4\xA4b";
    let text = "a\u{CA}\u{304}\u{EA}\u{30C}中b";
    for split in 0..=bytes.len() {
        let (first, second) = bytes.split_at(split);
        assert_eq!(
            stream(
                crate::multi_byte::BIG5,
                &[first, second],
                crate::DecodeInvalid::Error
            ),
            (String::from(text), END_OF_STREAM),
            "split at {split}"
        );
        for buf_len in [4, 5, 7, 64] {
            let mut reader = crate::DecodeStream::new(
                crate::multi_byte::BIG5,
                Trickle {
                    data: bytes,
                    step: split.max(1),
                },
            )
            .with_invalid(crate::DecodeInvalid::Error);
            let mut buf = alloc::vec![0; buf_len];
            let mut decoded = String::new();
            loop {
                let read = crate::DecodeStreamRead::read(&mut reader, &mut buf).unwrap();
                if read.is_empty() {
                    break;
                }
                decoded.push_str(read);
            }
            assert_eq!(decoded, text, "split at {split}, buffer {buf_len}");
        }
    }
}

/// Inputs larger than the reservation steps of the bulk loops give the same results for every output buffer.
#[test]
fn large_inputs_into_std_buffers() {
    let mut rng = Rng(0x1A26_E000_0000_0001);
    let mut text = String::new();
    while text.len() < 3 << 20 {
        text.push_str(&rng.text());
    }
    for (name, charset, _) in charsets() {
        let mut builder = bytedata::SharedBytesBuilder::new();
        let encoded = charset.encode_into(&text, &mut builder);
        let mut vec = Vec::new();
        assert_eq!(charset.encode_into_vec(&text, &mut vec), encoded, "{name}");
        assert_eq!(vec.as_slice(), builder.as_ref(), "{name}");
        #[cfg(feature = "bytes_1")]
        {
            let mut buf = bytes_1::BytesMut::new();
            assert_eq!(
                charset.encode_into_bytes(&text, &mut buf),
                encoded,
                "{name}"
            );
            assert_eq!(&buf[..], builder.as_ref(), "{name}");
        }

        let mut chars = bytedata::SharedStrBuilder::new();
        let decoded = charset.decode_into(&vec, &mut chars);
        let mut string = String::new();
        assert_eq!(
            charset.decode_into_string(&vec, &mut string),
            decoded,
            "{name}"
        );
        assert_eq!(string.as_str(), chars.as_str(), "{name}");
    }
}
