//! ## ASCII-7 compatible charset encoding
//!
//! This module provides the base for an 8-bit ASCII-7 compatible charset encoder.
//! See the [`AsciiCompatible`] struct for more information.

/// An ASCII-7 compatible charset encoder.
///
/// This struct provides the base for an 8-bit ASCII-7 compatible charset encoder.
/// As the 128 first characters are the same as ASCII-7, this needs to map the 128 extended characters to the corresponding unicode character.
/// A list of the extended characters is provided as a static array to the [`AsciiCompatible::new`] function to allow this charset to substitute the bytes and characters.
///
/// If the encoding you are implementing does not have the full set of 128 extended characters defined, you can use the `'\0'` value to trigger [`DecodeResult::InvalidChar`] for the missing characters.
///
/// *The feature guarded ISO-8859 and windows charsets in this crate internally uses `AsciiCompatible` to provide their charset encoding.*
///
/// [`DecodeResult::InvalidChar`]: crate::DecodeResult::InvalidChar
#[cfg_attr(docsrs, doc(cfg(feature = "ascii7-compat")))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AsciiCompatible {
    chars: &'static [char; 128],
    name: &'static str,
    /// Tables for decoding.
    tables: crate::simd::SingleByteTables,
    /// Tables for encoding with SIMD.
    encode_tables: crate::simd::SingleByteEncodeTables,
    /// Table for encoding.
    reverse: ReverseMap,
}

/// A map from the code points of the bytes `0x80..=0xFF` of a charset to the bytes.
///
/// The two blocks of 256 code points with the most characters, which usually hold the letters of the
/// charset's script, are looked up directly. The other code points are found in a hash map
/// using open addressing with linear probing over twice as many slots as entries, which only
/// stores the bytes; the code point of a slot is looked up in the charset's characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C, align(64))]
struct ReverseMap {
    /// The bytes of the code points of the blocks in `hot_blocks`, with `0` for an unmapped code point.
    hot: [[u8; 256]; HOT_BLOCKS],
    /// The hash map of all code points, with `0` for an empty slot (mapped bytes are always `>= 0x80`).
    slots: [u8; REVERSE_SLOTS],
    /// The code points shifted right by 8 of the blocks of `hot`, `u32::MAX` when unused.
    hot_blocks: [u32; HOT_BLOCKS],
}

/// The number of blocks of a [`ReverseMap`] that are looked up directly.
const HOT_BLOCKS: usize = 2;

/// The number of slots of a [`ReverseMap`].
const REVERSE_SLOTS: usize = 256;

impl ReverseMap {
    const SLOTS: usize = REVERSE_SLOTS;

    #[inline]
    const fn slot(cp: u32) -> usize {
        // Fibonacci hashing: the high bits of the product are well distributed
        (cp.wrapping_mul(0x9E37_79B1) >> 24) as usize
    }

    /// Build the map. Unmapped bytes are left out, and only the first byte of a repeated character is kept.
    const fn new(chars: &[char; 128]) -> Self {
        let hot_blocks = Self::hot_blocks(chars);
        let mut hot = [[0_u8; 256]; HOT_BLOCKS];
        let mut index = 0;
        while index < 128 {
            let cp = chars[index] as u32;
            let mut hot_index = 0;
            while hot_index < HOT_BLOCKS {
                let slot = &mut hot[hot_index][(cp & 0xFF) as usize];
                if cp != 0 && cp >> 8_u32 == hot_blocks[hot_index] && *slot == 0 {
                    #[expect(clippy::cast_possible_truncation)]
                    {
                        *slot = (0x80 + index) as u8;
                    }
                }
                hot_index += 1;
            }
            index += 1;
        }
        let mut slots = [0_u8; Self::SLOTS];
        let mut i = 0;
        while i < 128 {
            let cp = chars[i] as u32;
            if cp != 0 {
                let mut slot = Self::slot(cp);
                while slots[slot] != 0 && chars[(slots[slot] & 0x7F) as usize] as u32 != cp {
                    slot = (slot + 1) % Self::SLOTS;
                }
                if slots[slot] == 0 {
                    #[expect(clippy::cast_possible_truncation)]
                    {
                        slots[slot] = (0x80 + i) as u8;
                    }
                }
            }
            i += 1;
        }
        Self {
            hot,
            slots,
            hot_blocks,
        }
    }

