//! Clean-room pure-Rust LZSS + length-limited Canonical Huffman block codec.
//!
//! Block wire format:
//! - Byte `0`: mode byte
//!   - `0`: Stored (raw uncompressed payload immediately follows)
//!   - `1`: Compressed LZSS + Canonical Huffman stream:
//!     - `litlen_count: u16` (number of literal/length code lengths stored, 1..=286)
//!     - `dist_count: u8` (number of distance code lengths stored, 0..=30)
//!     - `litlen_lengths: [u8; litlen_count]` (each 0..=15)
//!     - `dist_lengths: [u8; dist_count]` (each 0..=15)
//!     - LSB-first bitstream of canonical Huffman symbols & extra bits terminated by symbol 256 (EOB).

use crate::error::{OxideError, Result};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

const WINDOW_SIZE: usize = 32_768;
const WINDOW_MASK: usize = WINDOW_SIZE - 1;
const MIN_MATCH: usize = 3;
const MAX_MATCH: usize = 258;
const HASH_BITS: usize = 15;
const HASH_SIZE: usize = 1 << HASH_BITS;
const HASH_MASK: usize = HASH_SIZE - 1;
const MAX_CODE_BITS: usize = 15;
const LITLEN_ALPHABET: usize = 286;
const DIST_ALPHABET: usize = 30;
const EOB_SYMBOL: u16 = 256;
const NIL: u32 = u32::MAX;

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];

const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

#[inline]
fn hash3(data: &[u8], pos: usize) -> usize {
    let v = (data[pos] as u32) | ((data[pos + 1] as u32) << 8) | ((data[pos + 2] as u32) << 16);
    ((v.wrapping_mul(2_654_435_761)) >> (32 - HASH_BITS)) as usize & HASH_MASK
}

const fn build_len_code_table() -> [(u16, u8, u16); MAX_MATCH + 1] {
    let mut table = [(257u16, 0u8, 0u16); MAX_MATCH + 1];
    let mut len = MIN_MATCH;
    while len <= MAX_MATCH {
        let mut i = LENGTH_BASE.len() - 1;
        loop {
            if len as u16 >= LENGTH_BASE[i] {
                table[len] = (257 + i as u16, LENGTH_EXTRA[i], len as u16 - LENGTH_BASE[i]);
                break;
            }
            if i == 0 {
                break;
            }
            i -= 1;
        }
        len += 1;
    }
    table
}

const LEN_TABLE: [(u16, u8, u16); MAX_MATCH + 1] = build_len_code_table();

#[inline(always)]
fn encode_length(len: usize) -> (u16, u8, u16) {
    LEN_TABLE[len.min(MAX_MATCH)]
}

#[inline(always)]
fn encode_dist(dist: usize) -> (u16, u8, u16) {
    if dist <= 4 {
        return (dist.saturating_sub(1) as u16, 0, 0);
    }
    let d = (dist - 1) as u32;
    let msb = 31 - d.leading_zeros();
    let extra_bits = (msb - 1) as u8;
    let code = (msb * 2 + ((d >> extra_bits) & 1)) as u16;
    let extra_val = (d & ((1u32 << extra_bits) - 1)) as u16;
    (code, extra_bits, extra_val)
}

/// Reusable scratch buffers for LZSS hashing to avoid per-block heap allocation.
pub struct LzssScratch {
    head: Vec<u32>,
    prev: Vec<u32>,
}

impl Default for LzssScratch {
    fn default() -> Self {
        Self::new()
    }
}

impl LzssScratch {
    pub fn new() -> Self {
        Self {
            head: vec![NIL; HASH_SIZE],
            prev: vec![NIL; WINDOW_SIZE],
        }
    }

    #[inline]
    fn reset(&mut self) {
        self.head.fill(NIL);
        self.prev.fill(NIL);
    }
}

#[derive(Clone, Copy)]
enum Token {
    Literal(u8),
    Match { len: u16, dist: u16 },
    EndOfBlock,
}

