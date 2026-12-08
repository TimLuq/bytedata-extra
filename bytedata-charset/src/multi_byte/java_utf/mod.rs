/// An encoding for Java modified UTF-8.
///
/// Java JNI operations use a modified version of UTF-8 encoding to be able to be compatible with UTF-16 charpoints and cstrings.
///
/// The modifications are that null characters ('\0') are encoded as two bytes and chars above `'\uFFFF'` are encoded as separate surrogate pairs which would be invalid utf-8.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[non_exhaustive]
#[cfg_attr(docsrs, doc(cfg(feature = "java")))]
pub struct JavaModifiedUtf8Encoding;

/// Java modified UTF-8 encoding.
#[cfg_attr(docsrs, doc(cfg(feature = "java")))]
pub static JAVA_MUTF_8: JavaModifiedUtf8Encoding = JavaModifiedUtf8Encoding::new();

impl JavaModifiedUtf8Encoding {
    /// Create a new MUTF-8 encoding instance.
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
        // standard UTF-8 is a subset of MUTF-8 (raw null bytes are accepted in slices),
        // so validate as much as possible with the SIMD UTF-8 validator
        let valid = utf8_prefix_len(bytes);
        if valid != 0 {
            return crate::DecodeResult::Utf8(valid as u64);
        }
        if let Some((ch, len)) = special_sequence(bytes) {
            return crate::DecodeResult::Char(ch, len);
        }
        // SAFETY: The pointer is valid and the length is correct.
        unsafe { decode_const_inner(bytes.as_ptr(), bytes.len()) }
    }

    /// Decodes a full MUTF-8 slice into a `bytedata::SharedStrBuilder`.
    #[cfg(feature = "alloc")]
    #[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
    #[allow(clippy::allow_attributes)]
    #[allow(clippy::missing_inline_in_public_items)]
    pub fn decode_into(
        bytes: &[u8],
        chars: &mut bytedata::SharedStrBuilder,
    ) -> crate::result::ExhaustiveDecodeResult<(u32, u32)> {
        if bytes.is_empty() {
            return crate::result::ExhaustiveDecodeResult::Decoded((0, 0));
        }
        decode_slice_into(bytes, chars, false)
    }

    /// Decode characters from the given cstring.
    ///
    /// ## Safety
    ///
    /// The caller must ensure that the pointer is valid and points to a null-terminated string.
    #[inline]
    #[must_use]
    #[expect(clippy::missing_const_for_fn)]
    pub unsafe fn decode_cstr(bytes: *const core::ffi::c_char) -> crate::DecodeResult {
        // SAFETY: forward the safety guarantee to the inner function.
        unsafe { decode_const_inner(bytes.cast::<u8>(), 0) }
    }

    /// Decodes a full MUTF-8 cstring into a `bytedata::SharedStrBuilder`.
    ///
    /// ## Safety
    ///
    /// The caller must ensure that the pointer is valid and points to a null-terminated string.
    #[cfg(feature = "alloc")]
    #[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
    #[allow(clippy::allow_attributes)]
    #[allow(clippy::missing_inline_in_public_items)]
    pub unsafe fn decode_cstr_into(
        bytes: *const core::ffi::c_char,
        chars: &mut bytedata::SharedStrBuilder,
    ) -> crate::result::ExhaustiveDecodeResult<(u32, u32)> {
        // SAFETY: The caller guarantees that the pointer is a valid null-terminated string.
        let bytes = unsafe { core::ffi::CStr::from_ptr(bytes) }.to_bytes();
        if bytes.is_empty() {
            return crate::result::ExhaustiveDecodeResult::Empty;
        }
        decode_slice_into(bytes, chars, true)
    }

    /// Decodes a full MUTF-8 cstring to a standard UTF-8 inplace.
    ///
    /// ## Safety
    ///
    /// The caller must ensure that the pointer is valid and points to a null-terminated string.
    #[allow(clippy::allow_attributes)]
    #[allow(clippy::missing_inline_in_public_items)]
    pub unsafe fn decode_cstr_inplace(
        bytes: *mut core::ffi::c_char,
    ) -> crate::result::ExhaustiveDecodeResult<(u32, u32)> {
        // SAFETY: The caller guarantees that the pointer is a valid null-terminated string.
        let len = unsafe { core::ffi::CStr::from_ptr(bytes) }.count_bytes();
        if len == 0 {
            return crate::result::ExhaustiveDecodeResult::Empty;
        }
        let base = bytes.cast::<u8>();
        let mut consumed = 0;
        let mut written = 0;
        while consumed < len {
            // SAFETY: `consumed < len`, and the bytes at `consumed..len` have not been written to yet.
            let rest =
                unsafe { core::slice::from_raw_parts(base.wrapping_add(consumed), len - consumed) };
            match decode_cstr_step(rest) {
                crate::DecodeResult::Char(ch, con) => {
                    let ch_len = ch.len_utf8();
                    // SAFETY: a decoded MUTF-8 sequence is never shorter than its UTF-8 encoding,
                    // so `written..written + ch_len` lies within the already consumed bytes.
                    let region = unsafe {
                        core::slice::from_raw_parts_mut(base.wrapping_add(written), ch_len)
                    };
                    ch.encode_utf8(region);
                    consumed += con as usize;
                    written += ch_len;
                }
                crate::DecodeResult::MultiChar(ch1, ch2, con) => {
                    let ch1_len = ch1.len_utf8();
                    let ch2_len = ch2.len_utf8();
                    // SAFETY: a decoded MUTF-8 sequence is never shorter than its UTF-8 encoding,
                    // so `written..written + ch1_len + ch2_len` lies within the already consumed bytes.
                    let region = unsafe {
                        core::slice::from_raw_parts_mut(
                            base.wrapping_add(written),
                            ch1_len + ch2_len,
                        )
                    };
                    ch1.encode_utf8(region);
                    ch2.encode_utf8(&mut region[ch1_len..]);
                    consumed += con as usize;
                    written += ch1_len + ch2_len;
                }
                crate::DecodeResult::Utf8(utf8) => {
                    #[expect(clippy::cast_possible_truncation)]
                    let utf8 = utf8 as usize;
                    if written != consumed {
                        // SAFETY: both ranges lie within the string; `copy` handles the overlap.
                        unsafe {
                            core::ptr::copy(
                                base.wrapping_add(consumed),
                                base.wrapping_add(written),
                                utf8,
                            );
                        };
                    }
                    consumed += utf8;
                    written += utf8;
                }
                #[expect(clippy::cast_possible_truncation)]
                _ if consumed != 0 => {
                    return crate::result::ExhaustiveDecodeResult::Decoded((
                        consumed as u32,
                        written as u32,
                    ));
                }
                crate::DecodeResult::Empty => return crate::result::ExhaustiveDecodeResult::Empty,
                crate::DecodeResult::Incomplete => {
                    return crate::result::ExhaustiveDecodeResult::Incomplete;
                }
                crate::DecodeResult::InvalidChar(ch, con) => {
                    return crate::result::ExhaustiveDecodeResult::InvalidChar(ch, con);
                }
            }
        }
        if consumed > written {
            // SAFETY: `written < consumed <= len`, so this is within the string.
            unsafe { base.wrapping_add(written).write(0) };
        }
        #[expect(clippy::cast_possible_truncation)]
        crate::result::ExhaustiveDecodeResult::Decoded((consumed as u32, written as u32))
    }

    /// Encodes a `str` into a MUTF-8 `bytedata::SharedStrBuilder`.
    #[cfg(feature = "alloc")]
    #[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
    #[allow(clippy::allow_attributes)]
    #[allow(clippy::missing_inline_in_public_items)]
    pub fn encode_into(
        chars: &str,
        bytes: &mut bytedata::SharedBytesBuilder,
    ) -> crate::result::ExhaustiveEncodeResult<(u32, u32)> {
        Self::encode_into_out(chars, bytes)
    }

    /// [`JavaModifiedUtf8Encoding::encode_into`] for any output buffer.
    #[cfg(feature = "alloc")]
    fn encode_into_out<O: crate::out_buf::BytesOut + ?Sized>(
        chars: &str,
        bytes: &mut O,
    ) -> crate::result::ExhaustiveEncodeResult<(u32, u32)> {
        if chars.is_empty() {
            return crate::result::ExhaustiveEncodeResult::Empty;
        }
        let bytes_prefix = bytes.len();
        let input = chars.as_bytes();
        let mut consumed = 0;
        while consumed < input.len() {
            // SAFETY: `consumed < input.len()`.
            let rest = unsafe { input.get_unchecked(consumed..) };
            // enough when there are no special characters; otherwise the loop reserves again for the rest
            bytes.reserve(rest.len() + 8);
            // SAFETY: `encode_slice` initializes every byte it reports as written and never reads from `out`.
            let step = unsafe { bytes.apply_unfilled_uninit(|out| encode_slice(rest, out)) };
            if step == 0 {
                // the builder is at its size limit
                if consumed == 0 {
                    return crate::result::ExhaustiveEncodeResult::Overflow;
                }
                break;
            }
            consumed += step;
        }
        #[expect(clippy::cast_possible_truncation)]
        let consumed = consumed as u32;
        let encoded = bytes.len() - bytes_prefix;
        #[expect(clippy::cast_possible_truncation)]
        crate::result::ExhaustiveEncodeResult::Encoded((consumed, encoded as u32))
    }

    /// Encode characters from the given bytes.
    #[inline]
    #[must_use]
    pub fn encode(&self, chars: &str) -> crate::EncodeResult {
        if chars.is_empty() {
            return crate::EncodeResult::Empty;
        }
        let plain = encode_plain_len(chars.as_bytes());
        if plain > 6 || plain == chars.len() {
            return crate::EncodeResult::Utf8(plain as u64);
        }
        encode_const_inner(chars)
    }

    /// Decode a MUTF-8 byte sequence.
    #[inline]
    #[must_use]
    pub const fn decode_const(&self, bytes: &[u8]) -> crate::DecodeResult {
        if bytes.is_empty() {
            return crate::DecodeResult::Empty;
        }
        // SAFETY: The pointer is valid and the length is correct.
        unsafe { decode_const_inner(bytes.as_ptr(), bytes.len()) }
    }

    /// Encode a MUTF-8 character sequence.
    #[inline]
    #[must_use]
    pub const fn encode_const(&self, chars: &str) -> crate::EncodeResult {
        if chars.is_empty() {
            return crate::EncodeResult::Empty;
        }
        encode_const_inner(chars)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "java")))]
