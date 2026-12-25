//! Selects the active FSR 4 provider model inside `amd_fidelityfx_upscaler_dx12.dll`
//! v4.1.2 (`LARP_FSR4_MODEL=auto|int8|int8-rdna2|lite`) for RDNA 2 / 3 / 4 GPUs.

use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicUsize, Ordering::Relaxed};

use crate::amdgen::AmdGen;

const SWITCH: &str = "LARP_FSR4_MODEL";
const LIBRARY: &str = "amd_fidelityfx_upscaler_dx12.dll";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Model {
    Fp8,
    Int8,
    Int8Rdna2,
    Lite,
}

impl Model {
    const ALL: [Model; 4] = [Model::Fp8, Model::Int8, Model::Int8Rdna2, Model::Lite];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Model::Fp8 => "fp8",
            Model::Int8 => "int8",
            Model::Int8Rdna2 => "int8-rdna2",
            Model::Lite => "lite",
        }
    }

    fn type_name(self) -> &'static [u8] {
        match self {
            Model::Fp8 => b".?AVffxProvider_FSR4@@",
            Model::Int8 => b".?AVffxProvider_FSR4_Int8@@",
            Model::Int8Rdna2 => b".?AVffxProvider_FSR4_Int8_Navi2@@",
            Model::Lite => b".?AVffxProvider_FSR4Lite_Int8@@",
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

pub(crate) fn parse(value: Option<&str>) -> Result<Option<Model>, String> {
    let Some(value) = value.map(|v| v.trim().to_ascii_lowercase()).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    match value.as_str() {
        "auto" | "default" => Ok(None),
        "int8" => Ok(Some(Model::Int8)),
        "int8-rdna2" | "rdna2" => Ok(Some(Model::Int8Rdna2)),
        "lite" | "int8-lite" | "int8_lite" => Ok(Some(Model::Lite)),
        _ => Err(value),
    }
}

pub(crate) fn applies(amd: bool, generation: Option<AmdGen>) -> bool {
    amd && matches!(generation, Some(AmdGen::Gen6000 | AmdGen::Gen7000 | AmdGen::Gen9000))
}

pub(crate) fn keeps_amd_no(model: Model, generation: Option<AmdGen>) -> bool {
    match model {
        Model::Fp8 => true,
        Model::Int8 => generation == Some(AmdGen::Gen6000),
        Model::Int8Rdna2 | Model::Lite => false,
    }
}

pub(crate) fn steer(provider: Model, chosen: Model, amd_says: bool, keep_amd_no: bool) -> Option<bool> {
    if provider != chosen {
        return Some(false);
    }
    (amd_says || !keep_amd_no).then_some(true)
}

pub(crate) fn version_known(major: u16, minor: u16, patch: u16) -> bool {
    (major, minor, patch) == (4, 1, 2)
}

pub(crate) fn type_descriptor(data: &[u8], data_rva: u32, name: &[u8]) -> Option<u32> {
    let mut found = None;
    let mut from = 0;
    while let Some(at) = find(&data[from..], name).map(|p| p + from) {
        from = at + 1;
        if at < 16 || data.get(at + name.len()) != Some(&0) {
            continue;
        }
        let rva = data_rva.checked_add(u32::try_from(at - 16).ok()?)?;
        if rva % 8 != 0 {
            continue;
        }
        if found.replace(rva).is_some() {
            return None;
        }
    }
    found
}

pub(crate) fn object_locator(data: &[u8], data_rva: u32, descriptor: u32) -> Option<u32> {
    let mut found = None;
    for at in (0..data.len().saturating_sub(23)).step_by(4) {
        if u32_at(data, at + 12) != Some(descriptor)
            || u32_at(data, at) != Some(1)
            || u32_at(data, at + 4) != Some(0)
        {
            continue;
        }
        let rva = data_rva.checked_add(u32::try_from(at).ok()?)?;
        if u32_at(data, at + 20) != Some(rva) {
            continue;
        }
        if found.replace(rva).is_some() {
            return None;
        }
    }
    found
}

pub(crate) fn table(data: &[u8], data_rva: u32, base: u64, locator: u32) -> Option<u32> {
    let want = base.checked_add(u64::from(locator))?;
    let mut found = None;
    let start = (8 - data_rva as usize % 8) % 8;
    for at in (start..data.len().saturating_sub(7)).step_by(8) {
        if u64_at(data, at) != Some(want) {
            continue;
        }
        let rva = data_rva.checked_add(u32::try_from(at + 8).ok()?)?;
        if found.replace(rva).is_some() {
            return None;
        }
    }
    found
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    let (&first, rest) = needle.split_first()?;
    let mut at = 0;
    while at + needle.len() <= hay.len() {
        let next = hay[at..=hay.len() - needle.len()].iter().position(|&b| b == first)? + at;
        if &hay[next + 1..next + needle.len()] == rest {
            return Some(next);
        }
        at = next + 1;
    }
    None
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(data: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(data.get(at..at + 8)?.try_into().ok()?))
}

static CHOSEN: AtomicU8 = AtomicU8::new(0);
static KEEP_AMD_NO: AtomicBool = AtomicBool::new(false);
static ORIGINAL: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
static ASKED: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];

