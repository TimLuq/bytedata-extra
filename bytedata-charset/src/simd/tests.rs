//! Tests of the generic SIMD algorithms, run with the emulated backend (which documents the semantics
//! every backend must have) and with the native backend of the test machine.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::missing_asserts_for_indexing,
    clippy::default_numeric_fallback,
    clippy::shadow_unrelated,
    clippy::let_underscore_untyped,
    clippy::wildcard_enum_match_arm,
    clippy::min_ident_chars,
    clippy::tests_outside_test_module,
    clippy::type_complexity,
    clippy::manual_c_str_literals,
    clippy::deref_by_slicing,
    clippy::missing_const_for_fn,
    clippy::semicolon_inside_block,
    clippy::semicolon_outside_block,
    clippy::too_many_lines,
    clippy::items_after_statements,
    clippy::bool_assert_comparison,
    clippy::iter_nth_zero,
    reason = "tests"
)]

// the tests use `alloc` for their own data in every feature configuration, without exposing it to the
// library code (which must only use it behind the `alloc` feature)
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use core::mem::MaybeUninit;

use super::V128;
use super::emulated::Emulated;

/// Small deterministic PRNG (xorshift64*).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    #[cfg_attr(
        not(all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx")),
        expect(dead_code, reason = "only used by the x86 primitive tests")
    )]
    fn bytes(&mut self) -> [u8; 16] {
        let mut out = [0; 16];
        for byte in &mut out {
            // bias towards interesting values
            *byte = match self.below(4) {
                0 => self.next() as u8,
                1 => self.next() as u8 & 0x7F,
                2 => [
                    0, 0x7F, 0x80, 0xBF, 0xC0, 0xDF, 0xE0, 0xED, 0xEF, 0xF0, 0xF4, 0xFF,
                ][self.below(12)],
                _ => 0x80 | (self.next() as u8 & 0x3F),
            };
        }
        out
    }

    fn text(&mut self) -> String {
        const PIECES: [&str; 14] = [
            "plain ascii text ",
            "a",
            "\0",
            "å",
            "Räksmörgås ",
            "\u{7FF}",
            "\u{800}",
            "€",
            "日本語",
            "\u{FFFF}",
            "\u{D7FF}\u{E000}",
            "🐷",
            "🫶",
            "\u{10FFFF}",
        ];
        let mut text = String::new();
        for _ in 0..self.below(60) {
            text.push_str(PIECES[self.below(PIECES.len())]);
        }
        text
    }
}

fn uninit(len: usize) -> Vec<MaybeUninit<u8>> {
    let mut out = Vec::with_capacity(len);
    out.resize(len, MaybeUninit::new(0xAA));
    out
}

fn init(out: &[MaybeUninit<u8>], len: usize) -> Vec<u8> {
    // SAFETY: the tests only read bytes the code under test reported as written.
    out[..len]
        .iter()
        .map(|byte| unsafe { byte.assume_init() })
        .collect()
}

/// The native backend of the test machine, if it is usable.
macro_rules! with_backends {
    ($fun:ident) => {{
        $fun::<Emulated>("emulated");
        #[cfg(all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx"))]
        if is_x86_feature_detected!("avx2") {
            $fun::<super::x86::Sse>("sse");
        }
        #[cfg(all(target_arch = "x86_64", feature = "avx512bw"))]
        if super::x86::has_avx512vbmi() {
            $fun::<super::x86::SseVbmi>("sse+vbmi");
        }
        #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
        $fun::<super::aarch64::Neon>("neon");
    }};
}