impl crate::Charset for JavaModifiedUtf8Encoding {
    const CHARSET_NAME: &'static str = "x-mutf-8";

    #[inline]
    fn size_hint(&self) -> (u16, u16) {
        (1, 6)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "java")))]
impl crate::CharsetDecoding for JavaModifiedUtf8Encoding {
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
        if bytes.is_empty() {
            return crate::ExhaustiveDecodeResult::Empty;
        }
        decode_slice_into(bytes, chars, false)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn decode_into_string(
        &self,
        bytes: &[u8],
        chars: &mut alloc::string::String,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        if bytes.is_empty() {
            return crate::ExhaustiveDecodeResult::Empty;
        }
        decode_slice_into(bytes, chars, false)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "java")))]
impl crate::CharsetEncoding for JavaModifiedUtf8Encoding {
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
        Self::encode_into(chars, bytes)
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

#[inline]
#[must_use]
#[expect(clippy::too_many_lines)]
const fn encode_const_inner(chars: &str) -> crate::EncodeResult {
    let mut bytes = chars.as_bytes();
    let mut consumed = 0;
    let mut prev = Some(loop {
        let (charcode, charlen) = bytedata::const_utf8_char_next(bytes);

        // encode ascii characters as single bytes
        if charlen == 1 && charcode > 0 {
            consumed += 1;
            // SAFETY: one byte is consumed, so the slice is valid.
            bytes = unsafe { bytedata::const_slice_unchecked(bytes, 1..bytes.len()) };
            continue;
        }
        if charcode != 0 && charcode < 0x80 {
            if charlen == 2 {
                consumed += 2;
                // SAFETY: two bytes are consumed, so the slice is valid.
                bytes = unsafe { bytedata::const_slice_unchecked(bytes, 2..bytes.len()) };
                continue;
            }
            break (charcode, charlen);
        }

        // encode null character as two bytes
        if charcode == 0 {
            if charlen == 0 {
                if consumed != 0 {
                    return crate::EncodeResult::Utf8(consumed as u64);
                }
                if bytes.is_empty() {
                    return crate::EncodeResult::Empty;
                }
                return crate::EncodeResult::InvalidChar(bytes[0] as char, 1);
            }
            if charlen == 2 {
                consumed += 2;
                // SAFETY: two bytes are consumed, so the slice is valid.
                bytes = unsafe { bytedata::const_slice_unchecked(bytes, 2..bytes.len()) };
                continue;
            }
            break (charcode, charlen);
        }

        // encode two-byte characters
        if charcode < 0x0800 {
            if charlen == 2 {
                consumed += 2;
                // SAFETY: two bytes are consumed, so the slice is valid.
                bytes = unsafe { bytedata::const_slice_unchecked(bytes, 2..bytes.len()) };
                continue;
            }
            break (charcode, charlen);
        }

        // encode three-byte characters
        if charcode < 0x10000 {
            if charlen == 3 {
                consumed += 3;
                // SAFETY: three bytes are consumed, so the slice is valid.
                bytes = unsafe { bytedata::const_slice_unchecked(bytes, 3..bytes.len()) };
                continue;
            }
            break (charcode, charlen);
        }
        break (charcode, charlen);
    });

    // SAFETY: `MaybeUninit` is used to create an uninitialized array of bytes.
    #[expect(invalid_value, clippy::uninit_assumed_init)]
    let mut chunk: [u8; 14] = unsafe { core::mem::MaybeUninit::uninit().assume_init() };
    let mut outlen = if consumed != 0 {
        if consumed > 6 {
            return crate::EncodeResult::Utf8(consumed as u64);
        }
        // SAFETY: the chunk is uninitialized, so we can copy the utf-8 bytes into it.
        unsafe {
            core::ptr::copy_nonoverlapping(chars.as_bytes().as_ptr(), chunk.as_mut_ptr(), consumed);
        };
        consumed
    } else {
        0
    };

    #[expect(clippy::cast_possible_truncation)]
    loop {
        let (charcode, charlen) = match prev.take() {
            Some(prev) => prev,
            None => bytedata::const_utf8_char_next(bytes),
        };

        // encode ascii characters as single bytes
        if charlen == 1 && charcode > 0 {
            chunk[outlen] = charcode as u8;
            outlen += 1;
            consumed += 1;
            if outlen <= 12 {
                // SAFETY: one byte is consumed, so the slice is valid.
                bytes = unsafe { bytedata::const_slice_unchecked(bytes, 1..bytes.len()) };
                continue;
            }
            // SAFETY: the chunk contains `outlen` initialized bytes, so we can create a slice from it.
            let chunk = bytedata::ByteChunk::from_slice(unsafe {
                bytedata::const_slice_unchecked(&chunk, 0..outlen)
            });
            return crate::EncodeResult::Chunk(chunk, consumed as u16);
        }
        #[expect(clippy::cast_possible_truncation)]
        if charcode != 0 && charcode < 0x80 {
            chunk[outlen] = charcode as u8;
            outlen += 1;
            consumed += 1;
            if outlen <= 12 {
                // SAFETY: `b` bytes are consumed, so the slice is valid.
                bytes = unsafe {
                    bytedata::const_slice_unchecked(bytes, (charlen as usize)..bytes.len())
                };
                continue;
            }
            // SAFETY: the chunk contains `outlen` initialized bytes, so we can create a slice from it.
            let chunk = bytedata::ByteChunk::from_slice(unsafe {
                bytedata::const_slice_unchecked(&chunk, 0..outlen)
            });
            return crate::EncodeResult::Chunk(chunk, consumed as u16);
        }

        // encode null character as two bytes
        #[expect(clippy::cast_possible_truncation)]
        if charcode == 0 {
            if charlen == 0 {
                if outlen != 0 {
                    // SAFETY: the chunk contains `outlen` initialized bytes, so we can create a slice from it.
                    let chunk = bytedata::ByteChunk::from_slice(unsafe {
                        bytedata::const_slice_unchecked(&chunk, 0..outlen)
                    });
                    return crate::EncodeResult::Chunk(chunk, consumed as u16);
                }
                if bytes.is_empty() {
                    return crate::EncodeResult::Empty;
                }
                // SAFETY: `bytes` is a valid pointer, and the first byte exists.
                let ch = unsafe { bytes.as_ptr().read() };
                return crate::EncodeResult::InvalidChar(ch as char, 1);
            }
            // encode null byte as two bytes
            chunk[outlen] = 0xC0;
            chunk[outlen + 1] = 0x80;
            outlen += 2;
            consumed += charlen as usize;
            if outlen <= 12 {
                // SAFETY: `b` bytes are consumed, so the slice is valid.
                bytes = unsafe {
                    bytedata::const_slice_unchecked(bytes, (charlen as usize)..bytes.len())
                };
                continue;
            }
            // SAFETY: the chunk contains `outlen` initialized bytes, so we can create a slice from it.
            let chunk = bytedata::ByteChunk::from_slice(unsafe {
                bytedata::const_slice_unchecked(&chunk, 0..outlen)
            });
            return crate::EncodeResult::Chunk(chunk, consumed as u16);
        }

        // encode two-byte characters
        #[expect(clippy::cast_possible_truncation)]
        if charcode < 0x0800 {
            // encode characters above 0x7F as two bytes
            chunk[outlen] = 0xC0 | ((charcode >> 6) as u8);
            chunk[outlen + 1] = 0x80 | ((charcode & 0x3F) as u8);
            outlen += 2;
            consumed += charlen as usize;
            if outlen <= 12 {
                // SAFETY: `b` bytes are consumed, so the slice is valid.
                bytes = unsafe {
                    bytedata::const_slice_unchecked(bytes, (charlen as usize)..bytes.len())
                };
                continue;
            }
            // SAFETY: the chunk contains `outlen` initialized bytes, so we can create a slice from it.
            let chunk = bytedata::ByteChunk::from_slice(unsafe {
                bytedata::const_slice_unchecked(&chunk, 0..outlen)
            });
            return crate::EncodeResult::Chunk(chunk, consumed as u16);
        }

        // encode three-byte characters
        if charcode < 0x10000 {
            if outlen >= 12 {
                // SAFETY: the chunk contains `outlen` initialized bytes, so we can create a slice from it.
                let chunk = bytedata::ByteChunk::from_slice(unsafe {
                    bytedata::const_slice_unchecked(&chunk, 0..outlen)
                });
                return crate::EncodeResult::Chunk(chunk, consumed as u16);
            }
            // encode characters above 0x7F as three bytes
            chunk[outlen] = 0xE0 | ((charcode >> 12) as u8);
            chunk[outlen + 1] = 0x80 | (((charcode >> 6) & 0x3F) as u8);
            chunk[outlen + 2] = 0x80 | ((charcode & 0x3F) as u8);
            outlen += 3;
            consumed += charlen as usize;
            if outlen <= 12 {
                // SAFETY: `b` bytes are consumed, so the slice is valid.
                bytes = unsafe {
                    bytedata::const_slice_unchecked(bytes, (charlen as usize)..bytes.len())
                };
                continue;
            }
            // SAFETY: the chunk contains `outlen` initialized bytes, so we can create a slice from it.
            let chunk = bytedata::ByteChunk::from_slice(unsafe {
                bytedata::const_slice_unchecked(&chunk, 0..outlen)
            });
            return crate::EncodeResult::Chunk(chunk, consumed as u16);
        }

        // encode surrogate pairs as six bytes
        if outlen > 8 {
            // SAFETY: the chunk contains `outlen` initialized bytes, so we can create a slice from it.
            let chunk = bytedata::ByteChunk::from_slice(unsafe {
                bytedata::const_slice_unchecked(&chunk, 0..outlen)
            });
            return crate::EncodeResult::Chunk(chunk, consumed as u16);
        }
        let surrogate_sum = charcode - 0x10000;
        chunk[outlen] = 0xED;
        chunk[outlen + 1] = 0xA0 | ((surrogate_sum >> 16) as u8);
        chunk[outlen + 2] = 0x80 | (((surrogate_sum >> 10) & 0x3F) as u8);
        chunk[outlen + 3] = 0xED;
        chunk[outlen + 4] = 0xB0 | (((surrogate_sum >> 6) & 0x0F) as u8);
        chunk[outlen + 5] = 0x80 | ((surrogate_sum & 0x3F) as u8);
        outlen += 6;
        consumed += charlen as usize;
        if outlen <= 12 {
            // SAFETY: `b` bytes are consumed, so the slice is valid.
            bytes =
                unsafe { bytedata::const_slice_unchecked(bytes, (charlen as usize)..bytes.len()) };
            continue;
        }
        // SAFETY: the chunk contains `outlen` initialized bytes, so we can create a slice from it.
        let chunk = bytedata::ByteChunk::from_slice(unsafe {
            bytedata::const_slice_unchecked(&chunk, 0..outlen)
        });
        return crate::EncodeResult::Chunk(chunk, consumed as u16);
    }
}

/// Decode the next item of a slice that is the rest of a null-terminated string.
///
/// A sequence cut short by the terminator can never be completed, so it is reported as invalid instead of incomplete.
#[inline]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "only `Incomplete` needs a different treatment"
)]
fn decode_cstr_step(rest: &[u8]) -> crate::DecodeResult {
    match JAVA_MUTF_8.decode(rest) {
        // SAFETY: `rest` is followed by the null terminator.
        crate::DecodeResult::Incomplete => unsafe { decode_const_inner(rest.as_ptr(), 0) },
        other => other,
    }
}

