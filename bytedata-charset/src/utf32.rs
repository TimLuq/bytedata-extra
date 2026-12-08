use crate::{CharsetDecoding, CharsetEndian, DecodeResult};

/// An encoding for UTF-32LE and UTF-32BE.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
#[cfg_attr(docsrs, doc(cfg(feature = "utf-32")))]
pub struct Utf32Encoding(CharsetEndian);

/// UTF-32 little endian decoder.
#[cfg_attr(docsrs, doc(cfg(feature = "utf-32")))]
pub static UTF32_LE: Utf32Encoding = Utf32Encoding::UTF32_LE;
/// UTF-32 big endian decoder.
#[cfg_attr(docsrs, doc(cfg(feature = "utf-32")))]
pub static UTF32_BE: Utf32Encoding = Utf32Encoding::UTF32_BE;

impl Utf32Encoding {
    /// UTF-32 little endian decoder.
    pub const UTF32_LE: Self = Self::new(CharsetEndian::Little);
    /// UTF-32 big endian decoder.
    pub const UTF32_BE: Self = Self::new(CharsetEndian::Big);

    /// Create a new UTF-32 decoder with the specified endianness.
    #[inline]
    #[must_use]
    pub const fn new(endian: CharsetEndian) -> Self {
        Self(endian)
    }

    /// Decode a UTF-32 byte sequence.
    #[must_use]
    #[inline]
    pub const fn decode_const(self, bytes: &[u8]) -> DecodeResult {
        if bytes.is_empty() {
            return DecodeResult::Empty;
        }
        if bytes.len() < 4 {
            return DecodeResult::Incomplete;
        }
        let bytes: *const u8 = bytes.as_ptr();
        // SAFETY: bytes is at least 4 bytes long, so it is safe to read 4 unaligned bytes
        let base = unsafe { core::ptr::read_unaligned(bytes.cast::<u32>()) };
        let base = match self.0 {
            CharsetEndian::Big => u32::from_be(base),
            CharsetEndian::Little => u32::from_le(base),
        };
        match char::from_u32(base) {
            Some(ch) => DecodeResult::Char(ch, 4),
            None => DecodeResult::InvalidChar(base, 4),
        }
    }

    fn encode_inner(self, chars: &str) -> crate::EncodeResult {
        let mut buf = [0_u32; 3];
        let mut buf_use = 0;
        for (idx, ch) in chars.char_indices() {
            if buf_use == 3 {
                // SAFETY: buf is filled with valid u32 values in the correct endianness
                let buf = unsafe { core::mem::transmute::<[u32; 3], [u8; 12]>(buf) };
                #[expect(clippy::cast_possible_truncation)]
                return crate::EncodeResult::Chunk(
                    bytedata::ByteChunk::from_array(&buf),
                    idx as u16,
                );
            }
            let ch = ch as u32;
            buf[buf_use] = match self.0 {
                CharsetEndian::Big => ch.to_be(),
                CharsetEndian::Little => ch.to_le(),
            };
            buf_use += 1;
        }
        if buf_use == 0 {
            return crate::EncodeResult::Empty;
        }
        // SAFETY: buf is partially(?) filled with valid u32 values in the correct endianness
        let buf = unsafe { core::mem::transmute::<[u32; 3], [u8; 12]>(buf) };
        #[expect(clippy::cast_possible_truncation)]
        crate::EncodeResult::Chunk(
            bytedata::ByteChunk::from_slice(&buf[0..(buf_use << 2)]),
            chars.len() as u16,
        )
    }

    /// Detect the if the bytes are UTF-32 encoded.
    #[inline]
    #[must_use]
    pub const fn detect_const(self, bytes: &[u8]) -> crate::detect::DetectionResult {
        match self.0 {
            CharsetEndian::Big => detect_be(bytes),
            CharsetEndian::Little => detect_le(bytes),
        }
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "utf-32")))]
impl crate::Charset for Utf32Encoding {
    const CHARSET_NAME: &'static str = "utf-32";

    #[inline]
    fn size_hint(&self) -> (u16, u16) {
        (4, 4)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "utf-32")))]
