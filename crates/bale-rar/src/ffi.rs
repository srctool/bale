// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! The calls into UnRAR, and nothing else.

use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use unrar_sys as sys;

use crate::{Error, Header, Kind};

// `unrar_sys` 0.5.8 uses advapi32 on Windows and does not link it (plans/M0-results.md).
#[cfg(windows)]
#[link(name = "advapi32")]
// SAFETY: declares no functions; it only asks the linker for the library.
unsafe extern "system" {}

const WIDE: usize = 1024;
/// Seconds between the Windows epoch (1601) and the Unix one.
const WINDOWS_EPOCH: u64 = 11_644_473_600;
const HOST_UNIX: u32 = 3;

/// `RARHeaderDataEx` of `dll.hpp`, which is packed to single bytes. `unrar_sys` 0.5.8 declares it
/// without that, so every field from the first pointer on is four bytes off on 64-bit systems.
/// Zeroed is a valid value: null pointers and zero sizes mean "not wanted".
#[repr(C, packed)]
struct RawHeader {
    archive_name: [u8; 1024],
    archive_name_w: [sys::WCHAR; 1024],
    file_name: [u8; 1024],
    file_name_w: [sys::WCHAR; 1024],
    flags: u32,
    pack_size: u32,
    pack_size_high: u32,
    unp_size: u32,
    unp_size_high: u32,
    host_os: u32,
    file_crc: u32,
    file_time: u32,
    unp_ver: u32,
    method: u32,
    file_attr: u32,
    comment_buffer: *mut u8,
    comment_buffer_size: u32,
    comment_size: u32,
    comment_state: u32,
    dict_size: u32,
    hash_type: u32,
    hash: [u8; 32],
    redir_type: u32,
    redir_name: *mut sys::WCHAR,
    redir_name_size: u32,
    dir_target: u32,
    mtime_low: u32,
    mtime_high: u32,
    ctime_and_atime: [u32; 4],
    archive_name_ex: *mut sys::WCHAR,
    archive_name_ex_size: u32,
    file_name_ex: *mut sys::WCHAR,
    file_name_ex_size: u32,
    reserved: [u32; 982],
}

type Sink<'a> = &'a mut dyn FnMut(&[u8]) -> bool;

/// What the callback fills in while UnRAR runs.
#[derive(Default)]
struct State<'a> {
    sink: Option<Sink<'a>>,
    volumes: Vec<PathBuf>,
    missing: Option<String>,
}

pub(crate) struct Archive {
    handle: *const sys::Handle,
    flags: u32,
    volumes: Vec<PathBuf>,
}

impl Drop for Archive {
    fn drop(&mut self) {
        // SAFETY: the handle came from a successful open and is closed only here.
        unsafe { sys::RARCloseArchive(self.handle) };
    }
}

impl Archive {
    pub(crate) fn open(path: &Path, password: Option<&str>, unpack: bool) -> Result<Self, Error> {
        #[cfg(any(target_os = "linux", target_os = "netbsd"))]
        let name = {
            use std::os::unix::ffi::OsStrExt;
            CString::new(path.as_os_str().as_bytes()).map_err(|_| Error::Open)?
        };
        #[cfg(windows)]
        let name: Vec<sys::WCHAR> = {
            use std::os::windows::ffi::OsStrExt;
            path.as_os_str().encode_wide().chain([0]).collect()
        };
        #[cfg(not(any(windows, target_os = "linux", target_os = "netbsd")))]
        let name: Vec<sys::WCHAR> = path
            .to_str()
            .ok_or(Error::Open)?
            .chars()
            .map(|c| c as sys::WCHAR)
            .chain([0])
            .collect();
        let password = password
            .map(|p| CString::new(p).map_err(|_| Error::Password))
            .transpose()?;

        let mode = if unpack {
            sys::RAR_OM_EXTRACT
        } else {
            sys::RAR_OM_LIST
        };
        let mut data = sys::OpenArchiveDataEx::new(name.as_ptr().cast(), mode);
        // SAFETY: `data` and the name it points to outlive the call.
        let handle = unsafe { sys::RAROpenArchiveEx(&raw const data) };
        // `open_result` is written by the library through the pointer.
        let result = std::hint::black_box(&mut data).open_result as i32;
        if handle.is_null() {
            return Err(error(result));
        }
        let archive = Self {
            handle,
            flags: data.flags,
            volumes: Vec::new(),
        };
        if result != sys::ERAR_SUCCESS {
            return Err(error(result));
        }
        if let Some(password) = password {
            // SAFETY: a live handle and a nul-terminated string, which UnRAR copies.
            unsafe { sys::RARSetPassword(handle, password.as_ptr()) };
        }
        Ok(archive)
    }