/// Decode a non-empty slice (or the contents of a cstr when `cstr` is set) into `chars`.
#[cfg(feature = "alloc")]
fn decode_slice_into<O: crate::out_buf::StrOut + ?Sized>(
    bytes: &[u8],
    chars: &mut O,
    cstr: bool,
) -> crate::result::ExhaustiveDecodeResult<(u32, u32)> {
    // MUTF-8 never decodes into more UTF-8 bytes than it consumes, so one reservation covers all output
    chars.reserve(bytes.len());
    // SAFETY: `decode_slice_into_buf` only writes complete UTF-8 encoded characters,
    // initializes every byte it reports as written and never reads from `out`.
    unsafe {
        chars.apply_unfilled_uninit(|out| {
            let result = decode_slice_into_buf(bytes, out, cstr);
            let written = match result {
                crate::result::ExhaustiveDecodeResult::Decoded((_, written)) => written as usize,
                crate::result::ExhaustiveDecodeResult::InvalidChar(..)
                | crate::result::ExhaustiveDecodeResult::Incomplete
                | crate::result::ExhaustiveDecodeResult::Empty => 0,
            };
            (result, written)
        })
    }
}

/// Write the UTF-8 encoding of `ch` to `dst` and return its length.
///
/// ## Safety
///
/// `dst` must be valid for writing `ch.len_utf8()` bytes.
#[inline]
#[cfg(feature = "alloc")]
const unsafe fn write_char(dst: *mut u8, ch: char) -> usize {
    let mut buf = [0_u8; 4];
    let encoded = ch.encode_utf8(&mut buf);
    // SAFETY: guaranteed by the caller.
    unsafe { core::ptr::copy_nonoverlapping(encoded.as_ptr(), dst, encoded.len()) };
    encoded.len()
}

