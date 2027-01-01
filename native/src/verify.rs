//! Embedded indexes contain a little-endian file length and one BLAKE3-256
//! digest per 128 KiB chunk. reference_indexes verifies their provenance
//! against the original SHA-256 pins. Every guard reads every chunk anew.
use super::*;
use rayon::prelude::*;
use std::{fs::File, sync::LazyLock};
static POOL: LazyLock<rayon::ThreadPool> = LazyLock::new(|| {
    rayon::ThreadPoolBuilder::new()
        .num_threads(if cfg!(windows) { 8 } else { 6 })
        .build()
        .unwrap()
});
#[cfg(test)]
const ASSEMBLY: &str = "aaf09f7000da65742bf7f26cccbb64d77dfdfcf829e373ce1f238598d111b1b3";
#[cfg(test)]
const METADATA: &str = "2eb1233fc429842679c84c427a8e64a2da27ab8ccd289af41f5ac58c96ff35bf";
const CHUNK: usize = 128 * 1024;
const IMAGE: &[u8] = include_bytes!("assembly.b3");
const META: &[u8] = include_bytes!("metadata.b3");

// DuplicateHandle shares a synchronous file position. ReOpenFile creates an
// independent file object while retaining the original file identity.
#[cfg(windows)]
fn reader(file: &File) -> Option<File> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use windows_sys::Win32::{Foundation::INVALID_HANDLE_VALUE, Storage::FileSystem::*};
    // SAFETY: file is borrowed throughout the call. A successful handle is
    // newly owned and transferred exactly once to File.
    unsafe {
        let handle = ReOpenFile(
            file.as_raw_handle(),
            FILE_GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            0,
        );
        (handle != INVALID_HANDLE_VALUE).then(|| File::from_raw_handle(handle))
    }
}

fn check_file(path: &Path, index: &[u8], message: &str) -> Result<()> {
    let f = File::open(path).with_context(|| path.display().to_string())?;
    let stat = f.metadata()?;
    let length = u64::from_le_bytes(index.get(..8).context("Missing index header")?.try_into()?);
    ensure!(stat.is_file() && stat.len() == length, "{message}");
    ensure!(
        index.len() - 8 == length.div_ceil(CHUNK as u64) as usize * 32,
        "Invalid index length"
    );
    // Batch positional reads on Windows while checking each original digest.
    const BATCH: usize = if cfg!(windows) { 2 } else { 1 };
    thread_local! {static SCRATCH:std::cell::RefCell<Vec<u8>>=std::cell::RefCell::new(vec![0;CHUNK * BATCH]);}
    #[cfg(windows)]
    let readers: Vec<_> = (1..rayon::current_num_threads().min(8))
        .map(|_| reader(&f))
        .collect();
    index[8..]
        .par_chunks(32 * BATCH)
        .enumerate()
        .try_for_each(|(i, expected)| {
            SCRATCH.with_borrow_mut(|buf| -> Result<()> {
                let offset = (i * CHUNK * BATCH) as u64;
                let n = (length - offset).min((CHUNK * BATCH) as u64) as usize;
                let data = &mut buf[..n];
                #[cfg(unix)]
                std::os::unix::fs::FileExt::read_exact_at(&f, data, offset)?;
                #[cfg(windows)]
                let handle = rayon::current_thread_index()
                    .and_then(|i| readers.get(i))
                    .and_then(Option::as_ref)
                    .unwrap_or(&f);
                #[cfg(windows)]
                ensure!(
                    std::os::windows::fs::FileExt::seek_read(handle, data, offset)? == data.len(),
                    "{message}"
                );
                for (chunk, digest) in data.chunks(CHUNK).zip(expected.chunks_exact(32)) {
                    ensure!(blake3::hash(chunk).as_bytes() == digest, "{message}");
                }
                Ok(())
            })
        })?;
    let after = f.metadata()?;
    ensure!(
        stat.len() == after.len() && stat.modified()? == after.modified()?,
        "{message}"
    );
    Ok(())
}

