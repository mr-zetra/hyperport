//! Best-effort read-ahead hinting for sequential DirectStorage reads on the same open file.
//! Each worker opens at most one file-mapping handle lazily per `File`.

const GRANULARITY: u64 = 64 << 10;
const MAX_HINT: usize = 1 << 20;

#[derive(Debug, PartialEq)]
struct Window {
    base: u64,
    skip: usize,
    len: usize,
}

impl Window {
    fn new(size: u64, offset: u64, bytes: u32) -> Option<Self> {
        if bytes == 0 || offset.checked_add(u64::from(bytes))? > size {
            return None;
        }
        let skip = offset % GRANULARITY;
        Some(Self {
            base: offset - skip,
            skip: skip as usize,
            len: (bytes as usize).min(MAX_HINT),
        })
    }
}

#[cfg(windows)]
#[derive(Default)]
pub(super) struct Mapping(std::sync::OnceLock<Option<std::os::windows::io::OwnedHandle>>);

#[cfg(windows)]
impl Mapping {
    pub(super) fn hint(&self, file: &std::fs::File, size: u64, offset: u64, bytes: u32) {
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
        use windows_sys::Win32::System::Memory::{
            CreateFileMappingW, FILE_MAP_READ, MapViewOfFile, PAGE_READONLY,
            PrefetchVirtualMemory, UnmapViewOfFile, WIN32_MEMORY_RANGE_ENTRY,
        };
        use windows_sys::Win32::System::Threading::GetCurrentProcess;

        let Some(Window { base, skip, len }) = Window::new(size, offset, bytes) else {
            return;
        };
        let Some(mapping) = self.0.get_or_init(|| {
            // SAFETY: `file` stays open while any QueuedRequest references it.
            let handle = unsafe {
                CreateFileMappingW(
                    file.as_raw_handle(),
                    std::ptr::null(),
                    PAGE_READONLY,
                    0,
                    0,
                    std::ptr::null(),
                )
            };
            // SAFETY: valid handle returned by CreateFileMappingW.
            (!handle.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(handle) })
        }) else {
            return;
        };
        // SAFETY: aligned view spans `skip + len`, bounded within `size`.
        unsafe {
            let view = MapViewOfFile(
                mapping.as_raw_handle(),
                FILE_MAP_READ,
                (base >> 32) as u32,
                base as u32,
                skip + len,
            );
            if view.Value.is_null() {
                return;
            }
            let range = WIN32_MEMORY_RANGE_ENTRY {
                VirtualAddress: view.Value.byte_add(skip),
                NumberOfBytes: len,
            };
            PrefetchVirtualMemory(GetCurrentProcess(), 1, &range, 0);
            UnmapViewOfFile(view);
        }
    }
}

#[cfg(not(windows))]
#[derive(Default)]
pub(super) struct Mapping;

#[cfg(not(windows))]
impl Mapping {
    pub(super) fn hint(&self, _file: &std::fs::File, _size: u64, _offset: u64, _bytes: u32) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn invalid_ranges_do_not_create_a_mapping() {
        let file = std::fs::File::open(std::env::current_exe().unwrap()).unwrap();
        let size = file.metadata().unwrap().len();
        let mapping = Mapping::default();
        mapping.hint(&file, size, size, 1);
        assert!(mapping.0.get().is_none());
        mapping.hint(&file, size, size - 1, 1);
        assert!(mapping.0.get().is_some_and(Option::is_some));
    }

    #[test]
    fn unaligned_read_at_eof_keeps_high_offset_bits() {
        let size = (1u64 << 33) + 123;
        let offset = (1u64 << 33) + 100;
        assert_eq!(
            Window::new(size, offset, 23),
            Some(Window {
                base: 1u64 << 33,
                skip: 100,
                len: 23,
            })
        );
    }
}