/// Decode `bytes` into the uninitialized `out` buffer, returning `Decoded((consumed, written))` on success.
#[cfg(feature = "alloc")]
fn decode_slice_into_buf(
    bytes: &[u8],
    out: &mut [core::mem::MaybeUninit<u8>],
    cstr: bool,
) -> crate::result::ExhaustiveDecodeResult<(u32, u32)> {
    // The output never outgrows the consumed input, so this only cuts the input short when
    // the builder is at its size limit. A sequence cut in two then ends the decoding early.
    let len = if bytes.len() < out.len() {
        bytes.len()
    } else {
        out.len()
    };
    // SAFETY: `len <= bytes.len()`.
    let bytes = unsafe { bytes.get_unchecked(..len) };
    let out = out.as_mut_ptr().cast::<u8>();
    // invariant: `written <= consumed <= len <= out.len()`
    let mut consumed = 0;
    let mut written = 0;
    // whether the input has had surrogate pairs, which makes it worth to look for them while copying
    let mut surrogates = false;
    while consumed < len {
        // SAFETY: `consumed < len`.
        let mut rest = unsafe { bytes.get_unchecked(consumed..) };

        // the longest run of standard UTF-8 (and surrogate pairs, once there have been some) is copied
        // SAFETY: `written <= consumed`, and the output of the run is never longer than the run.
        let (valid, valid_written) =
            unsafe { copy_prefix(rest, out.wrapping_add(written), surrogates) };
        if valid != 0 {
            written += valid_written;
            consumed += valid;
            // SAFETY: `valid <= rest.len()`.
            rest = unsafe { rest.get_unchecked(valid..) };
        }
        // followed by the MUTF-8 specific sequences
        let mut progressed = valid != 0;
        while let Some((ch, seq_len)) = special_sequence(rest) {
            surrogates |= seq_len == 6;
            // SAFETY: `ch.len_utf8() < seq_len`, so the write stays within the consumed length.
            written += unsafe { write_char(out.wrapping_add(written), ch) };
            consumed += seq_len as usize;
            // SAFETY: `special_sequence` only matches complete sequences within `rest`.
            rest = unsafe { rest.get_unchecked(seq_len as usize..) };
            progressed = true;
        }
        if progressed || rest.is_empty() {
            continue;
        }

        // anything else: errors, incomplete data and leniently accepted non-standard forms
        // SAFETY: The pointer is valid and the length is correct.
        let mut result = unsafe { decode_const_inner(rest.as_ptr(), rest.len()) };
        if cstr && matches!(result, crate::DecodeResult::Incomplete) {
            // SAFETY: `rest` is followed by the null terminator.
            result = unsafe { decode_const_inner(rest.as_ptr(), 0) };
        }
        match result {
            crate::DecodeResult::Char(ch, con) => {
                // SAFETY: a decoded sequence is never shorter than the UTF-8 encoding of its character.
                written += unsafe { write_char(out.wrapping_add(written), ch) };
                consumed += con as usize;
            }
            crate::DecodeResult::MultiChar(ch1, ch2, con) => {
                let ch1_len = ch1.len_utf8();
                let ch2_len = ch2.len_utf8();
                // SAFETY: a decoded MUTF-8 sequence is never shorter than its UTF-8 encoding,
                // so `written..written + ch1_len + ch2_len` lies within the already consumed bytes.
                let region = unsafe {
                    core::slice::from_raw_parts_mut(out.wrapping_add(written), ch1_len + ch2_len)
                };
                ch1.encode_utf8(region);
                ch2.encode_utf8(&mut region[ch1_len..]);
                consumed += con as usize;
                written += ch1_len + ch2_len;
            }
            crate::DecodeResult::Utf8(utf8) => {
                #[expect(clippy::cast_possible_truncation)]
                let utf8 = utf8 as usize;
                // SAFETY: `written + utf8 <= consumed + utf8 <= len`.
                unsafe {
                    core::ptr::copy_nonoverlapping(rest.as_ptr(), out.wrapping_add(written), utf8);
                };
                written += utf8;
                consumed += utf8;
            }
            _ if consumed != 0 => break,
            crate::DecodeResult::Empty => return crate::result::ExhaustiveDecodeResult::Empty,
            crate::DecodeResult::Incomplete => {
                return crate::result::ExhaustiveDecodeResult::Incomplete;
            }
            crate::DecodeResult::InvalidChar(ch, con) => {
                return crate::result::ExhaustiveDecodeResult::InvalidChar(ch, con);
            }
        }
    }
    #[expect(clippy::cast_possible_truncation)]
    crate::result::ExhaustiveDecodeResult::Decoded((consumed as u32, written as u32))
}