fn find_best_match(
    input: &[u8],
    pos: usize,
    head: &[u32],
    prev: &[u32],
    max_chain: usize,
) -> (usize, usize) {
    if pos + MIN_MATCH > input.len() {
        return (0, 0);
    }
    let max_len = MAX_MATCH.min(input.len() - pos);
    let mut best_len = MIN_MATCH - 1;
    let mut best_dist = 0usize;
    let min_pos = pos.saturating_sub(WINDOW_SIZE);
    let mut candidate = head[hash3(input, pos)];
    let mut steps = 0usize;

    while candidate != NIL && (candidate as usize) >= min_pos && steps < max_chain {
        let cpos = candidate as usize;
        if cpos < pos {
            // Quick tail check before 8-byte word-at-a-time scan.
            if best_len < max_len
                && input[cpos + best_len] == input[pos + best_len]
                && input[cpos] == input[pos]
            {
                let mut len = 0usize;
                while len + 8 <= max_len {
                    let a =
                        u64::from_ne_bytes(input[cpos + len..cpos + len + 8].try_into().unwrap());
                    let b = u64::from_ne_bytes(input[pos + len..pos + len + 8].try_into().unwrap());
                    if a != b {
                        let diff = a ^ b;
                        #[cfg(target_endian = "little")]
                        {
                            len += (diff.trailing_zeros() >> 3) as usize;
                        }
                        #[cfg(target_endian = "big")]
                        {
                            len += (diff.leading_zeros() >> 3) as usize;
                        }
                        break;
                    }
                    len += 8;
                }
                while len < max_len && input[cpos + len] == input[pos + len] {
                    len += 1;
                }
                if len > best_len {
                    best_len = len;
                    best_dist = pos - cpos;
                    if best_len == max_len {
                        break;
                    }
                }
            }
        }
        let next = prev[cpos & WINDOW_MASK];
        if next != NIL && next >= candidate {
            break;
        }
        candidate = next;
        steps += 1;
    }

    if best_len >= MIN_MATCH {
        (best_len, best_dist)
    } else {
        (0, 0)
    }
}

#[inline]
fn insert_hash(input: &[u8], pos: usize, head: &mut [u32], prev: &mut [u32]) {
    if pos + MIN_MATCH <= input.len() {
        let h = hash3(input, pos);
        prev[pos & WINDOW_MASK] = head[h];
        head[h] = pos as u32;
    }
}

fn lzss_tokenize_with_scratch(input: &[u8], level: u8, scratch: &mut LzssScratch) -> Vec<Token> {
    let max_chain = match level {
        0 => 0,
        1 => 4,
        2 => 8,
        3 => 12,
        4 => 18,
        5 => 24,
        6 => 32,
        7 => 48,
        8 => 72,
        _ => 128,
    };
    let use_lazy = level >= 6;
    let nice_match = match level {
        1..=3 => 16,
        4..=6 => 64,
        _ => 128,
    };

    scratch.reset();
    let head = &mut scratch.head;
    let prev = &mut scratch.prev;
    let mut tokens = Vec::with_capacity(input.len() / 2 + 16);

    let mut pos = 0usize;
    while pos < input.len() {
        let (mut best_len, mut best_dist) = find_best_match(input, pos, head, prev, max_chain);

        if best_len >= MIN_MATCH {
            if use_lazy && best_len < nice_match && pos + 1 + MIN_MATCH <= input.len() {
                insert_hash(input, pos, head, prev);
                let (next_len, next_dist) =
                    find_best_match(input, pos + 1, head, prev, max_chain / 2 + 1);
                if next_len > best_len + 1 {
                    // Emit literal now and take the better match at pos + 1.
                    tokens.push(Token::Literal(input[pos]));
                    pos += 1;
                    best_len = next_len;
                    best_dist = next_dist;
                } else {
                    tokens.push(Token::Match {
                        len: best_len as u16,
                        dist: best_dist as u16,
                    });
                    for i in 1..best_len {
                        insert_hash(input, pos + i, head, prev);
                    }
                    pos += best_len;
                    continue;
                }
            }

            tokens.push(Token::Match {
                len: best_len as u16,
                dist: best_dist as u16,
            });
            for i in 0..best_len {
                insert_hash(input, pos + i, head, prev);
            }
            pos += best_len;
        } else {
            insert_hash(input, pos, head, prev);
            tokens.push(Token::Literal(input[pos]));
            pos += 1;
        }
    }
    tokens.push(Token::EndOfBlock);
    tokens
}