type IsSupported = unsafe extern "C" fn(provider: *const c_void, device: *mut c_void) -> bool;

unsafe extern "C" fn is_supported<const M: usize>(provider: *const c_void, device: *mut c_void) -> bool {
    let original = ORIGINAL[M].load(Relaxed);
    let amd_says = if original == 0 {
        false
    } else {
        // SAFETY: original vtable slot captured during patch().
        unsafe { std::mem::transmute::<usize, IsSupported>(original)(provider, device) }
    };
    let answer = match CHOSEN.load(Relaxed) {
        0 => amd_says,
        chosen => match steer(Model::ALL[M], Model::ALL[usize::from(chosen - 1)], amd_says, KEEP_AMD_NO.load(Relaxed)) {
            Some(answer) => answer,
            None => {
                let _ = CHOSEN.compare_exchange(chosen, 0, Relaxed, Relaxed);
                amd_says
            }
        },
    };
    ASKED[M].fetch_add(1, Relaxed);
    answer
}

const HOOKS: [IsSupported; 4] = [
    is_supported::<0>,
    is_supported::<1>,
    is_supported::<2>,
    is_supported::<3>,
];

pub(crate) fn chosen() -> Option<Model> {
    match CHOSEN.load(Relaxed) {
        0 => None,
        m => Some(Model::ALL[usize::from(m - 1)]),
    }
}

pub(crate) fn disarm() {
    CHOSEN.store(0, Relaxed);
}

pub(crate) fn install() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let asked = match parse(std::env::var(SWITCH).ok().as_deref()) {
            Ok(Some(model)) => model,
            Ok(None) => return,
            Err(word) => {
                tracing::warn!(value = %word, "FSR 4 model: {SWITCH} must be auto, int8, int8-rdna2 or lite");
                return;
            }
        };
        let Some(desc) = crate::host::host().and_then(|h| h.nr_adapter()) else {
            return;
        };
        let amd = desc.VendorId == crate::vendor::AMD;
        let generation = amd.then(|| crate::amdgen::generation(desc.DeviceId)).flatten();
        if !applies(amd, generation) {
            return;
        }
        if let Ok(line) = patch(asked) {
            KEEP_AMD_NO.store(keeps_amd_no(asked, generation), Relaxed);
            CHOSEN.store(asked.index() as u8 + 1, Relaxed);
            tracing::info!(asked = asked.name(), "FSR 4 model: {line}");
        }
    });
}

