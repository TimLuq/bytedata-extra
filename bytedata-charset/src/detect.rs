/// Confidence level of the charset detection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[expect(clippy::exhaustive_enums)]
pub enum Confidence {
    /// The charset is detected with a certain confidence.
    Certain,
    /// The charset is detected with a tentative confidence.
    /// Nothing indicates that this is the correct charset, but nothing indicates that it is not.
    Tentative,
    /// The charset is irrelevant to the data.
    Irrelevant,
}

/// A detector that checks if a charset is a possible match for the given byte sequence.
pub trait CharsetDetector {
    /// Detects the presence of a BOM or reasonable bytes in the given byte sequence.
    #[must_use]
    fn detect(&self, bytes: &[u8]) -> DetectionResult;
}

/// The result of a charset detection test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[expect(clippy::exhaustive_enums)]
pub enum DetectionResult {
    /// The charset is detected with a certain confidence.
    Certain,
    /// The charset is detected with a tentative confidence.
    /// Nothing guarantees that this is the correct charset, but nothing indicates that it is not.
    Tentative,
    /// The charset is irrelevant to the data.
    Irrelevant,
    /// The data input was too short to determine the charset.
    Incomplete,
}

impl DetectionResult {
    /// Returns true if the charset is detected with a certain confidence.
    #[inline]
    #[must_use]
    pub const fn is_certain(self) -> bool {
        matches!(self, Self::Certain)
    }

    /// Returns true if the charset is detected with a tentative confidence.
    #[inline]
    #[must_use]
    pub const fn is_tentative(self) -> bool {
        matches!(self, Self::Tentative)
    }

    /// Returns true if the charset is irrelevant to the data.
    #[inline]
    #[must_use]
    pub const fn is_irrelevant(self) -> bool {
        matches!(self, Self::Irrelevant)
    }

    /// Returns true if the data input was too short to determine the charset.
    #[inline]
    #[must_use]
    pub const fn is_incomplete(self) -> bool {
        matches!(self, Self::Incomplete)
    }

    /// Returns a result based on the confidence level.
    #[inline]
    #[must_use]
    pub const fn from_confidence(confidence: crate::detect::Confidence) -> Self {
        match confidence {
            crate::detect::Confidence::Certain => Self::Certain,
            crate::detect::Confidence::Tentative => Self::Tentative,
            crate::detect::Confidence::Irrelevant => Self::Irrelevant,
        }
    }

    /// Returns an optional confidence level.
    #[inline]
    #[must_use]
    pub const fn to_confidence(self) -> Option<crate::detect::Confidence> {
        match self {
            Self::Certain => Some(crate::detect::Confidence::Certain),
            Self::Tentative => Some(crate::detect::Confidence::Tentative),
            Self::Irrelevant => Some(crate::detect::Confidence::Irrelevant),
            Self::Incomplete => None,
        }
    }

    /// Returns the most certain result.
    #[inline]
    #[must_use]
    pub const fn min(self, other: Self) -> Self {
        match (self, other) {
            (Self::Certain, _) | (_, Self::Certain) => Self::Certain,
            (Self::Tentative, _) | (_, Self::Tentative) => Self::Tentative,
            (Self::Irrelevant, _) | (_, Self::Irrelevant) => Self::Irrelevant,
            (Self::Incomplete, Self::Incomplete) => Self::Incomplete,
        }
    }

    /// Returns `true` if `self` is more certain than `other`.
    #[inline]
    #[must_use]
    pub const fn le(self, other: Self) -> bool {
        match (self, other) {
            (Self::Certain, _) => true,
            (_, Self::Certain) => false,
            (Self::Tentative, _) => true,
            (_, Self::Tentative) => false,
            (Self::Irrelevant, _) => true,
            (_, Self::Irrelevant) => false,
            (Self::Incomplete, _) => true,
        }
    }
}

impl From<crate::detect::Confidence> for DetectionResult {
    #[inline]
    fn from(confidence: crate::detect::Confidence) -> Self {
        Self::from_confidence(confidence)
    }
}

