//! The VDP's own compression (TurboVega's, `VDU 23,0,&A0,id;&41,src;`
//! decompresses it): a port of `compress.h` of the Agon VDP (vdp-console8
//! `video/compression.h`), byte for byte the same output.
//!
//! A window of the last 256 literal bytes, 10-bit codes: `00` + a byte (a
//! literal), `01`/`10`/`11` + a window index (a copy of 4/8/16 bytes from
//! there). Only literals enter the window. The stream starts with the
//! header "Cmp", 'T' and the original length (32 bits, little-endian).

const WINDOW: usize = 256;

thread_local! {
    /// Off in the tests that compare with the self-hosted compiler (which
    /// does not compress): the pictures then go out as they are
    pub static OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
const STRING: usize = 16;

struct Bits {
    out: Vec<u8>,
    byte: u8,
    n: u8,
}

impl Bits {
    fn bit(&mut self, b: u8) {
        self.byte = self.byte << 1 | b;
        self.n += 1;
        if self.n == 8 {
            self.out.push(self.byte);
            self.byte = 0;
            self.n = 0;
        }
    }
    fn byte(&mut self, v: u8) {
        for i in (0..8).rev() {
            self.bit(v >> i & 1);
        }
    }
}

/// `data` compressed, with its header.
pub fn compress(data: &[u8]) -> Vec<u8> {
    let mut o = Bits { out: Vec::with_capacity(data.len() / 2 + 8), byte: 0, n: 0 };
    o.out.extend_from_slice(b"CmpT");
    o.out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    let mut window = [0u8; WINDOW];
    let (mut wsize, mut wwrite) = (0usize, 0usize);
    let mut string = [0u8; STRING];
    let (mut ssize, mut sread, mut swrite) = (0usize, 0usize, 0usize);
    // is the string's first `len` bytes in the window at `start`?
    let matches = |window: &[u8; WINDOW], string: &[u8; STRING], sread: usize, start: usize, len: usize| {
        (0..len).all(|i| window[(start + i) & (WINDOW - 1)] == string[(sread + i) & (STRING - 1)])
    };
    for &b in data {
        string[swrite] = b;
        swrite = (swrite + 1) & (STRING - 1);
        if ssize < STRING {
            ssize += 1;
        } else {
            sread = (sread + 1) & (STRING - 1);
        }
        if ssize < 16 {
            continue;
        }
        let mut done = false;
        for (len, code) in [(16usize, 3u8), (8, 2), (4, 1)] {
            if wsize >= len {
                if let Some(start) = (0..=wsize - len).find(|&s| matches(&window, &string, sread, s, len)) {
                    o.bit(code >> 1);
                    o.bit(code & 1);
                    o.byte(start as u8);
                    if len == 16 {
                        ssize = 0;
                    } else {
                        ssize -= len;
                        sread = (sread + len) & (STRING - 1);
                    }
                    done = true;
                    break;
                }
            }
        }
        if done {
            continue;
        }
        // the oldest byte goes out as a literal, into the window
        let old = string[sread];
        sread = (sread + 1) & (STRING - 1);
        o.bit(0);
        o.bit(0);
        o.byte(old);
        ssize -= 1;
        window[wwrite] = old;
        wwrite = (wwrite + 1) & (WINDOW - 1);
        if wsize < WINDOW {
            wsize += 1;
        }
    }
    while ssize > 0 {
        o.bit(0);
        o.bit(0);
        o.byte(string[sread]);
        sread = (sread + 1) & (STRING - 1);
        ssize -= 1;
    }
    if o.n > 0 {
        let last = o.byte << (8 - o.n);
        o.out.push(last);
    }
    o.out
}

#[cfg_attr(not(test), allow(dead_code))]
/// A compressed stream (with its header) unpacked, as the VDP does it;
/// None when the header is wrong.
pub fn decompress(c: &[u8]) -> Option<Vec<u8>> {
    if c.len() < 8 || &c[..4] != b"CmpT" {
        return None;
    }
    let size = u32::from_le_bytes([c[4], c[5], c[6], c[7]]) as usize;
    let mut out = Vec::with_capacity(size);
    let mut window = [0u8; WINDOW];
    let mut wwrite = 0usize;
    let (mut code, mut bits) = (0u16, 0u8);
    for &byte in &c[8..] {
        for i in (0..8).rev() {
            code = code << 1 | (byte >> i & 1) as u16;
            bits += 1;
            if bits < 10 {
                continue;
            }
            let (cmd, v) = (code >> 8 & 3, code as u8);
            code = 0;
            bits = 0;
            if cmd == 0 {
                window[wwrite] = v;
                wwrite = (wwrite + 1) & (WINDOW - 1);
                if out.len() < size {
                    out.push(v);
                }
                continue;
            }
            let len = [0, 4, 8, 16][cmd as usize];
            for k in 0..len {
                if out.len() >= size {
                    break;
                }
                out.push(window[(v as usize + k) & (WINDOW - 1)]);
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut seed = 7u32;
        let mut rnd = || {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            (seed >> 16) as u8
        };
        let mut cases: Vec<Vec<u8>> = vec![vec![], vec![5], vec![0; 1000], (0..=255).collect()];
        cases.push((0..5000).map(|_| rnd() & 3).collect());
        cases.push((0..5000).map(|i| if i % 37 < 20 { 0xC3 } else { rnd() }).collect());
        cases.push((0..3000).map(|_| rnd()).collect());
        for d in cases {
            let c = compress(&d);
            assert_eq!(decompress(&c).unwrap(), d, "{} bytes", d.len());
        }
        // a flat picture: 10 bits for every 4 bytes (only literals enter the
        // window, so it never holds 8 or 16 of them here)
        assert!(compress(&[0xC1; 10000]).len() < 3200);
    }
}