/// Copy a prefix of `bytes` that is valid UTF-8, apart from UTF-16 surrogate pairs encoded as 6 bytes,
/// to `dst`, converting the surrogate pairs to standard 4-byte sequences. Returns `(consumed, written)`.
///
/// The prefix is the longest valid standard UTF-8 prefix or longer. Surrogate pairs are only
/// looked for when `surrogates` is set, as that takes an extra pass over the data.
///
/// ## Safety
///
/// `dst` must be valid for writing `bytes.len()` bytes.
#[cfg(feature = "alloc")]
#[inline]
unsafe fn copy_prefix(bytes: &[u8], dst: *mut u8, surrogates: bool) -> (usize, usize) {
    /// Copy `bytes[from..to]` to `dst[at..]`.
    #[inline]
    const unsafe fn copy(bytes: &[u8], from: usize, to: usize, dst: *mut u8, at: usize) {
        // SAFETY: guaranteed by the caller.
        let src = unsafe { bytes.as_ptr().add(from) };
        // SAFETY: guaranteed by the caller.
        let dst = unsafe { dst.add(at) };
        // SAFETY: guaranteed by the caller.
        unsafe { core::ptr::copy_nonoverlapping(src, dst, to - from) };
    }
    const PROBE: usize = 16;
    // MUTF-8 special sequences tend to be close together, so a short ASCII probe runs first: when it ends
    // right at a special sequence (which is never valid standard UTF-8) the SIMD code does not need to be started
    let probe = bytes.len().min(PROBE);
    // SAFETY: `probe <= bytes.len()`.
    let ascii = crate::ascii7::ascii_prefix_len_const(unsafe { bytes.get_unchecked(..probe) });
    // SAFETY: `ascii <= bytes.len()`.
    let after_ascii = unsafe { bytes.get_unchecked(ascii..) };
    if after_ascii.is_empty() || (ascii < probe && special_sequence(after_ascii).is_some()) {
        // SAFETY: `ascii <= bytes.len()`.
        unsafe { copy(bytes, 0, ascii, dst, 0) };
        return (ascii, ascii);
    }
    let region = if surrogates {
        crate::simd::utf8_valid_start_surrogates(bytes)
    } else {
        0
    };
    if region <= ascii {
        // no surrogates so far, no SIMD support, or an error close by
        let valid = ascii + crate::utf8::valid_prefix_len(after_ascii);
        // SAFETY: `valid <= bytes.len()`.
        unsafe { copy(bytes, 0, valid, dst, 0) };
        return (valid, valid);
    }
    // SAFETY: `region <= bytes.len()`.
    let region = unsafe { bytes.get_unchecked(..region) };
    let mut consumed = 0;
    let mut written = 0;
    loop {
        // SAFETY: `consumed <= region.len()`.
        let rest = unsafe { region.get_unchecked(consumed..) };
        // SAFETY: `written <= consumed`, within the room of `dst`.
        let rest_dst = unsafe { dst.add(written) };
        // SAFETY: `dst` has room for the rest of the region at `written`.
        let next = consumed + unsafe { crate::simd::copy_until_surrogate(rest, rest_dst) };
        written += next - consumed;
        consumed = next;
        // a pair that is cut by the end of the region, or a lone surrogate, is left to the caller
        // SAFETY: `consumed <= region.len()`.
        let Some((ch, 6)) = special_sequence(unsafe { region.get_unchecked(consumed..) }) else {
            break;
        };
        let mut buf = [0_u8; 4];
        ch.encode_utf8(&mut buf);
        // SAFETY: the 4 bytes replace the 6 bytes of the pair.
        unsafe { copy(&buf, 0, 4, dst, written) };
        written += 4;
        consumed += 6;
    }
    (consumed, written)
}

