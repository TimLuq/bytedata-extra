use super::CharsetDecoding;

/// The operation to perform when an invalid character is encountered.
#[derive(Debug, Clone, Copy)]
#[expect(clippy::exhaustive_enums)]
pub enum DecodeInvalid {
    /// Replace the invalid character with the replacement character.
    Replace,
    /// Ignore the invalid character.
    Ignore,
    /// Return an error when an invalid character is encountered.
    Error,
}

/// Decodes a stream of bytes in a charset into UTF-8 text.
///
/// The source is either an iterator of byte chunks, decoded with [`DecodeStream::iter_next`],
#[cfg_attr(
    feature = "std",
    doc = "or an [`std::io::Read`], decoded through [`DecodeStreamRead`] or [`std::io::Read`]."
)]
#[cfg_attr(
    not(feature = "std"),
    doc = "or, with the `std` feature, an [`std::io::Read`](https://doc.rust-lang.org/std/io/trait.Read.html)."
)]
pub struct DecodeStream<'a, C, S> {
    charset: C,
    source: S,
    buffer: bytedata::ByteQueue<'a>,
    invalid: DecodeInvalid,
    /// Reused output of the bulk decoder when reading into a byte slice.
    #[cfg(all(feature = "alloc", feature = "std"))]
    scratch: bytedata::SharedStrBuilder,
}

impl<C: core::fmt::Debug, S> core::fmt::Debug for DecodeStream<'_, C, S> {
    #[inline]
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("DecodeStream")
            .field("charset", &self.charset)
            .field("buffer", &self.buffer)
            .field("invalid", &self.invalid)
            .finish()
    }
}

impl<C: CharsetDecoding, S> DecodeStream<'_, C, S> {
    /// Create a new decode stream.
    #[inline]
    #[must_use]
    pub const fn new(charset: C, source: S) -> Self {
        Self {
            charset,
            source,
            buffer: bytedata::ByteQueue::new(),
            invalid: DecodeInvalid::Replace,
            #[cfg(all(feature = "alloc", feature = "std"))]
            scratch: bytedata::SharedStrBuilder::new(),
        }
    }

    /// Set the invalid character handling.
    #[inline]
    pub const fn set_invalid(&mut self, invalid: DecodeInvalid) {
        self.invalid = invalid;
    }

    /// Set the invalid character handling.
    #[inline]
    #[must_use]
    pub const fn with_invalid(mut self, invalid: DecodeInvalid) -> Self {
        self.invalid = invalid;
        self
    }

    /// Returns the charset used for decoding.
    #[inline]
    pub const fn charset(&self) -> &C {
        &self.charset
    }
}

#[inline]
fn read_buffer<'a>(
    chunk_buffer_input_n: &mut usize,
    chunk_buffer_input: &mut [u8],
    charset_max_bytes: u16,
    buffer: &bytedata::ByteQueue<'a>,
) -> bytedata::ByteData<'a> {
    let mut input_n = *chunk_buffer_input_n;
    if input_n != 0 {
        let end = (charset_max_bytes as usize).min(chunk_buffer_input.len());
        let req = end - input_n;
        if req == 0 {
            return bytedata::ByteData::empty();
        }
        let mut moved = false;
        for byte in buffer.bytes().skip(input_n).take(req) {
            chunk_buffer_input[input_n] = byte;
            input_n += 1;
            *chunk_buffer_input_n = input_n;
            moved = true;
        }
        if !moved {
            return bytedata::ByteData::empty();
        }
        bytedata::ByteData::from_chunk_slice(&chunk_buffer_input[..input_n])
    } else if let Some(chunk) = buffer.front() {
        chunk.clone()
    } else {
        bytedata::ByteData::empty()
    }
}

/// Decoded text that has not been returned yet.
struct Pending {
    /// The text.
    #[cfg(feature = "alloc")]
    text: bytedata::SharedStrBuilder,
    /// The text.
    #[cfg(not(feature = "alloc"))]
    text: [u8; 14],
    /// The length of `text`.
    #[cfg(not(feature = "alloc"))]
    len: usize,
}

impl Pending {
    /// The amount of text that is collected before it is returned.
    #[cfg(feature = "alloc")]
    const TARGET: usize = 16 * 1024;
    /// The amount of text that is collected before it is returned (with room for one more character).
    #[cfg(not(feature = "alloc"))]
    const TARGET: usize = 11;

