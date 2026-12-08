/// An encoding for UTF-8.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[non_exhaustive]
pub struct Utf8Encoding;

/// UTF-8 encoding.
pub static UTF8: Utf8Encoding = Utf8Encoding::new();

impl Utf8Encoding {
    /// Create a new UTF-8 encoding instance.
    #[inline]
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Decode characters from the given bytes.
    #[inline]
    #[must_use]
    pub fn decode(&self, bytes: &[u8]) -> crate::DecodeResult {
        if bytes.is_empty() {
            return crate::DecodeResult::Empty;
        }
        decode_from(bytes, crate::simd::utf8_valid_start(bytes))
    }

    /// Encode characters from the given bytes.
    #[inline]
    #[must_use]
    #[expect(clippy::missing_const_for_fn)]
    pub fn encode(&self, chars: &str) -> crate::EncodeResult {
        if chars.is_empty() {
            return crate::EncodeResult::Empty;
        }
        crate::EncodeResult::Utf8(chars.len() as u64)
    }

    /// Decode a UTF-8 byte sequence.
    #[inline]
    #[must_use]
    pub const fn decode_const(&self, bytes: &[u8]) -> crate::DecodeResult {
        if bytes.is_empty() {
            return crate::DecodeResult::Empty;
        }
        decode_const_inner(bytes)
    }

    /// Encode a UTF-8 character sequence.
    #[inline]
    #[must_use]
    pub const fn encode_const(&self, chars: &str) -> crate::EncodeResult {
        if chars.is_empty() {
            return crate::EncodeResult::Empty;
        }
        crate::EncodeResult::Utf8(chars.len() as u64)
    }

    /// Detect if the given bytes are UTF-8 encoded.
    #[inline]
    #[must_use]
    pub const fn detect_const(bytes: &[u8]) -> crate::detect::DetectionResult {
        if bytes.is_empty() {
            return crate::detect::DetectionResult::Incomplete;
        }
        detect_const_inner(bytes)
    }
}

impl crate::Charset for Utf8Encoding {
    const CHARSET_NAME: &'static str = "utf-8";

    #[inline]
    fn size_hint(&self) -> (u16, u16) {
        (1, 4)
    }

    #[inline]
    fn charset_alias(&self) -> &[&'static str] {
        &[
            // IANA
            Self::CHARSET_NAME,
            "csutf8",
            // extra
            "utf8",
            "unicode-1-1-utf-8",
            "unicode11utf8",
            "unicode20utf8",
            "x-unicode20utf8",
        ]
    }
}

impl crate::detect::CharsetDetector for Utf8Encoding {
    #[inline]
    fn detect(&self, bytes: &[u8]) -> crate::detect::DetectionResult {
        Self::detect_const(bytes)
    }
}

impl crate::CharsetDecoding for Utf8Encoding {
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
        self.decode_into_out(bytes, chars)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn decode_into_string(
        &self,
        bytes: &[u8],
        chars: &mut alloc::string::String,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        self.decode_into_out(bytes, chars)
    }
}

impl crate::CharsetEncoding for Utf8Encoding {
    #[inline]
    fn encode(&self, chars: &str) -> crate::EncodeResult {
        Self::encode_const(self, chars)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn encode_into(
        &self,
        chars: &str,
        bytes: &mut bytedata::SharedBytesBuilder,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        Self::encode_into_out(chars, bytes)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn encode_into_vec(
        &self,
        chars: &str,
        bytes: &mut alloc::vec::Vec<u8>,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        Self::encode_into_out(chars, bytes)
    }

    #[cfg(feature = "bytes_1")]
    #[inline]
    fn encode_into_bytes(
        &self,
        chars: &str,
        bytes: &mut bytes_1::BytesMut,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        Self::encode_into_out(chars, bytes)
    }
}

#[expect(clippy::missing_asserts_for_indexing)]
const fn detect_const_inner(bytes: &[u8]) -> crate::detect::DetectionResult {
    let len = bytes.len();
    if bytes.is_empty() {
        return crate::detect::DetectionResult::Incomplete;
    }
    if bytes[0] == 0xEF {
        if len == 1 {
            return crate::detect::DetectionResult::Incomplete;
        }
        if bytes[1] == 0xBB {
            if len == 2 {
                return crate::detect::DetectionResult::Incomplete;
            }
            if bytes[2] == 0xBF {
                return crate::detect::DetectionResult::Certain;
            }
        }
        return crate::detect::DetectionResult::Irrelevant;
    }
    let mut i = 0;
    while i < len {
        if bytes[i] == 0 {
            return crate::detect::DetectionResult::Irrelevant;
        }
        if bytes[i] < 128 {
            i += 1;
            continue;
        }
        if bytes[i] & 0b1110_0000 == 0b1100_0000 {
            if i + 1 < len {
                if bytes[i + 1] & 0b1100_0000 == 0b1000_0000 {
                    i += 2;
                    continue;
                }
                return crate::detect::DetectionResult::Irrelevant;
            }
            if len >= 1024 {
                return crate::detect::DetectionResult::Certain;
            }
            return crate::detect::DetectionResult::Tentative;
        }

        return crate::detect::DetectionResult::Irrelevant;
    }
    crate::detect::DetectionResult::Tentative
}

/// Length of the longest prefix of `bytes` that is valid UTF-8, equivalent to [`core::str::Utf8Error::valid_up_to`].
#[inline]
#[must_use]
#[expect(clippy::redundant_pub_crate)]
#[cfg_attr(
    not(any(feature = "alloc", feature = "java")),
    expect(dead_code, reason = "only used by bulk decoding and the Java decoder")
)]
pub(crate) fn valid_prefix_len(bytes: &[u8]) -> usize {
    let start = crate::simd::utf8_valid_start(bytes);
    // SAFETY: `start <= bytes.len()`.
    let rest = unsafe { bytes.get_unchecked(start..) };
    match core::str::from_utf8(rest) {
        Ok(_) => bytes.len(),
        Err(err) => start + err.valid_up_to(),
    }
}

