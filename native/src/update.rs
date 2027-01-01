//! Stage official releases on the destination volume. Keep the previous
//! application until the replacement has constructed a window.
use super::*;
#[cfg(windows)]
use api::VERSION;
use std::sync::atomic::{AtomicI32, Ordering};
use std::{
    process::{Child, Command},
    time::Duration,
};
static PROGRESS: AtomicI32 = AtomicI32::new(-1);
#[unsafe(no_mangle)]
extern "C" fn update_progress() -> i32 {
    PROGRESS.load(Ordering::Relaxed)
}
fn image() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    if let Some(p) = std::env::var_os("APPIMAGE") {
        return Some(PathBuf::from(p));
    }
    None
}
fn validate_stage(root: &Path, name: &str) -> Result<PathBuf> {
    ensure!(
        Regex::new(r"^\.beast-update-[0-9a-f]{32}$")?.is_match(name),
        "Invalid update directory"
    );
    let stage = root.join(name);
    ensure!(
        !stage.is_symlink()
            && stage.is_dir()
            && stage.canonicalize()?.parent() == Some(root.canonicalize()?.as_path()),
        "Invalid update directory"
    );
    Ok(stage)
}
fn prepare(res: &Path, v: &str) -> Result<V> {
    PROGRESS.store(-1, Ordering::Relaxed);
    let app = image();
    ensure!(
        cfg!(windows) || app.is_some(),
        "In-app updates require the Windows build or Linux AppImage. Update source builds with Git."
    );
    let latest = network::manager_release()?.context("Already up to date")?;
    ensure!(
        latest["tag"] == format!("v{v}") && latest["version"] == v,
        "The release changed. Check for updates again."
    );
    let asset = &latest["asset"];
    let digest = txt(&asset["digest"]);
    ensure!(
        Regex::new("^sha256:[0-9a-f]{64}$")?.is_match(digest),
        "Missing GitHub checksum"
    );
    let size = asset["size"].as_u64().unwrap_or_default();
    ensure!(
        (1..=300_000_000).contains(&size),
        "Unexpected download size"
    );
    let url = format!(
        "https://github.com/muhammad-sarosh/BeastManager/releases/download/v{v}/{}",
        txt(&asset["name"])
    );
    let bytes = network::download(
        &url,
        size,
        false,
        false,
        Some(|n| PROGRESS.store(i32::from(n), Ordering::Relaxed)),
    )?;
    ensure!(
        bytes.len() as u64 == size && format!("sha256:{}", sha(&bytes)) == digest,
        "Update checksum failed"
    );
    PROGRESS.store(101, Ordering::Relaxed);
    let name = format!(".beast-update-{}", uuid::Uuid::new_v4().simple());
    let stage = app
        .as_deref()
        .and_then(Path::parent)
        .unwrap_or(res)
        .join(&name);
    fs::create_dir(&stage)?;
    let result = (|| -> Result<V> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let path = stage.join("download");
            atomic(&path, &bytes)?;
            fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
        }
        #[cfg(windows)]
        unpack_windows(&stage, v, &bytes)?;
        Ok(json!({"name":name,"version":v,"digest":digest}))
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(stage);
    }
    result
}
fn wait_ready(mut child: Child, stage: &Path, seconds: u32) -> Result<()> {
    for _ in 0..seconds * 10 {
        if stage.join("ready").is_file() {
            return Ok(());
        }
        if child.try_wait()?.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
    bail!("New version failed to start. Restoring previous files.")
}
#[cfg(unix)]
fn install_image(app: &Path, stage: &Path, digest: &str) -> Result<()> {
    let backup = stage.join("previous.AppImage");
    let package = stage.join("download");
    ensure!(
        !package.is_symlink() && format!("sha256:{}", sha(&fs::read(&package)?)) == digest,
        "Update checksum failed"
    );
    if fs::hard_link(app, &backup).is_err() {
        fs::copy(app, &backup)?;
    }
    fs::rename(&package, app)?;
    let r = (|| -> Result<()> {
        let child = Command::new(app)
            .arg("--appimage-extract-and-run")
            .arg("--image-updated")
            .arg(stage.file_name().unwrap())
            .env_remove("APPDIR")
            .env_remove("APPIMAGE")
            .env_remove("LD_LIBRARY_PATH")
            .env_remove("QT_PLUGIN_PATH")
            .env_remove("QT_QPA_PLATFORM_PLUGIN_PATH")
            .env_remove("QML2_IMPORT_PATH")
            .spawn()?;
        wait_ready(child, stage, 45)
    })();
    if r.is_err() {
        fs::rename(&backup, app)?;
    }
    let _ = fs::remove_dir_all(stage);
    r
}

#[cfg(any(windows, test))]
const FILES: [&str; 7] = [
    "_internal",
    "assets/beastmanager.png",
    "assets/library.png",
    "README.md",
    "MODDING.md",
    "loader.zip",
    "loader.sha256",
];
#[cfg(any(windows, test))]
fn unpack_windows(stage: &Path, v: &str, raw: &[u8]) -> Result<()> {
    ensure!(VER.is_match(v), "Invalid release version");
    let folder = format!("BeastManager-{v}");
    let exe = format!("{folder}.exe");
    let mut z = archive(raw)?;
    let mut left = 800_000_000u64;
    for name in z.file_names().map(str::to_owned).collect::<Vec<_>>() {
        let n = name
            .strip_prefix(&format!("{folder}/"))
            .context("Invalid update path")?;
        safe(n)?;
        ensure!(
            n.starts_with("_internal/") || FILES[1..].contains(&n) || n == exe,
            "Unexpected update file"
        );
        let b = entry(&mut z, &name, left)?;
        left -= b.len() as u64;
        ensure!(left > 0, "Oversized update");
        atomic(&stage.join(&folder).join(n), &b)?;
    }
    for n in FILES[1..]
        .iter()
        .copied()
        .chain([exe.as_str(), "_internal/assets/beastmanager.ico"])
    {
        ensure!(stage.join(&folder).join(n).is_file(), "Incomplete update");
    }
    Ok(())
}

#[cfg(windows)]
fn finish(res: &Path, file: &str) -> Result<()> {
    let stage = res.parent().context("Invalid update folder")?;
    let target = stage.parent().context("Invalid installation location")?;
    validate_stage(target, stage.file_name().unwrap().to_str().unwrap_or(""))?;
    ensure!(
        res.file_name().unwrap() == format!("BeastManager-{VERSION}").as_str()
            && Regex::new(r"^BeastManager(?:-\d+\.\d+\.\d+)?\.exe$")?.is_match(file)
            && target.join(file).is_file(),
        "Invalid installation location"
    );
    let backup = stage.join("backup");
    fs::create_dir(&backup)?;
    let mut saved = vec![];
    let mut installed = vec![];
    let result = (|| -> Result<()> {
        for n in FILES.into_iter().chain([file]) {
            let dest = target.join(n);
            let old = backup.join(n);
            if dest.exists() {
                fs::create_dir_all(old.parent().unwrap())?;
                fs::rename(&dest, &old)?;
                saved.push((old, dest.clone()));
            }
            let src = if n == file {
                res.join(format!("BeastManager-{VERSION}.exe"))
            } else {
                res.join(n)
            };
            fs::create_dir_all(dest.parent().unwrap())?;
            installed.push(dest.clone());
            if n == "_internal" {
                copy_tree(&src, &dest)?;
            } else {
                fs::copy(src, &dest)?;
            }
        }
        unsafe extern "C" {
            fn unlock_update();
        }
        unsafe {
            unlock_update();
        }
        let child = Command::new(target.join("_internal").join("BeastManager.exe"))
            .env("BEAST_LAUNCHER", file)
            .current_dir(target)
            .arg("--updated")
            .arg(stage.file_name().unwrap())
            .spawn()?;
        wait_ready(child, stage, 30)
    })();
    if result.is_err() {
        for p in installed.into_iter().rev() {
            if p.is_dir() {
                fs::remove_dir_all(p)?;
            } else if p.exists() {
                fs::remove_file(p)?;
            }
        }
        for (old, dest) in saved.into_iter().rev() {
            fs::rename(old, dest)?;
        }
    }
    result
}
#[cfg(windows)]
fn copy_tree(src: &Path, dest: &Path) -> Result<()> {
    fs::create_dir(dest)?;
    for e in fs::read_dir(src)? {
        let e = e?;
        let path = dest.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_tree(&e.path(), &path)?;
        } else {
            fs::copy(e.path(), path)?;
        }
    }
    Ok(())
}
pub fn handle(q: &V, res: &Path) -> Result<V> {
    let app = image();
    let root = app.as_deref().and_then(Path::parent).unwrap_or(res);
    match txt(&q["op"]) {
        "prepare" => return prepare(res, txt(&q["version"])),
        "ready" => {
            let stage = validate_stage(root, txt(&q["stage"]))?;
            ensure!(
                if app.is_some() {
                    stage.join("previous.AppImage").is_file()
                } else {
                    stage.join("backup").is_dir()
                },
                "Invalid update backup"
            );
            atomic(&stage.join("ready"), b"")?;
            #[cfg(windows)]
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(2500));
                let _ = fs::remove_dir_all(stage);
            });
        }
        "install" => {
            let s = &q["stage"];
            let stage = validate_stage(root, txt(&s["name"]))?;
            #[cfg(unix)]
            install_image(
                app.as_deref().context("Missing AppImage")?,
                &stage,
                txt(&s["digest"]),
            )?;
            #[cfg(windows)]
            {
                let v = txt(&s["version"]);
                ensure!(VER.is_match(v), "Invalid version");
                let exe = stage.join(format!("BeastManager-{v}/BeastManager-{v}.exe"));
                Command::new(exe)
                    .arg("--finish-update")
                    .arg(std::env::var_os("BEAST_LAUNCHER").context("Missing executable name")?)
                    .spawn()?;
            }
        }
        #[cfg(windows)]
        "finish" => finish(res, txt(&q["file"]))?,
        _ => bail!("Unexpected update command"),
    }
    Ok(V::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_paths() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let bad = pack(
            vec![(
                "BeastManager-1.0.0/_internal/../../state.json".into(),
                vec![],
            )],
            true,
        )?;
        assert!(unpack_windows(tmp.path(), "1.0.0", &bad).is_err());
        Ok(())
    }
    #[cfg(windows)]
    #[test]
    fn failed_windows_update_restores_runtime() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let stage = root.join(format!(".beast-update-{}", uuid::Uuid::new_v4().simple()));
        let res = stage.join(format!("BeastManager-{VERSION}"));
        let launcher = "BeastManager.exe";
        atomic(&root.join(launcher), b"launcher")?;
        atomic(&root.join("_internal/old.dll"), b"original")?;
        atomic(&root.join("assets/beastmanager.png"), b"icon")?;
        atomic(&root.join("data/state.json"), b"state")?;
        atomic(&res.join("_internal/new.dll"), b"replacement")?;
        // The missing icon fails after the runtime has been replaced.
        assert!(finish(&res, launcher).is_err());
        assert!(stage.join("backup").is_dir());
        assert_eq!(fs::read(root.join("_internal/old.dll"))?, b"original");
        assert!(!root.join("_internal/new.dll").exists());
        assert_eq!(fs::read(root.join("assets/beastmanager.png"))?, b"icon");
        assert_eq!(fs::read(root.join(launcher))?, b"launcher");
        assert_eq!(fs::read(root.join("data/state.json"))?, b"state");
        Ok(())
    }
    #[cfg(unix)]
    #[test]
    fn failed_start() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let app = tmp.path().join("app");
        let stage = tmp.path().join("stage");
        fs::create_dir(&stage)?;
        fs::write(&app, b"original")?;
        fs::write(stage.join("download"), b"invalid")?;
        assert!(install_image(&app, &stage, &format!("sha256:{}", sha(b"invalid"))).is_err());
        assert_eq!(fs::read(app)?, b"original");
        Ok(())
    }
}