    #[inline]
    const fn new() -> Self {
        Self {
            #[cfg(feature = "alloc")]
            text: bytedata::SharedStrBuilder::new(),
            #[cfg(not(feature = "alloc"))]
            text: [0; 14],
            #[cfg(not(feature = "alloc"))]
            len: 0,
        }
    }

    #[inline]
    const fn len(&self) -> usize {
        #[cfg(feature = "alloc")]
        return self.text.len();
        #[cfg(not(feature = "alloc"))]
        return self.len;
    }

    #[inline]
    const fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether enough text has been collected to be returned.
    #[inline]
    const fn is_full(&self) -> bool {
        self.len() >= Self::TARGET
    }

    #[inline]
    fn push(&mut self, ch: char) {
        #[cfg(feature = "alloc")]
        self.text.push(ch);
        #[cfg(not(feature = "alloc"))]
        {
            self.len += ch.encode_utf8(&mut self.text[self.len..]).len();
        }
    }

    /// Decode as much of `bytes` as possible with the bulk decoder, returning the number of bytes consumed.
    #[cfg(feature = "alloc")]
    #[inline]
    fn decode_into<C: CharsetDecoding>(&mut self, charset: &C, bytes: &[u8]) -> usize {
        match charset.decode_into(bytes, &mut self.text) {
            crate::ExhaustiveDecodeResult::Decoded((consumed, _)) => consumed as usize,
            crate::ExhaustiveDecodeResult::InvalidChar(..)
            | crate::ExhaustiveDecodeResult::Incomplete
            | crate::ExhaustiveDecodeResult::Empty => 0,
        }
    }

    /// Return the text.
    #[inline]
    fn take<'a>(self) -> bytedata::StringData<'a> {
        #[cfg(feature = "alloc")]
        {
            if self.text.len() <= bytedata::ByteChunk::LEN {
                // SAFETY: the text is valid UTF-8.
                return unsafe {
                    bytedata::StringData::from_bytedata_unchecked(
                        bytedata::ByteData::from_chunk_slice(self.text.as_bytes()),
                    )
                };
            }
            self.text.build_str()
        }
        #[cfg(not(feature = "alloc"))]
        {
            let chunk = bytedata::ByteData::from_chunk_slice(&self.text[..self.len]);
            // SAFETY: the buffer is filled with valid utf-8 data
            unsafe { bytedata::StringData::from_bytedata_unchecked(chunk) }
        }
    }
}