    pub(crate) fn is_later_volume(&self) -> bool {
        self.flags & sys::ROADF_VOLUME != 0 && self.flags & sys::ROADF_FIRSTVOLUME == 0
    }

    pub(crate) fn later_volumes(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.volumes)
    }

    /// Runs one library call with the callback pointing at `state`.
    fn with_state(
        &mut self,
        state: &mut State<'_>,
        call: impl FnOnce() -> i32,
    ) -> Result<i32, Error> {
        // SAFETY: `state` outlives `call`, and the callback is removed before it goes away.
        unsafe {
            sys::RARSetCallback(
                self.handle,
                Some(callback),
                std::ptr::from_mut(state) as sys::LPARAM,
            );
        }
        let result = call();
        // SAFETY: a live handle.
        unsafe { sys::RARSetCallback(self.handle, None, 0) };
        self.volumes.append(&mut state.volumes);
        match state.missing.take() {
            Some(name) => Err(Error::VolumeMissing(name)),
            None => Ok(result),
        }
    }

    pub(crate) fn next_header(&mut self) -> Result<Option<Header>, Error> {
        let mut target = [0 as sys::WCHAR; WIDE];
        // SAFETY: every field of `RawHeader` is valid when zeroed.
        let mut raw: Box<RawHeader> = unsafe { Box::new(std::mem::zeroed()) };
        raw.redir_name = target.as_mut_ptr();
        raw.redir_name_size = WIDE as u32;
        let handle = self.handle;
        let pointer = &raw mut *raw;
        let result = self.with_state(&mut State::default(), || {
            // SAFETY: a live handle, a header laid out as the library expects, and a name buffer
            // that lives until the call returns.
            unsafe { sys::RARReadHeaderEx(handle, pointer.cast()) }
        })?;
        match result {
            sys::ERAR_SUCCESS => Ok(Some(header(&raw, &target))),
            sys::ERAR_END_ARCHIVE => Ok(None),
            code => Err(error(code)),
        }
    }

    pub(crate) fn skip(&mut self) -> Result<(), Error> {
        self.process(sys::RAR_SKIP, &mut State::default())
    }

    /// Unpacks the entry just read into `sink`, which returns `false` to stop.
    pub(crate) fn unpack(&mut self, sink: &mut dyn FnMut(&[u8]) -> bool) -> Result<(), Error> {
        let mut state = State {
            sink: Some(sink),
            ..State::default()
        };
        self.process(sys::RAR_TEST, &mut state)
    }

    fn process(&mut self, operation: i32, state: &mut State<'_>) -> Result<(), Error> {
        let handle = self.handle;
        let result = self.with_state(state, || {
            // SAFETY: a live handle; no destination, because nothing is ever written to disk.
            unsafe { sys::RARProcessFile(handle, operation, std::ptr::null(), std::ptr::null()) }
        })?;
        match result {
            sys::ERAR_SUCCESS => Ok(()),
            code => Err(error(code)),
        }
    }
}