/// Build length-limited canonical Huffman code lengths (`<= MAX_CODE_BITS`) from symbol frequencies.
/// Satisfies Kraft's inequality exactly whenever >= 2 symbols have non-zero frequency.
pub fn build_code_lengths(freqs: &[u64], max_bits: usize) -> Vec<u8> {
    let mut lengths = vec![0u8; freqs.len()];
    let active: Vec<(usize, u64)> = freqs
        .iter()
        .enumerate()
        .filter(|(_, &f)| f > 0)
        .map(|(i, &f)| (i, f))
        .collect();

    if active.is_empty() {
        return lengths;
    }
    if active.len() == 1 {
        lengths[active[0].0] = 1;
        return lengths;
    }

    // Build standard Huffman tree via binary min-heap.
    struct Node {
        symbol: Option<usize>,
        left: Option<usize>,
        right: Option<usize>,
    }

    let mut nodes: Vec<Node> = Vec::with_capacity(active.len() * 2);
    let mut heap: BinaryHeap<Reverse<(u64, usize)>> = BinaryHeap::new();

    for &(sym, freq) in &active {
        let idx = nodes.len();
        nodes.push(Node {
            symbol: Some(sym),
            left: None,
            right: None,
        });
        heap.push(Reverse((freq, idx)));
    }

    while heap.len() > 1 {
        let Some(Reverse((f1, i1))) = heap.pop() else {
            break;
        };
        let Some(Reverse((f2, i2))) = heap.pop() else {
            break;
        };
        let parent = nodes.len();
        let sum = f1.saturating_add(f2);
        nodes.push(Node {
            symbol: None,
            left: Some(i1),
            right: Some(i2),
        });
        heap.push(Reverse((sum, parent)));
    }

    if let Some(Reverse((_, root))) = heap.pop() {
        let mut stack = vec![(root, 0usize)];
        while let Some((idx, depth)) = stack.pop() {
            let node = &nodes[idx];
            if let Some(sym) = node.symbol {
                lengths[sym] = depth.max(1) as u8;
            } else {
                if let Some(l) = node.left {
                    stack.push((l, depth + 1));
                }
                if let Some(r) = node.right {
                    stack.push((r, depth + 1));
                }
            }
        }
    }

    // Enforce `max_bits` bound while preserving a valid prefix-free Kraft sum.
    let mut overflow = false;
    for len in &mut lengths {
        if *len as usize > max_bits {
            *len = max_bits as u8;
            overflow = true;
        }
    }

    if overflow {
        let kraft_target: u64 = 1u64 << max_bits;
        let kraft_sum = |lens: &[u8]| -> u64 {
            lens.iter()
                .filter(|&&l| l > 0)
                .map(|&l| 1u64 << (max_bits - l as usize))
                .sum()
        };

        // Step 1: If over-committed, lengthen the deepest symbols under max_bits (preferring lower freq).
        while kraft_sum(&lengths) > kraft_target {
            let mut candidate: Option<(usize, u8, u64)> = None;
            for (sym, &l) in lengths.iter().enumerate() {
                if l > 0 && (l as usize) < max_bits {
                    let f = freqs[sym];
                    match candidate {
                        None => candidate = Some((sym, l, f)),
                        Some((_, cl, cf)) if l > cl || (l == cl && f < cf) => {
                            candidate = Some((sym, l, f));
                        }
                        _ => {}
                    }
                }
            }
            if let Some((sym, _, _)) = candidate {
                lengths[sym] += 1;
            } else {
                break;
            }
        }

        // Step 2: If under-committed, greedily shorten symbols (preferring highest frequency).
        let mut sum = kraft_sum(&lengths);
        while sum < kraft_target {
            let remaining = kraft_target - sum;
            let mut candidate: Option<(usize, u64)> = None;
            for (sym, &l) in lengths.iter().enumerate() {
                if l > 1 {
                    let delta = 1u64 << (max_bits - l as usize);
                    if delta <= remaining {
                        let f = freqs[sym];
                        match candidate {
                            None => candidate = Some((sym, f)),
                            Some((_, cf)) if f > cf => candidate = Some((sym, f)),
                            _ => {}
                        }
                    }
                }
            }
            if let Some((sym, _)) = candidate {
                let l = lengths[sym];
                sum += 1u64 << (max_bits - l as usize);
                lengths[sym] = l - 1;
            } else {
                break;
            }
        }
    }

    lengths
}

