#![allow(
    clippy::inline_always,
    clippy::missing_asserts_for_indexing,
    clippy::integer_division,
    clippy::default_numeric_fallback,
    clippy::else_if_without_else,
    clippy::large_stack_arrays,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    reason = "const table construction and small inlined lookups with checked bounds"
)]

mod big5_cp;

#[cfg(test)]
mod tests;

use big5_cp::BIG5_CP;

/// The first pointer of [`BIG5_CP`].
const FIRST_POINTER: usize = 942;

/// The lowest pointer used when encoding; the pointers below are only decoded (mostly HKSCS extensions).
const FIRST_ENCODE_POINTER: usize = (0xA1 - 0x81) * 157;

/// BIG5 encoding. A legacy encoding for traditional Chinese characters.
///
/// This is the Big5 encoding of the [WHATWG Encoding Standard](https://encoding.spec.whatwg.org/#big5),
/// which includes the HKSCS extensions when decoding.
/// Use [`UTF-8`] or [`UTF-16`] instead if possible.
///
/// Four byte sequences (`88 62`, `88 64`, `88 A3` and `88 A5`) decode to two characters each,
/// which [`Big5Encoding::decode_const`] reports as [`DecodeResult::MultiChar`](crate::DecodeResult::MultiChar).
///
/// [`UTF-8`]: crate::Utf8Encoding
/// [`UTF-16`]: crate::Utf16Encoding
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[non_exhaustive]
#[repr(transparent)]
#[cfg_attr(docsrs, doc(cfg(feature = "big5")))]
pub struct Big5Encoding;

/// BIG5 encoding.
#[cfg_attr(docsrs, doc(cfg(feature = "big5")))]
pub static BIG5: Big5Encoding = Big5Encoding::new();

impl Big5Encoding {
    /// Create a new BIG5 encoding instance.
    #[inline]
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Decode a BIG5 byte sequence.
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
        match decode_char(bytes) {
            Decoded::Char(ch, len) => crate::DecodeResult::Char(ch, len as u32),
            Decoded::Pair(first, second) => crate::DecodeResult::MultiChar(first, second, 2),
            Decoded::Invalid(data, len) => crate::DecodeResult::InvalidChar(data, len),
            Decoded::Incomplete => crate::DecodeResult::Incomplete,
        }
    }

    /// Encode a BIG5 character sequence.
    #[inline]
    #[must_use]
    pub const fn encode_const(&self, chars: &str) -> crate::EncodeResult {
        let bytes = chars.as_bytes();
        if bytes.is_empty() {
            return crate::EncodeResult::Empty;
        }
        let ascii = crate::ascii7::ascii_prefix_len_const(bytes);
        if ascii != 0 {
            return crate::EncodeResult::Utf8(ascii as u64);
        }
        let mut chunk = [0_u8; 14];
        let mut chunk_len = 0;
        let mut consumed = 0;
        // every character in a chunk is non-ASCII and encodes into 2 bytes
        while consumed < bytes.len() && chunk_len < chunk.len() && bytes[consumed] >= 0x80 {
            let (cp, len) = next_char(bytes, consumed);
            let pointer = encode_pointer(cp);
            if pointer == 0 {
                break;
            }
            let (lead, trail) = pointer_bytes(pointer);
            chunk[chunk_len] = lead;
            chunk[chunk_len + 1] = trail;
            chunk_len += 2;
            consumed += len;
        }
        if chunk_len == 0 {
            let (cp, len) = next_char(bytes, 0);
            // SAFETY: `cp` was decoded from a `str`.
            let ch = unsafe { char::from_u32_unchecked(cp) };
            #[expect(clippy::cast_possible_truncation)]
            return crate::EncodeResult::InvalidChar(ch, len as u16);
        }
        let chunk = match bytedata::const_slice(&chunk, 0..chunk_len) {
            Some(chunk) => chunk,
            None => &[],
        };
        #[expect(clippy::cast_possible_truncation)]
        crate::EncodeResult::Chunk(bytedata::ByteChunk::from_slice(chunk), consumed as u16)
    }

    /// Detect if the given bytes are BIG5 encoded.
    #[inline]
    #[must_use]
    pub const fn detect_const(bytes: &[u8]) -> crate::detect::DetectionResult {
        if bytes.is_empty() {
            return crate::detect::DetectionResult::Incomplete;
        }
        detect_const_inner(bytes)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "big5")))]
impl crate::Charset for Big5Encoding {
    const CHARSET_NAME: &'static str = "big5";

    #[inline]
    fn size_hint(&self) -> (u16, u16) {
        (1, 2)
    }

    #[inline]
    fn charset_alias(&self) -> &[&'static str] {
        &[
            // IANA
            Self::CHARSET_NAME,
            "csbig5",
            // other
            "cn-big5",
            "x-x-big5",
            "big5-hkscs",
        ]
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "big5")))]
impl crate::detect::CharsetDetector for Big5Encoding {
    #[inline]
    fn detect(&self, bytes: &[u8]) -> crate::detect::DetectionResult {
        Self::detect_const(bytes)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "big5")))]