impl<'a, C: CharsetDecoding, S: Iterator> DecodeStream<'a, C, S>
where
    S::Item: Into<bytedata::ByteData<'a>>,
{
    /// Pulls the next chunk of data from the source iterator and decodes it.
    ///
    /// Text that is already valid UTF-8 is returned without being copied.
    /// With [`DecodeInvalid::Error`] the text before an invalid character is returned first,
    /// and the error on the following call.
    #[expect(clippy::missing_inline_in_public_items)]
    pub fn iter_next(&mut self) -> Option<Result<bytedata::StringData<'a>, &'static str>> {
        let mut pending = Pending::new();
        let mut chunk_buffer_input = [0_u8; 14];
        let mut chunk_buffer_input_n = 0;
        loop {
            loop {
                let inner_buf = read_buffer(
                    &mut chunk_buffer_input_n,
                    &mut chunk_buffer_input,
                    self.charset.size_hint().1,
                    &self.buffer,
                );
                let result = self.charset.decode(inner_buf.as_slice());

                // decode everything that is not already UTF-8 in bulk
                #[cfg(feature = "alloc")]
                if !matches!(
                    result,
                    crate::DecodeResult::Utf8(_) | crate::DecodeResult::Empty
                ) {
                    let consumed = pending.decode_into(&self.charset, inner_buf.as_slice());
                    if consumed != 0 {
                        core::mem::drop(self.buffer.drain(..consumed));
                        chunk_buffer_input_n = 0;
                        if pending.is_full() {
                            return Some(Ok(pending.take()));
                        }
                        continue;
                    }
                }

                let skip = match result {
                    crate::DecodeResult::Char(ch, len) => {
                        pending.push(ch);
                        len
                    }
                    crate::DecodeResult::MultiChar(ch1, ch2, len) => {
                        pending.push(ch1);
                        pending.push(ch2);
                        u32::from(len)
                    }
                    crate::DecodeResult::InvalidChar(_char_data, len) => match self.invalid {
                        DecodeInvalid::Replace => {
                            pending.push('\u{FFFD}');
                            len
                        }
                        DecodeInvalid::Ignore => len,
                        DecodeInvalid::Error => {
                            if pending.is_empty() {
                                return Some(Err("invalid character"));
                            }
                            // the error is returned by the next call
                            return Some(Ok(pending.take()));
                        }
                    },
                    crate::DecodeResult::Utf8(len) => {
                        if !pending.is_empty() {
                            // return the UTF-8 by itself on the next call, without copying it
                            return Some(Ok(pending.take()));
                        }
                        #[expect(clippy::cast_possible_truncation)]
                        let len = len as usize;
                        core::mem::drop(self.buffer.drain(..len));
                        let inner_buf = if inner_buf.len() == len {
                            inner_buf
                        } else {
                            inner_buf.into_sliced(..len)
                        };
                        // SAFETY: the buffer is filled with valid utf-8 data
                        return Some(Ok(unsafe {
                            bytedata::StringData::from_bytedata_unchecked(inner_buf)
                        }));
                    }
                    crate::DecodeResult::Incomplete => {
                        // a character split between the front chunk and the following ones:
                        // continue decoding from a copy that joins them
                        if chunk_buffer_input_n == 0
                            && self.buffer.len() > inner_buf.len()
                            && inner_buf.len() < chunk_buffer_input.len()
                        {
                            chunk_buffer_input_n = inner_buf.len();
                            chunk_buffer_input[..chunk_buffer_input_n]
                                .copy_from_slice(inner_buf.as_slice());
                            continue;
                        }
                        break;
                    }
                    crate::DecodeResult::Empty => break,
                };
                core::mem::drop(self.buffer.drain(..skip as usize));
                chunk_buffer_input_n = 0;
                if pending.is_full() {
                    return Some(Ok(pending.take()));
                }
            }

            if !pending.is_empty() {
                return Some(Ok(pending.take()));
            }

            let Some(additional_data) = self.source.next() else {
                if !self.buffer.is_empty() {
                    return None;
                }
                return Some(Err("got to end of stream while decoding characters"));
            };

            let additional_data = additional_data.into();

            self.buffer.push_back(additional_data);
        }
    }
}

/// Decoding from an [`std::io::Read`] into a byte slice.
#[cfg(feature = "std")]
#[cfg_attr(docsrs, doc(cfg(feature = "std")))]
pub trait DecodeStreamRead {
    /// Read the next chunk of data from the stream and decode it into the buffer.
    ///
    /// # Errors
    ///
    /// - `std::io::ErrorKind::UnexpectedEof` → if the stream ends before the next character is fully read.
    /// - `*` → if the input stream returns an error.
    fn read<'a>(&'a mut self, buf: &'a mut [u8]) -> std::io::Result<&'a str>;
}