#[cfg(all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx"))]
#[test]
fn x86_primitives_match_emulation() {
    use super::x86::Sse;
    if !is_x86_feature_detected!("avx2") {
        return;
    }
    fn get(v: Sse) -> [u8; 16] {
        let mut out = [0; 16];
        unsafe { v.store(out.as_mut_ptr()) };
        out
    }
    let mut rng = Rng(0x1234_5678_9ABC_DEF0);
    unsafe {
        for _ in 0..10_000 {
            let (a, b) = (rng.bytes(), rng.bytes());
            let (sa, sb) = (Sse::load(a.as_ptr()), Sse::load(b.as_ptr()));
            let (ea, eb) = (Emulated(a), Emulated(b));
            let bound8 = rng.next() as u8;
            let bound16 = (rng.next() as u16).max(1);
            let nibbles = Emulated(a.map(|x| x & 0x0F));
            let idx = if rng.below(2) == 0 {
                nibbles
            } else {
                Emulated(a.map(|x| if x & 1 == 0 { x & 0x0F } else { 0xFF }))
            };
            let idx128 = Emulated(a.map(|x| x & 0x7F));
            let mut tables = [Emulated([0; 16]); 8];
            let mut sse_tables = [Sse::zero(); 8];
            for t in 0..8 {
                tables[t] = Emulated(rng.bytes());
                sse_tables[t] = Sse::load(tables[t].0.as_ptr());
            }
            let lanes_mask = ea.lt16(bound16);
            let s_lanes_mask = sa.lt16(bound16);
            let checks: [(&str, [u8; 16], [u8; 16]); 27] = [
                ("and", get(sa.and(sb)), ea.and(eb).0),
                ("or", get(sa.or(sb)), ea.or(eb).0),
                ("xor", get(sa.xor(sb)), ea.xor(eb).0),
                ("and_not", get(sa.and_not(sb)), ea.and_not(eb).0),
                (
                    "select",
                    get(sa.select(sb, Sse::splat8(7))),
                    ea.select(eb, Emulated([7; 16])).0,
                ),
                ("eq8", get(sa.eq8(sb)), ea.eq8(eb).0),
                ("subs8", get(sa.subs8(sb)), ea.subs8(eb).0),
                ("shr4_8", get(sa.shr4_8()), ea.shr4_8().0),
                ("ge8", get(sa.ge8(bound8.max(1))), ea.ge8(bound8.max(1)).0),
                (
                    "lookup16",
                    get(Sse::lookup16(sb, Sse::load(idx.0.as_ptr()))),
                    Emulated::lookup16(eb, idx).0,
                ),
                (
                    "lookup128",
                    get(Sse::lookup128(&sse_tables, Sse::load(idx128.0.as_ptr()))),
                    Emulated::lookup128(&tables, idx128).0,
                ),
                ("prev1", get(sa.prev1(sb)), ea.prev1(eb).0),
                ("prev2", get(sa.prev2(sb)), ea.prev2(eb).0),
                ("prev3", get(sa.prev3(sb)), ea.prev3(eb).0),
                ("next1", get(sa.next1()), ea.next1().0),
                ("next2", get(sa.next2()), ea.next2().0),
                ("shr16", get(sa.shr16::<6>()), ea.shr16::<6>().0),
                ("shl16", get(sa.shl16::<8>()), ea.shl16::<8>().0),
                ("lt16", get(s_lanes_mask), lanes_mask.0),
                ("eq16", get(sa.eq16(sb)), ea.eq16(eb).0),
                (
                    "narrow16",
                    get(Sse::narrow16(
                        sa.and(Sse::splat16(0xFF)),
                        sb.and(Sse::splat16(0xFF)),
                    )),
                    Emulated::narrow16(
                        ea.and(Emulated::splat16(0xFF)),
                        eb.and(Emulated::splat16(0xFF)),
                    )
                    .0,
                ),
                (
                    "zip_lo16",
                    get(Sse::zip_lo16(sa, sb)),
                    Emulated::zip_lo16(ea, eb).0,
                ),
                (
                    "zip_hi16",
                    get(Sse::zip_hi16(sa, sb)),
                    Emulated::zip_hi16(ea, eb).0,
                ),
                (
                    "zip_lo8",
                    get(Sse::zip_lo8(sa, sb)),
                    Emulated::zip_lo8(ea, eb).0,
                ),
                (
                    "zip_hi8",
                    get(Sse::zip_hi8(sa, sb)),
                    Emulated::zip_hi8(ea, eb).0,
                ),
                ("swap16", get(sa.swap16()), ea.swap16().0),
                (
                    "splat16",
                    get(Sse::splat16(bound16)),
                    Emulated::splat16(bound16).0,
                ),
            ];
            for (name, sse, emulated) in checks {
                assert_eq!(sse, emulated, "{name} for {a:02X?} {b:02X?}");
            }
            assert_eq!(get(sa.add16(sb)), ea.add16(eb).0, "add16");
            #[cfg(all(target_arch = "x86_64", feature = "avx512bw"))]
            if super::x86::has_avx512vbmi() {
                use super::x86::SseVbmi;
                let vbmi_tables = sse_tables.map(|t| SseVbmi::load(get(t).as_ptr()));
                let found = SseVbmi::lookup128(&vbmi_tables, SseVbmi::load(idx128.0.as_ptr()));
                let mut out = [0; 16];
                found.store(out.as_mut_ptr());
                assert_eq!(
                    out,
                    Emulated::lookup128(&tables, idx128).0,
                    "vbmi lookup128"
                );
            }
            for big_endian in [false, true] {
                let (mut sse, mut emulated) = ([0_u8; 32], [0_u8; 32]);
                sa.store_widened(sse.as_mut_ptr(), big_endian);
                ea.store_widened(emulated.as_mut_ptr(), big_endian);
                assert_eq!(sse, emulated, "store_widened {big_endian} for {a:02X?}");
            }
            assert_eq!(sa.high_bits(), ea.high_bits(), "high_bits");
            assert_eq!(sa.any_high_bit(), ea.any_high_bit(), "any_high_bit");
            assert_eq!(sa.any(), ea.any(), "any");
            assert_eq!(Sse::zero().any(), false, "any zero");
            assert_eq!(s_lanes_mask.mask16(), lanes_mask.mask16(), "mask16");
        }
    }
}

#[test]
fn ascii_prefix_len() {
    fn run<V: V128>(name: &str) {
        for len in 0..100 {
            let mut buf = alloc::vec![b'a'; len];
            assert_eq!(
                unsafe { super::ascii::ascii_prefix_len_generic::<V>(&buf) },
                len,
                "{name}"
            );
            for pos in 0..len {
                buf[pos] = 0x80 | (pos as u8);
                assert_eq!(
                    unsafe { super::ascii::ascii_prefix_len_generic::<V>(&buf) },
                    pos,
                    "{name} {len} {pos}"
                );
                buf[pos] = b'a';
            }
        }
    }
    with_backends!(run);
}

