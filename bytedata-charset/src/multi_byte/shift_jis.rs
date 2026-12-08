#![allow(
    clippy::inline_always,
    clippy::missing_asserts_for_indexing,
    clippy::integer_division,
    clippy::default_numeric_fallback,
    clippy::cast_possible_truncation,
    reason = "small inlined lookups with checked bounds"
)]

use super::jis::JIS0208_CP;
use super::table::Decoded;

/// The number of trail bytes of each lead byte.
const TRAILS: usize = 188;

/// The first pointer that decodes into the private use area (U+E000 and on), which the index does not hold.
const FIRST_PRIVATE_POINTER: usize = 8836;
/// The last pointer that decodes into the private use area.
const LAST_PRIVATE_POINTER: usize = 10715;

/// `Shift_JIS` encoding. A legacy encoding for Japanese.
///
/// This is the `Shift_JIS` encoding of the [WHATWG Encoding Standard](https://encoding.spec.whatwg.org/#shift_jis),
/// which matches windows-31j (code page 932): ASCII is kept as is (`0x5C` is `\` and `0x7E` is `~`),
/// and the NEC and IBM extensions are included.
/// Use [`UTF-8`] or [`UTF-16`] instead if possible.
///
/// [`UTF-8`]: crate::Utf8Encoding
/// [`UTF-16`]: crate::Utf16Encoding
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[non_exhaustive]
#[repr(transparent)]
#[cfg_attr(docsrs, doc(cfg(feature = "shift_jis")))]
pub struct ShiftJisEncoding;

/// `Shift_JIS` encoding.
#[cfg_attr(docsrs, doc(cfg(feature = "shift_jis")))]
pub static SHIFT_JIS: ShiftJisEncoding = ShiftJisEncoding::new();

impl ShiftJisEncoding {
    /// Create a new `Shift_JIS` encoding instance.
    #[inline]
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Decode the start of a `Shift_JIS` byte sequence.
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

    /// Detect if the given bytes are `Shift_JIS` encoded.
    #[inline]
    #[must_use]
    pub const fn detect_const(bytes: &[u8]) -> crate::detect::DetectionResult {
        if bytes.is_empty() {
            return crate::detect::DetectionResult::Incomplete;
        }
        detect_const_inner(bytes)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "shift_jis")))]
impl crate::Charset for ShiftJisEncoding {
    const CHARSET_NAME: &'static str = "shift_jis";

    #[inline]
    fn size_hint(&self) -> (u16, u16) {
        (1, 2)
    }

    #[inline]
    fn charset_alias(&self) -> &[&'static str] {
        &[
            // IANA
            Self::CHARSET_NAME,
            "ms_kanji",
            "csshiftjis",
            "windows-31j",
            // code pages
            "ms932",
            // other
            "shift-jis",
            "sjis",
            "x-sjis",
        ]
    }
}

super::table::impl_charset!(ShiftJisEncoding, "shift_jis");

/// Decode the non-ASCII character at the start of `bytes`.
#[inline]
const fn decode_char(bytes: &[u8]) -> Decoded {
    let lead = bytes[0];
    match lead {
        0x80 => return Decoded::Char('\u{80}', 1),
        0xA1..=0xDF => {
            // SAFETY: half-width katakana, U+FF61 to U+FF9F.
            let ch = unsafe { char::from_u32_unchecked(0xFF61 - 0xA1 + lead as u32) };
            return Decoded::Char(ch, 1);
        }
        0x81..=0x9F | 0xE0..=0xFC => {}
        _ => return Decoded::invalid(bytes, 1),
    }
    if bytes.len() < 2 {
        return Decoded::Incomplete;
    }
    let trail = bytes[1];
    if matches!(trail, 0x40..=0x7E | 0x80..=0xFC) {
        let lead_offset = if lead < 0xA0 { 0x81 } else { 0xC1 };
        let offset = if trail < 0x7F { 0x40 } else { 0x41 };
        let pointer = (lead as usize - lead_offset) * TRAILS + trail as usize - offset;
        if pointer >= FIRST_PRIVATE_POINTER && pointer <= LAST_PRIVATE_POINTER {
            // SAFETY: U+E000 to U+E757, in the private use area.
            let ch = unsafe {
                char::from_u32_unchecked((0xE000 - FIRST_PRIVATE_POINTER + pointer) as u32)
            };
            return Decoded::Char(ch, 2);
        }
        if pointer < JIS0208_CP.len()
            && let Some(decoded) = Decoded::from_index(JIS0208_CP[pointer], 2)
        {
            return decoded;
        }
    }
    // an ASCII trail byte is decoded on its own
    Decoded::invalid(bytes, if trail < 0x80 { 1 } else { 2 })
}

super::table::detect_by_decoding!();

/// Encode a non-ASCII code point.
#[inline(always)]
const fn encode_char(cp: u32) -> super::bulk::Encoded {
    let cp = match cp {
        0x80 => return ([0x80, 0, 0, 0], 1),
        0xA5 => return ([0x5C, 0, 0, 0], 1),
        0x203E => return ([0x7E, 0, 0, 0], 1),
        0xFF61..=0xFF9F => return ([(cp - 0xFF61 + 0xA1) as u8, 0, 0, 0], 1),
        0x2212 => 0xFF0D,
        _ => cp,
    };
    match super::jis::sjis_pointer(cp) {
        Some(pointer) => {
            let lead = pointer / TRAILS;
            let lead_offset = if lead < 0x1F { 0x81 } else { 0xC1 };
            let trail = pointer % TRAILS;
            let offset = if trail < 0x3F { 0x40 } else { 0x41 };
            (
                [(lead + lead_offset) as u8, (trail + offset) as u8, 0, 0],
                2,
            )
        }
        None => ([0; 4], 0),
    }
}

#[cfg(feature = "alloc")]
#[expect(
    clippy::multiple_inherent_impl,
    reason = "the generic bulk implementations"
)]
impl ShiftJisEncoding {
    /// The bulk decoder for any output buffer.
    fn decode_into_out<O: crate::out_buf::StrOut + ?Sized>(
        self,
        bytes: &[u8],
        chars: &mut O,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        // a single byte decodes into up to 3 bytes of UTF-8 (half-width katakana)
        super::bulk::decode_into(
            bytes,
            chars,
            3,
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