fn process(game: &Path) -> Result<()> {
    ensure!(
        !game.as_os_str().is_empty() && game.join("ChainedBeasts.exe").is_file(),
        "Choose the game folder in Settings."
    );
    #[cfg(target_os = "linux")]
    for item in fs::read_dir("/proc")?.flatten() {
        if item
            .file_name()
            .as_encoded_bytes()
            .iter()
            .all(u8::is_ascii_digit)
            && fs::read_to_string(item.path().join("comm"))
                .is_ok_and(|s| s.to_lowercase().contains("chainedbeasts"))
        {
            bail!("Close Chained Beasts first.")
        }
    }
    #[cfg(windows)]
    ensure!(
        !running("ChainedBeasts.exe")?,
        "Close Chained Beasts first."
    );
    Ok(())
}

#[cfg(windows)]
fn running(name: &str) -> Result<bool> {
    if let Some(found) = running_nt(name) {
        return Ok(found);
    }
    running_toolhelp(name)
}

#[cfg(windows)]
fn running_nt(name: &str) -> Option<bool> {
    #[repr(C)]
    struct UnicodeString {
        length: u16,
        maximum_length: u16,
        buffer: *const u16,
    }
    #[repr(C)]
    struct SystemProcessHeader {
        next_entry_offset: u32,
        number_of_threads: u32,
        reserved1: [u8; 48],
        image_name: UnicodeString,
    }
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQuerySystemInformation(
            system_information_class: u32,
            system_information: *mut std::ffi::c_void,
            system_information_length: u32,
            return_length: *mut u32,
        ) -> i32;
    }
    const SYSTEM_PROCESS_INFORMATION: u32 = 5;
    const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC0000004u32 as i32;

    thread_local! {
        static BUF: std::cell::RefCell<Vec<u8>> = std::cell::RefCell::new(vec![0u8; 512 * 1024]);
    }
    let target = name.as_bytes();
    BUF.with_borrow_mut(|buf| {
        for _ in 0..4 {
            let mut needed = 0u32;
            let status = unsafe {
                NtQuerySystemInformation(
                    SYSTEM_PROCESS_INFORMATION,
                    buf.as_mut_ptr().cast(),
                    buf.len() as u32,
                    &mut needed,
                )
            };
            if status == STATUS_INFO_LENGTH_MISMATCH {
                let next = (needed as usize).max(buf.len() * 2) + 64 * 1024;
                buf.resize(next, 0);
                continue;
            }
            if status < 0 {
                return None;
            }
            let mut offset = 0usize;
            while offset + size_of::<SystemProcessHeader>() <= buf.len() {
                // SAFETY: SystemProcessInformation entries are aligned and within `buf`.
                let hdr = unsafe { &*(buf.as_ptr().add(offset) as *const SystemProcessHeader) };
                let chars = (hdr.image_name.length / 2) as usize;
                if chars == target.len() && !hdr.image_name.buffer.is_null() {
                    let slice = unsafe { std::slice::from_raw_parts(hdr.image_name.buffer, chars) };
                    if slice
                        .iter()
                        .zip(target)
                        .all(|(&w, &b)| w < 128 && (w as u8).eq_ignore_ascii_case(&b))
                    {
                        return Some(true);
                    }
                }
                if hdr.next_entry_offset == 0 {
                    break;
                }
                offset = offset.checked_add(hdr.next_entry_offset as usize)?;
            }
            return Some(false);
        }
        None
    })
}

#[cfg(windows)]
fn running_toolhelp(name: &str) -> Result<bool> {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows_sys::Win32::{
        Foundation::{ERROR_NO_MORE_FILES, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::*,
    };
    // The snapshot belongs to this call. Keep it alive throughout enumeration,
    // including early returns on a match or an unexpected Win32 error.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error().into());
        }
        let _owner = OwnedHandle::from_raw_handle(snapshot);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snapshot, &mut entry) == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        loop {
            let exe = entry
                .szExeFile
                .split(|&c| c == 0)
                .next()
                .unwrap_or_default();
            if String::from_utf16_lossy(exe).eq_ignore_ascii_case(name) {
                return Ok(true);
            }
            if Process32NextW(snapshot, &mut entry) == 0 {
                let err = std::io::Error::last_os_error();
                if err.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) {
                    return Ok(false);
                }
                return Err(err.into());
            }
        }
    }
}

