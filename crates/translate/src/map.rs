//! A file mapped read-only. The pages are shared with every other user of the file and the
//! system can drop them at any time, so a pack costs no private memory.

use std::fs::File;
use std::io;
use std::path::Path;
use std::ptr::NonNull;

pub struct Map {
    at: NonNull<u8>,
    len: usize,
    /// Kept open: on Windows its share mode keeps writers out.
    _file: File,
}

// SAFETY: the mapping is read-only and lives until the drop, so any thread can read it.
unsafe impl Send for Map {}
// SAFETY: as above.
unsafe impl Sync for Map {}

impl Map {
    /// Maps the whole file. `fits` sees the size first, so a wrong file is never mapped.
    pub fn open(path: &Path, fits: impl Fn(u64) -> bool) -> io::Result<Option<Self>> {
        let file = open_file(path)?;
        let meta = file.metadata()?;
        if !meta.is_file() || meta.len() == 0 || !fits(meta.len()) {
            return Ok(None);
        }
        let Ok(len) = usize::try_from(meta.len()) else {
            return Ok(None);
        };
        Ok(Some(Self {
            at: map_file(&file, len)?,
            len,
            _file: file,
        }))
    }

    /// Hands back the pages read so far; the next use maps them again from the file cache. Linux
    /// maps 64 KB around each page it needs, so looking at a few numbers holds most of the file.
    pub fn release(&self) {
        // SAFETY: the range is our own mapping. It is read-only and unchanged, so the pages come
        // back with the same content. A failure changes nothing.
        #[cfg(target_os = "linux")]
        unsafe {
            libc::madvise(self.at.as_ptr().cast(), self.len, libc::MADV_DONTNEED)
        };
    }

    pub fn bytes(&self) -> &[u8] {
        // SAFETY: `at` starts a readable mapping of `len` bytes that lives as long as `self`.
        // Nothing here writes to it. On Windows nobody else can either while the file is
        // open; on Linux the caller must keep it unchanged, as `Pack::open` says.
        unsafe { std::slice::from_raw_parts(self.at.as_ptr(), self.len) }
    }
}

#[cfg(windows)]
fn open_file(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 1;
    File::options().read(true).share_mode(FILE_SHARE_READ).open(path)
}

/// Without waiting, or a pipe in the file's place would block here.
#[cfg(unix)]
fn open_file(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
}

#[cfg(windows)]
fn map_file(file: &File, len: usize) -> io::Result<NonNull<u8>> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Memory::{CreateFileMappingW, FILE_MAP_READ, MapViewOfFile, PAGE_READONLY};
    use windows::core::PCWSTR;

    // SAFETY: the file handle is open for the whole call; no name and no security attributes.
    let section = unsafe {
        CreateFileMappingW(
            HANDLE(file.as_raw_handle()),
            None,
            PAGE_READONLY,
            0,
            0,
            PCWSTR::null(),
        )?
    };
    // SAFETY: `section` is a valid read-only section of the file, which is `len` bytes long.
    let view = unsafe { MapViewOfFile(section, FILE_MAP_READ, 0, 0, len) };
    let at = NonNull::new(view.Value.cast::<u8>()).ok_or_else(io::Error::last_os_error);
    // SAFETY: `section` is ours and closed once; the view keeps the section alive.
    let _ = unsafe { CloseHandle(section) };
    at
}

#[cfg(unix)]
fn map_file(file: &File, len: usize) -> io::Result<NonNull<u8>> {
    use std::os::fd::AsRawFd;
    // SAFETY: a new private read-only mapping of an open file; the kernel picks the address.
    let at = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            len,
            libc::PROT_READ,
            libc::MAP_PRIVATE,
            file.as_raw_fd(),
            0,
        )
    };
    if at == libc::MAP_FAILED {
        return Err(io::Error::last_os_error());
    }
    NonNull::new(at.cast()).ok_or_else(|| io::Error::other("mapped at zero"))
}

impl Drop for Map {
    #[cfg(windows)]
    fn drop(&mut self) {
        use windows::Win32::System::Memory::{MEMORY_MAPPED_VIEW_ADDRESS, UnmapViewOfFile};
        // SAFETY: `at` came from MapViewOfFile and is unmapped once; no slice outlives `self`.
        let _ = unsafe {
            UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                Value: self.at.as_ptr().cast(),
            })
        };
    }

    #[cfg(unix)]
    fn drop(&mut self) {
        // SAFETY: `at` and `len` came from mmap and are unmapped once; no slice outlives `self`.
        unsafe { libc::munmap(self.at.as_ptr().cast(), self.len) };
    }
}