#[test]
fn utf8_validation() {
    fn run<V: V128>(name: &str) {
        let check = |bytes: &[u8]| {
            let start = unsafe { super::utf8_validate::valid_prefix_generic::<V>(bytes) };
            let valid = match core::str::from_utf8(bytes) {
                Ok(_) => bytes.len(),
                Err(err) => err.valid_up_to(),
            };
            assert!(start <= valid, "{name}: {start} > {valid} for {bytes:02X?}");
            assert!(
                core::str::from_utf8(&bytes[..start]).is_ok(),
                "{name}: prefix {start} is not a valid character sequence for {bytes:02X?}"
            );
            // the scalar code is only left with the error or at most one block
            assert!(
                valid - start < 20 || valid == bytes.len(),
                "{name}: start {start} far before {valid}"
            );
        };
        let fills: [&[u8]; 4] = [b"\x80\x80", b"\xBF\x80", b"\x80A", b"AA"];
        for pos in [0_usize, 1, 13, 14, 15, 16, 17, 30, 31, 32, 47] {
            let mut buf = alloc::vec![b'a'; 64];
            for lead in 0x80..=0xFF_u8 {
                for second in 0..=0xFF_u8 {
                    for fill in fills {
                        buf[pos] = lead;
                        buf[pos + 1] = second;
                        buf[pos + 2] = fill[0];
                        buf[pos + 3] = fill[1];
                        check(&buf);
                        check(&buf[..pos + 2]);
                    }
                }
            }
        }
        check_groups(name, |bytes| unsafe {
            super::utf8_validate::valid_prefix_generic::<V>(bytes)
        });
        let mut rng = Rng(0xFEED);
        for _ in 0..5_000 {
            let mut bytes = rng.text().into_bytes();
            if !bytes.is_empty() && rng.below(2) == 0 {
                let at = rng.below(bytes.len());
                bytes[at] = rng.next() as u8;
            }
            check(&bytes);
        }
    }
    with_backends!(run);
}

/// Check a validator on errors and unfinished sequences in every block of the groups that are
/// validated together (64 bytes of 16 byte vectors, 128 bytes of 32 byte vectors), at the group
/// boundaries followed by an all-ASCII group, and in the tail after the groups.
fn check_groups(name: &str, valid_prefix: impl Fn(&[u8]) -> usize) {
    let check = |bytes: &[u8]| {
        let start = valid_prefix(bytes);
        let valid = match core::str::from_utf8(bytes) {
            Ok(_) => bytes.len(),
            Err(err) => err.valid_up_to(),
        };
        assert!(start <= valid, "{name}: {start} > {valid} for {bytes:02X?}");
        assert!(
            core::str::from_utf8(&bytes[..start]).is_ok(),
            "{name}: prefix {start} is not a valid character sequence"
        );
        assert!(
            valid - start < 40 || valid == bytes.len(),
            "{name}: start {start} far before {valid}"
        );
    };
    let seconds = [
        0x00, 0x41, 0x7F, 0x80, 0x8F, 0x90, 0x9F, 0xA0, 0xBF, 0xC0, 0xFF,
    ];
    let fills: [&[u8]; 4] = [b"\x80\x80", b"\xBF\x80", b"\x80A", b"AA"];
    for pos in [
        48, 61, 62, 63, 64, 65, 79, 80, 95, 96, 111, 112, 125, 126, 127, 128, 129, 191, 255, 256,
        270, 285,
    ] {
        let mut buf = alloc::vec![b'a'; 300];
        for lead in 0x80..=0xFF_u8 {
            for second in seconds {
                for fill in fills {
                    buf[pos] = lead;
                    buf[pos + 1] = second;
                    buf[pos + 2] = fill[0];
                    buf[pos + 3] = fill[1];
                    check(&buf);
                    check(&buf[..=pos]);
                    check(&buf[..=pos + 1]);
                }
            }
        }
    }
}

#[cfg(all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx"))]
#[test]
fn utf8_validation_avx2() {
    if !std::is_x86_feature_detected!("avx2") {
        return;
    }
    check_groups("avx2", |bytes| unsafe {
        super::utf8_x86::valid_prefix_avx2(bytes)
    });
    let mut rng = Rng(0xFEED_0002);
    for _ in 0..5_000 {
        let mut bytes = Vec::new();
        for _ in 0..=rng.below(8) {
            bytes.extend_from_slice(rng.text().as_bytes());
        }
        if !bytes.is_empty() && rng.below(2) == 0 {
            let at = rng.below(bytes.len());
            bytes[at] = rng.next() as u8;
        }
        let start = unsafe { super::utf8_x86::valid_prefix_avx2(&bytes) };
        let valid = match core::str::from_utf8(&bytes) {
            Ok(_) => bytes.len(),
            Err(err) => err.valid_up_to(),
        };
        assert!(start <= valid && core::str::from_utf8(&bytes[..start]).is_ok());
    }
}

