#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

use anyhow::{Context, Result, bail, ensure};
use regex::Regex;
use serde_json::{Map, Value as V, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    sync::LazyLock,
};
mod verify;

fn sha(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}
fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(64);
    for b in bytes {
        write!(&mut out, "{b:02x}").unwrap();
    }
    out
}

mod api;
mod engine;
use engine::*;
fn locations() -> Result<(PathBuf, PathBuf)> {
    let exe = std::env::current_exe()?;
    let res = exe
        .parent()
        .context("Missing executable directory")?
        .to_owned();
    #[cfg(windows)]
    let res = if res.ends_with("_internal") {
        res.parent().context("Missing install folder")?.to_owned()
    } else {
        res
    };
    let root = if cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_some() {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or(
                std::env::home_dir()
                    .context("No home directory")?
                    .join(".local/share"),
            )
            .join("BeastManager")
    } else {
        res.clone()
    };
    Ok((root.join("data"), res))
}

unsafe extern "C" {
    fn run_ui(
        argc: i32,
        argv: *mut *mut std::ffi::c_char,
        style: *const std::ffi::c_char,
        root: *const std::ffi::c_char,
    ) -> i32;
}
fn main() -> Result<()> {
    use std::ffi::CString;
    let args = std::env::args()
        .map(CString::new)
        .collect::<Result<Vec<_>, _>>()?;
    let mut argv = args
        .iter()
        .map(|s| s.as_ptr().cast_mut())
        .collect::<Vec<_>>();
    argv.push(std::ptr::null_mut());
    let (base, _) = locations()?;
    let root = base.parent().context("Missing root")?;
    fs::create_dir_all(root)?;
    let style = CString::new(include_str!("../style.qss"))?;
    let root = CString::new(root.to_string_lossy().as_bytes())?;
    let code = unsafe {
        run_ui(
            args.len() as i32,
            argv.as_mut_ptr(),
            style.as_ptr(),
            root.as_ptr(),
        )
    };
    std::process::exit(code)
}

