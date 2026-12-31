// shutterdev-raw-helper - reads camera RAW files for other programs.
// Copyright (C) 2026 ShutterDev
//
// This program is free software; you can redistribute it and/or modify it
// under the terms of the GNU Lesser General Public License as published by
// the Free Software Foundation, version 2.1 only. See the file LICENSE.

//! Shared memory for big answers (INTERFACE.md, part "Transfer"), and the
//! few other Windows calls the helper needs. Plain declarations of
//! kernel32 functions, no package.
//!
//! The helper makes a named, page-file backed section of exactly the
//! payload's size (`Local\shutterdev-raw-helper-<pid>-<n>`), copies the
//! payload into it, closes its own view and keeps only the section's
//! handle until the asker sends `release` (or the helper ends).

/// A section waiting for the asker's `release`.
pub struct Section {
    #[cfg(windows)]
    handle: isize,
}

// The handle is only a number the kernel owns; it may move between threads.
unsafe impl Send for Section {}

#[cfg(windows)]
mod sys {
    #[link(name = "kernel32")]
    extern "system" {
        pub fn CreateFileMappingW(file: isize, attributes: *const core::ffi::c_void, protect: u32, size_high: u32, size_low: u32, name: *const u16) -> isize;
        pub fn MapViewOfFile(mapping: isize, access: u32, offset_high: u32, offset_low: u32, bytes: usize) -> *mut core::ffi::c_void;
        pub fn UnmapViewOfFile(address: *const core::ffi::c_void) -> i32;
        pub fn CloseHandle(handle: isize) -> i32;
        pub fn GetLastError() -> u32;
        pub fn SetErrorMode(mode: u32) -> u32;
        pub fn GetStdHandle(which: u32) -> isize;
        pub fn GetFileType(file: isize) -> u32;
    }
    pub const PAGE_READWRITE: u32 = 0x04;
    pub const FILE_MAP_WRITE: u32 = 0x0002;
    pub const ERROR_ALREADY_EXISTS: u32 = 183;
}

#[cfg(windows)]
impl Section {
    /// A new section named `name` holding a copy of `bytes` (not empty).
    pub fn create(name: &str, bytes: &[u8]) -> Result<Section, String> {
        if bytes.is_empty() {
            return Err("an empty payload goes through the pipe".to_string());
        }
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let size = bytes.len() as u64;
        // SAFETY: plain Win32 calls; the view is written only within its
        // size and unmapped before return; the handle is kept in `Section`.
        unsafe {
            let handle = sys::CreateFileMappingW(-1, std::ptr::null(), sys::PAGE_READWRITE, (size >> 32) as u32, size as u32, wide.as_ptr());
            if handle == 0 {
                return Err(format!("no shared memory of {size} bytes (Windows error {})", sys::GetLastError()));
            }
            if sys::GetLastError() == sys::ERROR_ALREADY_EXISTS {
                sys::CloseHandle(handle);
                return Err(format!("the shared memory {name} exists already"));
            }
            let view = sys::MapViewOfFile(handle, sys::FILE_MAP_WRITE, 0, 0, bytes.len());
            if view.is_null() {
                let e = sys::GetLastError();
                sys::CloseHandle(handle);
                return Err(format!("the shared memory could not be mapped (Windows error {e})"));
            }
            copy_in_parallel(bytes, view as *mut u8);
            sys::UnmapViewOfFile(view);
            Ok(Section { handle })
        }
    }
}

/// Copy `bytes` to `to` on several threads: the new section's pages are
/// made (and zeroed by Windows) as they are first written, which one
/// thread does at a fraction of the speed of several (measured in row H39:
/// a 393 MB picture).
#[cfg(windows)]
fn copy_in_parallel(bytes: &[u8], to: *mut u8) {
    const PIECE: usize = 1 << 16;
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 8);
    let share = bytes.len().div_ceil(threads).div_ceil(PIECE) * PIECE;
    if threads == 1 || share >= bytes.len() {
        // SAFETY: `to` maps at least `bytes.len()` writable bytes.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len()) };
        return;
    }
    let to = to as usize;
    std::thread::scope(|s| {
        for (k, part) in bytes.chunks(share).enumerate() {
            s.spawn(move || {
                // SAFETY: every thread writes its own, separate range of the
                // mapped view, which holds `bytes.len()` bytes.
                unsafe { std::ptr::copy_nonoverlapping(part.as_ptr(), (to as *mut u8).add(k * share), part.len()) };
            });
        }
    });
}

#[cfg(windows)]
impl Drop for Section {
    fn drop(&mut self) {
        // SAFETY: the handle was made by CreateFileMappingW and is closed once.
        unsafe {
            sys::CloseHandle(self.handle);
        }
    }
}

#[cfg(not(windows))]
impl Section {
    /// Shared memory is offered on Windows only.
    pub fn create(_name: &str, _bytes: &[u8]) -> Result<Section, String> {
        Err("shared memory is offered on Windows only; ask for transfer=pipe".to_string())
    }
}

/// Whether shared memory is offered here.
pub const SHM_OFFERED: bool = cfg!(windows);

/// No Windows error box for this process: a crash or a missing drive is an
/// ordinary end, never a box the user must click (Memora REL-15).
pub fn quiet_error_boxes() {
    #[cfg(windows)]
    // SAFETY: SetErrorMode only changes this process's error mode.
    unsafe {
        // SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX
        sys::SetErrorMode(0x0001 | 0x0002);
    }
}

/// Whether the helper's input is a console window (it was started by hand,
/// not by a program).
pub fn input_is_console() -> bool {
    #[cfg(windows)]
    // SAFETY: plain Win32 calls on this process's own standard handle.
    unsafe {
        // STD_INPUT_HANDLE = -10 as u32; FILE_TYPE_CHAR = 2
        let h = sys::GetStdHandle((-10i32) as u32);
        h != 0 && h != -1 && sys::GetFileType(h) == 2
    }
    #[cfg(not(windows))]
    {
        false
    }
}