#[cfg(all(target_arch = "x86_64", feature = "avx512bw"))]
#[test]
fn utf8_validation_avx512bw() {
    if !super::utf8_x86::has_avx512bw() {
        return;
    }
    check_groups("avx512bw", |bytes| unsafe {
        super::utf8_x86::valid_prefix_avx512bw(bytes)
    });
    let mut rng = Rng(0xFEED_0512);
    for round in 0..5_000 {
        let mut bytes = Vec::new();
        for _ in 0..=rng.below(8) {
            bytes.extend_from_slice(rng.text().as_bytes());
            if round % 2 == 0 {
                // runs of ASCII that fill whole groups, between non-ASCII text
                bytes.extend(core::iter::repeat_n(b'x', rng.below(300)));
            }
        }
        if !bytes.is_empty() && rng.below(2) == 0 {
            let at = rng.below(bytes.len());
            bytes[at] = rng.next() as u8;
        }
        if round % 3 == 0 {
            bytes.truncate(rng.below(bytes.len() + 1));
        }
        let start = unsafe { super::utf8_x86::valid_prefix_avx512bw(&bytes) };
        let valid = match core::str::from_utf8(&bytes) {
            Ok(_) => bytes.len(),
            Err(err) => err.valid_up_to(),
        };
        assert!(start <= valid && core::str::from_utf8(&bytes[..start]).is_ok());
        assert!(
            valid - start < 4 + 64 || valid == bytes.len() && start + 64 + 4 > valid,
            "start {start} far before {valid}"
        );
    }
}

/// The full transcoding: the generic code followed by the scalar code, as the dispatch functions do.
fn utf16_to_utf8_with<V: V128>(input: &[u8], big_endian: bool, cap: usize) -> (usize, Vec<u8>) {
    let mut out = uninit(cap);
    let ptr = out.as_mut_ptr().cast::<u8>();
    let (consumed, written) =
        unsafe { super::utf16::utf16_to_utf8_generic::<V>(input, big_endian, ptr, cap) };
    let (rest_consumed, rest_written, _) = unsafe {
        super::utf16::utf16_to_utf8_scalar(
            &input[consumed..],
            big_endian,
            ptr.add(written),
            cap - written,
            usize::MAX,
        )
    };
    (consumed + rest_consumed, init(&out, written + rest_written))
}

fn utf8_to_utf16_with<V: V128>(input: &str, big_endian: bool, cap: usize) -> (usize, Vec<u8>) {
    let mut out = uninit(cap);
    let ptr = out.as_mut_ptr().cast::<u8>();
    let input = input.as_bytes();
    let (consumed, written) =
        unsafe { super::utf16::utf8_to_utf16_generic::<V>(input, big_endian, ptr, cap) };
    let (rest_consumed, rest_written) = unsafe {
        super::utf16::utf8_to_utf16_scalar(
            &input[consumed..],
            big_endian,
            ptr.add(written),
            cap - written,
            usize::MAX,
        )
    };
    (consumed + rest_consumed, init(&out, written + rest_written))
}

fn utf16_bytes(units: &[u16], big_endian: bool) -> Vec<u8> {
    units
        .iter()
        .flat_map(|unit| {
            if big_endian {
                unit.to_be_bytes()
            } else {
                unit.to_le_bytes()
            }
        })
        .collect()
}

#[test]
fn utf16_to_utf8() {
    fn run<V: V128>(name: &str) {
        let mut rng = Rng(0xC0FF_EE00);
        for round in 0..6_000 {
            let text = rng.text();
            let mut units: Vec<u16> = text.encode_utf16().collect();
            if round % 3 == 0 && !units.is_empty() {
                // a lone or swapped surrogate, or a surrogate pair cut by the end
                let at = rng.below(units.len());
                units[at] = [0xD800, 0xDBFF, 0xDC00, 0xDFFF][rng.below(4)];
            }
            // the reference: everything up to the first error
            let mut expected = String::new();
            let mut expected_units = 0;
            for ch in char::decode_utf16(units.iter().copied()) {
                let Ok(ch) = ch else { break };
                expected.push(ch);
                expected_units += ch.len_utf16();
            }
            for big_endian in [false, true] {
                let input = utf16_bytes(&units, big_endian);
                let (consumed, out) =
                    utf16_to_utf8_with::<V>(&input, big_endian, expected.len() * 2 + 64);
                assert_eq!(out, expected.as_bytes(), "{name} {big_endian} {units:04X?}");
                assert_eq!(
                    consumed,
                    expected_units * 2,
                    "{name} {big_endian} {units:04X?}"
                );

                // a small output only gets whole characters
                let cap = rng.below(expected.len() + 1);
                let (consumed, out) = utf16_to_utf8_with::<V>(&input, big_endian, cap);
                let text = core::str::from_utf8(&out).expect("whole characters");
                assert!(expected.starts_with(text), "{name} cap {cap}");
                assert_eq!(
                    consumed,
                    text.encode_utf16().count() * 2,
                    "{name} cap {cap}"
                );
                assert!(expected.len() - out.len() < 4 + 64 || cap < out.len() + 4 + 64);
            }
        }
    }
    with_backends!(run);
}

