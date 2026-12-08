/// GBK encoding. A legacy encoding for simplified Chinese characters.
///
/// Use [`UTF-8`], [`UTF-16`], or [`GB18030`] instead if possible.
/// (GB18030 is an encoding backward compatible with GBK but support a much larger mapping against Unicode.)
///
/// [`UTF-8`]: crate::Utf8Encoding
/// [`UTF-16`]: crate::Utf16Encoding
/// [`GB18030`]: crate::multi_byte::Gb18030Encoding
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[non_exhaustive]
#[repr(transparent)]
#[cfg_attr(docsrs, doc(cfg(feature = "gbk")))]
pub struct GbkEncoding(super::Gb18030Encoding);

/// GBK encoding.
#[cfg_attr(docsrs, doc(cfg(feature = "gbk")))]
pub static GBK: GbkEncoding = GbkEncoding::new();

impl GbkEncoding {
    /// Create a new GBK encoding instance.
    #[inline]
    #[must_use]
    pub const fn new() -> Self {
        Self(super::Gb18030Encoding { gbk: true })
    }

    /// Decode a GBK byte sequence.
    ///
    /// GBK is decoded exactly like GB18030.
    #[inline]
    #[must_use]
    pub const fn decode_const(&self, bytes: &[u8]) -> crate::DecodeResult {
        self.0.decode_const(bytes)
    }

    /// Encode a GBK character sequence.
    ///
    /// Unlike GB18030, characters that need four bytes can not be encoded and `€` is encoded as `0x80`.
    #[inline]
    #[must_use]
    pub const fn encode_const(&self, chars: &str) -> crate::EncodeResult {
        self.0.encode_const(chars)
    }

    /// Detect if the given bytes are GBK encoded.
    #[inline]
    #[must_use]
    pub const fn detect_const(bytes: &[u8]) -> crate::detect::DetectionResult {
        if bytes.is_empty() {
            return crate::detect::DetectionResult::Incomplete;
        }
        super::Gb18030Encoding::detect_const(bytes)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "gbk")))]
impl crate::Charset for GbkEncoding {
    const CHARSET_NAME: &'static str = "gbk";

    #[inline]
    fn size_hint(&self) -> (u16, u16) {
        (1, 2)
    }

    #[inline]
    fn charset_alias(&self) -> &[&'static str] {
        &[
            // IANA
            Self::CHARSET_NAME,
            "csgbk",
            "cp936",
            "ms936",
            "windows-936",
            // other
            "chinese",
            "csgb2312",
            "csiso58gb231280",
            "gb2312",
            "gb_2312",
            "gb_2312-80",
            "iso-ir-58",
            "x-gbk",
        ]
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "gbk")))]
impl crate::detect::CharsetDetector for GbkEncoding {
    #[inline]
    fn detect(&self, bytes: &[u8]) -> crate::detect::DetectionResult {
        Self::detect_const(bytes)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "gbk")))]
impl crate::CharsetDecoding for GbkEncoding {
    #[inline]
    fn decode(&self, bytes: &[u8]) -> crate::DecodeResult {
        self.decode_const(bytes)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn decode_into(
        &self,
        bytes: &[u8],
        chars: &mut bytedata::SharedStrBuilder,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        self.0.decode_into_inner(bytes, chars)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn decode_into_string(
        &self,
        bytes: &[u8],
        chars: &mut alloc::string::String,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        self.0.decode_into_inner(bytes, chars)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "gbk")))]
impl crate::CharsetEncoding for GbkEncoding {
    #[inline]
    fn encode(&self, chars: &str) -> crate::EncodeResult {
        self.encode_const(chars)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn encode_into(
        &self,
        chars: &str,
        bytes: &mut bytedata::SharedBytesBuilder,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        self.0.encode_into_inner(chars, bytes)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn encode_into_vec(
        &self,
        chars: &str,
        bytes: &mut alloc::vec::Vec<u8>,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        self.0.encode_into_inner(chars, bytes)
    }

    #[cfg(feature = "bytes_1")]
    #[inline]
    fn encode_into_bytes(
        &self,
        chars: &str,
        bytes: &mut bytes_1::BytesMut,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        self.0.encode_into_inner(chars, bytes)
    }
}