fn patch(asked: Model) -> Result<String, String> {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    let wide: Vec<u16> = LIBRARY.encode_utf16().chain(Some(0)).collect();
    // SAFETY: NUL-terminated ASCII library name.
    let module = unsafe { GetModuleHandleW(wide.as_ptr()) } as usize;
    if module == 0 {
        return Err(format!("{LIBRARY} not loaded"));
    }
    let path = module_path(module);
    let (major, minor, patch_no, build) = file_version(&path).ok_or_else(|| format!("{path}: no file version"))?;
    if !version_known(major, minor, patch_no) {
        return Err(format!("{path} is {major}.{minor}.{patch_no}.{build}, expected 4.1.2"));
    }
    let image = Image::of(module).ok_or("unreadable PE headers")?;
    let mut tables = [0usize; 4];
    for model in Model::ALL {
        let rva = image
            .table_of(model.type_name())
            .ok_or_else(|| format!("{path}: missing {} provider", model.name()))?;
        let address = module + rva as usize;
        for slot in 0..4 {
            // SAFETY: verified readable section in loaded image.
            let target = unsafe { (address as *const usize).add(slot).read() };
            if !target.checked_sub(module).is_some_and(|r| image.in_code(r)) {
                return Err(format!("{path}: invalid slot for {}", model.name()));
            }
        }
        tables[model.index()] = address;
    }
    for model in Model::ALL {
        let slot = (tables[model.index()] as *mut usize).wrapping_add(2);
        // SAFETY: third vtable slot verified in image data section.
        let original = unsafe { slot.read() };
        ORIGINAL[model.index()].store(original, Relaxed);
        write_slot(slot, HOOKS[model.index()] as usize)?;
    }
    Ok(format!("{} selected on {} ({major}.{minor}.{patch_no}.{build})", asked.name(), path))
}

fn write_slot(slot: *mut usize, value: usize) -> Result<(), String> {
    use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
    let mut old = 0u32;
    // SAFETY: valid page inside loaded image vtable.
    if unsafe { VirtualProtect(slot.cast(), size_of::<usize>(), PAGE_READWRITE, &mut old) } == 0 {
        return Err("VirtualProtect failed".to_owned());
    }
    // SAFETY: 8-aligned writable vtable slot.
    unsafe { (*slot.cast::<AtomicUsize>()).store(value, Relaxed) };
    let mut back = 0u32;
    // SAFETY: restoring original page protection.
    let _ = unsafe { VirtualProtect(slot.cast(), size_of::<usize>(), old, &mut back) };
    Ok(())
}

struct Image {
    base: usize,
    sections: Vec<(u32, u32, bool)>,
}

impl Image {
    fn of(base: usize) -> Option<Image> {
        // SAFETY: loaded PE module headers at `base`.
        unsafe {
            let header = base as *const u8;
            if header.cast::<u16>().read_unaligned() != 0x5A4D {
                return None;
            }
            let nt = header.add(header.add(0x3C).cast::<u32>().read_unaligned() as usize);
            if nt.cast::<u32>().read_unaligned() != 0x4550 {
                return None;
            }
            let count = nt.add(6).cast::<u16>().read_unaligned() as usize;
            let optional_size = nt.add(20).cast::<u16>().read_unaligned() as usize;
            let table = nt.add(24 + optional_size);
            let sections = (0..count)
                .map(|i| {
                    let s = table.add(i * 40);
                    let size = s.add(8).cast::<u32>().read_unaligned();
                    let rva = s.add(12).cast::<u32>().read_unaligned();
                    let flags = s.add(36).cast::<u32>().read_unaligned();
                    (rva, size, flags & 0x2000_0000 != 0)
                })
                .collect();
            Some(Image { base, sections })
        }
    }

    fn in_code(&self, rva: usize) -> bool {
        self.sections
            .iter()
            .any(|&(start, size, exec)| exec && rva >= start as usize && rva < start as usize + size as usize)
    }

    fn data(&self) -> impl Iterator<Item = (u32, &[u8])> + '_ {
        self.sections.iter().filter(|s| !s.2 && s.1 > 0).filter_map(|&(rva, size, _)| {
            let start = self.base + rva as usize;
            let mut at = start;
            while at < start + size as usize {
                at = region_end(at)?;
            }
            // SAFETY: readable pages verified across section extent.
            Some((rva, unsafe { std::slice::from_raw_parts(start as *const u8, size as usize) }))
        })
    }

    fn table_of(&self, name: &[u8]) -> Option<u32> {
        let sections: Vec<(u32, &[u8])> = self.data().collect();
        let descriptor = unique(sections.iter().map(|&(rva, bytes)| type_descriptor(bytes, rva, name)))?;
        let locator = unique(sections.iter().map(|&(rva, bytes)| object_locator(bytes, rva, descriptor)))?;
        unique(sections.iter().map(|&(rva, bytes)| table(bytes, rva, self.base as u64, locator)))
    }
}

