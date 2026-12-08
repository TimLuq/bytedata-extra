//! The encodings of the [WHATWG Encoding Standard](https://encoding.spec.whatwg.org/), selected by label or detected from bytes.

use crate::detect::DetectionResult;

/// An encoding of the [WHATWG Encoding Standard](https://encoding.spec.whatwg.org/#names-and-labels),
/// which are the encodings that browsers support.
///
/// It decodes, encodes and detects through the charset of this crate that it names,
/// so it can be used wherever a charset is expected, such as in a [`DecodeStream`](crate::DecodeStream).
/// ISO-2022-JP is not supported.
///
/// The replacement encoding can not encode, so it encodes as UTF-8, its [output encoding](Self::output_encoding).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
#[cfg_attr(docsrs, doc(cfg(feature = "web")))]
pub enum WebCharset {
    /// UTF-8
    Utf8,
    /// IBM866
    Ibm866,
    /// ISO-8859-2
    Iso8859_2,
    /// ISO-8859-3
    Iso8859_3,
    /// ISO-8859-4
    Iso8859_4,
    /// ISO-8859-5
    Iso8859_5,
    /// ISO-8859-6
    Iso8859_6,
    /// ISO-8859-7
    Iso8859_7,
    /// ISO-8859-8
    Iso8859_8,
    /// ISO-8859-8-I
    Iso8859_8I,
    /// ISO-8859-10
    Iso8859_10,
    /// ISO-8859-13
    Iso8859_13,
    /// ISO-8859-14
    Iso8859_14,
    /// ISO-8859-15
    Iso8859_15,
    /// ISO-8859-16
    Iso8859_16,
    /// KOI8-R
    Koi8R,
    /// KOI8-U
    Koi8U,
    /// macintosh
    Macintosh,
    /// windows-874
    Windows874,
    /// windows-1250
    Windows1250,
    /// windows-1251
    Windows1251,
    /// windows-1252
    Windows1252,
    /// windows-1253
    Windows1253,
    /// windows-1254
    Windows1254,
    /// windows-1255
    Windows1255,
    /// windows-1256
    Windows1256,
    /// windows-1257
    Windows1257,
    /// windows-1258
    Windows1258,
    /// x-mac-cyrillic
    XMacCyrillic,
    /// GBK
    Gbk,
    /// gb18030
    Gb18030,
    /// Big5
    Big5,
    /// EUC-JP
    EucJp,
    /// `Shift_JIS`
    ShiftJis,
    /// EUC-KR
    EucKr,
    /// replacement
    Replacement,
    /// UTF-16BE
    Utf16Be,
    /// UTF-16LE
    Utf16Le,
    /// x-user-defined
    XUserDefined,
}

impl WebCharset {
    /// The number of encodings in the set.
    pub const COUNT: usize = 39;
    /// Every encoding, in the order of the standard.
    pub const ALL: [Self; Self::COUNT] = [
        Self::Utf8,
        Self::Ibm866,
        Self::Iso8859_2,
        Self::Iso8859_3,
        Self::Iso8859_4,
        Self::Iso8859_5,
        Self::Iso8859_6,
        Self::Iso8859_7,
        Self::Iso8859_8,
        Self::Iso8859_8I,
        Self::Iso8859_10,
        Self::Iso8859_13,
        Self::Iso8859_14,
        Self::Iso8859_15,
        Self::Iso8859_16,
        Self::Koi8R,
        Self::Koi8U,
        Self::Macintosh,
        Self::Windows874,
        Self::Windows1250,
        Self::Windows1251,
        Self::Windows1252,
        Self::Windows1253,
        Self::Windows1254,
        Self::Windows1255,
        Self::Windows1256,
        Self::Windows1257,
        Self::Windows1258,
        Self::XMacCyrillic,
        Self::Gbk,
        Self::Gb18030,
        Self::Big5,
        Self::EucJp,
        Self::ShiftJis,
        Self::EucKr,
        Self::Replacement,
        Self::Utf16Be,
        Self::Utf16Le,
        Self::XUserDefined,
    ];