#[test]
fn utf16_to_utf8_latin_blocks() {
    fn run<V: V128>(name: &str) {
        let mut rng = Rng(0x1A71_0016);
        for round in 0..3_000 {
            // only characters below `0x800`, to exercise the blocks of 32 code units
            let mut units: Vec<u16> = Vec::new();
            for _ in 0..rng.below(200) {
                units.push([0x41, 0x20, 0x7F, 0xE5, 0xF6, 0x80, 0x7FF][rng.below(7)]);
            }
            if round % 2 == 0 && !units.is_empty() {
                // a single unit that leaves the fast path
                let at = rng.below(units.len());
                units[at] = [0x800, 0x20AC, 0xFFFF, 0xD800, 0xDC00][rng.below(5)];
            }
            let mut expected = String::new();
            let mut expected_units = 0;
            for ch in char::decode_utf16(units.iter().copied()) {
                let Ok(ch) = ch else { break };
                expected.push(ch);
                expected_units += ch.len_utf16();
            }
            for big_endian in [false, true] {
                let input = utf16_bytes(&units, big_endian);
                for cap in [
                    expected.len() * 2 + 64,
                    expected.len() + 3,
                    rng.below(expected.len() + 1),
                ] {
                    let (consumed, out) = utf16_to_utf8_with::<V>(&input, big_endian, cap);
                    let text = core::str::from_utf8(&out).expect("whole characters");
                    assert!(
                        expected.starts_with(text),
                        "{name} {big_endian} cap {cap} {units:04X?}"
                    );
                    assert_eq!(
                        consumed,
                        text.encode_utf16().count() * 2,
                        "{name} cap {cap}"
                    );
                    if cap >= expected.len() + 3 {
                        assert_eq!(text, expected, "{name} {big_endian} cap {cap} {units:04X?}");
                        assert_eq!(consumed, expected_units * 2, "{name} cap {cap}");
                    }
                }
            }
        }
    }
    with_backends!(run);
}

#[test]
fn utf16_to_utf8_pairs() {
    fn run<V: V128>(name: &str) {
        let mut rng = Rng(0x5A1F_D83D);
        for round in 0..4_000 {
            // surrogate pairs at every lane position, between units of every UTF-8 length
            let mut units: Vec<u16> = Vec::new();
            for _ in 0..rng.below(120) {
                match rng.below(5) {
                    0 | 1 => {
                        let cp = [0x1_0000, 0x1_F437, 0x1_FAF6, 0x10_FFFF, 0x2_0000][rng.below(5)];
                        units.extend(char::from_u32(cp).unwrap().encode_utf16(&mut [0; 2]).iter());
                    }
                    2 => units.push([0x41, 0x7F, 0x00][rng.below(3)]),
                    3 => units.push([0xE5, 0x7FF, 0x80][rng.below(3)]),
                    _ => units.push([0x800, 0x20AC, 0xD7FF, 0xE000, 0xFFFF][rng.below(5)]),
                }
            }
            if round % 2 == 0 && !units.is_empty() {
                // a lone, reversed or doubled surrogate
                let at = rng.below(units.len());
                units[at] = [0xD800, 0xDBFF, 0xDC00, 0xDFFF][rng.below(4)];
            }
            let mut expected = String::new();
            let mut expected_units = 0;
            for ch in char::decode_utf16(units.iter().copied()) {
                let Ok(ch) = ch else { break };
                expected.push(ch);
                expected_units += ch.len_utf16();
            }
            for big_endian in [false, true] {
                let input = utf16_bytes(&units, big_endian);
                let (consumed, out) =
                    utf16_to_utf8_with::<V>(&input, big_endian, expected.len() * 2 + 64);
                assert_eq!(out, expected.as_bytes(), "{name} {big_endian} {units:04X?}");
                assert_eq!(consumed, expected_units * 2, "{name} {big_endian}");

                let cap = rng.below(expected.len() + 1);
                let (consumed, out) = utf16_to_utf8_with::<V>(&input, big_endian, cap);
                let text = core::str::from_utf8(&out).expect("whole characters");
                assert!(expected.starts_with(text), "{name} cap {cap}");
                assert_eq!(
                    consumed,
                    text.encode_utf16().count() * 2,
                    "{name} cap {cap}"
                );
            }
        }
    }
    with_backends!(run);
}