impl CharsetDecoding for Utf32Encoding {
    #[inline]
    fn decode(&self, bytes: &[u8]) -> DecodeResult {
        Self::decode_const(*self, bytes)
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

/// Decode complete UTF-32 units into `out` until an invalid unit, returning `(consumed, written)`.
#[cfg(feature = "alloc")]
fn decode_units(
    bytes: &[u8],
    big_endian: bool,
    out: &mut [core::mem::MaybeUninit<u8>],
) -> (usize, usize) {
    if big_endian {
        decode_units_endian::<true>(bytes, out)
    } else {
        decode_units_endian::<false>(bytes, out)
    }
}

/// Read a UTF-32 unit in the given endianness.
#[cfg(feature = "alloc")]
#[inline]
const fn read_unit<const BIG: bool>(unit: [u8; 4]) -> u32 {
    if BIG {
        u32::from_be_bytes(unit)
    } else {
        u32::from_le_bytes(unit)
    }
}

/// [`decode_units`] for a fixed endianness.
#[cfg(feature = "alloc")]
#[inline(always)]
#[expect(clippy::cast_possible_truncation, reason = "checked to be ASCII")]
#[expect(
    clippy::inline_always,
    reason = "instantiated once per endianness in a hot loop"
)]
fn decode_units_endian<const BIG: bool>(
    bytes: &[u8],
    out: &mut [core::mem::MaybeUninit<u8>],
) -> (usize, usize) {
    let units = bytes.as_chunks::<4>().0;
    let cap = out.len();
    let ptr = out.as_mut_ptr().cast::<u8>();
    let mut read = 0;
    let mut written = 0;
    while let Some(rest) = units.get(read..)
        && let Some(&first) = rest.first()
    {
        if cap - written >= 8
            && let Some(block) = rest.first_chunk::<8>()
        {
            let block = block.map(read_unit::<BIG>);
            // 8 ASCII units at once
            if block.iter().fold(0, |acc, &unit| acc | unit) < 0x80 {
                // SAFETY: there is room for 8 bytes at `written`.
                let dst = unsafe { ptr.add(written) }.cast::<[u8; 8]>();
                // SAFETY: as above.
                unsafe { dst.write_unaligned(block.map(|unit| unit as u8)) };
                read += 8;
                written += 8;
                continue;
            }
        }
        let Some(ch) = char::from_u32(read_unit::<BIG>(first)) else {
            break;
        };
        let len = ch.len_utf8();
        if cap - written < 4 {
            if cap - written < len {
                break;
            }
            let mut buf = [0_u8; 4];
            ch.encode_utf8(&mut buf);
            // SAFETY: there is room for `len` bytes at `written`.
            let dst = unsafe { ptr.add(written) };
            // SAFETY: as above.
            unsafe { core::ptr::copy_nonoverlapping(buf.as_ptr(), dst, len) };
        } else {
            let mut buf = [0_u8; 4];
            ch.encode_utf8(&mut buf);
            // SAFETY: there is room for 4 bytes at `written`; only `len` of them are counted.
            let dst = unsafe { ptr.add(written) }.cast::<[u8; 4]>();
            // SAFETY: as above.
            unsafe { dst.write_unaligned(buf) };
        }
        written += len;
        read += 1;
    }
    (read * 4, written)
}

