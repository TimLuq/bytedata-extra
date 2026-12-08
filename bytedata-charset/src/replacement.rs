//! The replacement encoding of the [WHATWG Encoding Standard](https://encoding.spec.whatwg.org/#replacement).

/// The replacement encoding, which decodes any non-empty input into a single error.
///
/// It exists to keep content in encodings that are known to be dangerous or unsupported on the web
/// (such as ISO-2022-KR and HZ-GB-2312) from being decoded as something that looks valid.
/// Their labels select this encoding.
///
/// The decoders of this crate are stateless, so every call of [`decode_const`](Self::decode_const) with
/// non-empty input reports all of it as one invalid sequence. A stream that is decoded in several steps
/// can therefore report more than one error, while the standard decodes a whole stream into exactly one
/// U+FFFD. Use [`decode_whole`](Self::decode_whole) to get the output of the standard.
///
/// There is no encoder: text is never encoded as replacement, the standard uses UTF-8 instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[non_exhaustive]
#[cfg_attr(docsrs, doc(cfg(feature = "replacement")))]
pub struct ReplacementEncoding;

/// The replacement encoding.
#[cfg_attr(docsrs, doc(cfg(feature = "replacement")))]
pub static REPLACEMENT: ReplacementEncoding = ReplacementEncoding::new();

impl ReplacementEncoding {
    /// Create a new replacement encoding instance.
    #[inline]
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Decode the given bytes: any non-empty input is one invalid sequence of all of its bytes.
    #[inline]
    #[must_use]
    pub const fn decode_const(&self, bytes: &[u8]) -> crate::DecodeResult {
        if bytes.is_empty() {
            return crate::DecodeResult::Empty;
        }
        let len = if bytes.len() > u32::MAX as usize {
            u32::MAX
        } else {
            #[expect(clippy::cast_possible_truncation, reason = "checked above")]
            {
                bytes.len() as u32
            }
        };
        crate::DecodeResult::InvalidChar(bytes[0] as u32, len)
    }

    /// The text that a whole stream decodes into: one U+FFFD for any non-empty input, otherwise nothing.
    #[inline]
    #[must_use]
    pub const fn decode_whole(bytes: &[u8]) -> &'static str {
        if bytes.is_empty() { "" } else { "\u{FFFD}" }
    }

    /// Detection never selects the replacement encoding, so it is always irrelevant.
    #[inline]
    #[must_use]
    pub const fn detect_const(bytes: &[u8]) -> crate::detect::DetectionResult {
        let _: &[u8] = bytes;
        crate::detect::DetectionResult::Irrelevant
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "replacement")))]
impl crate::Charset for ReplacementEncoding {
    const CHARSET_NAME: &'static str = "replacement";

    #[inline]
    fn size_hint(&self) -> (u16, u16) {
        (1, 1)
    }

    #[inline]
    fn charset_alias(&self) -> &[&'static str] {
        &[
            Self::CHARSET_NAME,
            "csiso2022kr",
            "hz-gb-2312",
            "iso-2022-cn",
            "iso-2022-cn-ext",
            "iso-2022-kr",
        ]
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "replacement")))]
impl crate::detect::CharsetDetector for ReplacementEncoding {
    #[inline]
    fn detect(&self, bytes: &[u8]) -> crate::detect::DetectionResult {
        Self::detect_const(bytes)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "replacement")))]
impl crate::CharsetDecoding for ReplacementEncoding {
    #[inline]
    fn decode(&self, bytes: &[u8]) -> crate::DecodeResult {
        self.decode_const(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CharsetDecoding, DecodeResult};

    #[test]
    fn decodes_into_one_error() {
        assert_eq!(REPLACEMENT.decode(b""), DecodeResult::Empty);
        assert_eq!(
            REPLACEMENT.decode(b"abc"),
            DecodeResult::InvalidChar(u32::from(b'a'), 3)
        );
        assert_eq!(ReplacementEncoding::decode_whole(b""), "");
        assert_eq!(ReplacementEncoding::decode_whole(b"\x1B$)C"), "\u{FFFD}");
        assert!(ReplacementEncoding::detect_const(b"abc").is_irrelevant());
    }
}