/// Convert canonical Huffman code lengths to LSB-first bit codes for encoding.
fn build_canonical_encode_table(lengths: &[u8]) -> Vec<(u16, u8)> {
    let mut bl_count = [0u32; MAX_CODE_BITS + 1];
    for &l in lengths {
        if l > 0 && (l as usize) <= MAX_CODE_BITS {
            bl_count[l as usize] += 1;
        }
    }
    let mut next_code = [0u32; MAX_CODE_BITS + 1];
    let mut code = 0u32;
    for bits in 1..=MAX_CODE_BITS {
        code = (code + bl_count[bits - 1]) << 1;
        next_code[bits] = code;
    }

    let mut table = vec![(0u16, 0u8); lengths.len()];
    for (sym, &len) in lengths.iter().enumerate() {
        if len > 0 {
            let c = next_code[len as usize] as u16;
            next_code[len as usize] += 1;
            table[sym] = (reverse_bits(c, len), len);
        }
    }
    table
}

#[inline]
fn reverse_bits(code: u16, len: u8) -> u16 {
    let mut v = code;
    let mut out = 0u16;
    for _ in 0..len {
        out = (out << 1) | (v & 1);
        v >>= 1;
    }
    out
}

struct BitWriter {
    buf: Vec<u8>,
    bit_buf: u64,
    bit_count: u8,
}

impl BitWriter {
    fn with_capacity(cap: usize) -> Self {
        Self {
            buf: Vec::with_capacity(cap),
            bit_buf: 0,
            bit_count: 0,
        }
    }

    #[inline]
    fn write_bits(&mut self, value: u16, count: u8) {
        if count == 0 {
            return;
        }
        self.bit_buf |= (value as u64) << self.bit_count;
        self.bit_count += count;
        while self.bit_count >= 8 {
            self.buf.push(self.bit_buf as u8);
            self.bit_buf >>= 8;
            self.bit_count -= 8;
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.bit_count > 0 {
            self.buf.push(self.bit_buf as u8);
        }
        self.buf
    }
}

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    bit_buf: u64,
    bit_count: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            bit_buf: 0,
            bit_count: 0,
        }
    }

    #[inline]
    fn refill(&mut self) {
        while self.bit_count <= 56 && self.pos < self.data.len() {
            self.bit_buf |= (self.data[self.pos] as u64) << self.bit_count;
            self.pos += 1;
            self.bit_count += 8;
        }
    }

    #[inline]
    fn read_bits(&mut self, count: u8) -> Result<u16> {
        if count == 0 {
            return Ok(0);
        }
        if self.bit_count < count {
            self.refill();
        }
        if self.bit_count < count {
            return Err(OxideError::CorruptedArchive(
                "Unexpected end of OXZ Huffman bitstream".to_string(),
            ));
        }
        let mask = (1u64 << count) - 1;
        let val = (self.bit_buf & mask) as u16;
        self.bit_buf >>= count;
        self.bit_count -= count;
        Ok(val)
    }
}

struct HuffmanDecoder {
    /// Lookup entries indexed by MSB-aligned canonical code? Even simpler & faster:
    /// flat 1-bit-at-a-time canonical decode using `first_code`, `counts`, `symbols`.
    counts: [u32; MAX_CODE_BITS + 1],
    symbols: Vec<u16>,
    /// Fast table for codes up to `FAST_BITS` bits: packs `(symbol << 5) | len`.
    fast_table: Vec<u32>,
    max_len: u8,
}

const FAST_BITS: usize = 9;

impl HuffmanDecoder {
    fn from_lengths(lengths: &[u8]) -> Result<Self> {
        let mut counts = [0u32; MAX_CODE_BITS + 1];
        let mut max_len = 0u8;
        for &l in lengths {
            if l as usize > MAX_CODE_BITS {
                return Err(OxideError::CorruptedArchive(format!(
                    "Invalid Huffman code length {l} > {MAX_CODE_BITS}"
                )));
            }
            if l > 0 {
                counts[l as usize] += 1;
                if l > max_len {
                    max_len = l;
                }
            }
        }

        // Verify Kraft inequality does not overflow.
        let mut left = 1i64;
        for &count in counts.iter().take(MAX_CODE_BITS + 1).skip(1) {
            left <<= 1;
            left -= count as i64;
            if left < 0 {
                return Err(OxideError::CorruptedArchive(
                    "Oversubscribed Huffman code table".to_string(),
                ));
            }
        }

        let mut offsets = [0usize; MAX_CODE_BITS + 1];
        let mut total = 0usize;
        for len in 1..=MAX_CODE_BITS {
            offsets[len] = total;
            total += counts[len] as usize;
        }
        let mut symbols = vec![0u16; total];
        let mut next_code = [0u32; MAX_CODE_BITS + 1];
        let mut code = 0u32;
        for bits in 1..=MAX_CODE_BITS {
            code = (code + counts[bits - 1]) << 1;
            next_code[bits] = code;
        }

        let mut fast_table = vec![0u32; 1 << FAST_BITS];
        for (sym, &len) in lengths.iter().enumerate() {
            if len > 0 {
                let l = len as usize;
                let off = offsets[l];
                symbols[off] = sym as u16;
                offsets[l] += 1;

                let c = next_code[l] as u16;
                next_code[l] += 1;
                if l <= FAST_BITS {
                    let rev = reverse_bits(c, len) as usize;
                    let fill_step = 1usize << l;
                    let entry = ((sym as u32) << 5) | (len as u32);
                    let mut idx = rev;
                    while idx < fast_table.len() {
                        fast_table[idx] = entry;
                        idx += fill_step;
                    }
                }
            }
        }

        Ok(Self {
            counts,
            symbols,
            fast_table,
            max_len,
        })
    }