    /// The name of the encoding in the standard, such as `Shift_JIS` or `windows-1252`.
    ///
    /// This differs from [`charset_name`](crate::CharsetRef::charset_name), which is the lower case name of the charset of this crate.
    #[inline]
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Ibm866 => "IBM866",
            Self::Iso8859_2 => "ISO-8859-2",
            Self::Iso8859_3 => "ISO-8859-3",
            Self::Iso8859_4 => "ISO-8859-4",
            Self::Iso8859_5 => "ISO-8859-5",
            Self::Iso8859_6 => "ISO-8859-6",
            Self::Iso8859_7 => "ISO-8859-7",
            Self::Iso8859_8 => "ISO-8859-8",
            Self::Iso8859_8I => "ISO-8859-8-I",
            Self::Iso8859_10 => "ISO-8859-10",
            Self::Iso8859_13 => "ISO-8859-13",
            Self::Iso8859_14 => "ISO-8859-14",
            Self::Iso8859_15 => "ISO-8859-15",
            Self::Iso8859_16 => "ISO-8859-16",
            Self::Koi8R => "KOI8-R",
            Self::Koi8U => "KOI8-U",
            Self::Macintosh => "macintosh",
            Self::Windows874 => "windows-874",
            Self::Windows1250 => "windows-1250",
            Self::Windows1251 => "windows-1251",
            Self::Windows1252 => "windows-1252",
            Self::Windows1253 => "windows-1253",
            Self::Windows1254 => "windows-1254",
            Self::Windows1255 => "windows-1255",
            Self::Windows1256 => "windows-1256",
            Self::Windows1257 => "windows-1257",
            Self::Windows1258 => "windows-1258",
            Self::XMacCyrillic => "x-mac-cyrillic",
            Self::Gbk => "GBK",
            Self::Gb18030 => "gb18030",
            Self::Big5 => "Big5",
            Self::EucJp => "EUC-JP",
            Self::ShiftJis => "Shift_JIS",
            Self::EucKr => "EUC-KR",
            Self::Replacement => "replacement",
            Self::Utf16Be => "UTF-16BE",
            Self::Utf16Le => "UTF-16LE",
            Self::XUserDefined => "x-user-defined",
        }
    }

    /// The encoding that has the given label, as when [getting an encoding](https://encoding.spec.whatwg.org/#concept-encoding-get).
    ///
    /// Leading and trailing ASCII whitespace is ignored and letters are compared without regard to ASCII case.
    /// Returns `None` for unknown labels and for the labels of ISO-2022-JP, which is not supported.
    #[must_use]
    #[expect(
        clippy::missing_inline_in_public_items,
        reason = "a binary search that is not worth inlining"
    )]
    pub const fn from_label(label: &str) -> Option<Self> {
        let label = crate::detect::trim_label(label);
        let mut low = 0;
        let mut high = LABELS.len();
        while low < high {
            let mid = low + ((high - low) >> 1_u32);
            let (name, charset) = LABELS[mid];
            match compare_label(label, name.as_bytes()) {
                core::cmp::Ordering::Equal => return Some(charset),
                core::cmp::Ordering::Less => high = mid,
                core::cmp::Ordering::Greater => low = mid + 1,
            }
        }
        None
    }

    /// The [output encoding](https://encoding.spec.whatwg.org/#get-an-output-encoding) of this encoding,
    /// which is what URLs and forms are encoded with: UTF-8 for replacement, UTF-16BE and UTF-16LE, otherwise the encoding itself.
    #[inline]
    #[must_use]
    pub const fn output_encoding(self) -> Self {
        if matches!(self, Self::Replacement | Self::Utf16Be | Self::Utf16Le) {
            Self::Utf8
        } else {
            self
        }
    }

    /// The charset that decodes this encoding.
    #[inline]
    #[must_use]
    pub const fn decoder(self) -> &'static dyn crate::CharsetDecoding {
        match self {
            Self::Utf8 => &crate::UTF8,
            Self::Ibm866 => &crate::single_byte::IBM866,
            Self::Iso8859_2 => &crate::iso_8859::ISO_8859_2,
            Self::Iso8859_3 => &crate::iso_8859::ISO_8859_3,
            Self::Iso8859_4 => &crate::iso_8859::ISO_8859_4,
            Self::Iso8859_5 => &crate::iso_8859::ISO_8859_5,
            Self::Iso8859_6 => &crate::iso_8859::ISO_8859_6,
            Self::Iso8859_7 => &crate::iso_8859::ISO_8859_7,
            Self::Iso8859_8 => &crate::iso_8859::ISO_8859_8,
            Self::Iso8859_8I => &crate::iso_8859::ISO_8859_8_I,
            Self::Iso8859_10 => &crate::iso_8859::ISO_8859_10,
            Self::Iso8859_13 => &crate::iso_8859::ISO_8859_13,
            Self::Iso8859_14 => &crate::iso_8859::ISO_8859_14,
            Self::Iso8859_15 => &crate::iso_8859::ISO_8859_15,
            Self::Iso8859_16 => &crate::iso_8859::ISO_8859_16,
            Self::Koi8R => &crate::single_byte::KOI8_R,
            Self::Koi8U => &crate::single_byte::KOI8_U,
            Self::Macintosh => &crate::single_byte::MACINTOSH,
            Self::Windows874 => &crate::windows::WINDOWS_874,
            Self::Windows1250 => &crate::windows::WINDOWS_1250,
            Self::Windows1251 => &crate::windows::WINDOWS_1251,
            Self::Windows1252 => &crate::windows::WINDOWS_1252,
            Self::Windows1253 => &crate::windows::WINDOWS_1253,
            Self::Windows1254 => &crate::windows::WINDOWS_1254,
            Self::Windows1255 => &crate::windows::WINDOWS_1255,
            Self::Windows1256 => &crate::windows::WINDOWS_1256,
            Self::Windows1257 => &crate::windows::WINDOWS_1257,
            Self::Windows1258 => &crate::windows::WINDOWS_1258,
            Self::XMacCyrillic => &crate::single_byte::X_MAC_CYRILLIC,
            Self::Gbk => &crate::multi_byte::GBK,
            Self::Gb18030 => &crate::multi_byte::GB18030,
            Self::Big5 => &crate::multi_byte::BIG5,
            Self::EucJp => &crate::multi_byte::EUC_JP,
            Self::ShiftJis => &crate::multi_byte::SHIFT_JIS,
            Self::EucKr => &crate::multi_byte::EUC_KR,
            Self::Replacement => &crate::REPLACEMENT,
            Self::Utf16Be => &crate::UTF16_BE,
            Self::Utf16Le => &crate::UTF16_LE,
            Self::XUserDefined => &crate::single_byte::X_USER_DEFINED,
        }
    }

    /// The charset that encodes this encoding, which is UTF-8 for replacement.
    #[inline]
    #[must_use]
    pub const fn encoder(self) -> &'static dyn crate::CharsetEncoding {
        match self {
            Self::Utf8 | Self::Replacement => &crate::UTF8,
            Self::Ibm866 => &crate::single_byte::IBM866,
            Self::Iso8859_2 => &crate::iso_8859::ISO_8859_2,
            Self::Iso8859_3 => &crate::iso_8859::ISO_8859_3,
            Self::Iso8859_4 => &crate::iso_8859::ISO_8859_4,
            Self::Iso8859_5 => &crate::iso_8859::ISO_8859_5,
            Self::Iso8859_6 => &crate::iso_8859::ISO_8859_6,
            Self::Iso8859_7 => &crate::iso_8859::ISO_8859_7,
            Self::Iso8859_8 => &crate::iso_8859::ISO_8859_8,
            Self::Iso8859_8I => &crate::iso_8859::ISO_8859_8_I,
            Self::Iso8859_10 => &crate::iso_8859::ISO_8859_10,
            Self::Iso8859_13 => &crate::iso_8859::ISO_8859_13,
            Self::Iso8859_14 => &crate::iso_8859::ISO_8859_14,
            Self::Iso8859_15 => &crate::iso_8859::ISO_8859_15,
            Self::Iso8859_16 => &crate::iso_8859::ISO_8859_16,
            Self::Koi8R => &crate::single_byte::KOI8_R,
            Self::Koi8U => &crate::single_byte::KOI8_U,
            Self::Macintosh => &crate::single_byte::MACINTOSH,
            Self::Windows874 => &crate::windows::WINDOWS_874,
            Self::Windows1250 => &crate::windows::WINDOWS_1250,
            Self::Windows1251 => &crate::windows::WINDOWS_1251,
            Self::Windows1252 => &crate::windows::WINDOWS_1252,
            Self::Windows1253 => &crate::windows::WINDOWS_1253,
            Self::Windows1254 => &crate::windows::WINDOWS_1254,
            Self::Windows1255 => &crate::windows::WINDOWS_1255,
            Self::Windows1256 => &crate::windows::WINDOWS_1256,
            Self::Windows1257 => &crate::windows::WINDOWS_1257,
            Self::Windows1258 => &crate::windows::WINDOWS_1258,
            Self::XMacCyrillic => &crate::single_byte::X_MAC_CYRILLIC,
            Self::Gbk => &crate::multi_byte::GBK,
            Self::Gb18030 => &crate::multi_byte::GB18030,
            Self::Big5 => &crate::multi_byte::BIG5,
            Self::EucJp => &crate::multi_byte::EUC_JP,
            Self::ShiftJis => &crate::multi_byte::SHIFT_JIS,
            Self::EucKr => &crate::multi_byte::EUC_KR,
            Self::Utf16Be => &crate::UTF16_BE,
            Self::Utf16Le => &crate::UTF16_LE,
            Self::XUserDefined => &crate::single_byte::X_USER_DEFINED,
        }
    }

    /// Detect if the given bytes can be in this encoding, see [`CharsetDetector`](crate::detect::CharsetDetector).
    #[must_use]
    #[expect(
        clippy::missing_inline_in_public_items,
        reason = "a large dispatch that is not worth inlining"
    )]
    pub const fn detect_const(self, bytes: &[u8]) -> DetectionResult {
        match self {
            Self::Utf8 => crate::Utf8Encoding::detect_const(bytes),
            Self::Ibm866 => crate::single_byte::IBM866
                .ascii_compat()
                .detect_const(bytes),
            Self::Iso8859_2 => crate::iso_8859::ISO_8859_2
                .ascii_compat()
                .detect_const(bytes),
            Self::Iso8859_3 => crate::iso_8859::ISO_8859_3
                .ascii_compat()
                .detect_const(bytes),
            Self::Iso8859_4 => crate::iso_8859::ISO_8859_4
                .ascii_compat()
                .detect_const(bytes),
            Self::Iso8859_5 => crate::iso_8859::ISO_8859_5
                .ascii_compat()
                .detect_const(bytes),
            Self::Iso8859_6 => crate::iso_8859::ISO_8859_6
                .ascii_compat()
                .detect_const(bytes),
            Self::Iso8859_7 => crate::iso_8859::ISO_8859_7
                .ascii_compat()
                .detect_const(bytes),
            Self::Iso8859_8 => crate::iso_8859::ISO_8859_8
                .ascii_compat()
                .detect_const(bytes),
            Self::Iso8859_8I => crate::iso_8859::ISO_8859_8_I
                .ascii_compat()
                .detect_const(bytes),
            Self::Iso8859_10 => crate::iso_8859::ISO_8859_10
                .ascii_compat()
                .detect_const(bytes),
            Self::Iso8859_13 => crate::iso_8859::ISO_8859_13
                .ascii_compat()
                .detect_const(bytes),
            Self::Iso8859_14 => crate::iso_8859::ISO_8859_14
                .ascii_compat()
                .detect_const(bytes),
            Self::Iso8859_15 => crate::iso_8859::ISO_8859_15
                .ascii_compat()
                .detect_const(bytes),
            Self::Iso8859_16 => crate::iso_8859::ISO_8859_16
                .ascii_compat()
                .detect_const(bytes),
            Self::Koi8R => crate::single_byte::KOI8_R
                .ascii_compat()
                .detect_const(bytes),
            Self::Koi8U => crate::single_byte::KOI8_U
                .ascii_compat()
                .detect_const(bytes),
            Self::Macintosh => crate::single_byte::MACINTOSH
                .ascii_compat()
                .detect_const(bytes),
            Self::Windows874 => crate::windows::WINDOWS_874
                .ascii_compat()
                .detect_const(bytes),
            Self::Windows1250 => crate::windows::WINDOWS_1250
                .ascii_compat()
                .detect_const(bytes),
            Self::Windows1251 => crate::windows::WINDOWS_1251
                .ascii_compat()
                .detect_const(bytes),
            Self::Windows1252 => crate::windows::WINDOWS_1252
                .ascii_compat()
                .detect_const(bytes),
            Self::Windows1253 => crate::windows::WINDOWS_1253
                .ascii_compat()
                .detect_const(bytes),
            Self::Windows1254 => crate::windows::WINDOWS_1254
                .ascii_compat()
                .detect_const(bytes),
            Self::Windows1255 => crate::windows::WINDOWS_1255
                .ascii_compat()
                .detect_const(bytes),
            Self::Windows1256 => crate::windows::WINDOWS_1256
                .ascii_compat()
                .detect_const(bytes),
            Self::Windows1257 => crate::windows::WINDOWS_1257
                .ascii_compat()
                .detect_const(bytes),
            Self::Windows1258 => crate::windows::WINDOWS_1258
                .ascii_compat()
                .detect_const(bytes),
            Self::XMacCyrillic => crate::single_byte::X_MAC_CYRILLIC
                .ascii_compat()
                .detect_const(bytes),
            Self::Gbk => crate::multi_byte::GbkEncoding::detect_const(bytes),
            Self::Gb18030 => crate::multi_byte::Gb18030Encoding::detect_const(bytes),
            Self::Big5 => crate::multi_byte::Big5Encoding::detect_const(bytes),
            Self::EucJp => crate::multi_byte::EucJpEncoding::detect_const(bytes),
            Self::ShiftJis => crate::multi_byte::ShiftJisEncoding::detect_const(bytes),
            Self::EucKr => crate::multi_byte::EucKrEncoding::detect_const(bytes),
            Self::Replacement => crate::ReplacementEncoding::detect_const(bytes),
            Self::Utf16Be => crate::Utf16Encoding::UTF16_BE.detect_const(bytes),
            Self::Utf16Le => crate::Utf16Encoding::UTF16_LE.detect_const(bytes),
            Self::XUserDefined => crate::single_byte::X_USER_DEFINED
                .ascii_compat()
                .detect_const(bytes),
        }
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "web")))]
impl crate::CharsetRef for WebCharset {
    #[inline]
    fn charset_name(&self) -> &'static str {
        self.decoder().charset_name()
    }

    #[inline]
    fn size_hint(&self) -> (u16, u16) {
        self.decoder().size_hint()
    }

    #[inline]
    fn charset_alias(&self) -> &[&'static str] {
        self.decoder().charset_alias()
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "web")))]
impl crate::detect::CharsetDetector for WebCharset {
    #[inline]
    fn detect(&self, bytes: &[u8]) -> DetectionResult {
        self.detect_const(bytes)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "web")))]
