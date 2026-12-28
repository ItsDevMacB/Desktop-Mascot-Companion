//! Memory that is shared with the compositor: that is how pictures get to it.

use rustix::fs::{fcntl_add_seals, ftruncate, memfd_create, MemfdFlags, SealFlags};
use rustix::mm::{mmap, munmap, MapFlags, ProtFlags};
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::ptr::{null_mut, NonNull};

pub(super) struct Shared {
    file: OwnedFd,
    start: NonNull<u32>,
    bytes: usize,
}

impl Shared {
    /// All zeros, which is see-through. It takes no memory until it is written.
    pub fn new(bytes: usize) -> io::Result<Self> {
        let file = memfd_create("desk-buddy", MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING)?;
        ftruncate(&file, bytes as u64)?;
        // The other side can count on it: it will not be cut short while it is reading.
        fcntl_add_seals(&file, SealFlags::SHRINK | SealFlags::SEAL)?;
        let (how, kind) = (ProtFlags::READ | ProtFlags::WRITE, MapFlags::SHARED);
        // SAFETY: it asks for a new place in memory, so nothing that was there is lost.
        let start = unsafe { mmap(null_mut(), bytes, how, kind, &file, 0) }?;
        let start = NonNull::new(start.cast()).ok_or(io::ErrorKind::OutOfMemory)?;
        Ok(Self { file, start, bytes })
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn pixels(&mut self) -> &mut [u32] {
        // SAFETY: the memory is this long, lives as long as `self` and is reached only through it. The
        // compositor reads it as well, but it is never written while it is its turn.
        unsafe { std::slice::from_raw_parts_mut(self.start.as_ptr(), self.bytes / 4) }
    }
}

impl AsFd for Shared {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.file.as_fd()
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // SAFETY: it was mapped in `new`, and nobody uses it any more.
        let _ = unsafe { munmap(self.start.as_ptr().cast(), self.bytes) };
    }
}
