//! PE image inspection and safe in-memory page patching for `libxess_fg.dll`.

use std::ffi::c_void;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Page {
    pub(super) owned: bool,
    pub(super) image: bool,
    pub(super) committed: bool,
    pub(super) execute_read: bool,
    pub(super) covers: bool,
}

impl Page {
    pub(super) fn as_shipped(&self) -> bool {
        self.owned && self.image && self.committed && self.execute_read && self.covers
    }
}

pub(super) trait Module {
    fn version(&self) -> Option<[u16; 4]>;
    fn file(&self) -> Result<(u64, String), String>;
    fn read(&self, rva: u32, len: usize) -> Option<Vec<u8>>;
    fn page(&self, rva: u32, len: usize) -> Option<Page>;
    fn write(&mut self, rva: u32, bytes: &[u8]) -> Result<(), String>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Header {
    pub(super) timestamp: u32,
    pub(super) size_of_image: u32,
    pub(super) text: Option<(u32, u32)>,
}

pub(super) const HEADER_BYTES: usize = 0x1000;

pub(super) fn header(bytes: &[u8]) -> Option<Header> {
    let u16_at = |at: usize| Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?));
    let u32_at = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    if bytes.get(..2)? != b"MZ" {
        return None;
    }
    let pe = u32_at(0x3C)? as usize;
    let optional = pe + 24;
    let x64 = bytes.get(pe..pe + 4)? == b"PE\0\0"
        && u16_at(pe + 4)? == 0x8664
        && u16_at(optional)? == 0x20B;
    if !x64 {
        return None;
    }
    let sections = optional + usize::from(u16_at(pe + 20)?);
    let text = (0..usize::from(u16_at(pe + 6)?))
        .map(|i| sections + 40 * i)
        .find(|&at| bytes.get(at..at + 8) == Some(&b".text\0\0\0"[..]))
        .and_then(|at| {
            let (size, start) = (u32_at(at + 8)?, u32_at(at + 12)?);
            Some((start, start.checked_add(size)?))
        });
    Some(Header {
        timestamp: u32_at(pe + 8)?,
        size_of_image: u32_at(optional + 56)?,
        text,
    })
}

pub(super) fn fixed_version(resource: &[u8]) -> Option<[u16; 4]> {
    const KEY: &str = "VS_VERSION_INFO";
    const FIXED: usize = 40;
    let u16_at = |at: usize| {
        Some(u16::from_le_bytes(
            resource.get(at..at + 2)?.try_into().ok()?,
        ))
    };
    let u32_at = |at: usize| {
        Some(u32::from_le_bytes(
            resource.get(at..at + 4)?.try_into().ok()?,
        ))
    };
    let key_matches = KEY
        .encode_utf16()
        .enumerate()
        .all(|(i, c)| u16_at(6 + 2 * i) == Some(c));
    if !key_matches || u16_at(2)? < 52 || u32_at(FIXED)? != 0xFEEF_04BD {
        return None;
    }
    let (high, low) = (u32_at(FIXED + 8)?, u32_at(FIXED + 12)?);
    Some([
        (high >> 16) as u16,
        high as u16,
        (low >> 16) as u16,
        low as u16,
    ])
}

/// Self-contained FIPS 180-4 SHA-256 hex digest for DLL identity checks.
pub(super) fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut block_buf = [0u8; 128];
    let mut chunks = data.chunks_exact(64);
    let process = |h: &mut [u32; 8], chunk: &[u8]| {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[4 * i..4 * i + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    };
    for chunk in &mut chunks {
        process(&mut h, chunk);
    }
    let rem = chunks.remainder();
    block_buf[..rem.len()].copy_from_slice(rem);
    block_buf[rem.len()] = 0x80;
    let total_blocks = if rem.len() < 56 { 64 } else { 128 };
    block_buf[total_blocks - 8..total_blocks].copy_from_slice(&bit_len.to_be_bytes());
    for chunk in block_buf[..total_blocks].chunks_exact(64) {
        process(&mut h, chunk);
    }
    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(out, "{word:08x}");
    }
    out
}

pub(super) struct Loaded {
    base: usize,
}

impl Loaded {
    pub(super) fn new(module: usize) -> Self {
        Loaded { base: module }
    }