/// The AVX-512 UTF-16 to UTF-8 transcoder, followed by the scalar code, and the dispatcher.
#[cfg(all(target_arch = "x86_64", feature = "avx512bw"))]
#[test]
fn utf16_to_utf8_avx512() {
    fn transcode(input: &[u8], big_endian: bool, cap: usize, dispatch: bool) -> (usize, Vec<u8>) {
        let mut out = uninit(cap);
        if dispatch {
            let (consumed, written) = super::utf16_to_utf8(input, big_endian, &mut out);
            return (consumed, init(&out, written));
        }
        let ptr = out.as_mut_ptr().cast::<u8>();
        let (consumed, written) = unsafe {
            super::utf16_avx512::utf16_to_utf8_avx512(input, big_endian, ptr, cap)
        };
        let (rest_consumed, rest_written, _) = unsafe {
            super::utf16::utf16_to_utf8_scalar(
                &input[consumed..],
                big_endian,
                ptr.add(written),
                cap - written,
                usize::MAX,
            )
        };
        (consumed + rest_consumed, init(&out, written + rest_written))
    }

    if !super::utf16_avx512::has_avx512vbmi2() {
        return;
    }
    let mut rng = Rng(0x5A1F_0512);
    for round in 0..6_000 {
        // runs of one kind of character, so that blocks of every kind are seen, as well as mixed blocks
        let mut units: Vec<u16> = Vec::new();
        for _ in 0..rng.below(24) {
            let kind = rng.below(5);
            for _ in 0..rng.below(40) {
                match if rng.below(4) == 0 { rng.below(5) } else { kind } {
                    0 | 1 => {
                        let cp = [0x1_0000, 0x1_F437, 0x1_FAF6, 0x10_FFFF, 0x2_0000][rng.below(5)];
                        units.extend(char::from_u32(cp).unwrap().encode_utf16(&mut [0; 2]).iter());
                    }
                    2 => units.push([0x41, 0x7F, 0x00][rng.below(3)]),
                    3 => units.push([0xE5, 0x7FF, 0x80][rng.below(3)]),
                    _ => units.push([0x800, 0x20AC, 0xD7FF, 0xE000, 0xFFFF][rng.below(5)]),
                }
            }
        }
        if round % 3 == 0 && !units.is_empty() {
            // a lone, reversed or doubled surrogate
            let at = rng.below(units.len());
            units[at] = [0xD800, 0xDBFF, 0xDC00, 0xDFFF][rng.below(4)];
        }
        let mut expected = String::new();
        let mut expected_units = 0;
        for ch in char::decode_utf16(units.iter().copied()) {
            let Ok(ch) = ch else { break };
            expected.push(ch);
            expected_units += ch.len_utf16();
        }
        for big_endian in [false, true] {
            let input = utf16_bytes(&units, big_endian);
            for dispatch in [false, true] {
                let name = if dispatch { "dispatch" } else { "avx512" };
                let (consumed, out) =
                    transcode(&input, big_endian, expected.len() * 2 + 128, dispatch);
                assert_eq!(out, expected.as_bytes(), "{name} {big_endian} {units:04X?}");
                assert_eq!(consumed, expected_units * 2, "{name} {big_endian}");

                let cap = rng.below(expected.len() + 1);
                let (consumed, out) = transcode(&input, big_endian, cap, dispatch);
                let text = core::str::from_utf8(&out).expect("whole characters");
                assert!(expected.starts_with(text), "{name} cap {cap}");
                assert_eq!(consumed, text.encode_utf16().count() * 2, "{name} cap {cap}");
            }
        }
    }
}

#[test]
fn utf8_to_utf16() {
    fn run<V: V128>(name: &str) {
        let mut rng = Rng(0xBEEF_CAFE);
        for _ in 0..6_000 {
            let text = rng.text();
            // start at a random character boundary to vary the alignment of the blocks
            let skip = text
                .char_indices()
                .nth(rng.below(4))
                .map_or(text.len(), |(at, _)| at);
            let text = &text[skip..];
            let units: Vec<u16> = text.encode_utf16().collect();
            for big_endian in [false, true] {
                let expected = utf16_bytes(&units, big_endian);
                let (consumed, out) =
                    utf8_to_utf16_with::<V>(text, big_endian, expected.len() + 64);
                assert_eq!(out, expected, "{name} {big_endian} {text:?}");
                assert_eq!(consumed, text.len(), "{name}");

                let cap = rng.below(expected.len() + 1);
                let (consumed, out) = utf8_to_utf16_with::<V>(text, big_endian, cap);
                assert!(text.is_char_boundary(consumed), "{name} cap {cap}");
                assert_eq!(
                    out,
                    utf16_bytes(
                        &text[..consumed].encode_utf16().collect::<Vec<_>>(),
                        big_endian
                    )
                );
                assert!(
                    out.len() <= cap && out.len() + 4 > cap.min(expected.len()),
                    "{name} cap {cap} out {}",
                    out.len()
                );
            }
        }
    }
    with_backends!(run);
}

#[test]
fn utf8_to_utf16_blocks() {
    fn run<V: V128>(name: &str) {
        let mut rng = Rng(0x0F0F_1616);
        // long runs of one sequence length, to exercise the 64-byte ASCII groups and blocks
        // with sequences of every length at every position, including those crossing blocks
        const CHARS: [&[char]; 4] = [
            &['a', ' ', '\0', '\x7F'],
            &['å', '\u{80}', '\u{7FF}', 'Ω'],
            &['€', '日', '\u{800}', '\u{FFFF}', '\u{D7FF}', '\u{E000}'],
            &['🐷', '🫶', '\u{10000}', '\u{10FFFF}', '\u{1F600}'],
        ];
        for _ in 0..3_000 {
            let mut text = String::new();
            for _ in 0..rng.below(12) {
                let set = CHARS[rng.below(CHARS.len())];
                for _ in 0..rng.below(80) {
                    // mostly the same kind, sometimes another one
                    let set = if rng.below(8) == 0 {
                        CHARS[rng.below(CHARS.len())]
                    } else {
                        set
                    };
                    text.push(set[rng.below(set.len())]);
                }
            }
            let units: Vec<u16> = text.encode_utf16().collect();
            for big_endian in [false, true] {
                let expected = utf16_bytes(&units, big_endian);
                let (consumed, out) =
                    utf8_to_utf16_with::<V>(&text, big_endian, expected.len() + 64);
                assert_eq!(out, expected, "{name} {big_endian} {text:?}");
                assert_eq!(consumed, text.len(), "{name}");

                let cap = rng.below(expected.len() + 1);
                let (consumed, out) = utf8_to_utf16_with::<V>(&text, big_endian, cap);
                assert!(text.is_char_boundary(consumed), "{name} cap {cap}");
                assert_eq!(
                    out,
                    utf16_bytes(
                        &text[..consumed].encode_utf16().collect::<Vec<_>>(),
                        big_endian
                    ),
                    "{name} cap {cap}"
                );
                assert!(out.len() <= cap, "{name} cap {cap}");
            }
        }
    }
    with_backends!(run);
}