#[cfg(feature = "std")]
#[cfg_attr(docsrs, doc(cfg(feature = "std")))]
impl<C: CharsetDecoding, S: std::io::Read> DecodeStreamRead for DecodeStream<'_, C, S> {
    #[expect(clippy::too_many_lines, clippy::missing_inline_in_public_items)]
    fn read<'a>(&'a mut self, buf: &'a mut [u8]) -> std::io::Result<&'a str> {
        debug_assert!(buf.len() >= 4, "buf.len() must be at least 4 bytes");
        let mut t_offset = 0;
        let mut chunk_buffer = [0_u8; 12];
        loop {
            let fail: std::io::ErrorKind;
            let mut chunk_buffer_n = 0;
            loop {
                let inner_buf = read_buffer(
                    &mut chunk_buffer_n,
                    &mut chunk_buffer,
                    self.charset.size_hint().1,
                    &self.buffer,
                );
                let result = self.charset.decode(inner_buf.as_slice());

                // decode everything that is not already UTF-8 in bulk, from as many bytes as can fit
                #[cfg(feature = "alloc")]
                if !matches!(
                    result,
                    crate::DecodeResult::Utf8(_) | crate::DecodeResult::Empty
                ) {
                    match self.read_bulk(inner_buf.as_slice(), &mut buf[t_offset..]) {
                        Some(0) => {}
                        Some(written) => {
                            t_offset += written;
                            chunk_buffer_n = 0;
                            continue;
                        }
                        None => {
                            fail = std::io::ErrorKind::WriteZero;
                            break;
                        }
                    }
                }

                match result {
                    crate::DecodeResult::Char(ch, len) => {
                        let u8len = ch.len_utf8();
                        if u8len <= buf.len() - t_offset {
                            ch.encode_utf8(&mut buf[t_offset..]);
                            t_offset += u8len;
                            core::mem::drop(self.buffer.drain(..len as usize));
                            chunk_buffer_n = 0;
                            continue;
                        }
                        fail = std::io::ErrorKind::WriteZero;
                        break;
                    }
                    crate::DecodeResult::MultiChar(ch1, ch2, len) => {
                        let u8len1 = ch1.len_utf8();
                        let u8len2 = ch2.len_utf8();
                        if u8len1 + u8len2 <= buf.len() - t_offset {
                            ch1.encode_utf8(&mut buf[t_offset..]);
                            ch2.encode_utf8(&mut buf[t_offset + u8len1..]);
                            t_offset += u8len1 + u8len2;
                            core::mem::drop(self.buffer.drain(..len as usize));
                            chunk_buffer_n = 0;
                            continue;
                        }
                        fail = std::io::ErrorKind::WriteZero;
                        break;
                    }
                    crate::DecodeResult::InvalidChar(_char_data, len) => {
                        match self.invalid {
                            DecodeInvalid::Replace => {
                                if 3 <= buf.len() - t_offset {
                                    buf[t_offset] = 0xEF;
                                    buf[t_offset + 1] = 0xBF;
                                    buf[t_offset + 2] = 0xBD;
                                    t_offset += 3;
                                    core::mem::drop(self.buffer.drain(..len as usize));
                                    chunk_buffer_n = 0;
                                    continue;
                                }
                                fail = std::io::ErrorKind::WriteZero;
                                break;
                            }
                            DecodeInvalid::Ignore => {
                                core::mem::drop(self.buffer.drain(..len as usize));
                                chunk_buffer_n = 0;
                            }
                            DecodeInvalid::Error => {
                                if t_offset != 0 {
                                    // SAFETY: the buffer is filled with valid utf-8 data up to `t_offset`
                                    return Ok(unsafe {
                                        core::str::from_utf8_unchecked(&buf[..t_offset])
                                    });
                                }
                                return Err(std::io::Error::new(
                                    std::io::ErrorKind::InvalidData,
                                    "invalid character",
                                ));
                            }
                        }
                    }
                    crate::DecodeResult::Utf8(len) => {
                        let maxlen = buf.len() as u64 - t_offset as u64;
                        let slic = inner_buf.as_slice();
                        #[expect(clippy::cast_possible_truncation)]
                        let len = if len > maxlen {
                            let maxlen = maxlen as usize;
                            if maxlen == 0 {
                                // the output is full
                                fail = std::io::ErrorKind::WriteZero;
                                break;
                            }
                            let start = maxlen - 1;
                            let mut i = start;
                            while i > 0 && (slic[i] & 0xC0) == 0x80 {
                                i -= 1;
                            }
                            let add = match slic[i] {
                                0xC0..=0xDF => 2,
                                0xE0..=0xEF => 3,
                                0xF0..=0xF7 => 4,
                                _ => 1,
                            };
                            if add == maxlen - i {
                                i = maxlen;
                            }
                            i
                        } else {
                            len as usize
                        };
                        if len == 0 {
                            // not even the next character fits in the output
                            fail = std::io::ErrorKind::WriteZero;
                            break;
                        }
                        let end = t_offset + len;
                        buf[t_offset..end].copy_from_slice(&slic[..len]);
                        t_offset += len;
                        core::mem::drop(self.buffer.drain(..len));
                        chunk_buffer_n = 0;
                    }
                    crate::DecodeResult::Empty => {
                        fail = std::io::ErrorKind::BrokenPipe;
                        break;
                    }
                    crate::DecodeResult::Incomplete => {
                        if chunk_buffer_n == 0
                            && self.buffer.len() > inner_buf.len()
                            && inner_buf.len() < chunk_buffer.len()
                        {
                            chunk_buffer_n = inner_buf.len();
                            chunk_buffer[..chunk_buffer_n].copy_from_slice(inner_buf.as_slice());
                            continue;
                        }
                        fail = std::io::ErrorKind::UnexpectedEof;
                        break;
                    }
                }
            }

            // if the buffer was filled from the inner buffer, we should return the result
            if t_offset != 0 {
                // SAFETY: the buffer is filled with valid utf-8 data up to `t_offset`
                return Ok(unsafe { core::str::from_utf8_unchecked(&buf[..t_offset]) });
            }

            // if the user provided buffer is smaller than the chunk buffer, we should use it for the next read
            let (zero_cop, wbuf) = if buf.len() < chunk_buffer.len() {
                (false, chunk_buffer.as_mut_slice())
            } else {
                // there are some lifetime issues with the buffer since we mix two different buffers,
                // so we need to transmute the lifetime away
                // SAFETY: the usage lifetime is the shorter of the two lifetimes
                let buf = unsafe { core::mem::transmute_copy::<&mut [u8], &mut [u8]>(&buf) };
                (true, buf)
            };

            // read more bytes from the source
            let len = self.source.read(wbuf)?;
            if len == 0 {
                if self.buffer.is_empty() {
                    // SAFETY: the buffer is empty, so we can return an empty string
                    return Ok(unsafe { core::str::from_utf8_unchecked(&buf[..0]) });
                }
                if fail == std::io::ErrorKind::BrokenPipe {
                    // encoder returned "empty", but we have some bytes left
                    // for now, we just return the empty string

                    // SAFETY: the buffer is empty, so we can return an empty string
                    return Ok(unsafe { core::str::from_utf8_unchecked(&buf[..0]) });
                }
                return Err(std::io::Error::new(
                    fail,
                    "got to end of stream while decoding characters",
                ));
            }

            // if the charset is single-byte or var-byte, we can test if the read data starts with something utf-8 compatible
            if self.buffer.is_empty()
                && zero_cop
                && self.charset.size_hint().0 == 1
                && let crate::DecodeResult::Utf8(utf_len) = self.charset.decode(&buf[..len])
            {
                #[expect(clippy::cast_possible_truncation)]
                let utf_len = utf_len as usize;
                if utf_len == len {
                    // SAFETY: the whole chunk is utf-8 compatible, so return it without copying
                    return Ok(unsafe { core::str::from_utf8_unchecked(&buf[..len]) });
                }
                // mark the utf-8 compatible part as read
                t_offset += utf_len;
            }

            // fill buffer with the read data
            let data = &wbuf[t_offset..len];
            let data = if data.len() <= bytedata::ByteChunk::LEN {
                bytedata::ByteData::from_chunk_slice(data)
            } else {
                bytedata::ByteData::from_shared(data.into())
            };
            self.buffer.push_back(data);
        }
    }
}