impl crate::CharsetDecoding for WebCharset {
    #[inline]
    fn decode(&self, bytes: &[u8]) -> crate::DecodeResult {
        self.decoder().decode(bytes)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn decode_into(
        &self,
        bytes: &[u8],
        chars: &mut bytedata::SharedStrBuilder,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        self.decoder().decode_into(bytes, chars)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn decode_into_string(
        &self,
        bytes: &[u8],
        chars: &mut alloc::string::String,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        self.decoder().decode_into_string(bytes, chars)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "web")))]
impl crate::CharsetEncoding for WebCharset {
    #[inline]
    fn encode(&self, chars: &str) -> crate::EncodeResult {
        self.encoder().encode(chars)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn encode_into(
        &self,
        chars: &str,
        bytes: &mut bytedata::SharedBytesBuilder,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        self.encoder().encode_into(chars, bytes)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn encode_into_vec(
        &self,
        chars: &str,
        bytes: &mut alloc::vec::Vec<u8>,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        self.encoder().encode_into_vec(chars, bytes)
    }

    #[cfg(feature = "bytes_1")]
    #[inline]
    fn encode_into_bytes(
        &self,
        chars: &str,
        bytes: &mut bytes_1::BytesMut,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        self.encoder().encode_into_bytes(chars, bytes)
    }
}

/// A selector between the [encodings of the web](WebCharset), by label or by detection.
///
/// Detection follows the standard where it is defined: a byte order mark selects UTF-8, UTF-16LE or UTF-16BE
/// with certainty. Otherwise the most certain of the encodings that the bytes are valid in is selected,
/// where ties go to the first in this order:
/// UTF-8, `Shift_JIS`, EUC-JP, EUC-KR, Big5, gb18030, GBK, windows-1252, the other single-byte encodings
/// in the order of the standard, UTF-16LE, UTF-16BE and x-user-defined.
/// Only the validity of the bytes is checked, not how likely the text is, and as windows-1252 can decode any bytes,
/// UTF-16 without a byte order mark and x-user-defined are never detected. Replacement is never detected.
///
/// Every encoding checks the whole input, so pass a prefix of large inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
#[cfg_attr(docsrs, doc(cfg(feature = "web")))]
pub struct WebCharsetSelector;

impl WebCharsetSelector {
    /// Create a new selector.
    #[inline]
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Select the most likely encoding of the given bytes, see [`WebCharsetSelector`].
    #[must_use]
    #[expect(
        clippy::missing_inline_in_public_items,
        reason = "a larger function that is not worth inlining"
    )]
    pub const fn select_const(bytes: &[u8]) -> (WebCharset, DetectionResult) {
        match *bytes {
            [0xEF, 0xBB, 0xBF, ..] => return (WebCharset::Utf8, DetectionResult::Certain),
            [0xFE, 0xFF, ..] => return (WebCharset::Utf16Be, DetectionResult::Certain),
            [0xFF, 0xFE, ..] => return (WebCharset::Utf16Le, DetectionResult::Certain),
            _ => {}
        }
        let mut best = (DETECTION_ORDER[0], DETECTION_ORDER[0].detect_const(bytes));
        let mut at = 1;
        while at < DETECTION_ORDER.len() {
            let charset = DETECTION_ORDER[at];
            let result = charset.detect_const(bytes);
            // switch only to a strictly more certain result, so the first of the most certain is kept
            if !best.1.le(result) {
                best = (charset, result);
            }
            at += 1;
        }
        best
    }