    #[inline]
    fn decode(&self, reader: &mut BitReader<'_>) -> Result<u16> {
        if self.max_len == 0 {
            return Err(OxideError::CorruptedArchive(
                "Attempted to decode from empty Huffman table".to_string(),
            ));
        }

        reader.refill();
        if reader.bit_count >= FAST_BITS as u8 || reader.pos >= reader.data.len() {
            let peek = (reader.bit_buf & ((1u64 << FAST_BITS) - 1)) as usize;
            let entry = self.fast_table[peek];
            if entry != 0 {
                let len = (entry & 0x1F) as u8;
                if reader.bit_count >= len {
                    reader.bit_buf >>= len;
                    reader.bit_count -= len;
                    return Ok((entry >> 5) as u16);
                }
            }
        }

        // Fallback bit-by-bit canonical decode for codes > FAST_BITS.
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0usize;
        for len in 1..=MAX_CODE_BITS {
            let bit = reader.read_bits(1)? as i32;
            code |= bit;
            let count = self.counts[len] as i32;
            if code - count < first {
                return Ok(self.symbols[index + (code - first) as usize]);
            }
            index += count as usize;
            first += count;
            first <<= 1;
            code <<= 1;
        }

        Err(OxideError::CorruptedArchive(
            "Invalid Huffman code encountered in OXZ stream".to_string(),
        ))
    }
}

fn make_stored_block(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len() + 1);
    out.push(0u8);
    out.extend_from_slice(input);
    out
}

/// Compress a single block reusing caller-supplied [`LzssScratch`] buffers.
pub fn compress_block_with_scratch(input: &[u8], level: u8, scratch: &mut LzssScratch) -> Vec<u8> {
    if level == 0 || input.len() < 16 {
        return make_stored_block(input);
    }

    let tokens = lzss_tokenize_with_scratch(input, level.min(9), scratch);
    let mut litlen_freqs = [0u64; LITLEN_ALPHABET];
    let mut dist_freqs = [0u64; DIST_ALPHABET];

    for tok in &tokens {
        match *tok {
            Token::Literal(b) => litlen_freqs[b as usize] += 1,
            Token::EndOfBlock => litlen_freqs[EOB_SYMBOL as usize] += 1,
            Token::Match { len, dist } => {
                let (lcode, _, _) = encode_length(len as usize);
                let (dcode, _, _) = encode_dist(dist as usize);
                litlen_freqs[lcode as usize] += 1;
                dist_freqs[dcode as usize] += 1;
            }
        }
    }

    let litlen_lengths = build_code_lengths(&litlen_freqs, MAX_CODE_BITS);
    let dist_lengths = build_code_lengths(&dist_freqs, MAX_CODE_BITS);

    let litlen_count = litlen_lengths
        .iter()
        .rposition(|&l| l > 0)
        .map(|i| i + 1)
        .unwrap_or(EOB_SYMBOL as usize + 1);
    let dist_count = dist_lengths
        .iter()
        .rposition(|&l| l > 0)
        .map(|i| i + 1)
        .unwrap_or(0);

    let litlen_table = build_canonical_encode_table(&litlen_lengths[..litlen_count]);
    let dist_table = build_canonical_encode_table(&dist_lengths[..dist_count]);

    let mut bw = BitWriter::with_capacity(input.len() / 2 + 64);
    bw.buf.push(1u8); // mode = LZSS + Canonical Huffman
    bw.buf
        .extend_from_slice(&(litlen_count as u16).to_le_bytes());
    bw.buf.push(dist_count as u8);
    bw.buf.extend_from_slice(&litlen_lengths[..litlen_count]);
    bw.buf.extend_from_slice(&dist_lengths[..dist_count]);

    for tok in tokens {
        match tok {
            Token::Literal(b) => {
                let (code, bits) = litlen_table[b as usize];
                bw.write_bits(code, bits);
            }
            Token::EndOfBlock => {
                let (code, bits) = litlen_table[EOB_SYMBOL as usize];
                bw.write_bits(code, bits);
            }
            Token::Match { len, dist } => {
                let (lcode, lextra_bits, lextra_val) = encode_length(len as usize);
                let (code, bits) = litlen_table[lcode as usize];
                bw.write_bits(code, bits);
                bw.write_bits(lextra_val, lextra_bits);

                let (dcode, dextra_bits, dextra_val) = encode_dist(dist as usize);
                let (dc, db) = dist_table[dcode as usize];
                bw.write_bits(dc, db);
                bw.write_bits(dextra_val, dextra_bits);
            }
        }
    }

    let packed = bw.finish();
    if packed.len() > input.len() {
        make_stored_block(input)
    } else {
        packed
    }
}