#[test]
fn single_byte_encoding() {
    fn run<V: V128>(name: &str) {
        // the second window of 2-byte sequences (as Cyrillic) and of 3-byte sequences (as Thai)
        run_with::<V>(name, 0x400);
        run_with::<V>(name, 0xE00);
    }
    fn run_with<V: V128>(name: &str, second_window: u32) {
        let mut rng = Rng(0x5EED_E4C0 ^ u64::from(second_window));
        // most characters in two windows, a few in a third one and outside the BMP, some unmapped bytes,
        // and a character of two bytes
        let mut chars = ['\0'; 128];
        for (i, ch) in chars.iter_mut().enumerate() {
            *ch = match i % 8 {
                0..=2 => char::from_u32(0x80 + i as u32).unwrap(),
                3 | 4 => char::from_u32(second_window + i as u32).unwrap(),
                5 => char::from_u32(0x2000 + i as u32).unwrap(),
                6 if i % 3 == 0 => '\0',
                _ => char::from_u32(0xF780 + i as u32).unwrap(),
            };
        }
        chars[127] = chars[8];
        chars[126] = '🐷';
        let tables = super::SingleByteEncodeTables::new(&chars);
        let encodable: Vec<char> = chars.iter().copied().filter(|&ch| ch != '\0').collect();
        let reference = |ch: char| -> Option<u8> {
            if ch.is_ascii() {
                return Some(ch as u8);
            }
            chars
                .iter()
                .position(|&other| other == ch)
                .map(|i| 0x80 | i as u8)
        };
        let find = |cp: u32| char::from_u32(cp).and_then(reference);
        // the vectorized code only leaves characters that can not be encoded and those outside the BMP
        let vectorized = |ch: char| reference(ch).is_some() && (ch as u32) < 0x1_0000;
        for round in 0..6_000 {
            let mut text = String::new();
            let high_per_mille = [700, 300, 30, 0][round % 4];
            for _ in 0..rng.below(300) {
                if rng.below(1000) < high_per_mille {
                    text.push(encodable[rng.below(encodable.len())]);
                } else {
                    text.push(char::from(rng.next() as u8 & 0x7F));
                }
            }
            if round % 5 == 0 && !text.is_empty() {
                // a character that can not be encoded
                let at = text
                    .char_indices()
                    .nth(rng.below(text.chars().count()))
                    .unwrap()
                    .0;
                text.insert(at, ['ж', '🫶', '\u{80}', '\u{FFFF}'][rng.below(4)]);
            }
            let mut expected = Vec::new();
            for ch in text.chars() {
                let Some(byte) = reference(ch) else { break };
                expected.push(byte);
            }
            for cap in [text.len() + 64, rng.below(text.len() + 1)] {
                let mut out = uninit(cap);
                let (consumed, written) = unsafe {
                    super::single_byte::encode_generic::<V>(
                        &tables,
                        text.as_bytes(),
                        out.as_mut_ptr().cast::<u8>(),
                        cap,
                        &find,
                    )
                };
                assert!(text.is_char_boundary(consumed), "{name} round {round}");
                let prefix = &text[..consumed];
                assert_eq!(written, prefix.chars().count(), "{name} round {round}");
                assert_eq!(
                    init(&out, written),
                    expected[..written],
                    "{name} round {round} {prefix:?}"
                );
                if round % 7 == 0 {
                    // the dispatch gives the same result, or nothing without SIMD support
                    let mut dispatched = uninit(cap);
                    if let Some((dispatched_consumed, dispatched_written)) =
                        super::encode_single_byte(&tables, &text, &mut dispatched, &find)
                    {
                        assert!(
                            text.is_char_boundary(dispatched_consumed),
                            "{name} dispatch"
                        );
                        assert_eq!(
                            init(&dispatched, dispatched_written),
                            expected[..dispatched_written],
                            "{name} dispatch round {round}"
                        );
                    }
                }
                if cap > text.len() + 32 {
                    // only stops within a block or two of the first character it leaves to the scalar code
                    let stop = text[consumed..]
                        .char_indices()
                        .find(|&(_, ch)| !vectorized(ch))
                        .map_or(text.len(), |(at, _)| consumed + at);
                    assert!(
                        stop - consumed < 32,
                        "{name} round {round}: stopped at {consumed} before {stop}"
                    );
                }
            }
        }
    }
    with_backends!(run);
}

