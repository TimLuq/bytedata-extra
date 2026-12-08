/// An encoding for ASCII-7.
///
/// In general, you can use the UTF-8 encoding instead of ASCII-7.
/// The only reason to use ASCII-7 is if you need to *ensure* that the text is ASCII-only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[non_exhaustive]
pub struct Ascii7Encoding;

/// ASCII-7 encoding.
pub static ASCII7: Ascii7Encoding = Ascii7Encoding::new();

impl Ascii7Encoding {
    /// Create a new ASCII-7 encoding instance.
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
        decode_after_prefix(bytes, ascii_prefix_len(bytes))
    }

    /// Decode a ASCII-7 sequence.
    #[inline]
    #[must_use]
    pub const fn decode_const(&self, bytes: &[u8]) -> crate::DecodeResult {
        if bytes.is_empty() {
            return crate::DecodeResult::Empty;
        }
        decode_after_prefix(bytes, ascii_prefix_len_const(bytes))
    }

    /// Encode characters from the given bytes.
    #[inline]
    #[must_use]
    pub fn encode(&self, chars: &str) -> crate::EncodeResult {
        if chars.is_empty() {
            return crate::EncodeResult::Empty;
        }
        encode_after_prefix(chars, ascii_prefix_len(chars.as_bytes()))
    }

    /// Encode a ASCII-7 character sequence.
    #[inline]
    #[must_use]
    pub const fn encode_const(&self, chars: &str) -> crate::EncodeResult {
        if chars.is_empty() {
            return crate::EncodeResult::Empty;
        }
        encode_after_prefix(chars, ascii_prefix_len_const(chars.as_bytes()))
    }

    /// Detect if the given bytes are ASCII-7 encoded.
    #[inline]
    #[must_use]
    pub fn detect(bytes: &[u8]) -> crate::detect::DetectionResult {
        if bytes.is_empty() {
            return crate::DetectionResult::Incomplete;
        }
        if ascii_prefix_len(bytes) != bytes.len() || bytes.contains(&0) {
            return crate::detect::DetectionResult::Irrelevant;
        }
        if bytes.len() > 1024 {
            return crate::detect::DetectionResult::Certain;
        }
        crate::detect::DetectionResult::Tentative
    }

    /// Detect if the given bytes are ASCII-7 encoded.
    #[inline]
    #[must_use]
    pub const fn detect_const(bytes: &[u8]) -> crate::detect::DetectionResult {
        if bytes.is_empty() {
            return crate::detect::DetectionResult::Incomplete;
        }
        detect_const_inner(bytes)
    }
}

impl crate::Charset for Ascii7Encoding {
    const CHARSET_NAME: &'static str = "ascii-7";

    #[inline]
    fn charset_name(&self) -> &'static str {
        "us-ascii"
    }

    #[inline]
    fn size_hint(&self) -> (u16, u16) {
        (1, 4)
    }

    #[inline]
    fn charset_alias(&self) -> &[&'static str] {
        &[
            "us-ascii",
            "iso-ir-6",
            "ansi_x3.4-1968",
            "ansi_x3.4-1986",
            "iso_646.irv:1991",
            "iso646-us",
            "us",
            "ibm367",
            "cp367",
            "csascii",
        ]
    }
}

impl crate::detect::CharsetDetector for Ascii7Encoding {
    #[inline]
    fn detect(&self, bytes: &[u8]) -> crate::detect::DetectionResult {
        Self::detect_const(bytes)
    }
}

impl crate::CharsetDecoding for Ascii7Encoding {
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
        Self::decode_into_out(bytes, chars)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn decode_into_string(
        &self,
        bytes: &[u8],
        chars: &mut alloc::string::String,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        Self::decode_into_out(bytes, chars)
    }
}

impl crate::CharsetEncoding for Ascii7Encoding {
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

const fn detect_const_inner(bytes: &[u8]) -> crate::detect::DetectionResult {
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        if bytes[i] == 0 {
            return crate::detect::DetectionResult::Irrelevant;
        }
        if bytes[i] < 128 {
            i += 1;
            continue;
        }
        return crate::detect::DetectionResult::Irrelevant;
    }
    if len > 1024 {
        return crate::detect::DetectionResult::Certain;
    }
    crate::detect::DetectionResult::Tentative
}