    fn query(
        &self,
        rva: u32,
    ) -> Option<windows_sys::Win32::System::Memory::MEMORY_BASIC_INFORMATION> {
        use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let address = self.base.checked_add(rva as usize)?;
        let got = unsafe {
            VirtualQuery(
                address as *const c_void,
                &mut info,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        (got != 0).then_some(info)
    }
}

impl Module for Loaded {
    fn version(&self) -> Option<[u16; 4]> {
        use windows_sys::Win32::System::LibraryLoader::{
            FindResourceW, LoadResource, LockResource, SizeofResource,
        };
        const NAME: usize = 1;
        const KIND: usize = 16;
        let module = self.base as *mut c_void;
        let resource = unsafe {
            let found = FindResourceW(module, NAME as *const u16, KIND as *const u16);
            if found.is_null() {
                return None;
            }
            let size = SizeofResource(module, found) as usize;
            let data = LockResource(LoadResource(module, found)) as *const u8;
            if data.is_null() || size == 0 {
                return None;
            }
            std::slice::from_raw_parts(data, size)
        };
        fixed_version(resource)
    }

    fn file(&self) -> Result<(u64, String), String> {
        use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
        let mut path = vec![0u16; 32 * 1024];
        let len = unsafe {
            GetModuleFileNameW(
                self.base as *mut c_void,
                path.as_mut_ptr(),
                path.len() as u32,
            )
        } as usize;
        if len == 0 || len >= path.len() {
            return Err("the module's file name is not known".to_owned());
        }
        let path = String::from_utf16_lossy(&path[..len]);
        let bytes = std::fs::read(&path).map_err(|e| format!("{path} not read ({e})"))?;
        Ok((bytes.len() as u64, sha256_hex(&bytes)))
    }

    fn read(&self, rva: u32, len: usize) -> Option<Vec<u8>> {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY,
            PAGE_GUARD, PAGE_READONLY, PAGE_READWRITE, PAGE_WRITECOPY,
        };
        let readable = PAGE_READONLY
            | PAGE_READWRITE
            | PAGE_WRITECOPY
            | PAGE_EXECUTE_READ
            | PAGE_EXECUTE_READWRITE
            | PAGE_EXECUTE_WRITECOPY;
        let mut at = rva as usize;
        let end = rva as usize + len;
        while at < end {
            let info = self.query(at as u32)?;
            let usable = info.State == MEM_COMMIT
                && info.Protect & readable != 0
                && info.Protect & PAGE_GUARD == 0;
            if !usable {
                return None;
            }
            at = info.BaseAddress as usize + info.RegionSize - self.base;
        }
        let mut out = vec![0u8; len];
        unsafe {
            std::ptr::copy_nonoverlapping(
                (self.base + rva as usize) as *const u8,
                out.as_mut_ptr(),
                len,
            );
        }
        Some(out)
    }

    fn page(&self, rva: u32, len: usize) -> Option<Page> {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_IMAGE, PAGE_EXECUTE_READ};
        let info = self.query(rva)?;
        let end = self.base + rva as usize + len;
        Some(Page {
            owned: info.AllocationBase as usize == self.base,
            image: info.Type == MEM_IMAGE,
            committed: info.State == MEM_COMMIT,
            execute_read: info.Protect == PAGE_EXECUTE_READ,
            covers: end <= info.BaseAddress as usize + info.RegionSize,
        })
    }

    fn write(&mut self, rva: u32, bytes: &[u8]) -> Result<(), String> {
        use windows_sys::Win32::Foundation::GetLastError;
        use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
        use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        let address = (self.base + rva as usize) as *mut c_void;
        let mut was = 0u32;
        if unsafe { VirtualProtect(address, bytes.len(), PAGE_EXECUTE_READWRITE, &mut was) } == 0 {
            return Err(format!(
                "the protection was not lifted (error {})",
                unsafe { GetLastError() }
            ));
        }
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), address.cast::<u8>(), bytes.len());
        }
        let mut lifted = 0u32;
        let restored = unsafe { VirtualProtect(address, bytes.len(), was, &mut lifted) } != 0;
        unsafe { FlushInstructionCache(GetCurrentProcess(), address, bytes.len()) };
        if restored {
            Ok(())
        } else {
            Err(format!(
                "the protection was not given back (error {})",
                unsafe { GetLastError() }
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::sha256_hex;

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