/// Finish decoding when `bytes[..start]` is already known to be valid UTF-8 ending on a character boundary.
#[inline]
fn decode_from(bytes: &[u8], start: usize) -> crate::DecodeResult {
    debug_assert!(start <= bytes.len(), "start must be within the input");
    // SAFETY: `start <= bytes.len()`.
    let rest = unsafe { bytes.get_unchecked(start..) };
    match core::str::from_utf8(rest) {
        Ok(_) => crate::DecodeResult::Utf8(bytes.len() as u64),
        Err(err) => {
            let valid = start + err.valid_up_to();
            if valid != 0 {
                return crate::DecodeResult::Utf8(valid as u64);
            }
            if err.error_len().is_some() {
                crate::DecodeResult::InvalidChar(u32::from(bytes[0]), 1)
            } else {
                crate::DecodeResult::Incomplete
            }
        }
    }
}

#[inline]
#[must_use]
const fn decode_const_inner(bytes: &[u8]) -> crate::DecodeResult {
    match core::str::from_utf8(bytes) {
        Ok(st) => crate::DecodeResult::Utf8(st.len() as u64),
        Err(err) => {
            let vp = err.valid_up_to();
            if vp != 0 {
                return crate::DecodeResult::Utf8(vp as u64);
            }
            if err.error_len().is_some() {
                crate::DecodeResult::InvalidChar(bytes[0] as u32, 1)
            } else {
                crate::DecodeResult::Incomplete
            }
        }
    }
}

#[cfg(feature = "alloc")]
#[expect(
    clippy::multiple_inherent_impl,
    reason = "the generic bulk implementations"
)]
impl Utf8Encoding {
    /// The bulk decoder for any output buffer.
    fn decode_into_out<O: crate::out_buf::StrOut + ?Sized>(
        self,
        bytes: &[u8],
        chars: &mut O,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        let valid = valid_prefix_len(bytes);
        if valid == 0 {
            return match Self::decode(&self, bytes) {
                crate::DecodeResult::InvalidChar(ch, len) => {
                    crate::ExhaustiveDecodeResult::InvalidChar(ch, len)
                }
                crate::DecodeResult::Incomplete => crate::ExhaustiveDecodeResult::Incomplete,
                crate::DecodeResult::Char(..)
                | crate::DecodeResult::MultiChar(..)
                | crate::DecodeResult::Utf8(_)
                | crate::DecodeResult::Empty => crate::ExhaustiveDecodeResult::Empty,
            };
        }
        // SAFETY: `valid <= bytes.len()`.
        let text = unsafe { bytes.get_unchecked(..valid) };
        // SAFETY: the first `valid` bytes have been validated as UTF-8.
        chars.push_str(unsafe { core::str::from_utf8_unchecked(text) });
        #[expect(clippy::cast_possible_truncation)]
        let valid = valid as u32;
        crate::ExhaustiveDecodeResult::Decoded((valid, valid))
    }

    /// The bulk encoder for any output buffer.
    fn encode_into_out<O: crate::out_buf::BytesOut + ?Sized>(
        chars: &str,
        bytes: &mut O,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        if chars.is_empty() {
            return crate::ExhaustiveEncodeResult::Empty;
        }
        bytes.extend_from_slice(chars.as_bytes());
        #[expect(clippy::cast_possible_truncation)]
        let len = chars.len() as u32;
        crate::ExhaustiveEncodeResult::Encoded((len, len))
    }
}

#[cfg(test)]
mod tests;