#[cfg_attr(docsrs, doc(cfg(feature = "utf-32")))]
impl crate::CharsetEncoding for Utf32Encoding {
    #[inline]
    fn encode(&self, chars: &str) -> crate::EncodeResult {
        let len = chars.len();
        if len == 0 {
            return crate::EncodeResult::Empty;
        }
        self.encode_inner(chars)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn encode_into(
        &self,
        chars: &str,
        bytes: &mut bytedata::SharedBytesBuilder,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        self.encode_into_out(chars, bytes)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn encode_into_vec(
        &self,
        chars: &str,
        bytes: &mut alloc::vec::Vec<u8>,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        self.encode_into_out(chars, bytes)
    }

    #[cfg(feature = "bytes_1")]
    #[inline]
    fn encode_into_bytes(
        &self,
        chars: &str,
        bytes: &mut bytes_1::BytesMut,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        self.encode_into_out(chars, bytes)
    }
}

/// Encode `chars` as UTF-32 into `out` while there is room, returning `(consumed, written)`.
#[cfg(feature = "alloc")]
fn encode_units(
    chars: &str,
    big_endian: bool,
    out: &mut [core::mem::MaybeUninit<u8>],
) -> (usize, usize) {
    if big_endian {
        encode_units_endian::<true>(chars, out)
    } else {
        encode_units_endian::<false>(chars, out)
    }
}

/// Write a UTF-32 unit in the given endianness.
#[cfg(feature = "alloc")]
#[inline]
const fn unit_bytes<const BIG: bool>(cp: u32) -> [u8; 4] {
    if BIG {
        cp.to_be_bytes()
    } else {
        cp.to_le_bytes()
    }
}

/// [`encode_units`] for a fixed endianness.
#[cfg(feature = "alloc")]
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "instantiated once per endianness in a hot loop"
)]
fn encode_units_endian<const BIG: bool>(
    chars: &str,
    out: &mut [core::mem::MaybeUninit<u8>],
) -> (usize, usize) {
    let bytes = chars.as_bytes();
    let units = out.len() >> 2_u32;
    let ptr = out.as_mut_ptr().cast::<[u8; 4]>();
    let mut read = 0;
    let mut written = 0;
    while written < units
        && let Some(rest) = bytes.get(read..)
        && !rest.is_empty()
    {
        if units - written >= 8
            && let Some(&block) = rest.first_chunk::<8>()
            && u64::from_ne_bytes(block) & 0x8080_8080_8080_8080 == 0
        {
            // 8 ASCII characters at once
            // SAFETY: there is room for 8 units at `written`.
            let dst = unsafe { ptr.add(written) }.cast::<[[u8; 4]; 8]>();
            // SAFETY: as above.
            unsafe { dst.write_unaligned(block.map(|byte| unit_bytes::<BIG>(u32::from(byte)))) };
            read += 8;
            written += 8;
            continue;
        }
        // SAFETY: `read` is on a character boundary of `chars`, before its end.
        let ch = unsafe { chars.get_unchecked(read..) }.chars().next();
        let Some(ch) = ch else { break };
        // SAFETY: `written < units`.
        let dst = unsafe { ptr.add(written) };
        // SAFETY: as above.
        unsafe { dst.write_unaligned(unit_bytes::<BIG>(ch as u32)) };
        read += ch.len_utf8();
        written += 1;
    }
    (read, written * 4)
}

#[must_use]
#[expect(clippy::missing_asserts_for_indexing)]
const fn detect_be(bytes: &[u8]) -> crate::detect::DetectionResult {
    let len = bytes.len();
    if len < 4 {
        return crate::detect::DetectionResult::Incomplete;
    }
    // UTF-32BE BOM
    if bytes[0] == 0x00 && bytes[1] == 0x00 && bytes[2] == 0xFE && bytes[3] == 0xFF {
        return crate::detect::DetectionResult::Certain;
    }

    let bytes: *const u8 = bytes.as_ptr();

    // when no BOM is present, check for bytes matching UTF-32BE
    let mut i = 0;
    while i + 4 <= len {
        // SAFETY: the length check guarantees that the `base+i`` pointer is valid and has at least 4 bytes
        let bytes = unsafe { bytes.add(i) };
        // SAFETY: bytes is at least 4 bytes long, so it is safe to read 4 unaligned bytes
        let ch = u32::from_be(unsafe { core::ptr::read_unaligned(bytes.cast::<u32>()) });
        if char::from_u32(ch).is_none() {
            return crate::detect::DetectionResult::Irrelevant;
        }
        i += 4;
    }
    if i < 16 {
        crate::detect::DetectionResult::Incomplete
    } else {
        crate::detect::DetectionResult::Tentative
    }
}