/// Compress a single block using pure-Rust LZSS + length-limited Canonical Huffman coding.
/// Automatically falls back to Stored mode if compression does not shrink the block.
pub fn compress_block(input: &[u8], level: u8) -> Vec<u8> {
    if level == 0 || input.len() < 16 {
        return make_stored_block(input);
    }
    let mut scratch = LzssScratch::new();
    compress_block_with_scratch(input, level, &mut scratch)
}

/// Decompress a single OXZ block produced by [`compress_block`] and verify exact output size.
pub fn decompress_block(input: &[u8], expected_len: usize) -> Result<Vec<u8>> {
    let Some((&mode, rest)) = input.split_first() else {
        return Err(OxideError::CorruptedArchive(
            "Empty OXZ compressed block".to_string(),
        ));
    };

    match mode {
        0 => {
            if rest.len() != expected_len {
                return Err(OxideError::CorruptedArchive(format!(
                    "OXZ stored block size mismatch: got {}, expected {}",
                    rest.len(),
                    expected_len
                )));
            }
            Ok(rest.to_vec())
        }
        1 => {
            if rest.len() < 3 {
                return Err(OxideError::CorruptedArchive(
                    "Truncated OXZ block header".to_string(),
                ));
            }
            let litlen_count = u16::from_le_bytes([rest[0], rest[1]]) as usize;
            let dist_count = rest[2] as usize;
            if litlen_count <= EOB_SYMBOL as usize
                || litlen_count > LITLEN_ALPHABET
                || dist_count > DIST_ALPHABET
            {
                return Err(OxideError::CorruptedArchive(
                    "Invalid OXZ Huffman alphabet sizes".to_string(),
                ));
            }
            let hdr_end = 3 + litlen_count + dist_count;
            if rest.len() < hdr_end {
                return Err(OxideError::CorruptedArchive(
                    "Truncated OXZ Huffman code length table".to_string(),
                ));
            }

            let litlen_dec = HuffmanDecoder::from_lengths(&rest[3..3 + litlen_count])?;
            let dist_dec = if dist_count > 0 {
                Some(HuffmanDecoder::from_lengths(
                    &rest[3 + litlen_count..hdr_end],
                )?)
            } else {
                None
            };

            let mut reader = BitReader::new(&rest[hdr_end..]);
            let mut out = Vec::with_capacity(expected_len.min(4 * 1024 * 1024));

            loop {
                let sym = litlen_dec.decode(&mut reader)?;
                if sym < 256 {
                    if out.len() >= expected_len {
                        return Err(OxideError::CorruptedArchive(
                            "OXZ block expanded beyond expected length".to_string(),
                        ));
                    }
                    out.push(sym as u8);
                } else if sym == EOB_SYMBOL {
                    break;
                } else {
                    let lidx = (sym - 257) as usize;
                    if lidx >= LENGTH_BASE.len() {
                        return Err(OxideError::CorruptedArchive(format!(
                            "Invalid OXZ length symbol {sym}"
                        )));
                    }
                    let extra_len = reader.read_bits(LENGTH_EXTRA[lidx])?;
                    let match_len = (LENGTH_BASE[lidx] + extra_len) as usize;

                    let Some(ref ddec) = dist_dec else {
                        return Err(OxideError::CorruptedArchive(
                            "OXZ match symbol encountered without distance table".to_string(),
                        ));
                    };
                    let dsym = ddec.decode(&mut reader)? as usize;
                    if dsym >= DIST_BASE.len() {
                        return Err(OxideError::CorruptedArchive(format!(
                            "Invalid OXZ distance symbol {dsym}"
                        )));
                    }
                    let extra_dist = reader.read_bits(DIST_EXTRA[dsym])?;
                    let match_dist = (DIST_BASE[dsym] + extra_dist) as usize;

                    if match_dist == 0 || match_dist > out.len() {
                        return Err(OxideError::CorruptedArchive(format!(
                            "Invalid OXZ back-reference distance {match_dist} at offset {}",
                            out.len()
                        )));
                    }
                    if out.len() + match_len > expected_len {
                        return Err(OxideError::CorruptedArchive(
                            "OXZ match expanded beyond expected length".to_string(),
                        ));
                    }

                    if match_dist >= match_len {
                        let start = out.len() - match_dist;
                        out.extend_from_within(start..start + match_len);
                    } else {
                        // Byte-by-byte copy handles overlapping matches (e.g. RLE dist == 1) accurately.
                        for _ in 0..match_len {
                            let b = out[out.len() - match_dist];
                            out.push(b);
                        }
                    }
                }
            }

            if out.len() != expected_len {
                return Err(OxideError::CorruptedArchive(format!(
                    "OXZ block size mismatch after EOB: got {}, expected {}",
                    out.len(),
                    expected_len
                )));
            }
            Ok(out)
        }
        other => Err(OxideError::CorruptedArchive(format!(
            "Unknown OXZ block mode {other}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_repetitive_and_random() {
        let mut rep = Vec::new();
        for i in 0..4000u32 {
            rep.extend_from_slice(
                format!("OxideZip pure-Rust LZSS+Huffman test line {i:04} ====\n").as_bytes(),
            );
        }
        let packed = compress_block(&rep, 6);
        assert!(packed.len() < rep.len() / 5);
        let unpacked = decompress_block(&packed, rep.len()).unwrap();
        assert_eq!(unpacked, rep);

        // High-entropy pseudo-random block should safely fall back to stored.
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        let noise: Vec<u8> = (0..10_000)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state as u8
            })
            .collect();
        let packed_noise = compress_block(&noise, 9);
        let unpacked_noise = decompress_block(&packed_noise, noise.len()).unwrap();
        assert_eq!(unpacked_noise, noise);
    }

    #[test]
    fn huffman_length_limit_fibonacci_distribution() {
        // Fibonacci frequencies force naive Huffman trees past 15 bits.
        let mut freqs = vec![0u64; 32];
        let mut a = 1u64;
        let mut b = 1u64;
        for f in &mut freqs {
            *f = a;
            let c = a.saturating_add(b);
            a = b;
            b = c;
        }
        let lengths = build_code_lengths(&freqs, MAX_CODE_BITS);
        assert!(lengths
            .iter()
            .all(|&l| l > 0 && l as usize <= MAX_CODE_BITS));
        let kraft: u64 = lengths
            .iter()
            .map(|&l| 1u64 << (MAX_CODE_BITS - l as usize))
            .sum();
        assert_eq!(kraft, 1u64 << MAX_CODE_BITS);
    }

    #[test]
    fn fast_encode_length_and_dist_match_reference() {
        for len in MIN_MATCH..=MAX_MATCH {
            let mut ref_val = (257u16, 0u8, 0u16);
            for i in (0..LENGTH_BASE.len()).rev() {
                if len as u16 >= LENGTH_BASE[i] {
                    ref_val = (257 + i as u16, LENGTH_EXTRA[i], len as u16 - LENGTH_BASE[i]);
                    break;
                }
            }
            assert_eq!(encode_length(len), ref_val, "length mismatch at {len}");
        }
        for dist in 1..=WINDOW_SIZE {
            let mut ref_val = (0u16, 0u8, 0u16);
            for i in (0..DIST_BASE.len()).rev() {
                if dist as u16 >= DIST_BASE[i] {
                    ref_val = (i as u16, DIST_EXTRA[i], dist as u16 - DIST_BASE[i]);
                    break;
                }
            }
            assert_eq!(encode_dist(dist), ref_val, "dist mismatch at {dist}");
        }
    }
}