extern "C" fn callback(
    message: sys::UINT,
    state: sys::LPARAM,
    first: sys::LPARAM,
    second: sys::LPARAM,
) -> i32 {
    // SAFETY: `with_state` passed a `State` that is alive and unused elsewhere during the call.
    let Some(state) = (unsafe { (state as *mut State<'_>).as_mut() }) else {
        return -1;
    };
    match message {
        sys::UCM_PROCESSDATA => {
            let Some(sink) = state.sink.as_mut() else {
                return 0;
            };
            // SAFETY: UnRAR passes a buffer of `second` bytes, valid until the callback returns.
            let chunk = unsafe { std::slice::from_raw_parts(first as *const u8, second as usize) };
            if sink(chunk) { 0 } else { -1 }
        }
        sys::UCM_CHANGEVOLUMEW => {
            // SAFETY: a nul-terminated name in UnRAR's own buffer of at least 2048 characters.
            let name = unsafe { wide(first as *const sys::WCHAR, 2048) };
            let path = PathBuf::from(name);
            if second == sys::RAR_VOL_ASK {
                state.missing = path.file_name().map(|n| n.to_string_lossy().into_owned());
                return -1;
            }
            state.volumes.push(path);
            1
        }
        // No password was set; asking again would loop.
        sys::UCM_NEEDPASSWORD | sys::UCM_NEEDPASSWORDW => -1,
        _ => 0,
    }
}

/// # Safety
/// `pointer` must be readable up to a nul or `max` characters.
unsafe fn wide(pointer: *const sys::WCHAR, max: usize) -> String {
    let mut length = 0;
    // SAFETY: the caller's contract.
    while length < max && unsafe { *pointer.add(length) } != 0 {
        length += 1;
    }
    // SAFETY: `length` characters were just read.
    let units = unsafe { std::slice::from_raw_parts(pointer, length) };
    text(units)
}

#[cfg(windows)]
fn text(units: &[sys::WCHAR]) -> String {
    String::from_utf16_lossy(units)
}

#[cfg(not(windows))]
fn text(units: &[sys::WCHAR]) -> String {
    units
        .iter()
        .map(|&c| char::from_u32(c as u32).unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

fn terminated(units: &[sys::WCHAR]) -> String {
    let end = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    text(&units[..end])
}

fn header(raw: &RawHeader, target: &[sys::WCHAR]) -> Header {
    let join = |low: u32, high: u32| u64::from(high) << 32 | u64::from(low);
    // Copied out: a packed field cannot be borrowed.
    let name = raw.file_name_w;
    let name = terminated(&name);
    #[cfg(windows)]
    let name = name.replace('\\', "/");

    let unix = raw.host_os == HOST_UNIX;
    let unix_link = unix && raw.file_attr & 0o170_000 == 0o120_000;
    // Redirection types: 1 to 3 are symlinks and junctions, 4 a hard link, 5 a file copy.
    let kind = match raw.redir_type {
        1..=3 => Kind::Symlink,
        0 if unix_link => Kind::Symlink,
        0 if raw.flags & sys::RHDF_DIRECTORY != 0 => Kind::Dir,
        0 => Kind::File,
        _ => Kind::Other,
    };
    let stored = terminated(target);

    let ticks = join(raw.mtime_low, raw.mtime_high);
    let modified = (ticks / 10_000_000)
        .checked_sub(WINDOWS_EPOCH)
        .map(|secs| UNIX_EPOCH + Duration::new(secs, (ticks % 10_000_000) as u32 * 100));

    Header {
        name,
        kind,
        size: join(raw.unp_size, raw.unp_size_high),
        packed: join(raw.pack_size, raw.pack_size_high),
        modified,
        mode: unix.then_some(raw.file_attr),
        encrypted: raw.flags & sys::RHDF_ENCRYPTED != 0,
        target: (kind == Kind::Symlink && !stored.is_empty()).then_some(stored),
    }
}

fn error(code: i32) -> Error {
    match code {
        sys::ERAR_MISSING_PASSWORD | sys::ERAR_BAD_PASSWORD => Error::Password,
        sys::ERAR_BAD_DATA => Error::Damaged("a checksum does not match"),
        sys::ERAR_BAD_ARCHIVE => Error::Damaged("not a whole RAR archive"),
        sys::ERAR_EREAD => Error::Damaged("the archive cannot be read to its end"),
        sys::ERAR_UNKNOWN_FORMAT | sys::ERAR_EREFERENCE => Error::Unsupported,
        sys::ERAR_EOPEN => Error::Open,
        sys::ERAR_NO_MEMORY => Error::Damaged("it needs more memory than there is"),
        _ => Error::Damaged("UnRAR could not read it"),
    }
}