/// A charset detector that can select the most likely charset from the given byte sequence.
pub trait CharsetSelector: CharsetDetector {
    /// The charset type that is selected
    type Charset: crate::CharsetRef;

    /// Selects the most likely charset from the given byte sequence.
    #[must_use]
    fn select(&self, bytes: &[u8]) -> (Self::Charset, DetectionResult);

    /// Selects the charset that has the given label (name or alias) among the charsets this selector selects between.
    ///
    /// Leading and trailing ASCII whitespace is ignored, and letters are compared without regard to ASCII case,
    /// as when [getting an encoding](https://encoding.spec.whatwg.org/#concept-encoding-get) from a label.
    /// Returns `None` when no charset has the label.
    #[must_use]
    fn select_label(&self, label: &str) -> Option<Self::Charset>;
}

impl<T: crate::CharsetRef + CharsetDetector + Copy> CharsetSelector for T {
    type Charset = T;

    #[inline]
    fn select(&self, bytes: &[u8]) -> (Self::Charset, DetectionResult) {
        (*self, self.detect(bytes))
    }

    #[inline]
    fn select_label(&self, label: &str) -> Option<Self::Charset> {
        has_label(self, label).then_some(*self)
    }
}

/// The label without leading and trailing ASCII whitespace.
#[inline]
#[expect(clippy::redundant_pub_crate, reason = "shared with the web selector")]
pub(crate) const fn trim_label(label: &str) -> &[u8] {
    label.as_bytes().trim_ascii()
}

/// Whether the trimmed `label` equals `name` without regard to ASCII case.
#[inline]
#[expect(clippy::redundant_pub_crate, reason = "shared with the web selector")]
pub(crate) const fn label_eq(label: &[u8], name: &str) -> bool {
    label.eq_ignore_ascii_case(name.as_bytes())
}

/// Whether `charset` has `label` as its name or one of its aliases, see [`CharsetSelector::select_label`].
#[inline]
#[expect(clippy::redundant_pub_crate, reason = "shared with the web selector")]
pub(crate) fn has_label<C: crate::CharsetRef + ?Sized>(charset: &C, label: &str) -> bool {
    let label = trim_label(label);
    label_eq(label, charset.charset_name())
        || charset
            .charset_alias()
            .iter()
            .any(|alias| label_eq(label, alias))
}

/// A charset detector that can select the most likely UTF charset from the given byte sequence.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct UtfDetector;

impl UtfDetector {
    /// Detect the if the bytes are UTF encoded.
    #[must_use]
    #[expect(
        clippy::missing_inline_in_public_items,
        reason = "a larger function that is not worth inlining"
    )]
    pub const fn detect_const(bytes: &[u8]) -> DetectionResult {
        let x = [
            crate::Utf8Encoding::detect_const(bytes),
            crate::Utf16Encoding::UTF16_BE.detect_const(bytes),
            crate::Utf16Encoding::UTF16_LE.detect_const(bytes),
            #[cfg(feature = "utf-32")]
            crate::Utf32Encoding::UTF32_BE.detect_const(bytes),
            #[cfg(feature = "utf-32")]
            crate::Utf32Encoding::UTF32_LE.detect_const(bytes),
        ];
        let mut pos = 0;
        let mut idx = 1;
        while idx < x.len() {
            // switch only to a strictly more certain result, so the first of the most certain is kept
            if !x[pos].le(x[idx]) {
                pos = idx;
            }
            idx += 1;
        }
        x[pos]
    }

    /// Select the most likely UTF charset from the given byte sequence.
    #[must_use]
    #[expect(
        clippy::missing_inline_in_public_items,
        reason = "a larger function that is not worth inlining"
    )]
    pub const fn select_const(bytes: &[u8]) -> (&'static dyn crate::CharsetRef, DetectionResult) {
        let x = [
            (
                &crate::Utf8Encoding as &'static dyn crate::CharsetRef,
                crate::Utf8Encoding::detect_const(bytes),
            ),
            (
                &crate::Utf16Encoding::UTF16_BE as &'static dyn crate::CharsetRef,
                crate::Utf16Encoding::UTF16_BE.detect_const(bytes),
            ),
            (
                &crate::Utf16Encoding::UTF16_LE as &'static dyn crate::CharsetRef,
                crate::Utf16Encoding::UTF16_LE.detect_const(bytes),
            ),
            #[cfg(feature = "utf-32")]
            (
                &crate::Utf32Encoding::UTF32_BE as &'static dyn crate::CharsetRef,
                crate::Utf32Encoding::UTF32_BE.detect_const(bytes),
            ),
            #[cfg(feature = "utf-32")]
            (
                &crate::Utf32Encoding::UTF32_LE as &'static dyn crate::CharsetRef,
                crate::Utf32Encoding::UTF32_LE.detect_const(bytes),
            ),
        ];

        let mut pos = 0;
        let mut idx = 1;
        while idx < x.len() {
            // switch only to a strictly more certain result, so the first of the most certain is kept
            if !x[pos].1.le(x[idx].1) {
                pos = idx;
            }
            idx += 1;
        }
        x[pos]
    }
}