/// Length of the longest valid standard UTF-8 prefix.
///
/// MUTF-8 special sequences tend to be close together, so a short ASCII probe runs first: when it ends right at
/// a special sequence (which is never valid standard UTF-8) the SIMD validator does not need to be started at all.
#[inline]
fn utf8_prefix_len(bytes: &[u8]) -> usize {
    const PROBE: usize = 16;
    let probe = if bytes.len() < PROBE {
        bytes.len()
    } else {
        PROBE
    };
    // SAFETY: `probe <= bytes.len()`.
    let ascii = crate::ascii7::ascii_prefix_len_const(unsafe { bytes.get_unchecked(..probe) });
    if ascii == bytes.len() {
        return ascii;
    }
    // SAFETY: `ascii < bytes.len()`.
    let rest = unsafe { bytes.get_unchecked(ascii..) };
    if ascii < probe && special_sequence(rest).is_some() {
        return ascii;
    }
    ascii + crate::utf8::valid_prefix_len(rest)
}

/// Decode a MUTF-8 specific sequence at the start of `bytes`:
/// an encoded null (`C0 80`) or a supplementary character encoded as a surrogate pair.
#[inline]
const fn special_sequence(bytes: &[u8]) -> Option<(char, u32)> {
    const fn is_cont(byte: u8) -> bool {
        byte & 0xC0 == 0x80
    }
    match *bytes {
        [0xC0, 0x80, ..] => Some(('\0', 2)),
        [
            0xED,
            high @ 0xA0..=0xAF,
            high_low,
            0xED,
            low @ 0xB0..=0xBF,
            low_low,
            ..,
        ] if is_cont(high_low) && is_cont(low_low) => {
            let high = ((high as u32 & 0x0F) << 6) | (high_low as u32 & 0x3F);
            let low = ((low as u32 & 0x0F) << 6) | (low_low as u32 & 0x3F);
            // SAFETY: a surrogate pair always combines into a valid supplementary code point.
            let ch = unsafe { char::from_u32_unchecked(0x1_0000 + ((high << 10) | low)) };
            Some((ch, 6))
        }
        _ => None,
    }
}

