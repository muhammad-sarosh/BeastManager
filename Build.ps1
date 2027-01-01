# Run in an x64 MSVC developer shell with QT_ROOT set to the Qt 6 SDK.
$ErrorActionPreference = 'Stop'
if (!$env:QT_ROOT) { throw 'Set QT_ROOT to the Qt MSVC installation directory.' }
if ((Get-FileHash loader.zip -Algorithm SHA256).Hash -ne (Get-Content loader.sha256 -Raw).Trim()) {
    throw 'Invalid loader archive'
}
$version = [regex]::Match((Get-Content version.py -Raw), "APP_VERSION = '(\d+\.\d+\.\d+)'").Groups[1].Value
if (!$version) { throw 'Invalid release version' }
$name = "BeastManager-$version"
if (Test-Path "dist/$name/data") { throw 'This build contains user data. Use a separate build directory.' }
$work = Join-Path "$PWD/.build" ([guid]::NewGuid().ToString('N'))
$root = "$work/$name"
$runtime = "$root/_internal"
New-Item -ItemType Directory -Force "$runtime/assets","$root/assets",'dist' | Out-Null
cargo build --release --locked
if ($LASTEXITCODE) { throw 'Native build failed' }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
Copy-Item "$target/release/BeastManager.exe" $runtime
& "$env:QT_ROOT/bin/windeployqt.exe" --release --no-translations "$runtime/BeastManager.exe"
if ($LASTEXITCODE) { throw 'Qt deployment failed' }
Copy-Item "$env:QT_ROOT/bin/../plugins/platforms/qoffscreen.dll" "$runtime/platforms/"
# Support standalone MSVC toolchains without a registered Visual Studio install.
if ($env:MSVC_REDIST_DIR) {
    foreach ($dll in 'msvcp140','msvcp140_1','msvcp140_2','vcruntime140','vcruntime140_1') {
        Copy-Item "$env:MSVC_REDIST_DIR/$dll.dll" $runtime
    }
}
'1 ICON "assets/beastmanager.ico"' | Set-Content -Encoding ascii "$work/icon.rc"
rc.exe /nologo "/fo$work/icon.res" "$work/icon.rc"
if ($LASTEXITCODE) { throw 'Icon build failed' }
rustc --edition 2024 native/launcher.rs -C "link-arg=$work/icon.res" -O -o "$work/$name.exe"
if ($LASTEXITCODE) { throw 'Launcher build failed' }
# rustc may emit a PDB next to the launcher. Only ship the executable.
Copy-Item "$work/$name.exe" "$root/"
$allowed = @("$name.exe",'assets/beastmanager.png','assets/library.png','loader.zip','loader.sha256','README.md','MODDING.md')
Copy-Item assets/beastmanager.ico "$runtime/assets/"
Copy-Item assets/beastmanager.png,assets/library.png "$root/assets/"
Copy-Item loader.zip,loader.sha256,README.md,MODDING.md "$root/"
$zip = "$PWD/dist/$name-Windows.zip"
Add-Type -AssemblyName System.IO.Compression,System.IO.Compression.FileSystem
$stream = [IO.Compression.ZipFile]::Open("$work/build.zip",[IO.Compression.ZipArchiveMode]::Create)
try {
    foreach ($file in Get-ChildItem -LiteralPath $root -File -Recurse) {
        $entry = $file.FullName.Substring($work.Length+1).Replace('\','/')
        $relative = $entry.Substring($name.Length+1)
        if (!$relative.StartsWith('_internal/') -and $relative -cnotin $allowed) {
            throw "Unexpected update file: $relative"
        }
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($stream,$file.FullName,$entry) | Out-Null
    }
} finally { $stream.Dispose() }
Move-Item "$work/build.zip" $zip -Force
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLowerInvariant()
"$hash  $name-Windows.zip" | Set-Content -Encoding ascii "$zip.sha256"