#[cfg(all(feature = "alloc", feature = "std"))]
#[expect(
    clippy::multiple_inherent_impl,
    reason = "the bulk `Read` support only exists with `alloc` and `std`"
)]
impl<C: CharsetDecoding, S> DecodeStream<'_, C, S> {
    /// Decode the start of `bytes` (the front of the buffer) in bulk into `out`.
    ///
    /// Returns the number of bytes written, which is `0` when nothing could be decoded in bulk,
    /// or `None` when the next characters do not fit in `out`.
    fn read_bulk(&mut self, bytes: &[u8], out: &mut [u8]) -> Option<usize> {
        // a byte never decodes into more than 4 bytes of UTF-8, so that much input always fits,
        // but at least one character is attempted
        let max_char = usize::from(self.charset.size_hint().1).max(1);
        let mut input = bytes.len().min((out.len() >> 2_u32).max(max_char));
        let mut overflowed = false;
        let (consumed, written) = loop {
            if input == 0 {
                // nothing fits, or the bulk decoder can not decode the next character
                return if overflowed { None } else { Some(0) };
            }
            self.scratch.clear();
            let crate::ExhaustiveDecodeResult::Decoded((consumed, written)) =
                self.charset.decode_into(&bytes[..input], &mut self.scratch)
            else {
                return if overflowed { None } else { Some(0) };
            };
            let written = written as usize;
            if written <= out.len() {
                break (consumed, written);
            }
            // only possible when the output is almost full: try again with less input
            overflowed = true;
            input -= 1;
        };
        out[..written].copy_from_slice(self.scratch.as_bytes());
        core::mem::drop(self.buffer.drain(..consumed as usize));
        Some(written)
    }
}

#[cfg(feature = "std")]
#[cfg_attr(docsrs, doc(cfg(feature = "std")))]
impl<C: CharsetDecoding, S: std::io::Read> std::io::Read for DecodeStream<'_, C, S> {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        DecodeStreamRead::read(self, buf).map(str::len)
    }
}
