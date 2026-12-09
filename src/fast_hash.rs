//! Zero-dependency ultra-fast non-cryptographic hashing (FxHash-style),
//! ASCII byte lookup tables, and zero-heap stack identifiers for compiler hot paths.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::{BuildHasherDefault, Hasher};
use std::ops::Deref;

const FX_K: u64 = 0x517c_c1b7_2722_0a95;

#[derive(Default)]
pub struct FxHasher {
    hash: u64,
}

impl FxHasher {
    #[inline(always)]
    fn add_to_hash(&mut self, i: u64) {
        self.hash = self.hash.rotate_left(5).bitxor(i).wrapping_mul(FX_K);
    }
}

trait BitXorExt {
    fn bitxor(self, rhs: Self) -> Self;
}
impl BitXorExt for u64 {
    #[inline(always)]
    fn bitxor(self, rhs: Self) -> Self {
        self ^ rhs
    }
}

impl Hasher for FxHasher {
    #[inline(always)]
    fn write(&mut self, mut bytes: &[u8]) {
        while bytes.len() >= 8 {
            let chunk = u64::from_ne_bytes([
                bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
            ]);
            self.add_to_hash(chunk);
            bytes = &bytes[8..];
        }
        if bytes.len() >= 4 {
            let chunk = u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as u64;
            self.add_to_hash(chunk);
            bytes = &bytes[4..];
        }
        if bytes.len() >= 2 {
            let chunk = u16::from_ne_bytes([bytes[0], bytes[1]]) as u64;
            self.add_to_hash(chunk);
            bytes = &bytes[2..];
        }
        if let Some(&b) = bytes.first() {
            self.add_to_hash(b as u64);
        }
    }

    #[inline(always)]
    fn write_u8(&mut self, i: u8) {
        self.add_to_hash(i as u64);
    }

    #[inline(always)]
    fn write_u16(&mut self, i: u16) {
        self.add_to_hash(i as u64);
    }

    #[inline(always)]
    fn write_u32(&mut self, i: u32) {
        self.add_to_hash(i as u64);
    }

    #[inline(always)]
    fn write_u64(&mut self, i: u64) {
        self.add_to_hash(i);
    }

    #[inline(always)]
    fn write_usize(&mut self, i: usize) {
        self.add_to_hash(i as u64);
    }

    #[inline(always)]
    fn finish(&self) -> u64 {
        self.hash
    }
}

pub type FxBuildHasher = BuildHasherDefault<FxHasher>;
pub type FastMap<K, V> = HashMap<K, V, FxBuildHasher>;
pub type FastSet<T> = HashSet<T, FxBuildHasher>;

#[inline(always)]
pub fn fast_map<K, V>() -> FastMap<K, V> {
    FastMap::with_hasher(FxBuildHasher::default())
}

#[inline(always)]
pub fn fast_map_cap<K, V>(cap: usize) -> FastMap<K, V> {
    FastMap::with_capacity_and_hasher(cap, FxBuildHasher::default())
}

#[inline(always)]
pub fn fast_set<T>() -> FastSet<T> {
    FastSet::with_hasher(FxBuildHasher::default())
}

#[inline(always)]
pub fn fast_set_cap<T>(cap: usize) -> FastSet<T> {
    FastSet::with_capacity_and_hasher(cap, FxBuildHasher::default())
}

/// Compile-time 256-entry ASCII lookup tables for branchless hot loops.
pub const ASCII_WS: [bool; 256] = {
    let mut t = [false; 256];
    t[b' ' as usize] = true;
    t[b'\t' as usize] = true;
    t[b'\n' as usize] = true;
    t[b'\r' as usize] = true;
    t
};

pub const IDENT_START: [bool; 256] = {
    let mut t = [false; 256];
    let mut i = 0usize;
    while i < 256 {
        let b = i as u8;
        if b.is_ascii_alphabetic() || b == b'_' || b >= 0x80 {
            t[i] = true;
        }
        i += 1;
    }
    t
};

pub const IDENT_CONT: [bool; 256] = {
    let mut t = [false; 256];
    let mut i = 0usize;
    while i < 256 {
        let b = i as u8;
        if b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80 {
            t[i] = true;
        }
        i += 1;
    }
    t
};

#[inline(always)]
pub fn is_ws(b: u8) -> bool {
    ASCII_WS[b as usize]
}

#[inline(always)]
pub fn is_ident_start(b: u8) -> bool {
    IDENT_START[b as usize]
}

#[inline(always)]
pub fn is_ident_cont(b: u8) -> bool {
    IDENT_CONT[b as usize]
}

/// Zero-heap stack string for generated JS variable identifiers like `el_42`, `t_109`, `__act_3`.
#[derive(Clone, Copy)]
pub struct StackVar {
    buf: [u8; 32],
    len: u8,
}

impl StackVar {
    #[inline]
    pub fn from_prefix_id(prefix: &str, mut id: usize) -> Self {
        let mut buf = [0u8; 32];
        let pb = prefix.as_bytes();
        let plen = pb.len().min(18);
        buf[..plen].copy_from_slice(&pb[..plen]);
        buf[plen] = b'_';
        let mut pos = plen + 1;

        let mut digits = [0u8; 20];
        let mut dlen = 0usize;
        if id == 0 {
            digits[0] = b'0';
            dlen = 1;
        } else {
            while id > 0 {
                digits[dlen] = b'0' + (id % 10) as u8;
                id /= 10;
                dlen += 1;
            }
        }
        for i in (0..dlen).rev() {
            if pos < 32 {
                buf[pos] = digits[i];
                pos += 1;
            }
        }
        Self {
            buf,
            len: pos as u8,
        }
    }

    #[inline]
    pub fn with_suffix(mut self, suffix: &str) -> Self {
        let sb = suffix.as_bytes();
        let mut pos = self.len as usize;
        for &b in sb {
            if pos < 32 {
                self.buf[pos] = b;
                pos += 1;
            }
        }
        self.len = pos as u8;
        self
    }

    #[inline(always)]
    pub fn as_str(&self) -> &str {
        // SAFETY: prefix is valid UTF-8 ASCII and digits are ASCII '0'..'9'.
        unsafe { std::str::from_utf8_unchecked(&self.buf[..self.len as usize]) }
    }
}

impl Deref for StackVar {
    type Target = str;
    #[inline(always)]
    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for StackVar {
    #[inline(always)]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl AsRef<str> for StackVar {
    #[inline(always)]
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

/// Zero-heap stack string for `el_42.el` or `state.<short>` formatting.
#[inline(always)]
pub fn push_usize(out: &mut String, mut n: usize) {
    let mut digits = [0u8; 20];
    let mut len = 0usize;
    if n == 0 {
        out.push('0');
        return;
    }
    while n > 0 {
        digits[len] = b'0' + (n % 10) as u8;
        n /= 10;
        len += 1;
    }
    let mut rev = [0u8; 20];
    for i in 0..len {
        rev[i] = digits[len - 1 - i];
    }
    // SAFETY: digits are strictly ASCII '0'..'9'
    let s = unsafe { std::str::from_utf8_unchecked(&rev[..len]) };
    out.push_str(s);
}