    /// How certain the selection of the most likely encoding of the given bytes is.
    #[inline]
    #[must_use]
    pub const fn detect_const(bytes: &[u8]) -> DetectionResult {
        Self::select_const(bytes).1
    }

    /// Select the encoding with the given label, see [`WebCharset::from_label`].
    #[inline]
    #[must_use]
    pub const fn select_label_const(label: &str) -> Option<WebCharset> {
        WebCharset::from_label(label)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "web")))]
impl crate::detect::CharsetDetector for WebCharsetSelector {
    #[inline]
    fn detect(&self, bytes: &[u8]) -> DetectionResult {
        Self::detect_const(bytes)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "web")))]
impl crate::detect::CharsetSelector for WebCharsetSelector {
    type Charset = WebCharset;

    #[inline]
    fn select(&self, bytes: &[u8]) -> (Self::Charset, DetectionResult) {
        Self::select_const(bytes)
    }

    #[inline]
    fn select_label(&self, label: &str) -> Option<Self::Charset> {
        WebCharset::from_label(label)
    }
}

/// The encodings that detection selects between, in order of preference, see [`WebCharsetSelector`].
const DETECTION_ORDER: [WebCharset; 38] = [
    WebCharset::Utf8,
    WebCharset::ShiftJis,
    WebCharset::EucJp,
    WebCharset::EucKr,
    WebCharset::Big5,
    WebCharset::Gb18030,
    WebCharset::Gbk,
    WebCharset::Windows1252,
    WebCharset::Ibm866,
    WebCharset::Iso8859_2,
    WebCharset::Iso8859_3,
    WebCharset::Iso8859_4,
    WebCharset::Iso8859_5,
    WebCharset::Iso8859_6,
    WebCharset::Iso8859_7,
    WebCharset::Iso8859_8,
    WebCharset::Iso8859_8I,
    WebCharset::Iso8859_10,
    WebCharset::Iso8859_13,
    WebCharset::Iso8859_14,
    WebCharset::Iso8859_15,
    WebCharset::Iso8859_16,
    WebCharset::Koi8R,
    WebCharset::Koi8U,
    WebCharset::Macintosh,
    WebCharset::Windows874,
    WebCharset::Windows1250,
    WebCharset::Windows1251,
    WebCharset::Windows1253,
    WebCharset::Windows1254,
    WebCharset::Windows1255,
    WebCharset::Windows1256,
    WebCharset::Windows1257,
    WebCharset::Windows1258,
    WebCharset::XMacCyrillic,
    WebCharset::Utf16Le,
    WebCharset::Utf16Be,
    WebCharset::XUserDefined,
];