impl crate::CharsetDecoding for Big5Encoding {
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

#[cfg_attr(docsrs, doc(cfg(feature = "big5")))]
impl crate::CharsetEncoding for Big5Encoding {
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

/// A decoded non-ASCII character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Decoded {
    /// A character and the number of bytes it was decoded from.
    Char(char, usize),
    /// Two characters decoded from 2 bytes.
    Pair(char, char),
    /// Invalid data and the number of bytes to skip.
    Invalid(u32, u32),
    /// More bytes are needed.
    Incomplete,
}

/// Decode the non-ASCII character at the start of `bytes`.
#[inline]
const fn decode_char(bytes: &[u8]) -> Decoded {
    let lead = bytes[0];
    if lead < 0x81 || lead == 0xFF {
        return Decoded::Invalid(lead as u32, 1);
    }
    if bytes.len() < 2 {
        return Decoded::Incomplete;
    }
    let trail = bytes[1];
    let offset = if trail < 0x7F { 0x40 } else { 0x62 };
    if matches!(trail, 0x40..=0x7E | 0xA1..=0xFE) {
        let pointer = (lead as usize - 0x81) * 157 + (trail as usize - offset);
        match pointer {
            1133 => return Decoded::Pair('\u{CA}', '\u{304}'),
            1135 => return Decoded::Pair('\u{CA}', '\u{30C}'),
            1164 => return Decoded::Pair('\u{EA}', '\u{304}'),
            1166 => return Decoded::Pair('\u{EA}', '\u{30C}'),
            _ => {}
        }
        if pointer >= FIRST_POINTER && pointer - FIRST_POINTER < BIG5_CP.len() {
            let ch = BIG5_CP[pointer - FIRST_POINTER];
            if ch != '\0' {
                return Decoded::Char(ch, 2);
            }
        }
    }
    if trail < 0x80 {
        // the second byte is ASCII and decoded on its own
        Decoded::Invalid(lead as u32, 1)
    } else {
        Decoded::Invalid(((lead as u32) << 8) | trail as u32, 2)
    }
}

/// [`decode_char`] for the bulk decoder.
#[cfg(feature = "alloc")]
#[inline(always)]
const fn decode_step(bytes: &[u8]) -> super::bulk::DecodeStep {
    match decode_char(bytes) {
        Decoded::Char(ch, len) => super::bulk::DecodeStep::Char(ch, len),
        Decoded::Pair(first, second) => super::bulk::DecodeStep::Pair(first, second, 2),
        Decoded::Invalid(..) | Decoded::Incomplete => super::bulk::DecodeStep::Stop,
    }
}

/// The code point and UTF-8 length of the character at `at` in valid UTF-8 `bytes`.
#[inline]
const fn next_char(bytes: &[u8], at: usize) -> (u32, usize) {
    let (_, rest) = bytes.split_at(at);
    if rest[0] < 0x80 {
        return (rest[0] as u32, 1);
    }
    super::bulk::next_char(rest)
}

/// The bytes of an encoding pointer.
#[inline]
#[expect(clippy::cast_possible_truncation, clippy::integer_division)]
const fn pointer_bytes(pointer: u16) -> (u8, u8) {
    let lead = (pointer / 157) as u8 + 0x81;
    let trail = (pointer % 157) as u8;
    let offset = if trail < 0x3F { 0x40 } else { 0x62 };
    (lead, trail + offset)
}

/// [`pointer_bytes`] for the bulk encoder.
#[cfg(feature = "alloc")]
#[inline(always)]
const fn encode_step(cp: u32) -> super::bulk::Encoded {
    let pointer = encode_pointer(cp);
    if pointer == 0 {
        return ([0; 4], 0);
    }
    let (lead, trail) = pointer_bytes(pointer);
    ([lead, trail, 0, 0], 2)
}

/// The pointer to encode a non-ASCII code point as, or `0` when it can not be encoded.
#[inline]
const fn encode_pointer(cp: u32) -> u16 {
    if cp <= 0xFFFF {
        let block = ENCODE.block_of[(cp >> 8) as usize];
        if block == 0 {
            return 0;
        }
        return ENCODE.blocks[block as usize - 1][(cp & 0xFF) as usize];
    }
    // binary search of the few characters outside the BMP
    let mut low = 0;
    let mut high = ENCODE.astral_cp.len();
    while low < high {
        let mid = low + (high - low) / 2;
        let at = ENCODE.astral_cp[mid];
        if at == cp {
            return ENCODE.astral_pointer[mid];
        }
        if at < cp {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    0
}

/// Code points that are encoded with the last of their pointers instead of the first.
const fn encode_with_last_pointer(cp: u32) -> bool {
    matches!(cp, 0x2550 | 0x255E | 0x2561 | 0x256A | 0x5341 | 0x5345)
}

/// Counts of what the encoding tables need: `(BMP blocks of 256 code points, code points outside the BMP)`.
const fn encode_table_sizes() -> (usize, usize) {
    let mut used = [false; 256];
    let mut blocks = 0;
    let mut astral = 0;
    let mut pointer = FIRST_ENCODE_POINTER;
    while pointer - FIRST_POINTER < BIG5_CP.len() {
        let cp = BIG5_CP[pointer - FIRST_POINTER] as u32;
        if cp > 0xFFFF {
            // no code point outside the BMP has more than one pointer
            astral += 1;
        } else if cp != 0 && !used[(cp >> 8) as usize] {
            used[(cp >> 8) as usize] = true;
            blocks += 1;
        }
        pointer += 1;
    }
    (blocks, astral)
}

/// The number of BMP blocks of [`EncodeTables`].
const BMP_BLOCKS: usize = encode_table_sizes().0;
/// The number of code points outside the BMP of [`EncodeTables`].
const ASTRAL: usize = encode_table_sizes().1;

/// Tables from code points to encoding pointers, built at compile time from [`BIG5_CP`].
struct EncodeTables {
    /// For each block of 256 BMP code points, the index plus one into `blocks`, or `0` when there is none.
    block_of: [u8; 256],
    /// The pointers of BMP code points, `0` when there is none.
    blocks: [[u16; 256]; BMP_BLOCKS],
    /// The encodable code points outside the BMP, sorted.
    astral_cp: [u32; ASTRAL],
    /// The pointers of `astral_cp`.
    astral_pointer: [u16; ASTRAL],
}

impl EncodeTables {
    #[expect(clippy::cast_possible_truncation)]
    const fn new() -> Self {
        let mut tables = Self {
            block_of: [0; 256],
            blocks: [[0; 256]; BMP_BLOCKS],
            astral_cp: [0; ASTRAL],
            astral_pointer: [0; ASTRAL],
        };
        let mut blocks = 0;
        let mut astral = 0;
        let mut pointer = FIRST_ENCODE_POINTER;
        while pointer - FIRST_POINTER < BIG5_CP.len() {
            let cp = BIG5_CP[pointer - FIRST_POINTER] as u32;
            if cp > 0xFFFF {
                // insertion sort, as the pointers are not in code point order
                let mut at = astral;
                while at > 0 && tables.astral_cp[at - 1] > cp {
                    tables.astral_cp[at] = tables.astral_cp[at - 1];
                    tables.astral_pointer[at] = tables.astral_pointer[at - 1];
                    at -= 1;
                }
                tables.astral_cp[at] = cp;
                tables.astral_pointer[at] = pointer as u16;
                astral += 1;
            } else if cp != 0 {
                let block = (cp >> 8) as usize;
                if tables.block_of[block] == 0 {
                    blocks += 1;
                    tables.block_of[block] = blocks as u8;
                }
                let slot =
                    &mut tables.blocks[tables.block_of[block] as usize - 1][(cp & 0xFF) as usize];
                if *slot == 0 || encode_with_last_pointer(cp) {
                    *slot = pointer as u16;
                }
            }
            pointer += 1;
        }
        tables
    }
}

/// The encoding tables.
static ENCODE: EncodeTables = EncodeTables::new();

/// Detect BIG5 by decoding: invalid data makes it irrelevant.
const fn detect_const_inner(mut bytes: &[u8]) -> crate::detect::DetectionResult {
    /// The number of bytes needed for a tentative result.
    const MIN_LEN: usize = 4;
    let mut offset = 0;
    while !bytes.is_empty() {
        let len = if bytes[0] < 0x80 {
            crate::ascii7::ascii_prefix_len_const(bytes)
        } else {
            match decode_char(bytes) {
                Decoded::Char(_, len) => len,
                Decoded::Pair(..) => 2,
                Decoded::Invalid(..) => return crate::detect::DetectionResult::Irrelevant,
                Decoded::Incomplete => break,
            }
        };
        offset += len;
        let (_, rest) = bytes.split_at(len);
        bytes = rest;
    }
    if offset < MIN_LEN {
        crate::detect::DetectionResult::Incomplete
    } else {
        crate::detect::DetectionResult::Tentative
    }
}

#[cfg(feature = "alloc")]
#[expect(
    clippy::multiple_inherent_impl,
    reason = "the generic bulk implementations"
)]
impl Big5Encoding {
    /// The bulk decoder for any output buffer.
    fn decode_into_out<O: crate::out_buf::StrOut + ?Sized>(
        self,
        bytes: &[u8],
        chars: &mut O,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        // 2 bytes decode into at most 4 bytes of UTF-8
        super::bulk::decode_into(bytes, chars, 2, decode_step, |bytes| {
            self.decode_const(bytes)
        })
    }

    /// The bulk encoder for any output buffer.
    fn encode_into_out<O: crate::out_buf::BytesOut + ?Sized>(
        self,
        chars: &str,
        bytes: &mut O,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        // non-ASCII characters are at least 2 bytes of UTF-8 and encode into 2 bytes
        super::bulk::encode_into(chars, bytes, 1, encode_step, |chars| {
            self.encode_const(chars)
        })
    }
}