impl CharsetDetector for UtfDetector {
    #[inline]
    fn detect(&self, bytes: &[u8]) -> DetectionResult {
        Self::detect_const(bytes)
    }
}

impl CharsetSelector for UtfDetector {
    type Charset = &'static dyn crate::CharsetRef;

    #[inline]
    fn select(&self, bytes: &[u8]) -> (Self::Charset, DetectionResult) {
        Self::select_const(bytes)
    }

    #[inline]
    fn select_label(&self, label: &str) -> Option<Self::Charset> {
        let charsets: &[&'static dyn crate::CharsetRef] = &[
            &crate::Utf8Encoding,
            &crate::Utf16Encoding::UTF16_BE,
            &crate::Utf16Encoding::UTF16_LE,
            #[cfg(feature = "utf-32")]
            &crate::Utf32Encoding::UTF32_BE,
            #[cfg(feature = "utf-32")]
            &crate::Utf32Encoding::UTF32_LE,
        ];
        charsets
            .iter()
            .copied()
            .find(|charset| has_label(*charset, label))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CharsetRef;

    /// The first alias, which tells the byte orders of UTF-16 apart.
    fn alias(charset: &dyn CharsetRef) -> &'static str {
        charset.charset_alias()[0]
    }

    #[test]
    fn utf_detector_keeps_the_most_certain() {
        let (charset, result) = UtfDetector::select_const(b"\xEF\xBB\xBFabc");
        assert_eq!(
            (alias(charset), result),
            ("utf-8", DetectionResult::Certain)
        );
        let (utf_16, utf_16_result) = UtfDetector::select_const(b"\xFF\xFEa\x00");
        assert_eq!(
            (alias(utf_16), utf_16_result),
            ("utf-16le", DetectionResult::Certain)
        );
        assert!(UtfDetector::detect_const(b"\xEF\xBB\xBFabc").is_certain());
    }

    #[cfg(feature = "utf-32")]
    #[test]
    fn utf_detector_detects_utf_32_le() {
        assert!(UtfDetector::detect_const(b"\xFF\xFE\x00\x00a\x00\x00\x00").is_certain());
    }

    #[test]
    fn select_label_of_a_single_charset() {
        assert_eq!(
            crate::UTF8
                .select_label(" \tUTF8\n")
                .map(|charset| charset.charset_name()),
            Some("utf-8")
        );
        assert_eq!(crate::UTF8.select_label("latin1"), None);
        assert_eq!(crate::UTF8.select_label("utf-8x"), None);
    }

    #[test]
    fn select_label_of_utf_detector() {
        for (label, expected) in [
            ("utf-8", Some("utf-8")),
            ("UTF-16BE", Some("utf-16be")),
            (" unicode ", Some("utf-16le")),
            ("big5", None),
        ] {
            assert_eq!(
                UtfDetector.select_label(label).map(alias),
                expected,
                "{label}"
            );
        }
    }
}
