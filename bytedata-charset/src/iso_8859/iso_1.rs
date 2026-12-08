use crate::ascii7_compat::AsciiCompatible;

/// A mapper from bytes over 128 to the corresponding unicode character.
static ENCODER: AsciiCompatible = AsciiCompatible::new(
    <Iso8859_1 as crate::Charset>::CHARSET_NAME,
    &super::ISO_8859_1_CHARSET,
);

/// An encoding for ISO-8859-1.
#[cfg_attr(docsrs, doc(cfg(feature = "iso-8859-1")))]
pub static ISO_8859_1: Iso8859_1 = Iso8859_1::new();

/// An encoding for ISO-8859-1.
/// If possible use [`UTF-8`] instead.
///
/// [`UTF-8`]: crate::Utf8Encoding
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(clippy::exhaustive_structs)]
#[cfg_attr(docsrs, doc(cfg(feature = "iso-8859-1")))]
pub struct Iso8859_1;

impl Iso8859_1 {
    /// Create a new ISO-8859-1 encoding instance.
    #[inline]
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Decode characters from the given bytes.
    #[must_use]
    #[inline]
    pub const fn decode_const(&self, bytes: &[u8]) -> crate::DecodeResult {
        if bytes.is_empty() {
            return crate::DecodeResult::Empty;
        }
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] < 128 {
                i += 1;
                continue;
            }
            break;
        }
        if i != 0 {
            return crate::DecodeResult::Utf8(i as u64);
        }
        let chr = bytes[0] as char;
        crate::DecodeResult::Char(chr, 1)
    }

    /// Decode characters from the given bytes.
    #[inline]
    #[must_use]
    pub fn decode(&self, bytes: &[u8]) -> crate::DecodeResult {
        if bytes.is_empty() {
            return crate::DecodeResult::Empty;
        }
        let ascii_len = crate::ascii7::ascii_prefix_len(bytes);
        if ascii_len != 0 {
            return crate::DecodeResult::Utf8(ascii_len as u64);
        }
        crate::DecodeResult::Char(bytes[0] as char, 1)
    }

    /// Encode characters from the given bytes.
    #[inline]
    #[must_use]
    pub const fn encode_const(&self, chars: &str) -> crate::EncodeResult {
        ENCODER.encode_const(chars)
    }

    /// Encode characters from the given bytes.
    #[inline]
    #[must_use]
    pub fn encode(&self, chars: &str) -> crate::EncodeResult {
        ENCODER.encode(chars)
    }

    /// Get the generic ASCII-compatible charset encoder for this charset.
    #[must_use]
    #[inline]
    pub const fn ascii_compat(&self) -> &'static AsciiCompatible {
        &ENCODER
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "iso-8859-1")))]
impl core::default::Default for Iso8859_1 {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "iso-8859-1")))]
impl crate::Charset for Iso8859_1 {
    const CHARSET_NAME: &'static str = "iso-8859-1";

    #[inline]
    fn size_hint(&self) -> (u16, u16) {
        (1, 1)
    }

    #[inline]
    fn charset_alias(&self) -> &[&'static str] {
        &[
            // IANA
            Self::CHARSET_NAME,
            "iso-ir-100",
            "iso_8859-1",
            "csisolatin1",
            "latin1",
            "l1",
            "iso_8859-1:1987",
            // code pages
            "cp819",
            "ibm819",
            "cp28591",
            "windows-28591",
        ]
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "iso-8859-1")))]
impl crate::CharsetDecoding for Iso8859_1 {
    #[inline]
    fn decode(&self, bytes: &[u8]) -> crate::DecodeResult {
        Self::decode(self, bytes)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn decode_into(
        &self,
        bytes: &[u8],
        chars: &mut bytedata::SharedStrBuilder,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        ENCODER.decode_into(bytes, chars)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn decode_into_string(
        &self,
        bytes: &[u8],
        chars: &mut alloc::string::String,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        crate::CharsetDecoding::decode_into_string(&ENCODER, bytes, chars)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "iso-8859-1")))]
impl crate::CharsetEncoding for Iso8859_1 {
    #[inline]
    fn encode(&self, chars: &str) -> crate::EncodeResult {
        Self::encode(self, chars)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn encode_into(
        &self,
        chars: &str,
        bytes: &mut bytedata::SharedBytesBuilder,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        ENCODER.encode_into(chars, bytes)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn encode_into_vec(
        &self,
        chars: &str,
        bytes: &mut alloc::vec::Vec<u8>,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        crate::CharsetEncoding::encode_into_vec(&ENCODER, chars, bytes)
    }

    #[cfg(feature = "bytes_1")]
    #[inline]
    fn encode_into_bytes(
        &self,
        chars: &str,
        bytes: &mut bytes_1::BytesMut,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        crate::CharsetEncoding::encode_into_bytes(&ENCODER, chars, bytes)
    }
}
