$ErrorActionPreference='Stop'
$env:TEMP="$PWD\.build"
$env:TMP=$env:TEMP
$env:PYINSTALLER_CONFIG_DIR=$env:TEMP
$env:PYTHONDONTWRITEBYTECODE='1'
if (!(Test-Path .build)) { New-Item -ItemType Directory .build }
$py='.build/venv/Scripts/python.exe'
if (!(Test-Path $py)) {
    python -m venv .build/venv
    & $py -m pip install --no-cache-dir PySide6-Essentials==6.12.1 pyinstaller==6.22.3
}
$version = & $py version.py
if ($LASTEXITCODE -or $version -notmatch '^\d+\.\d+\.\d+$') { throw 'Invalid release version' }
$name="BeastManager-$version"
if (Test-Path "dist/$name/data") { throw 'This build contains user data. Use a separate build directory.' }
& $py bundle.py .
if ($LASTEXITCODE) {throw 'Bundle failed'}
& $py -m PyInstaller --noconfirm --windowed --icon assets/beastmanager.ico --add-data "assets/beastmanager.ico:assets" --name "$name" --workpath .build/work --specpath . manager.py
if ($LASTEXITCODE) {throw 'Build failed'}
Copy-Item loader.zip,loader.sha256,README.md,MODDING.md dist/$name/
New-Item -ItemType Directory -Force dist/$name/assets | Out-Null
Copy-Item assets/beastmanager.png,assets/library.png dist/$name/assets/
& $py package_release.py
if ($LASTEXITCODE) {throw "Package verification failed"}