    /// The blocks of 256 code points with the most characters, in order.
    const fn hot_blocks(chars: &[char; 128]) -> [u32; HOT_BLOCKS] {
        let mut hot_blocks = [u32::MAX; HOT_BLOCKS];
        let mut hot_index = 0;
        while hot_index < HOT_BLOCKS {
            let mut best_count = 0_u32;
            let mut index = 0;
            while index < 128 {
                let block = chars[index] as u32 >> 8_u32;
                let mut taken = chars[index] == '\0';
                let mut earlier = 0;
                while earlier < hot_index {
                    taken |= hot_blocks[earlier] == block;
                    earlier += 1;
                }
                if !taken {
                    let mut count = 0_u32;
                    let mut other = 0;
                    while other < 128 {
                        if chars[other] != '\0' && chars[other] as u32 >> 8_u32 == block {
                            count += 1;
                        }
                        other += 1;
                    }
                    if count > best_count {
                        best_count = count;
                        hot_blocks[hot_index] = block;
                    }
                }
                index += 1;
            }
            hot_index += 1;
        }
        hot_blocks
    }

    /// The byte that decodes to `cp`, if any, given the characters the map was built from. `cp` must not be `0`.
    #[inline]
    const fn find(&self, cp: u32, chars: &[char; 128]) -> Option<u8> {
        let block = cp >> 8_u32;
        let mut hot_index = 0;
        while hot_index < HOT_BLOCKS {
            if block == self.hot_blocks[hot_index] {
                let byte = self.hot[hot_index][(cp & 0xFF) as usize];
                return if byte == 0 { None } else { Some(byte) };
            }
            hot_index += 1;
        }
        let mut slot = Self::slot(cp);
        loop {
            let byte = self.slots[slot];
            if byte == 0 {
                return None;
            }
            if chars[(byte & 0x7F) as usize] as u32 == cp {
                return Some(byte);
            }
            slot = (slot + 1) % Self::SLOTS;
        }
    }
}

impl AsciiCompatible {
    /// Create a new ASCII-compatible charset encoding instance.
    #[inline]
    #[must_use]
    pub const fn new(name: &'static str, chars: &'static [char; 128]) -> Self {
        Self {
            chars,
            name,
            tables: crate::simd::SingleByteTables::new(chars),
            encode_tables: crate::simd::SingleByteEncodeTables::new(chars),
            reverse: ReverseMap::new(chars),
        }
    }

    /// Decode characters from the given bytes.
    #[inline]
    #[must_use]
    pub const fn decode_const(&self, bytes: &[u8]) -> crate::DecodeResult {
        if bytes.is_empty() {
            return crate::DecodeResult::Empty;
        }
        let ascii_len = crate::ascii7::ascii_prefix_len_const(bytes);
        if ascii_len != 0 {
            return crate::DecodeResult::Utf8(ascii_len as u64);
        }
        decode_const_inner(self.chars, bytes[0])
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
        decode_const_inner(self.chars, bytes[0])
    }

    /// Decode as many characters as possible from the given bytes into `chars`.
    ///
    /// See [`CharsetDecoding::decode_into`](crate::CharsetDecoding::decode_into) for the result.
    #[cfg(feature = "alloc")]
    #[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
    #[inline]
    #[must_use]
    pub fn decode_into(
        &self,
        bytes: &[u8],
        chars: &mut bytedata::SharedStrBuilder,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        self.decode_into_out(bytes, chars)
    }

    /// [`AsciiCompatible::decode_into`] for any output buffer.
    #[cfg(feature = "alloc")]
    fn decode_into_out<O: crate::out_buf::StrOut + ?Sized>(
        &self,
        bytes: &[u8],
        chars: &mut O,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        if bytes.is_empty() {
            return crate::ExhaustiveDecodeResult::Empty;
        }
        let prefix = chars.len();
        let mut consumed = 0;
        while consumed < bytes.len() {
            // SAFETY: `consumed < bytes.len()`.
            let rest = unsafe { bytes.get_unchecked(consumed..) };
            // most code pages decode to at most 2 UTF-8 bytes per byte; more space is reserved as needed
            chars.reserve(rest.len().saturating_mul(2).saturating_add(64));
            // SAFETY: `decode_single_byte` only writes complete UTF-8 encoded characters,
            // initializes every byte it reports as written and never reads from `out`.
            let step = unsafe {
                chars.apply_unfilled_uninit(|out| {
                    let (step, written) =
                        crate::simd::decode_single_byte(&self.tables, self.chars, rest, out);
                    (step, written)
                })
            };
            if step == 0 {
                // an unmapped byte
                break;
            }
            consumed += step;
        }
        if consumed == 0 {
            return crate::ExhaustiveDecodeResult::InvalidChar(u32::from(bytes[0]), 1);
        }
        #[expect(clippy::cast_possible_truncation)]
        crate::ExhaustiveDecodeResult::Decoded((consumed as u32, (chars.len() - prefix) as u32))
    }

