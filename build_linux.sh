#!/usr/bin/env bash
# Run from the project root with PySide6 Essentials and PyInstaller installed.
set -euo pipefail
work="$PWD/.build/linux"
app="$work/dist/BeastManager"
mkdir -p "$work" dist
export PYINSTALLER_CONFIG_DIR="$work/cache" TMPDIR="$work" PYTHONDONTWRITEBYTECODE=1
python bundle.py .
version=$(python version.py)
out="$PWD/dist/BeastManager-$version-Linux-x86_64.AppImage"
if ! test -f "$work/runtime"; then
    curl -fLsS https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64 -o "$work/runtime"
fi
echo "617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46  $work/runtime" | sha256sum -c
python -m PyInstaller --noconfirm --name BeastManager --add-data "$PWD/assets/beastmanager.ico:assets" \
    --distpath "$work/dist" --workpath "$work/build" --specpath "$work" "$PWD/manager.py"
cp loader.zip loader.sha256 README.md MODDING.md "$app/"
cp assets/beastmanager.png "$app/beastmanager.png"
cp assets/beastmanager.png "$app/.DirIcon"
cat > "$app/AppRun" <<'EOF'
#!/bin/sh
exec "$APPDIR/BeastManager" "$@"
EOF
chmod +x "$app/AppRun"
cat > "$app/beastmanager.desktop" <<'EOF'
[Desktop Entry]
Name=BeastManager
Exec=BeastManager
Type=Application
Icon=beastmanager
Categories=Game;Utility;
EOF
ldd "$app/_internal/PySide6/Qt/plugins/platforms/libqxcb.so" > "$work/deps.txt" || true
if grep 'not found' "$work/deps.txt"; then echo 'Install missing XCB dependencies' >&2; exit 1; fi
mksquashfs "$app" "$work/image" -noappend -all-root -no-progress -comp zstd
cat "$work/runtime" "$work/image" > "$out.tmp"
chmod +x "$out.tmp"
mv "$out.tmp" "$out"
(cd dist && sha256sum "$(basename "$out")" > "$(basename "$out").sha256")
