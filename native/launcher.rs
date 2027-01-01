#![windows_subsystem = "windows"]
// Keep Qt DLLs in the existing _internal directory so portable updates can
// still replace the complete runtime in one operation.
fn main() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    let root = exe.parent().unwrap();
    std::process::Command::new(root.join("_internal/BeastManager.exe"))
        .args(std::env::args_os().skip(1))
        .env("BEAST_LAUNCHER", exe.file_name().unwrap())
        .current_dir(root)
        .spawn()?;
    Ok(())
}