    /// Encode as many characters as possible from the given string into `bytes`.
    ///
    /// See [`CharsetEncoding::encode_into`](crate::CharsetEncoding::encode_into) for the result.
    #[cfg(feature = "alloc")]
    #[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
    #[inline]
    #[must_use]
    pub fn encode_into(
        &self,
        chars: &str,
        bytes: &mut bytedata::SharedBytesBuilder,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        self.encode_into_out(chars, bytes)
    }

    /// [`AsciiCompatible::encode_into`] for any output buffer.
    #[cfg(feature = "alloc")]
    fn encode_into_out<O: crate::out_buf::BytesOut + ?Sized>(
        &self,
        chars: &str,
        bytes: &mut O,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        if chars.is_empty() {
            return crate::ExhaustiveEncodeResult::Empty;
        }
        // every character is encoded as a single byte, which is never more than its UTF-8 encoding
        bytes.reserve(chars.len());
        // SAFETY: `encode_slice` initializes every byte it reports as written and never reads from `out`.
        let (consumed, written) = unsafe {
            bytes.apply_unfilled_uninit(|out| {
                let result = self.encode_slice(chars, out);
                (result, result.1)
            })
        };
        if consumed == 0 {
            return match self.encode(chars) {
                crate::EncodeResult::InvalidChar(ch, len) => {
                    crate::ExhaustiveEncodeResult::InvalidChar(ch, len)
                }
                crate::EncodeResult::Incomplete => crate::ExhaustiveEncodeResult::Incomplete,
                // only reachable when the builder is at its size limit
                crate::EncodeResult::Chunk(..)
                | crate::EncodeResult::Utf8(_)
                | crate::EncodeResult::Empty => crate::ExhaustiveEncodeResult::Overflow,
            };
        }
        #[expect(clippy::cast_possible_truncation)]
        crate::ExhaustiveEncodeResult::Encoded((consumed as u32, written as u32))
    }

    /// Encode `input` into `out` until a character can not be encoded or `out` is full.
    /// Returns `(consumed, written)`.
    #[cfg(feature = "alloc")]
    fn encode_slice(&self, input: &str, out: &mut [core::mem::MaybeUninit<u8>]) -> (usize, usize) {
        /// Bytes encoded by the scalar code before trying the SIMD code again
        /// after it has stopped, as the characters it leaves tend to come together.
        const SCALAR_RUN: usize = 32;
        let mut consumed = 0;
        let mut written = 0;
        loop {
            // SAFETY: `consumed` is on a character boundary of `input`.
            let simd_input = unsafe { input.get_unchecked(consumed..) };
            // SAFETY: `written <= out.len()`.
            let simd_out = unsafe { out.get_unchecked_mut(written..) };
            let find = |cp: u32| self.reverse.find(cp, self.chars);
            let limit = match crate::simd::encode_single_byte(
                &self.encode_tables,
                simd_input,
                simd_out,
                &find,
            ) {
                Some((simd_consumed, simd_written)) => {
                    consumed += simd_consumed;
                    written += simd_written;
                    SCALAR_RUN
                }
                None => usize::MAX,
            };
            // SAFETY: `consumed <= input.len()`.
            let rest = unsafe { input.as_bytes().get_unchecked(consumed..) };
            // SAFETY: `written <= out.len()`.
            let out_rest = unsafe { out.get_unchecked_mut(written..) };
            let (scalar_consumed, scalar_written) = self.encode_scalar(rest, out_rest, limit);
            consumed += scalar_consumed;
            written += scalar_written;
            if scalar_consumed < limit {
                // the end of the input or the output, or a character that can not be encoded
                return (consumed, written);
            }
        }
    }