#[expect(clippy::missing_asserts_for_indexing)]
const fn detect_le(bytes: &[u8]) -> crate::detect::DetectionResult {
    let len = bytes.len();
    if len < 4 {
        return crate::detect::DetectionResult::Incomplete;
    }
    // UTF-32LE BOM
    if bytes[0] == 0xFF && bytes[1] == 0xFE && bytes[2] == 0x00 && bytes[3] == 0x00 {
        return crate::detect::DetectionResult::Certain;
    }

    let bytes: *const u8 = bytes.as_ptr();

    // when no BOM is present, check for bytes matching UTF-32LE
    let mut i = 0;
    while i + 4 <= len {
        // SAFETY: the length check guarantees that the `base+i`` pointer is valid and has at least 4 bytes
        let bytes = unsafe { bytes.add(i) };
        // SAFETY: bytes is at least 4 bytes long, so it is safe to read 4 unaligned bytes
        let ch = u32::from_le(unsafe { core::ptr::read_unaligned(bytes.cast::<u32>()) });
        if char::from_u32(ch).is_none() {
            return crate::detect::DetectionResult::Irrelevant;
        }
        i += 4;
    }
    if i < 16 {
        crate::detect::DetectionResult::Incomplete
    } else {
        crate::detect::DetectionResult::Tentative
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "utf-32")))]
impl crate::detect::CharsetDetector for Utf32Encoding {
    #[inline]
    fn detect(&self, bytes: &[u8]) -> crate::detect::DetectionResult {
        match self.0 {
            CharsetEndian::Big => detect_be(bytes),
            CharsetEndian::Little => detect_le(bytes),
        }
    }
}

#[cfg(feature = "alloc")]
#[expect(
    clippy::multiple_inherent_impl,
    reason = "the generic bulk implementations"
)]
impl Utf32Encoding {
    /// The bulk decoder for any output buffer.
    fn decode_into_out<O: crate::out_buf::StrOut + ?Sized>(
        self,
        bytes: &[u8],
        chars: &mut O,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        let units = bytes.len() >> 2_u32;
        if units == 0 {
            return match self.decode_const(bytes) {
                DecodeResult::Incomplete => crate::ExhaustiveDecodeResult::Incomplete,
                DecodeResult::Char(..)
                | DecodeResult::MultiChar(..)
                | DecodeResult::InvalidChar(..)
                | DecodeResult::Utf8(_)
                | DecodeResult::Empty => crate::ExhaustiveDecodeResult::Empty,
            };
        }
        // every unit becomes at most 4 bytes of UTF-8
        chars.reserve(units * 4);
        let big_endian = matches!(self.0, CharsetEndian::Big);
        // SAFETY: `decode_units` writes complete UTF-8 encoded characters, initializes
        // every byte it reports as written and never reads from `out`.
        let (consumed, written) = unsafe {
            chars.apply_unfilled_uninit(|out| {
                let result = decode_units(bytes, big_endian, out);
                (result, result.1)
            })
        };
        if consumed == 0 {
            return match self.decode_const(bytes) {
                DecodeResult::InvalidChar(data, len) => {
                    crate::ExhaustiveDecodeResult::InvalidChar(data, len)
                }
                // only reachable when the builder is at its size limit
                DecodeResult::Char(..)
                | DecodeResult::MultiChar(..)
                | DecodeResult::Utf8(_)
                | DecodeResult::Incomplete
                | DecodeResult::Empty => crate::ExhaustiveDecodeResult::Empty,
            };
        }
        #[expect(clippy::cast_possible_truncation)]
        crate::ExhaustiveDecodeResult::Decoded((consumed as u32, written as u32))
    }