/// Build the decode result for `bytes` given the length of its leading ASCII run.
#[inline]
const fn decode_after_prefix(bytes: &[u8], ascii_len: usize) -> crate::DecodeResult {
    if ascii_len != 0 {
        return crate::DecodeResult::Utf8(ascii_len as u64);
    }
    // a non-ASCII byte is never a valid ASCII-7 character
    crate::DecodeResult::InvalidChar(bytes[0] as u32, 1)
}

/// Build the encode result for `chars` given the length of its leading ASCII run.
#[inline]
const fn encode_after_prefix(chars: &str, ascii_len: usize) -> crate::EncodeResult {
    if ascii_len != 0 {
        return crate::EncodeResult::Utf8(ascii_len as u64);
    }
    let (ch, blen) = bytedata::const_utf8_char_next(chars.as_bytes());
    // SAFETY: `chars` is a valid non-empty `str`, so the first code point is a valid `char`.
    let ch = unsafe { char::from_u32_unchecked(ch) };
    #[expect(clippy::cast_possible_truncation)]
    crate::EncodeResult::InvalidChar(ch, blen as u16)
}

/// Returns the number of leading bytes in `bytes` that are ASCII (`< 0x80`).
///
/// Dispatches at runtime to the widest available SIMD implementation.
#[inline]
#[must_use]
#[expect(clippy::redundant_pub_crate)]
pub(crate) fn ascii_prefix_len(bytes: &[u8]) -> usize {
    #[cfg(all(target_arch = "x86_64", feature = "avx512bw"))]
    if bytes.len() >= 64 && is_x86_feature_detected!("avx512bw") {
        // SAFETY: avx512bw has been detected.
        return unsafe { ascii_prefix_len_avx512bw(bytes) };
    }

    #[cfg(all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx"))]
    if bytes.len() >= 32 && is_x86_feature_detected!("avx2") {
        // SAFETY: avx2 has been detected.
        return unsafe { ascii_prefix_len_avx2(bytes) };
    }

    if let Some(len) = crate::simd::ascii_prefix_len_simd(bytes) {
        return len;
    }

    ascii_prefix_len_const(bytes)
}

/// Returns the number of leading bytes in `bytes` that are ASCII (`< 0x80`).
///
/// Portable implementation checking 8 bytes at a time.
#[inline]
#[must_use]
#[expect(clippy::redundant_pub_crate)]
pub(crate) const fn ascii_prefix_len_const(bytes: &[u8]) -> usize {
    const HIGH_BITS: u64 = 0x8080_8080_8080_8080;
    let len = bytes.len();
    let ptr = bytes.as_ptr();
    let mut i = 0;
    while i + 8 <= len {
        // SAFETY: `i + 8 <= len`, so 8 bytes are readable from `ptr + i`.
        let word = unsafe { ptr.wrapping_add(i).cast::<u64>().read_unaligned() };
        // normalize so that the first byte in memory is the least significant byte
        let high = u64::from_le(word) & HIGH_BITS;
        if high != 0 {
            return i + (high.trailing_zeros() >> 3_u32) as usize;
        }
        i += 8;
    }
    while i < len {
        if bytes[i] >= 0x80 {
            return i;
        }
        i += 1;
    }
    len
}

#[cfg(all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx"))]
#[target_feature(enable = "avx2")]
unsafe fn ascii_prefix_len_avx2(bytes: &[u8]) -> usize {
    #[cfg(target_arch = "x86")]
    use core::arch::x86::{__m256i, _mm256_loadu_si256, _mm256_movemask_epi8};
    #[cfg(target_arch = "x86_64")]
    use core::arch::x86_64::{__m256i, _mm256_loadu_si256, _mm256_movemask_epi8};

    let len = bytes.len();
    let ptr = bytes.as_ptr();
    let mut i = 0;
    while i + 32 <= len {
        // SAFETY: `i + 32 <= len`, so 32 bytes are readable from `ptr + i`.
        #[expect(clippy::cast_ptr_alignment)]
        let data = unsafe { _mm256_loadu_si256(ptr.wrapping_add(i).cast::<__m256i>()) };
        // one bit per byte, set when the high bit of the byte is set
        #[expect(clippy::cast_sign_loss)]
        let mask = _mm256_movemask_epi8(data) as u32;
        if mask != 0 {
            return i + mask.trailing_zeros() as usize;
        }
        i += 32;
    }
    // SAFETY: `i <= len`.
    i + ascii_prefix_len_const(unsafe { bytes.get_unchecked(i..) })
}