    /// Encode the valid UTF-8 `input`, starting on a character boundary, into `out`
    /// until at least `limit` bytes are consumed, a character can not be encoded or `out` is full.
    /// Returns `(consumed, written)`.
    #[cfg(feature = "alloc")]
    fn encode_scalar(
        &self,
        input: &[u8],
        out: &mut [core::mem::MaybeUninit<u8>],
        limit: usize,
    ) -> (usize, usize) {
        let cap = out.len();
        let out = out.as_mut_ptr().cast::<u8>();
        let len = input.len();
        let ptr = input.as_ptr();
        let mut consumed = 0;
        let mut written = 0;
        while consumed < len && written < cap && consumed < limit {
            // SAFETY: `consumed < len`.
            let first = unsafe { *ptr.wrapping_add(consumed) };
            if first < 0x80 {
                // long runs of ASCII are copied in bulk, short ones (like spaces between words) byte by byte
                // SAFETY: `consumed < len`.
                let rest = unsafe { input.get_unchecked(consumed..) };
                let ascii = if rest.len() >= 16 && rest[..8].is_ascii() {
                    crate::ascii7::ascii_prefix_len(rest)
                } else {
                    1
                };
                let ascii = if ascii <= cap - written {
                    ascii
                } else {
                    cap - written
                };
                // SAFETY: `written + ascii <= cap` and `ascii <= rest.len()`.
                unsafe {
                    core::ptr::copy_nonoverlapping(rest.as_ptr(), out.wrapping_add(written), ascii);
                };
                consumed += ascii;
                written += ascii;
                continue;
            }
            // decode the character of the valid UTF-8 input
            let byte = |at: usize| -> u32 {
                // SAFETY: a lead byte is followed by its continuation bytes in valid UTF-8.
                u32::from(unsafe { *ptr.wrapping_add(consumed + at) }) & 0x3F
            };
            let lead = u32::from(first);
            let (cp, seq_len): (u32, usize) = if lead < 0xE0 {
                (((lead & 0x1F) << 6_u32) | byte(1), 2)
            } else if lead < 0xF0 {
                (((lead & 0x0F) << 12_u32) | (byte(1) << 6_u32) | byte(2), 3)
            } else {
                let cp =
                    ((lead & 0x07) << 18_u32) | (byte(1) << 12_u32) | (byte(2) << 6_u32) | byte(3);
                (cp, 4)
            };
            let Some(encoded) = self.reverse.find(cp, self.chars) else {
                break;
            };
            // SAFETY: `written < cap`.
            unsafe { out.wrapping_add(written).write(encoded) };
            written += 1;
            consumed += seq_len;
        }
        (consumed, written)
    }

    /// Encode characters from the given bytes.
    #[inline]
    #[must_use]
    pub const fn encode_const(&self, chars: &str) -> crate::EncodeResult {
        if chars.is_empty() {
            return crate::EncodeResult::Empty;
        }
        let ascii_len = crate::ascii7::ascii_prefix_len_const(chars.as_bytes());
        if ascii_len != 0 {
            return crate::EncodeResult::Utf8(ascii_len as u64);
        }
        encode_const_inner(&self.reverse, self.chars, chars)
    }

    /// Encode characters from the given bytes.
    #[inline]
    #[must_use]
    pub fn encode(&self, chars: &str) -> crate::EncodeResult {
        if chars.is_empty() {
            return crate::EncodeResult::Empty;
        }
        let ascii_len = crate::ascii7::ascii_prefix_len(chars.as_bytes());
        if ascii_len != 0 {
            return crate::EncodeResult::Utf8(ascii_len as u64);
        }
        encode_const_inner(&self.reverse, self.chars, chars)
    }

    /// Detect if the given bytes can be in this charset: every byte has to be mapped to a character.
    ///
    /// Any text where that holds is a tentative match, as single-byte charsets have no structure to check.
    #[inline]
    #[must_use]
    pub const fn detect_const(&self, bytes: &[u8]) -> crate::detect::DetectionResult {
        if bytes.is_empty() {
            return crate::detect::DetectionResult::Incomplete;
        }
        let mut at = 0;
        while at < bytes.len() {
            let byte = bytes[at];
            if byte >= 0x80 && self.chars[(byte & 0x7F) as usize] == '\0' {
                return crate::detect::DetectionResult::Irrelevant;
            }
            at += 1;
        }
        crate::detect::DetectionResult::Tentative
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "ascii7-compat")))]
impl crate::detect::CharsetDetector for AsciiCompatible {
    #[inline]
    fn detect(&self, bytes: &[u8]) -> crate::detect::DetectionResult {
        self.detect_const(bytes)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "ascii7-compat")))]
impl crate::Charset for AsciiCompatible {
    const CHARSET_NAME: &'static str = "ASCII-compatible";
    #[inline]
    fn charset_name(&self) -> &'static str {
        self.name
    }

    #[inline]
    fn size_hint(&self) -> (u16, u16) {
        (1, 1)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "ascii7-compat")))]