/// Encode as much of the UTF-8 `input` as fits into the uninitialized `out` buffer,
/// stopping only on character boundaries. Returns `((consumed, written), written)`.
#[cfg(feature = "alloc")]
fn encode_slice(input: &[u8], out: &mut [core::mem::MaybeUninit<u8>]) -> (usize, usize) {
    let cap = out.len();
    let out = out.as_mut_ptr().cast::<u8>();
    let mut consumed = 0;
    let mut written = 0;
    while consumed < input.len() {
        // SAFETY: `consumed < input.len()`.
        let rest = unsafe { input.get_unchecked(consumed..) };
        let plain = encode_plain_len(rest);
        let mut fit = if plain <= cap - written {
            plain
        } else {
            cap - written
        };
        if fit < plain {
            // do not split a character when the output is full
            while fit != 0 && rest[fit] & 0xC0 == 0x80 {
                fit -= 1;
            }
        }
        // SAFETY: `written + fit <= cap`.
        unsafe { core::ptr::copy_nonoverlapping(rest.as_ptr(), out.wrapping_add(written), fit) };
        consumed += fit;
        written += fit;
        if fit < plain || fit == rest.len() {
            break;
        }
        // SAFETY: `fit < rest.len()`.
        let first = unsafe { *rest.get_unchecked(fit) };
        if first == 0 {
            if written + 2 > cap {
                break;
            }
            // SAFETY: `written + 2 <= cap`.
            unsafe {
                core::ptr::copy_nonoverlapping(
                    [0xC0_u8, 0x80].as_ptr(),
                    out.wrapping_add(written),
                    2,
                );
            };
            consumed += 1;
            written += 2;
        } else {
            if written + 6 > cap {
                break;
            }
            // the input is valid UTF-8, so this is a complete 4-byte sequence
            // SAFETY: `fit < rest.len()`.
            let (code_point, _) =
                bytedata::const_utf8_char_next(unsafe { rest.get_unchecked(fit..) });
            let pair = surrogate_pair_bytes(code_point);
            // SAFETY: `written + 6 <= cap`.
            unsafe { core::ptr::copy_nonoverlapping(pair.as_ptr(), out.wrapping_add(written), 6) };
            consumed += 4;
            written += 6;
        }
    }
    (consumed, written)
}

/// Number of leading bytes of a UTF-8 string that are encoded identically in MUTF-8,
/// i.e. the index of the first null byte or 4-byte sequence lead.
#[inline]
fn encode_plain_len(bytes: &[u8]) -> usize {
    // special characters are often close together, so check a few bytes before the vectorized scan
    const PROBE: usize = 16;
    let probe = if bytes.len() < PROBE {
        bytes.len()
    } else {
        PROBE
    };
    let mut i = 0;
    while i < probe {
        let byte = bytes[i];
        if byte == 0 || byte >= 0xF0 {
            return i;
        }
        i += 1;
    }
    if probe == bytes.len() {
        return probe;
    }
    // SAFETY: `probe < bytes.len()`.
    probe + encode_plain_len_wide(unsafe { bytes.get_unchecked(probe..) })
}

/// Vectorized part of [`encode_plain_len`].
#[inline]
fn encode_plain_len_wide(bytes: &[u8]) -> usize {
    #[cfg(all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx"))]
    if bytes.len() >= 64 && is_x86_feature_detected!("avx2") {
        // SAFETY: avx2 has been detected.
        return unsafe { encode_plain_len_avx2(bytes) };
    }
    encode_plain_len_generic(bytes)
}

/// [`encode_plain_len_generic`] compiled with AVX2 enabled.
#[cfg(all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx"))]
#[target_feature(enable = "avx2")]
fn encode_plain_len_avx2(bytes: &[u8]) -> usize {
    encode_plain_len_generic(bytes)
}

/// Portable implementation of [`encode_plain_len`], written so that the block check auto-vectorizes.
#[inline(always)]
fn encode_plain_len_generic(bytes: &[u8]) -> usize {
    const BLOCK: usize = 64;
    let mut offset = 0;
    let (blocks, _) = bytes.as_chunks::<BLOCK>();
    for block in blocks {
        // branch-free over the whole block so that it compiles to vector compares
        #[expect(
            clippy::needless_bitwise_bool,
            reason = "non-short-circuiting on purpose"
        )]
        let special = block
            .iter()
            .fold(false, |acc, &byte| acc | (byte == 0) | (byte >= 0xF0));
        if special {
            break;
        }
        offset += BLOCK;
    }
    // SAFETY: `offset <= bytes.len()`.
    let rest = unsafe { bytes.get_unchecked(offset..) };
    offset
        + rest
            .iter()
            .position(|&byte| byte == 0 || byte >= 0xF0)
            .unwrap_or(rest.len())
}

/// MUTF-8 encoding of a supplementary code point as a pair of 3-byte encoded surrogates.
#[inline]
#[cfg(feature = "alloc")]
const fn surrogate_pair_bytes(code_point: u32) -> [u8; 6] {
    let offset = code_point - 0x1_0000;
    [
        0xED,
        0xA0 | ((offset >> 16) & 0x0F) as u8,
        0x80 | ((offset >> 10) & 0x3F) as u8,
        0xED,
        0xB0 | ((offset >> 6) & 0x0F) as u8,
        0x80 | (offset & 0x3F) as u8,
    ]
}

/// Result for a non-empty slice that does not start with a complete sequence:
/// [`Incomplete`](crate::DecodeResult::Incomplete) when more data could complete it, otherwise invalid.
const fn incomplete_or_invalid(data: &[u8]) -> crate::DecodeResult {
    let first = data[0];
    let needed = if first & 0xE0 == 0xC0 {
        2
    } else if first & 0xF0 == 0xE0 {
        3
    } else if first & 0xF8 == 0xF0 {
        4
    } else {
        0
    };
    if data.len() >= needed {
        return crate::DecodeResult::InvalidChar(first as u32, 1);
    }
    let mut i = 1;
    while i < data.len() {
        if data[i] & 0xC0 != 0x80 {
            return crate::DecodeResult::InvalidChar(first as u32, 1);
        }
        i += 1;
    }
    crate::DecodeResult::Incomplete
}