#[cfg(all(target_arch = "x86_64", feature = "avx512bw"))]
#[target_feature(enable = "avx512bw", enable = "avx512f")]
unsafe fn ascii_prefix_len_avx512bw(bytes: &[u8]) -> usize {
    use core::arch::x86_64::{__m512i, _mm512_loadu_si512, _mm512_movepi8_mask};

    let len = bytes.len();
    let ptr = bytes.as_ptr();
    let mut i = 0;
    while i + 64 <= len {
        // SAFETY: `i + 64 <= len`, so 64 bytes are readable from `ptr + i`.
        #[expect(clippy::cast_ptr_alignment)]
        let data = unsafe { _mm512_loadu_si512(ptr.wrapping_add(i).cast::<__m512i>()) };
        // one bit per byte, set when the high bit of the byte is set
        let mask = _mm512_movepi8_mask(data);
        if mask != 0 {
            return i + mask.trailing_zeros() as usize;
        }
        i += 64;
    }
    // SAFETY: `i <= len`.
    let rest = unsafe { bytes.get_unchecked(i..) };
    #[cfg(feature = "avx")]
    if rest.len() >= 32 {
        // SAFETY: avx512bw implies avx2.
        return i + unsafe { ascii_prefix_len_avx2(rest) };
    }
    i + ascii_prefix_len_const(rest)
}

#[cfg(feature = "alloc")]
#[expect(
    clippy::multiple_inherent_impl,
    reason = "the generic bulk implementations"
)]
impl Ascii7Encoding {
    /// The bulk decoder for any output buffer.
    fn decode_into_out<O: crate::out_buf::StrOut + ?Sized>(
        bytes: &[u8],
        chars: &mut O,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        if bytes.is_empty() {
            return crate::ExhaustiveDecodeResult::Empty;
        }
        let ascii = ascii_prefix_len(bytes);
        if ascii == 0 {
            return crate::ExhaustiveDecodeResult::InvalidChar(u32::from(bytes[0]), 1);
        }
        // SAFETY: `ascii <= bytes.len()`.
        let text = unsafe { bytes.get_unchecked(..ascii) };
        // SAFETY: ASCII is valid UTF-8.
        chars.push_str(unsafe { core::str::from_utf8_unchecked(text) });
        #[expect(clippy::cast_possible_truncation)]
        let ascii = ascii as u32;
        crate::ExhaustiveDecodeResult::Decoded((ascii, ascii))
    }

    /// The bulk encoder for any output buffer.
    fn encode_into_out<O: crate::out_buf::BytesOut + ?Sized>(
        chars: &str,
        bytes: &mut O,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        if chars.is_empty() {
            return crate::ExhaustiveEncodeResult::Empty;
        }
        let ascii = ascii_prefix_len(chars.as_bytes());
        if ascii == 0 {
            return match encode_after_prefix(chars, 0) {
                crate::EncodeResult::InvalidChar(ch, len) => {
                    crate::ExhaustiveEncodeResult::InvalidChar(ch, len)
                }
                crate::EncodeResult::Incomplete => crate::ExhaustiveEncodeResult::Incomplete,
                crate::EncodeResult::Chunk(..)
                | crate::EncodeResult::Utf8(_)
                | crate::EncodeResult::Empty => crate::ExhaustiveEncodeResult::Empty,
            };
        }
        // SAFETY: `ascii <= chars.len()`.
        bytes.extend_from_slice(unsafe { chars.as_bytes().get_unchecked(..ascii) });
        #[expect(clippy::cast_possible_truncation)]
        let ascii = ascii as u32;
        crate::ExhaustiveEncodeResult::Encoded((ascii, ascii))
    }
}

#[cfg(test)]
mod tests;
