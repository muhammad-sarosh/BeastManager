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
    let parent = path.parent().context("Invalid path")?;
    fs::create_dir_all(parent)?;
    // A normal, exclusively created sibling avoids having to clear Windows
    // temporary attributes before the same-volume replacement.
    let tmp = parent.join(format!("{}.tmp", uuid::Uuid::new_v4().simple()));
    let mut file = fs::File::create_new(&tmp)?;
    let result = file.write_all(b);
    drop(file);
    if let Err(error) = result.and_then(|_| fs::rename(&tmp, path)) {
        let _ = fs::remove_file(tmp);
        return Err(error.into());
    }
    Ok(())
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