mod package;
use package::*;
fn txt(v: &V) -> &str {
    v.as_str().unwrap_or_default()
}
fn obj(v: &V) -> Result<&Map<String, V>> {
    v.as_object().context("Invalid data")
}
fn arr(v: &V) -> Result<&Vec<V>> {
    v.as_array().context("Invalid list")
}
#[cfg(windows)]
fn atomic(path: &Path, b: &[u8]) -> Result<()> {
    use std::{
        os::windows::{
            ffi::OsStrExt,
            io::{FromRawHandle, OwnedHandle},
        },
        sync::atomic::{AtomicU64, Ordering},
    };
    use windows_sys::Win32::{
        Foundation::{
            ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS, ERROR_INVALID_FUNCTION,
            ERROR_INVALID_PARAMETER, ERROR_NOT_SUPPORTED, ERROR_PATH_NOT_FOUND,
            INVALID_HANDLE_VALUE,
        },
        Storage::FileSystem::{
            CREATE_NEW, CreateFileW, DELETE, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_WRITE,
            FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FileDispositionInfo,
            FileRenameInfo, FileRenameInfoEx, MOVEFILE_REPLACE_EXISTING, MoveFileExW,
            SetFileInformationByHandle, WriteFile,
        },
    };
    const FILE_RENAME_FLAG_REPLACE_IF_EXISTS: u32 = 0x1;
    const FILE_RENAME_FLAG_POSIX_SEMANTICS: u32 = 0x2;

    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let target = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::path::absolute(path)?
    };
    let parent = target.parent().context("Invalid path")?;
    let pid = std::process::id();
    let mut created_parent = false;
    let (tmp, handle) = loop {
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp = parent.join(format!(".bm-{pid}-{seq:x}.tmp"));
        let wide: Vec<u16> = tmp.as_os_str().encode_wide().chain([0]).collect();
        // Open once with write + delete so NTFS replacement finishes on the same
        // handle without a second CreateFileW/CloseHandle round trip.
        let raw = unsafe {
            CreateFileW(
                wide.as_ptr(),
                FILE_GENERIC_WRITE | DELETE,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                CREATE_NEW,
                FILE_ATTRIBUTE_NORMAL,
                std::ptr::null_mut(),
            )
        };
        if raw != INVALID_HANDLE_VALUE {
            break (tmp, unsafe { OwnedHandle::from_raw_handle(raw) });
        }
        let err = std::io::Error::last_os_error();
        match err.raw_os_error().map(|e| e as u32) {
            Some(ERROR_PATH_NOT_FOUND) if !created_parent => {
                fs::create_dir_all(parent)?;
                created_parent = true;
            }
            Some(ERROR_FILE_EXISTS | ERROR_ALREADY_EXISTS) => continue,
            _ => return Err(err.into()),
        }
    };

    let cleanup = |handle: OwnedHandle, tmp: &Path| {
        let delete: u8 = 1;
        let ok = unsafe {
            use std::os::windows::io::AsRawHandle;
            SetFileInformationByHandle(
                handle.as_raw_handle(),
                FileDispositionInfo,
                (&delete as *const u8).cast(),
                1,
            )
        };
        drop(handle);
        if ok == 0 {
            let _ = fs::remove_file(tmp);
        }
    };

    let mut remaining = b;
    while !remaining.is_empty() {
        let chunk = remaining.len().min(u32::MAX as usize) as u32;
        let mut written = 0u32;
        let ok = unsafe {
            use std::os::windows::io::AsRawHandle;
            WriteFile(
                handle.as_raw_handle(),
                remaining.as_ptr(),
                chunk,
                &mut written,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            let err = std::io::Error::last_os_error();
            cleanup(handle, &tmp);
            return Err(err.into());
        }
        remaining = &remaining[written as usize..];
    }

    let dst: Vec<u16> = target.as_os_str().encode_wide().chain([0]).collect();
    let name_bytes = (dst.len() - 1) * 2;
    let total = 20 + name_bytes + 2;
    let mut info = vec![0u8; total];
    let flags = FILE_RENAME_FLAG_REPLACE_IF_EXISTS | FILE_RENAME_FLAG_POSIX_SEMANTICS;
    info[0..4].copy_from_slice(&flags.to_le_bytes());
    info[16..20].copy_from_slice(&(name_bytes as u32).to_le_bytes());
    let dst_bytes = unsafe { std::slice::from_raw_parts(dst.as_ptr().cast::<u8>(), name_bytes) };
    info[20..20 + name_bytes].copy_from_slice(dst_bytes);

    let ok = unsafe {
        use std::os::windows::io::AsRawHandle;
        SetFileInformationByHandle(
            handle.as_raw_handle(),
            FileRenameInfoEx,
            info.as_ptr().cast(),
            total as u32,
        )
    };
    if ok != 0 {
        return Ok(());
    }
    let err = std::io::Error::last_os_error();
    if matches!(
        err.raw_os_error().map(|e| e as u32),
        Some(ERROR_INVALID_PARAMETER | ERROR_NOT_SUPPORTED | ERROR_INVALID_FUNCTION)
    ) {
        // Non-NTFS volumes (FAT32/exFAT/SMB) may reject POSIX rename flags.
        info[0..4].copy_from_slice(&1u32.to_le_bytes());
        let ok = unsafe {
            use std::os::windows::io::AsRawHandle;
            SetFileInformationByHandle(
                handle.as_raw_handle(),
                FileRenameInfo,
                info.as_ptr().cast(),
                total as u32,
            )
        };
        if ok != 0 {
            return Ok(());
        }
        drop(handle);
        let src: Vec<u16> = tmp.as_os_str().encode_wide().chain([0]).collect();
        if unsafe { MoveFileExW(src.as_ptr(), dst.as_ptr(), MOVEFILE_REPLACE_EXISTING) } != 0 {
            return Ok(());
        }
        let move_err = std::io::Error::last_os_error();
        let _ = fs::remove_file(&tmp);
        return Err(move_err.into());
    }
    cleanup(handle, &tmp);
    Err(err.into())
}

#[cfg(not(windows))]
fn atomic(path: &Path, b: &[u8]) -> Result<()> {
    let parent = path.parent().context("Invalid path")?;
    fs::create_dir_all(parent)?;
    let options = tempfile::Builder::new();
    #[cfg(unix)]
    let options = {
        let mut options = options;
        use std::os::unix::fs::PermissionsExt;
        options.permissions(fs::Permissions::from_mode(0o666));
        options
    };
    let mut t = options.tempfile_in(parent)?;
    t.write_all(b)?;
    t.persist(path).map_err(|e| e.error)?;
    Ok(())
}
mod config;
mod network;
mod sharing;
#[cfg(test)]
mod tests;
mod update;