/// Number of bytes (at most 4) that may be read from `ptr` without passing a null terminator.
/// The terminator itself is included in the window.
///
/// ## Safety
///
/// `ptr` must point into a null-terminated string.
#[inline]
const unsafe fn cstr_window(ptr: *const u8) -> usize {
    let mut n = 0;
    while n < 4 {
        // SAFETY: all previous bytes were non-null, so this byte is still part of the cstr.
        let byte = unsafe { ptr.wrapping_add(n).read() };
        n += 1;
        if byte == 0 {
            break;
        }
    }
    n
}

#[must_use]
#[expect(clippy::too_many_lines)]
const unsafe fn decode_const_inner(bytes: *const u8, maxlen: usize) -> crate::DecodeResult {
    let has_end = maxlen > 0;
    let mut utflen = 0;
    loop {
        let data = {
            // SAFETY: The pointer is valid and has been read up to this point
            let bytes_offset = unsafe { bytes.add(utflen) };
            if has_end {
                // SAFETY: The pointer is valid and the length is assumed to be correct.
                unsafe { core::slice::from_raw_parts(bytes_offset, maxlen - utflen) }
            } else {
                // SAFETY: `bytes_offset` points into the cstr since no terminator has been passed.
                let window = unsafe { cstr_window(bytes_offset) };
                // SAFETY: The window never extends past the null terminator.
                unsafe { core::slice::from_raw_parts(bytes_offset, window) }
            }
        };
        let (charcode, charlen) = bytedata::const_utf8_char_next(data);
        if charcode == 0 {
            if charlen == 0 {
                if utflen != 0 {
                    return crate::DecodeResult::Utf8(utflen as u64);
                }
                if has_end {
                    if data.is_empty() {
                        return crate::DecodeResult::Empty;
                    }
                    return incomplete_or_invalid(data);
                }
                return crate::DecodeResult::InvalidChar(data[0] as u32, 1);
            }
            if charlen == 1 {
                if has_end {
                    utflen += 1;
                    continue;
                }
                if utflen != 0 {
                    return crate::DecodeResult::Utf8(utflen as u64);
                }
                return crate::DecodeResult::Empty;
            }
            if utflen != 0 {
                return crate::DecodeResult::Utf8(utflen as u64);
            }
            return crate::DecodeResult::Char('\0', charlen);
        }
        if charcode < 0x80 {
            if charlen == 1 {
                utflen += 1;
                continue;
            }
            if utflen != 0 {
                return crate::DecodeResult::Utf8(utflen as u64);
            }
            // SAFETY: `a` is a valid ASCII character, so we can create a char from it.
            return crate::DecodeResult::Char(
                unsafe { char::from_u32_unchecked(charcode) },
                charlen,
            );
        }
        // process two-byte characters
        if charcode < 0x0800 {
            if charlen == 2 {
                utflen += 2;
                continue;
            }
            if utflen != 0 {
                return crate::DecodeResult::Utf8(utflen as u64);
            }
            // SAFETY: `a` is a valid low character, so we can create a char from it.
            return crate::DecodeResult::Char(
                unsafe { char::from_u32_unchecked(charcode) },
                charlen,
            );
        }
        // 4-byte characters should never occur in Java modified UTF-8, but we handle them anyway
        if charcode > 0x10_FFFF {
            if utflen != 0 {
                return crate::DecodeResult::Utf8(utflen as u64);
            }
            return crate::DecodeResult::InvalidChar(data[0] as u32, 1);
        }
        if charcode >= 0x10000 {
            if charlen == 4 {
                utflen += 4;
                continue;
            }
            if utflen != 0 {
                return crate::DecodeResult::Utf8(utflen as u64);
            }
            // SAFETY: `a` is a valid high character, so we can create a char from it.
            return crate::DecodeResult::Char(
                unsafe { char::from_u32_unchecked(charcode) },
                charlen,
            );
        }
        // process 3-byte characters
        if charcode < 0xD800 || charcode >= 0xE000 {
            if charlen == 3 {
                utflen += 3;
                continue;
            }
            if utflen != 0 {
                return crate::DecodeResult::Utf8(utflen as u64);
            }
            // SAFETY: `a` is a valid mid character, so we can create a char from it.
            return crate::DecodeResult::Char(
                unsafe { char::from_u32_unchecked(charcode) },
                charlen,
            );
        }
        if utflen != 0 {
            return crate::DecodeResult::Utf8(utflen as u64);
        }
        if charcode & 0xFC00 == 0xD800 {
            // SAFETY: The pointer is valid and the length is assumed to be correct.
            let bytes_offset = unsafe { bytes.add(utflen + charlen as usize) };
            let maxrest = if has_end {
                maxlen - utflen - charlen as usize
            } else {
                // SAFETY: `bytes_offset` points into the cstr since the previous character was not null.
                unsafe { cstr_window(bytes_offset) }
            };
            // SAFETY: The pointer is valid and the length is assumed to be correct.
            let (ap, bp) = bytedata::const_utf8_char_next(unsafe {
                core::slice::from_raw_parts(bytes_offset, maxrest)
            });
            if ap & 0xFFFF_FC00 == 0xDC00 {
                // decode surrogate pair
                let low = ap & 0x3FF;
                let high = charcode & 0x3FF;
                // SAFETY: `high` and `low` are valid surrogate pairs, so we can create a char from them.
                let ch = unsafe { char::from_u32_unchecked(((high << 10) | low) + 0x10000) };
                return crate::DecodeResult::Char(ch, charlen + bp);
            }
            // a low surrogate (`ED B_ __`) cut off by the end of the slice may still follow
            if has_end && maxrest < 3 {
                // SAFETY: `maxrest` bytes are readable from `bytes_offset`.
                let rest = unsafe { core::slice::from_raw_parts(bytes_offset, maxrest) };
                if matches!(*rest, [] | [0xED] | [0xED, 0xB0..=0xBF]) {
                    return crate::DecodeResult::Incomplete;
                }
            }
        }
        return crate::DecodeResult::InvalidChar(charcode, charlen);
    }
}

#[cfg(test)]
mod tests;
