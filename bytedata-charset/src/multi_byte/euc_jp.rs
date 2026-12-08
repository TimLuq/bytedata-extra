#![allow(
    clippy::inline_always,
    clippy::missing_asserts_for_indexing,
    clippy::integer_division,
    clippy::default_numeric_fallback,
    clippy::cast_possible_truncation,
    reason = "small inlined lookups with checked bounds"
)]

use super::jis::{JIS0208_CP, JIS0212_CP};
use super::table::Decoded;

/// The number of trail bytes of each lead byte.
const TRAILS: usize = 94;

/// EUC-JP encoding. A legacy encoding for Japanese.
///
/// This is the EUC-JP encoding of the [WHATWG Encoding Standard](https://encoding.spec.whatwg.org/#euc-jp):
/// JIS X 0208 characters are two bytes, half-width katakana are `0x8E` followed by one byte,
/// and JIS X 0212 characters are `0x8F` followed by two bytes.
/// JIS X 0212 is only decoded, never encoded.
/// Use [`UTF-8`] or [`UTF-16`] instead if possible.
///
/// [`UTF-8`]: crate::Utf8Encoding
/// [`UTF-16`]: crate::Utf16Encoding
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[non_exhaustive]
#[repr(transparent)]
#[cfg_attr(docsrs, doc(cfg(feature = "euc-jp")))]
pub struct EucJpEncoding;

/// EUC-JP encoding.
#[cfg_attr(docsrs, doc(cfg(feature = "euc-jp")))]
pub static EUC_JP: EucJpEncoding = EucJpEncoding::new();

impl EucJpEncoding {
    /// Create a new EUC-JP encoding instance.
    #[inline]
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Decode the start of an EUC-JP byte sequence.
    #[inline]
    #[must_use]
    pub const fn decode_const(&self, bytes: &[u8]) -> crate::DecodeResult {
        if bytes.is_empty() {
            return crate::DecodeResult::Empty;
        }
        let ascii = crate::ascii7::ascii_prefix_len_const(bytes);
        if ascii != 0 {
            return crate::DecodeResult::Utf8(ascii as u64);
        }
        decode_char(bytes).to_result()
    }

    super::table::encode_by_chars!();

    /// Detect if the given bytes are EUC-JP encoded.
    #[inline]
    #[must_use]
    pub const fn detect_const(bytes: &[u8]) -> crate::detect::DetectionResult {
        if bytes.is_empty() {
            return crate::detect::DetectionResult::Incomplete;
        }
        detect_const_inner(bytes)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "euc-jp")))]
impl crate::Charset for EucJpEncoding {
    const CHARSET_NAME: &'static str = "euc-jp";

    #[inline]
    fn size_hint(&self) -> (u16, u16) {
        (1, 3)
    }

    #[inline]
    fn charset_alias(&self) -> &[&'static str] {
        &[
            // IANA
            Self::CHARSET_NAME,
            "cseucpkdfmtjapanese",
            "extended_unix_code_packed_format_for_japanese",
            // other
            "x-euc-jp",
        ]
    }
}

super::table::impl_charset!(EucJpEncoding, "euc-jp");

/// Whether `byte` is a byte of a JIS X 0208 or JIS X 0212 character.
#[inline(always)]
const fn is_jis_byte(byte: u8) -> bool {
    byte >= 0xA1 && byte <= 0xFE
}

/// The pointer of the two bytes of a JIS character.
#[inline(always)]
const fn pointer(lead: u8, trail: u8) -> usize {
    (lead as usize - 0xA1) * TRAILS + trail as usize - 0xA1
}

/// Decode the non-ASCII character at the start of `bytes`.
#[inline]
const fn decode_char(bytes: &[u8]) -> Decoded {
    let lead = bytes[0];
    if lead != 0x8E && lead != 0x8F && !is_jis_byte(lead) {
        return Decoded::invalid(bytes, 1);
    }
    if bytes.len() < 2 {
        return Decoded::Incomplete;
    }
    let second = bytes[1];
    match lead {
        0x8E => {
            if second >= 0xA1 && second <= 0xDF {
                // SAFETY: half-width katakana, U+FF61 to U+FF9F.
                let ch = unsafe { char::from_u32_unchecked(0xFF61 - 0xA1 + second as u32) };
                return Decoded::Char(ch, 2);
            }
        }
        0x8F => {
            if is_jis_byte(second) {
                if bytes.len() < 3 {
                    return Decoded::Incomplete;
                }
                let third = bytes[2];
                if is_jis_byte(third) {
                    let pointer = pointer(second, third);
                    if pointer < JIS0212_CP.len()
                        && let Some(decoded) = Decoded::from_index(JIS0212_CP[pointer], 3)
                    {
                        return decoded;
                    }
                }
                // an ASCII third byte is decoded on its own
                return Decoded::invalid(bytes, if third < 0x80 { 2 } else { 3 });
            }
        }
        _ => {
            if is_jis_byte(second) {
                let pointer = pointer(lead, second);
                if pointer < JIS0208_CP.len()
                    && let Some(decoded) = Decoded::from_index(JIS0208_CP[pointer], 2)
                {
                    return decoded;
                }
            }
        }
    }
    // an ASCII second byte is decoded on its own
    Decoded::invalid(bytes, if second < 0x80 { 1 } else { 2 })
}

super::table::detect_by_decoding!();

/// Encode a non-ASCII code point.
#[inline(always)]
const fn encode_char(cp: u32) -> super::bulk::Encoded {
    let cp = match cp {
        0xA5 => return ([0x5C, 0, 0, 0], 1),
        0x203E => return ([0x7E, 0, 0, 0], 1),
        0xFF61..=0xFF9F => return ([0x8E, (cp - 0xFF61 + 0xA1) as u8, 0, 0], 2),
        0x2212 => 0xFF0D,
        _ => cp,
    };
    match super::jis::ENCODE.pointer(cp) {
        // the first pointer of every code point is below 94 * 94, so the bytes stay within 0xA1..=0xFE
        Some(pointer) => (
            [
                (pointer / TRAILS) as u8 + 0xA1,
                (pointer % TRAILS) as u8 + 0xA1,
                0,
                0,
            ],
            2,
        ),
        None => ([0; 4], 0),
    }
}

#[cfg(feature = "alloc")]
#[expect(
    clippy::multiple_inherent_impl,
    reason = "the generic bulk implementations"
)]
impl EucJpEncoding {
    /// The bulk decoder for any output buffer.
    fn decode_into_out<O: crate::out_buf::StrOut + ?Sized>(
        self,
        bytes: &[u8],
        chars: &mut O,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        // 2 bytes decode into at most 3 bytes of UTF-8, and 3 bytes into at most 3
        super::bulk::decode_into(
            bytes,
            chars,
            2,
            |bytes| decode_char(bytes).to_step(),
            |bytes| self.decode_const(bytes),
        )
    }

    /// The bulk encoder for any output buffer.
    fn encode_into_out<O: crate::out_buf::BytesOut + ?Sized>(
        self,
        chars: &str,
        bytes: &mut O,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        // non-ASCII characters are at least 2 bytes of UTF-8 and encode into at most 2 bytes
        super::bulk::encode_into(chars, bytes, 1, encode_char, |chars| {
            self.encode_const(chars)
        })
    }
}
