$ErrorActionPreference='Stop'
$env:TEMP="$PWD\.build"
$env:TMP=$env:TEMP
$env:PYINSTALLER_CONFIG_DIR=$env:TEMP
$env:PYTHONDONTWRITEBYTECODE='1'
if (Test-Path dist/BeastManager-0.2.4/data) { throw 'Move the existing portable installation to a safe folder before rebuilding.' }
if (!(Test-Path .build)) { New-Item -ItemType Directory .build }
$py='.build/venv/Scripts/python.exe'
if (!(Test-Path $py)) {
    python -m venv .build/venv
    & $py -m pip install --no-cache-dir PySide6-Essentials==6.12.1 pyinstaller==6.22.3
}
& $py bundle.py .
if ($LASTEXITCODE) {throw 'Bundle failed'}
& $py -m PyInstaller --noconfirm --windowed --icon assets/beastmanager.ico --add-data "assets/beastmanager.ico:assets" --name BeastManager-0.2.4 --workpath .build/work --specpath . manager.py
if ($LASTEXITCODE) {throw 'Build failed'}
Copy-Item loader.zip,loader.sha256,README.md,MODDING.md dist/BeastManager-0.2.4/
New-Item -ItemType Directory -Force dist/BeastManager-0.2.4/assets | Out-Null
Copy-Item assets/beastmanager.png,assets/library.png dist/BeastManager-0.2.4/assets/