#[test]
fn single_byte_decoding() {
    fn run<V: V128>(name: &str) {
        let mut rng = Rng(0x5EED_5EED);
        // a table with characters of all UTF-8 lengths and some unmapped bytes
        let mut chars = ['\0'; 128];
        for (i, ch) in chars.iter_mut().enumerate() {
            *ch = match i % 5 {
                0 => char::from_u32(0x80 + i as u32).unwrap(),
                1 => char::from_u32(0x400 + i as u32).unwrap(),
                2 => char::from_u32(0x2000 + 7 * i as u32).unwrap(),
                3 if i % 3 == 0 => '\0',
                _ => char::from_u32(0xF780 + i as u32).unwrap(),
            };
        }
        let tables = super::SingleByteTables::new(&chars);
        for round in 0..6_000 {
            // dense, mostly ASCII and only ASCII, to cover the paths for each
            let (len, high_per_mille) = match round % 3 {
                0 => (rng.below(100), 667),
                1 => (rng.below(300), 30),
                _ => (rng.below(300), 0),
            };
            let mut input: Vec<u8> = (0..len)
                .map(|_| {
                    if rng.below(1000) >= high_per_mille {
                        rng.next() as u8 & 0x7F
                    } else {
                        0x80 | rng.next() as u8
                    }
                })
                .collect();
            if high_per_mille == 0 && len > 0 && rng.below(2) == 0 {
                // a single other byte somewhere in a long run of ASCII
                input[rng.below(len)] |= 0x80;
            }
            let mut expected = String::new();
            let mut expected_consumed = 0;
            for &byte in &input {
                let ch = if byte < 0x80 {
                    char::from(byte)
                } else {
                    chars[usize::from(byte & 0x7F)]
                };
                if byte >= 0x80 && ch == '\0' {
                    break;
                }
                expected.push(ch);
                expected_consumed += 1;
            }
            let cap = expected.len() + 64;
            let mut out = uninit(cap);
            let ptr = out.as_mut_ptr().cast::<u8>();
            let (consumed, written) = unsafe {
                super::single_byte::decode_generic::<V>(&tables, &chars, &input, ptr, cap)
            };
            // the generic code stops at blocks with unmapped bytes; the rest is checked through the dispatch
            assert!(consumed <= expected_consumed, "{name}");
            let out = init(&out, written);
            assert_eq!(out, expected.as_bytes()[..out.len()], "{name} {input:02X?}");
            assert_eq!(
                core::str::from_utf8(&out).unwrap().chars().count(),
                consumed,
                "{name}"
            );

            let mut out = uninit(cap);
            let (consumed, written) = super::decode_single_byte(&tables, &chars, &input, &mut out);
            assert_eq!(
                init(&out, written),
                expected.as_bytes(),
                "{name} dispatch {input:02X?}"
            );
            assert_eq!(consumed, expected_consumed, "{name} dispatch");
        }
    }
    with_backends!(run);
}

/// Whether `bytes` is valid UTF-8 when UTF-16 surrogates encoded as 3-byte sequences are allowed.
#[cfg(all(feature = "java", feature = "alloc"))]
fn valid_with_surrogates(bytes: &[u8]) -> bool {
    let mut replaced = bytes.to_vec();
    for at in 0..replaced.len().saturating_sub(2) {
        if replaced[at] == 0xED
            && (0xA0..=0xBF).contains(&replaced[at + 1])
            && replaced[at + 2] & 0xC0 == 0x80
        {
            // any valid 3-byte sequence
            replaced[at..at + 3].copy_from_slice("\u{FFFD}".as_bytes());
        }
    }
    core::str::from_utf8(&replaced).is_ok()
}

#[cfg(all(feature = "java", feature = "alloc"))]
#[test]
fn utf8_validation_with_surrogates() {
    // `vectorized` is not set for the dispatch, which may not have a vectorized implementation
    fn run(name: &str, vectorized: bool, valid_prefix: impl Fn(&[u8]) -> usize) {
        let mut rng = Rng(0x0050_2206_47E5);
        for round in 0..20_000 {
            let mut bytes = Vec::new();
            for _ in 0..=rng.below(8) {
                bytes.extend_from_slice(rng.text().as_bytes());
                // surrogate pairs and lone surrogates
                match rng.below(4) {
                    0 => bytes.extend_from_slice(&[0xED, 0xA0, 0xBD, 0xED, 0xB0, 0x80]),
                    1 => bytes.extend_from_slice(&[0xED, 0xBF, 0xBF]),
                    _ => {}
                }
            }
            if !bytes.is_empty() && round % 3 == 0 {
                let at = rng.below(bytes.len());
                bytes[at] = rng.next() as u8;
            }
            let start = valid_prefix(&bytes);
            assert!(start <= bytes.len());
            assert!(
                valid_with_surrogates(&bytes[..start]),
                "{name}: {start} {bytes:02X?}"
            );
            // never shorter than the strict validation, apart from the last block
            let strict = match core::str::from_utf8(&bytes) {
                Ok(_) => bytes.len(),
                Err(err) => err.valid_up_to(),
            };
            assert!(
                !vectorized || start + 64 >= strict || start >= strict,
                "{name}: {start} < {strict}"
            );
        }
    }
    run("emulated", true, |bytes| unsafe {
        super::utf8_validate::valid_prefix_generic_with::<Emulated>(
            bytes,
            &super::utf8_validate::BYTE_2_HIGH_SURROGATES,
        )
    });
    run("dispatch", false, super::utf8_valid_start_surrogates);
    #[cfg(all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx"))]
    if std::is_x86_feature_detected!("avx2") {
        run("avx2", true, |bytes| unsafe {
            super::utf8_x86::valid_prefix_surrogates_avx2(bytes)
        });
    }
}