impl crate::CharsetDecoding for AsciiCompatible {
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
        Self::decode_into(self, bytes, chars)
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

#[cfg_attr(docsrs, doc(cfg(feature = "ascii7-compat")))]
impl crate::CharsetEncoding for AsciiCompatible {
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
        Self::encode_into(self, chars, bytes)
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

#[inline]
const fn decode_const_inner(chars: &[char; 128], byte: u8) -> crate::DecodeResult {
    let by = (byte & 0x7F) as usize;
    // SAFETY: The index is always in bounds.
    let ptr = unsafe { chars.as_ptr().add(by) };
    // SAFETY: The pointer is always valid.
    let ch = unsafe { ptr.read() };
    if ch == '\0' {
        crate::DecodeResult::InvalidChar(byte as u32, 1)
    } else {
        crate::DecodeResult::Char(ch, 1)
    }
}

/// The rest of `data` after its first character of `len` bytes.
#[inline]
const fn skip_char(data: &str, len: u32) -> Option<&str> {
    match bytedata::const_slice_str(data, (len as usize)..data.len()) {
        bytedata::StrSliceResult::Success(rest) => Some(rest),
        bytedata::StrSliceResult::OutOfBounds | bytedata::StrSliceResult::InvalidUtf8 => None,
    }
}

const fn encode_const_inner(
    reverse: &ReverseMap,
    chars: &[char; 128],
    data: &str,
) -> crate::EncodeResult {
    /// Find a character in the extended charset. Returns `0` if not found or if the value was actually `0`.
    #[inline]
    const fn find_char(reverse: &ReverseMap, chars: &[char; 128], ch: u32) -> u8 {
        if ch < 128 {
            #[expect(clippy::cast_possible_truncation)]
            return ch as u8;
        }
        match reverse.find(ch, chars) {
            Some(byte) => byte,
            None => 0,
        }
    }
    let mut buf = [0_u8; 14];
    let mut consumed = 0;
    let mut buff_off = 0;
    let mut ascii_off = 0;
    let mut ascii_con = 0;
    let mut mode_ascii = false;
    let mut chardata = data;
    loop {
        let (cp, b_len) = bytedata::const_utf8_char_next(chardata.as_bytes());
        if b_len == 0 {
            if chardata.is_empty() || consumed != 0 {
                break;
            }
            return crate::EncodeResult::Incomplete;
        }
        if cp < 128 {
            #[expect(clippy::cast_possible_truncation)]
            let cp = cp as u8;
            buf[buff_off] = cp;
            if b_len != 1 {
                mode_ascii = false;
                buff_off += 1;
                consumed += b_len;
                if buff_off < buf.len() {
                    chardata = match skip_char(chardata, b_len) {
                        Some(rest) => rest,
                        None => break,
                    };
                    continue;
                }
                break;
            }
            if !mode_ascii {
                mode_ascii = true;
                ascii_off = buff_off;
                ascii_con = consumed;
            }
            buff_off += 1;
            consumed += 1;
            if buff_off < buf.len() {
                chardata = match skip_char(chardata, b_len) {
                    Some(rest) => rest,
                    None => break,
                };
                continue;
            }
            break;
        }
        let found = find_char(reverse, chars, cp);
        if found == 0 && cp != 0 {
            if consumed != 0 {
                break;
            }
            if let Some(x) = char::from_u32(cp) {
                #[expect(clippy::cast_possible_truncation)]
                return crate::EncodeResult::InvalidChar(x, b_len as u16);
            }
            return crate::EncodeResult::Incomplete;
        }
        if mode_ascii {
            mode_ascii = false;
        }
        buf[buff_off] = found;
        buff_off += 1;
        consumed += b_len;
        if buff_off != buf.len() {
            chardata = match skip_char(chardata, b_len) {
                Some(rest) => rest,
                None => break,
            };
            continue;
        }
        break;
    }
    if buff_off == 0 {
        return crate::EncodeResult::Empty;
    }
    let buff_off = if mode_ascii { ascii_off } else { buff_off };
    let consumed = if mode_ascii { ascii_con } else { consumed };
    let slice = bytedata::const_or_bytes(bytedata::const_slice(buf.as_slice(), 0..buff_off), b"");
    #[expect(clippy::cast_possible_truncation)]
    let consumed = consumed as u16;
    crate::EncodeResult::Chunk(bytedata::ByteChunk::from_slice(slice), consumed)
}
