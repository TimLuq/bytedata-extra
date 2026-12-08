#![allow(
    clippy::inline_always,
    clippy::missing_asserts_for_indexing,
    clippy::integer_division,
    clippy::default_numeric_fallback,
    clippy::cast_possible_truncation,
    clippy::large_stack_arrays,
    reason = "const table construction and small inlined lookups with checked bounds"
)]

mod euc_kr_cp;

#[cfg(test)]
mod tests;

use super::table::{Decoded, EncodeTable};
use euc_kr_cp::EUC_KR_CP;

/// The number of trail bytes of each lead byte.
const TRAILS: usize = 190;

/// EUC-KR encoding. A legacy encoding for Korean.
///
/// This is the EUC-KR encoding of the [WHATWG Encoding Standard](https://encoding.spec.whatwg.org/#euc-kr),
/// which is a superset of the original EUC-KR (also known as Unified Hangul Code or windows-949).
/// Use [`UTF-8`] or [`UTF-16`] instead if possible.
///
/// [`UTF-8`]: crate::Utf8Encoding
/// [`UTF-16`]: crate::Utf16Encoding
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[non_exhaustive]
#[repr(transparent)]
#[cfg_attr(docsrs, doc(cfg(feature = "euc-kr")))]
pub struct EucKrEncoding;

/// EUC-KR encoding.
#[cfg_attr(docsrs, doc(cfg(feature = "euc-kr")))]
pub static EUC_KR: EucKrEncoding = EucKrEncoding::new();

impl EucKrEncoding {
    /// Create a new EUC-KR encoding instance.
    #[inline]
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Decode the start of an EUC-KR byte sequence.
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

    /// Detect if the given bytes are EUC-KR encoded.
    #[inline]
    #[must_use]
    pub const fn detect_const(bytes: &[u8]) -> crate::detect::DetectionResult {
        if bytes.is_empty() {
            return crate::detect::DetectionResult::Incomplete;
        }
        detect_const_inner(bytes)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "euc-kr")))]
impl crate::Charset for EucKrEncoding {
    const CHARSET_NAME: &'static str = "euc-kr";

    #[inline]
    fn size_hint(&self) -> (u16, u16) {
        (1, 2)
    }

    #[inline]
    fn charset_alias(&self) -> &[&'static str] {
        &[
            // IANA
            Self::CHARSET_NAME,
            "cseuckr",
            "ks_c_5601-1987",
            "iso-ir-149",
            "ks_c_5601-1989",
            "ksc_5601",
            "korean",
            "csksc56011987",
            // code pages
            "windows-949",
            // other
            "ksc5601",
        ]
    }
}

super::table::impl_charset!(EucKrEncoding, "euc-kr");

/// Decode the non-ASCII character at the start of `bytes`.
#[inline]
const fn decode_char(bytes: &[u8]) -> Decoded {
    let lead = bytes[0];
    if lead < 0x81 || lead == 0xFF {
        return Decoded::invalid(bytes, 1);
    }
    if bytes.len() < 2 {
        return Decoded::Incomplete;
    }
    let trail = bytes[1];
    if trail >= 0x41 && trail != 0xFF {
        let pointer = (lead as usize - 0x81) * TRAILS + (trail as usize - 0x41);
        if pointer < EUC_KR_CP.len()
            && let Some(decoded) = Decoded::from_index(EUC_KR_CP[pointer], 2)
        {
            return decoded;
        }
    }
    // an ASCII trail byte is decoded on its own
    Decoded::invalid(bytes, if trail < 0x80 { 1 } else { 2 })
}

super::table::detect_by_decoding!();

/// The number of blocks of [`ENCODE`].
const BLOCKS: usize = super::table::block_count(&EUC_KR_CP, EUC_KR_CP.len());

/// The table from code points to pointers.
static ENCODE: EncodeTable<BLOCKS> = EncodeTable::new(&EUC_KR_CP, EUC_KR_CP.len());

/// Encode a non-ASCII code point.
#[inline(always)]
const fn encode_char(cp: u32) -> super::bulk::Encoded {
    match ENCODE.pointer(cp) {
        Some(pointer) => (
            [
                (pointer / TRAILS) as u8 + 0x81,
                (pointer % TRAILS) as u8 + 0x41,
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
impl EucKrEncoding {
    /// The bulk decoder for any output buffer.
    fn decode_into_out<O: crate::out_buf::StrOut + ?Sized>(
        self,
        bytes: &[u8],
        chars: &mut O,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        // 2 bytes decode into at most 3 bytes of UTF-8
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
        // non-ASCII characters are at least 2 bytes of UTF-8 and encode into 2 bytes
        super::bulk::encode_into(chars, bytes, 1, encode_char, |chars| {
            self.encode_const(chars)
        })
    }
}