fn unique(found: impl Iterator<Item = Option<u32>>) -> Option<u32> {
    let mut found = found.flatten();
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

fn region_end(address: usize) -> Option<usize> {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, VirtualQuery};
    let mut info = MEMORY_BASIC_INFORMATION::default();
    // SAFETY: VirtualQuery on current process address space.
    if unsafe { VirtualQuery(address as *const c_void, &mut info, size_of_val(&info)) } == 0 {
        return None;
    }
    (info.State == MEM_COMMIT && readable(info.Protect))
        .then(|| (info.BaseAddress as usize).saturating_add(info.RegionSize))
}

fn readable(protect: u32) -> bool {
    use windows_sys::Win32::System::Memory::{
        PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_READONLY,
        PAGE_READWRITE, PAGE_WRITECOPY,
    };
    protect & PAGE_GUARD == 0
        && matches!(
            protect & 0xFF,
            PAGE_READONLY
                | PAGE_READWRITE
                | PAGE_WRITECOPY
                | PAGE_EXECUTE_READ
                | PAGE_EXECUTE_READWRITE
                | PAGE_EXECUTE_WRITECOPY
        )
}

fn module_path(module: usize) -> String {
    use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
    let mut buffer = vec![0u16; 1024];
    // SAFETY: loaded module & buffer.
    let n = unsafe { GetModuleFileNameW(module as _, buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    String::from_utf16_lossy(&buffer[..n.min(buffer.len())])
}

fn file_version(path: &str) -> Option<(u16, u16, u16, u16)> {
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
    };
    let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    // SAFETY: NUL-terminated path.
    let size = unsafe { GetFileVersionInfoSizeW(wide.as_ptr(), std::ptr::null_mut()) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    // SAFETY: sized buffer.
    if unsafe { GetFileVersionInfoW(wide.as_ptr(), 0, size, data.as_mut_ptr().cast()) } == 0 {
        return None;
    }
    let mut info: *mut c_void = std::ptr::null_mut();
    let mut len = 0u32;
    let root = [u16::from(b'\\'), 0];
    // SAFETY: query root VS_FIXEDFILEINFO inside `data`.
    if unsafe { VerQueryValueW(data.as_ptr().cast(), root.as_ptr(), &mut info, &mut len) } == 0
        || info.is_null()
        || (len as usize) < size_of::<VS_FIXEDFILEINFO>()
    {
        return None;
    }
    // SAFETY: aligned copy from `data`.
    let fixed = unsafe { info.cast::<VS_FIXEDFILEINFO>().read_unaligned() };
    Some((
        (fixed.dwFileVersionMS >> 16) as u16,
        fixed.dwFileVersionMS as u16,
        (fixed.dwFileVersionLS >> 16) as u16,
        fixed.dwFileVersionLS as u16,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fsr4_model_parsing_and_steer_logic() {
        assert_eq!(parse(None), Ok(None));
        assert_eq!(parse(Some("auto")), Ok(None));
        assert_eq!(parse(Some("int8")), Ok(Some(Model::Int8)));
        assert_eq!(parse(Some("int8-rdna2")), Ok(Some(Model::Int8Rdna2)));
        assert_eq!(parse(Some("lite")), Ok(Some(Model::Lite)));
        assert!(applies(true, Some(AmdGen::Gen6000)));
        assert!(applies(true, Some(AmdGen::Gen7000)));
        assert!(applies(true, Some(AmdGen::Gen9000)));
        assert!(!applies(true, Some(AmdGen::Gen5000)));
        assert_eq!(steer(Model::Int8, Model::Int8, false, false), Some(true));
        assert_eq!(steer(Model::Int8, Model::Int8, false, true), None);
        assert_eq!(steer(Model::Fp8, Model::Int8, true, false), Some(false));
    }
}