#[cfg(windows)]
#[test]
fn finds_running_executable() -> Result<()> {
    let exe = std::env::current_exe()?;
    let name = exe.file_name().unwrap().to_string_lossy();
    assert!(running(&name.to_ascii_uppercase())?);
    assert!(!running(&format!("{}.exe", uuid::Uuid::new_v4()))?);
    Ok(())
}
pub fn guard(game: &Path) -> Result<()> {
    ensure!(
        !game.as_os_str().is_empty() && game.join("ChainedBeasts.exe").is_file(),
        "Choose the game folder in Settings."
    );
    POOL.install(|| {
        let (assembly, (running, metadata)) = rayon::join(
            || {
                check_file(
                    &game.join("GameAssembly.dll"),
                    IMAGE,
                    "Requires Steam build 27542405.",
                )
            },
            || {
                rayon::join(
                    || process(game),
                    || {
                        check_file(
                            &game.join(
                                "ChainedBeasts_Data/il2cpp_data/Metadata/global-metadata.dat",
                            ),
                            META,
                            "Game metadata mismatch",
                        )
                    },
                )
            },
        );
        running?;
        assembly?;
        metadata
    })
}
#[test]
fn same_size_edit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test");
    let bytes = vec![42; 900001];
    let index = encode_index(&bytes);
    let verify = || check_file(&path, &index, "changed");
    fs::write(&path, &bytes).unwrap();
    verify().unwrap();
    verify().unwrap();
    let original = path.metadata().unwrap().modified().unwrap();
    let mut altered = bytes.clone();
    altered[777777] = 0;
    fs::write(&path, altered).unwrap();
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(original)
        .unwrap();
    assert!(verify().is_err());
    for n in [
        0,
        CHUNK - 1,
        CHUNK,
        2 * CHUNK - 1,
        2 * CHUNK,
        bytes.len() - 1,
    ] {
        let mut changed = bytes.clone();
        changed[n] ^= 1;
        fs::write(&path, changed).unwrap();
        assert!(verify().is_err());
    }
    fs::write(&path, &bytes[..bytes.len() - 1]).unwrap();
    assert!(verify().is_err());
    fs::write(&path, [bytes.as_slice(), b"x"].concat()).unwrap();
    assert!(verify().is_err());
    fs::write(&path, bytes).unwrap();
    verify().unwrap();
}

#[test]
#[ignore = "requires the supported Steam installation"]
fn reference_indexes() -> Result<()> {
    let game = detect();
    for (name, digest, index) in [
        ("GameAssembly.dll", ASSEMBLY, "assembly"),
        (
            "ChainedBeasts_Data/il2cpp_data/Metadata/global-metadata.dat",
            METADATA,
            "metadata",
        ),
    ] {
        let bytes = fs::read(game.join(name))?;
        ensure!(sha(&bytes) == digest, "Unsupported {name}");
        let encoded = encode_index(&bytes);
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("src/{index}.b3"));
        if std::env::var_os("BEAST_GENERATE_INDEX").is_some() {
            fs::write(&path, &encoded)?;
        }
        ensure!(fs::read(path)? == encoded, "Wrong index for {name}");
    }
    Ok(())
}
#[cfg(test)]
fn encode_index(bytes: &[u8]) -> Vec<u8> {
    let mut encoded = (bytes.len() as u64).to_le_bytes().to_vec();
    for data in bytes.chunks(CHUNK) {
        encoded.extend_from_slice(blake3::hash(data).as_bytes());
    }
    encoded
}

#[test]
fn shipped_indexes() {
    assert_eq!(
        sha(IMAGE),
        "e730e335419518c2bd90cc9dc4e0764bb47fdb3c7440f3a333cd75672130787d"
    );
    assert_eq!(
        sha(META),
        "a1a4ad5d19d65451ef710fb80cb618d7e8b2954f595fbcc188eeccb5c33fc623"
    );
}