/// Compare a trimmed label with a lower case label of [`LABELS`], without regard to the ASCII case of `label`.
const fn compare_label(label: &[u8], name: &[u8]) -> core::cmp::Ordering {
    let mut at = 0;
    while at < label.len() && at < name.len() {
        let byte = label[at].to_ascii_lowercase();
        if byte != name[at] {
            return if byte < name[at] {
                core::cmp::Ordering::Less
            } else {
                core::cmp::Ordering::Greater
            };
        }
        at += 1;
    }
    if label.len() < name.len() {
        core::cmp::Ordering::Less
    } else if label.len() > name.len() {
        core::cmp::Ordering::Greater
    } else {
        core::cmp::Ordering::Equal
    }
}

/// The labels of the [WHATWG Encoding Standard](https://encoding.spec.whatwg.org/#names-and-labels), sorted.
///
/// Generated from <https://encoding.spec.whatwg.org/encodings.json>, without the labels of ISO-2022-JP.
const LABELS: [(&str, WebCharset); 226] = [
    ("866", WebCharset::Ibm866),
    ("ansi_x3.4-1968", WebCharset::Windows1252),
    ("arabic", WebCharset::Iso8859_6),
    ("ascii", WebCharset::Windows1252),
    ("asmo-708", WebCharset::Iso8859_6),
    ("big5", WebCharset::Big5),
    ("big5-hkscs", WebCharset::Big5),
    ("chinese", WebCharset::Gbk),
    ("cn-big5", WebCharset::Big5),
    ("cp1250", WebCharset::Windows1250),
    ("cp1251", WebCharset::Windows1251),
    ("cp1252", WebCharset::Windows1252),
    ("cp1253", WebCharset::Windows1253),
    ("cp1254", WebCharset::Windows1254),
    ("cp1255", WebCharset::Windows1255),
    ("cp1256", WebCharset::Windows1256),
    ("cp1257", WebCharset::Windows1257),
    ("cp1258", WebCharset::Windows1258),
    ("cp819", WebCharset::Windows1252),
    ("cp866", WebCharset::Ibm866),
    ("csbig5", WebCharset::Big5),
    ("cseuckr", WebCharset::EucKr),
    ("cseucpkdfmtjapanese", WebCharset::EucJp),
    ("csgb2312", WebCharset::Gbk),
    ("csibm866", WebCharset::Ibm866),
    ("csiso2022kr", WebCharset::Replacement),
    ("csiso58gb231280", WebCharset::Gbk),
    ("csiso88596e", WebCharset::Iso8859_6),
    ("csiso88596i", WebCharset::Iso8859_6),
    ("csiso88598e", WebCharset::Iso8859_8),
    ("csiso88598i", WebCharset::Iso8859_8I),
    ("csisolatin1", WebCharset::Windows1252),
    ("csisolatin2", WebCharset::Iso8859_2),
    ("csisolatin3", WebCharset::Iso8859_3),
    ("csisolatin4", WebCharset::Iso8859_4),
    ("csisolatin5", WebCharset::Windows1254),
    ("csisolatin6", WebCharset::Iso8859_10),
    ("csisolatin9", WebCharset::Iso8859_15),
    ("csisolatinarabic", WebCharset::Iso8859_6),
    ("csisolatincyrillic", WebCharset::Iso8859_5),
    ("csisolatingreek", WebCharset::Iso8859_7),
    ("csisolatinhebrew", WebCharset::Iso8859_8),
    ("cskoi8r", WebCharset::Koi8R),
    ("csksc56011987", WebCharset::EucKr),
    ("csmacintosh", WebCharset::Macintosh),
    ("csshiftjis", WebCharset::ShiftJis),
    ("csunicode", WebCharset::Utf16Le),
    ("cyrillic", WebCharset::Iso8859_5),
    ("dos-874", WebCharset::Windows874),
    ("ecma-114", WebCharset::Iso8859_6),
    ("ecma-118", WebCharset::Iso8859_7),
    ("elot_928", WebCharset::Iso8859_7),
    ("euc-jp", WebCharset::EucJp),
    ("euc-kr", WebCharset::EucKr),
    ("gb18030", WebCharset::Gb18030),
    ("gb2312", WebCharset::Gbk),
    ("gb_2312", WebCharset::Gbk),
    ("gb_2312-80", WebCharset::Gbk),
    ("gbk", WebCharset::Gbk),
    ("greek", WebCharset::Iso8859_7),
    ("greek8", WebCharset::Iso8859_7),
    ("hebrew", WebCharset::Iso8859_8),
    ("hz-gb-2312", WebCharset::Replacement),
    ("ibm819", WebCharset::Windows1252),
    ("ibm866", WebCharset::Ibm866),
    ("iso-10646-ucs-2", WebCharset::Utf16Le),
    ("iso-2022-cn", WebCharset::Replacement),
    ("iso-2022-cn-ext", WebCharset::Replacement),
    ("iso-2022-kr", WebCharset::Replacement),
    ("iso-8859-1", WebCharset::Windows1252),
    ("iso-8859-10", WebCharset::Iso8859_10),
    ("iso-8859-11", WebCharset::Windows874),
    ("iso-8859-13", WebCharset::Iso8859_13),
    ("iso-8859-14", WebCharset::Iso8859_14),
    ("iso-8859-15", WebCharset::Iso8859_15),
    ("iso-8859-16", WebCharset::Iso8859_16),
    ("iso-8859-2", WebCharset::Iso8859_2),
    ("iso-8859-3", WebCharset::Iso8859_3),
    ("iso-8859-4", WebCharset::Iso8859_4),
    ("iso-8859-5", WebCharset::Iso8859_5),
    ("iso-8859-6", WebCharset::Iso8859_6),
    ("iso-8859-6-e", WebCharset::Iso8859_6),
    ("iso-8859-6-i", WebCharset::Iso8859_6),
    ("iso-8859-7", WebCharset::Iso8859_7),
    ("iso-8859-8", WebCharset::Iso8859_8),
    ("iso-8859-8-e", WebCharset::Iso8859_8),
    ("iso-8859-8-i", WebCharset::Iso8859_8I),
    ("iso-8859-9", WebCharset::Windows1254),
    ("iso-ir-100", WebCharset::Windows1252),
    ("iso-ir-101", WebCharset::Iso8859_2),
    ("iso-ir-109", WebCharset::Iso8859_3),
    ("iso-ir-110", WebCharset::Iso8859_4),
    ("iso-ir-126", WebCharset::Iso8859_7),
    ("iso-ir-127", WebCharset::Iso8859_6),
    ("iso-ir-138", WebCharset::Iso8859_8),
    ("iso-ir-144", WebCharset::Iso8859_5),
    ("iso-ir-148", WebCharset::Windows1254),
    ("iso-ir-149", WebCharset::EucKr),
    ("iso-ir-157", WebCharset::Iso8859_10),
    ("iso-ir-58", WebCharset::Gbk),
    ("iso8859-1", WebCharset::Windows1252),
    ("iso8859-10", WebCharset::Iso8859_10),
    ("iso8859-11", WebCharset::Windows874),
    ("iso8859-13", WebCharset::Iso8859_13),
    ("iso8859-14", WebCharset::Iso8859_14),
    ("iso8859-15", WebCharset::Iso8859_15),
    ("iso8859-2", WebCharset::Iso8859_2),
    ("iso8859-3", WebCharset::Iso8859_3),
    ("iso8859-4", WebCharset::Iso8859_4),
    ("iso8859-5", WebCharset::Iso8859_5),
    ("iso8859-6", WebCharset::Iso8859_6),
    ("iso8859-7", WebCharset::Iso8859_7),
    ("iso8859-8", WebCharset::Iso8859_8),
    ("iso8859-9", WebCharset::Windows1254),
    ("iso88591", WebCharset::Windows1252),
    ("iso885910", WebCharset::Iso8859_10),
    ("iso885911", WebCharset::Windows874),
    ("iso885913", WebCharset::Iso8859_13),
    ("iso885914", WebCharset::Iso8859_14),
    ("iso885915", WebCharset::Iso8859_15),
    ("iso88592", WebCharset::Iso8859_2),
    ("iso88593", WebCharset::Iso8859_3),
    ("iso88594", WebCharset::Iso8859_4),
    ("iso88595", WebCharset::Iso8859_5),
    ("iso88596", WebCharset::Iso8859_6),
    ("iso88597", WebCharset::Iso8859_7),
    ("iso88598", WebCharset::Iso8859_8),
    ("iso88599", WebCharset::Windows1254),
    ("iso_8859-1", WebCharset::Windows1252),
    ("iso_8859-15", WebCharset::Iso8859_15),
    ("iso_8859-1:1987", WebCharset::Windows1252),
    ("iso_8859-2", WebCharset::Iso8859_2),
    ("iso_8859-2:1987", WebCharset::Iso8859_2),
    ("iso_8859-3", WebCharset::Iso8859_3),
    ("iso_8859-3:1988", WebCharset::Iso8859_3),
    ("iso_8859-4", WebCharset::Iso8859_4),
    ("iso_8859-4:1988", WebCharset::Iso8859_4),
    ("iso_8859-5", WebCharset::Iso8859_5),
    ("iso_8859-5:1988", WebCharset::Iso8859_5),
    ("iso_8859-6", WebCharset::Iso8859_6),
    ("iso_8859-6:1987", WebCharset::Iso8859_6),
    ("iso_8859-7", WebCharset::Iso8859_7),
    ("iso_8859-7:1987", WebCharset::Iso8859_7),
    ("iso_8859-8", WebCharset::Iso8859_8),
    ("iso_8859-8:1988", WebCharset::Iso8859_8),
    ("iso_8859-9", WebCharset::Windows1254),
    ("iso_8859-9:1989", WebCharset::Windows1254),
    ("koi", WebCharset::Koi8R),
    ("koi8", WebCharset::Koi8R),
    ("koi8-r", WebCharset::Koi8R),
    ("koi8-ru", WebCharset::Koi8U),
    ("koi8-u", WebCharset::Koi8U),
    ("koi8_r", WebCharset::Koi8R),
    ("korean", WebCharset::EucKr),
    ("ks_c_5601-1987", WebCharset::EucKr),
    ("ks_c_5601-1989", WebCharset::EucKr),
    ("ksc5601", WebCharset::EucKr),
    ("ksc_5601", WebCharset::EucKr),
    ("l1", WebCharset::Windows1252),
    ("l2", WebCharset::Iso8859_2),
    ("l3", WebCharset::Iso8859_3),
    ("l4", WebCharset::Iso8859_4),
    ("l5", WebCharset::Windows1254),
    ("l6", WebCharset::Iso8859_10),
    ("l9", WebCharset::Iso8859_15),
    ("latin1", WebCharset::Windows1252),
    ("latin2", WebCharset::Iso8859_2),
    ("latin3", WebCharset::Iso8859_3),
    ("latin4", WebCharset::Iso8859_4),
    ("latin5", WebCharset::Windows1254),
    ("latin6", WebCharset::Iso8859_10),
    ("logical", WebCharset::Iso8859_8I),
    ("mac", WebCharset::Macintosh),
    ("macintosh", WebCharset::Macintosh),
    ("ms932", WebCharset::ShiftJis),
    ("ms_kanji", WebCharset::ShiftJis),
    ("replacement", WebCharset::Replacement),
    ("shift-jis", WebCharset::ShiftJis),
    ("shift_jis", WebCharset::ShiftJis),
    ("sjis", WebCharset::ShiftJis),
    ("sun_eu_greek", WebCharset::Iso8859_7),
    ("tis-620", WebCharset::Windows874),
    ("ucs-2", WebCharset::Utf16Le),
    ("unicode", WebCharset::Utf16Le),
    ("unicode-1-1-utf-8", WebCharset::Utf8),
    ("unicode11utf8", WebCharset::Utf8),
    ("unicode20utf8", WebCharset::Utf8),
    ("unicodefeff", WebCharset::Utf16Le),
    ("unicodefffe", WebCharset::Utf16Be),
    ("us-ascii", WebCharset::Windows1252),
    ("utf-16", WebCharset::Utf16Le),
    ("utf-16be", WebCharset::Utf16Be),
    ("utf-16le", WebCharset::Utf16Le),
    ("utf-8", WebCharset::Utf8),
    ("utf8", WebCharset::Utf8),
    ("visual", WebCharset::Iso8859_8),
    ("windows-1250", WebCharset::Windows1250),
    ("windows-1251", WebCharset::Windows1251),
    ("windows-1252", WebCharset::Windows1252),
    ("windows-1253", WebCharset::Windows1253),
    ("windows-1254", WebCharset::Windows1254),
    ("windows-1255", WebCharset::Windows1255),
    ("windows-1256", WebCharset::Windows1256),
    ("windows-1257", WebCharset::Windows1257),
    ("windows-1258", WebCharset::Windows1258),
    ("windows-31j", WebCharset::ShiftJis),
    ("windows-874", WebCharset::Windows874),
    ("windows-949", WebCharset::EucKr),
    ("x-cp1250", WebCharset::Windows1250),
    ("x-cp1251", WebCharset::Windows1251),
    ("x-cp1252", WebCharset::Windows1252),
    ("x-cp1253", WebCharset::Windows1253),
    ("x-cp1254", WebCharset::Windows1254),
    ("x-cp1255", WebCharset::Windows1255),
    ("x-cp1256", WebCharset::Windows1256),
    ("x-cp1257", WebCharset::Windows1257),
    ("x-cp1258", WebCharset::Windows1258),
    ("x-euc-jp", WebCharset::EucJp),
    ("x-gbk", WebCharset::Gbk),
    ("x-mac-cyrillic", WebCharset::XMacCyrillic),
    ("x-mac-roman", WebCharset::Macintosh),
    ("x-mac-ukrainian", WebCharset::XMacCyrillic),
    ("x-sjis", WebCharset::ShiftJis),
    ("x-unicode20utf8", WebCharset::Utf8),
    ("x-user-defined", WebCharset::XUserDefined),
    ("x-x-big5", WebCharset::Big5),
];

#[cfg(test)]
mod tests;