    /// The bulk encoder for any output buffer.
    fn encode_into_out<O: crate::out_buf::BytesOut + ?Sized>(
        self,
        chars: &str,
        bytes: &mut O,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        if chars.is_empty() {
            return crate::ExhaustiveEncodeResult::Empty;
        }
        // every character becomes 4 bytes, and is at least 1 byte of UTF-8
        bytes.reserve(chars.len().saturating_mul(4));
        let big_endian = matches!(self.0, CharsetEndian::Big);
        // SAFETY: `encode_units` initializes every byte it reports as written and never reads from `out`.
        let (consumed, written) = unsafe {
            bytes.apply_unfilled_uninit(|out| {
                let result = encode_units(chars, big_endian, out);
                (result, result.1)
            })
        };
        if consumed == 0 {
            // the builder is at its size limit
            return crate::ExhaustiveEncodeResult::Overflow;
        }
        #[expect(clippy::cast_possible_truncation)]
        crate::ExhaustiveEncodeResult::Encoded((consumed as u32, written as u32))
    }
}

#[cfg(test)]
#[cfg(feature = "alloc")]
#[expect(
    clippy::indexing_slicing,
    clippy::integer_division,
    clippy::expect_used,
    clippy::string_slice,
    clippy::shadow_unrelated,
    clippy::min_ident_chars,
    reason = "tests"
)]
mod tests {
    use alloc::string::String;
    use alloc::vec::Vec;
    use core::mem::MaybeUninit;

    /// Texts with ASCII runs of every length around the blocks of 8 units.
    fn texts() -> Vec<String> {
        let mut out = Vec::new();
        for run in 0..20 {
            for other in ["", "å", "€", "🐷", "\u{7F}\u{80}"] {
                let mut text = String::new();
                for k in 0..3 {
                    text.extend(core::iter::repeat_n('a', run + k));
                    text.push_str(other);
                }
                out.push(text);
            }
        }
        out
    }

    fn init(out: &[MaybeUninit<u8>], len: usize) -> Vec<u8> {
        // SAFETY: the first `len` bytes were reported as written.
        out[..len]
            .iter()
            .map(|byte| unsafe { byte.assume_init() })
            .collect()
    }

    #[test]
    fn bulk_units() {
        for text in texts() {
            for big_endian in [false, true] {
                let units: Vec<u8> = text
                    .chars()
                    .flat_map(|ch| {
                        if big_endian {
                            (ch as u32).to_be_bytes()
                        } else {
                            (ch as u32).to_le_bytes()
                        }
                    })
                    .collect();
                for cap in 0..units.len() + 8 {
                    let mut out = alloc::vec![MaybeUninit::uninit(); cap];
                    let (consumed, written) = super::encode_units(&text, big_endian, &mut out);
                    assert_eq!(
                        written,
                        (cap / 4).min(units.len() / 4) * 4,
                        "{text:?} {cap}"
                    );
                    assert_eq!(init(&out, written), units[..written], "{text:?} {cap}");
                    assert_eq!(text[..consumed].chars().count() * 4, written);

                    let mut out = alloc::vec![MaybeUninit::uninit(); cap];
                    let (consumed, written) = super::decode_units(&units, big_endian, &mut out);
                    let decoded = String::from_utf8(init(&out, written)).expect("whole characters");
                    assert!(text.starts_with(&decoded), "{text:?} {cap}");
                    assert_eq!(consumed, decoded.chars().count() * 4);
                    let next = text[decoded.len()..].chars().next();
                    assert!(
                        next.is_none_or(|ch| cap - written < ch.len_utf8()),
                        "{text:?} {cap}"
                    );
                }
                // an invalid unit at every position stops the decoding there
                for at in 0..units.len() / 4 {
                    for bad in [0xD800_u32, 0xDFFF, 0x11_0000, 0xFFFF_FFFF] {
                        let mut units = units.clone();
                        let bad = if big_endian {
                            bad.to_be_bytes()
                        } else {
                            bad.to_le_bytes()
                        };
                        units[at * 4..at * 4 + 4].copy_from_slice(&bad);
                        let mut out = alloc::vec![MaybeUninit::uninit(); units.len()];
                        let (consumed, written) = super::decode_units(&units, big_endian, &mut out);
                        assert_eq!(consumed, at * 4, "{text:?} {at}");
                        let expected: String = text.chars().take(at).collect();
                        assert_eq!(init(&out, written), expected.as_bytes());
                    }
                }
            }
        }
    }
}
