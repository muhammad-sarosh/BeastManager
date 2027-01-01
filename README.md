# BeastManager for Chained Beasts

[Download BeastManager for Windows or Linux](https://github.com/muhammad-sarosh/BeastManager/releases/latest) and check the release notes for the supported Chained Beasts build and bundled BepInEx loader.

![BeastManager Library with Loadout Presets and Couch Online enabled](assets/library.png)

**Linux (x86-64)** — Download the AppImage from the release, save it in a writable folder and enable **Allow executing file as program** in its properties (or run `chmod +x BeastManager-*-Linux-x86_64.AppImage`). Open the AppImage. The native Rust and Qt build runs without Python. Use a modern desktop distribution with glibc at least 2.39, such as Ubuntu 24.04. If FUSE is unavailable, run the AppImage with `--appimage-extract-and-run`.

Run the Windows game in Steam using Proton. Copy the launch option in **Settings → Steam Play / Proton** to the game's Steam properties under **General → Launch Options**.

```
WINEDLLOVERRIDES="winhttp.dll=n,b" %command%
```

The AppImage keeps profiles and mod storage in `~/.local/share/BeastManager/data` (or under `$XDG_DATA_HOME`). If Steam detection misses a library, select the folder containing `ChainedBeasts.exe` in Settings.

**Windows** — Extract the complete Windows ZIP to a writable folder outside the game directory. Run the BeastManager executable from that folder. Close the game before changing mods.

**Upgrading manually from an older build?** Close BeastManager, back up its `data` folder and copy that folder beside the new executable before launching it. Keep a backup outside the build directory if you build from source.

## First session

1. Confirm the detected installation in Settings. Choose the directory containing ChainedBeasts.exe if necessary.
2. Drop one or more ZIPs into Library or choose Import ZIP. Select multiple mod ZIPs together with Ctrl or Shift and review their destination before installing. A matching installed plugin can be adopted by importing its package. Unmanaged mods can still load even when the library is empty. On first install, accept the loader prompt if needed. Installation changes the game directory. Only install software you trust.
3. Use Library to toggle or remove plugins. Disabling retains their contents in local storage. Removal takes them out of all profiles. Configs and cached backups remain.
4. Launch modded or Play vanilla through Steam. Play vanilla sends --doorstop-enabled false to Steam for that launch only. Enabling a mod re-enables the loader for direct Steam launches. Other loaders are outside the manager's control.
5. Launch a plugin once to generate its settings, then close the game. Choose **Configure** in Library or **Edit** in Settings. Search by name or description, browse sections, adjust values and select **Save changes**. Use **Edit as text** for unsupported entries. Files without recognized settings open in text mode. Settings are shared across profiles. In-game preset data is separate.
6. Undo last change restores the previous managed files and profile state if the files still match. It does not back up game saves. Make independent save backups before trying gameplay mods.

## Importing a manually installed mod

If a new package conflicts with an unmanaged plugin, review the listed files. **Cancel** leaves them alone. **Back up and replace** verifies a ZIP of the originals in `data/backups` before installing the new files. Use **Settings → Undo last change** immediately after import to reverse it. The backup ZIP stays available after later changes. Files already tracked by BeastManager remain protected from unexpected external edits.

## Playing together

### Send a profile

1. Activate the profile you want to share. Choose **Profiles → Export**. **Include saved mod settings** starts on. Review the listed files for private values first. Turn it off to share only the mod list, versions and download details.
2. Download checks start automatically. Choose **Export JSON** for a lightweight profile. If a download is unavailable, you can include the missing mods in a ZIP instead.
3. Choose **Save local ZIP** at any time to include every active mod, including mods with working links. This works offline and does not wait for download checks. Only redistribute mods you have permission to share.

### Receive a profile

1. Close the game. Choose **Profiles → Import profile**, open the ZIP or JSON and review the suggested new name, versions and sources. Only accept trusted packages. Choose whether to apply any included settings.
2. BeastManager reuses matching installed mods, reads included packages directly and downloads the rest. If anything is unavailable, the pending profile lists missing items across restarts. Your current profile stays active. Use **Add ZIPs** to select the entire bundle or several individual mod ZIPs without extracting them. **Review & retry** checks remaining sources again.
3. When everything matches, BeastManager installs the mods and activates the profile. Installed versions and config files are shared across profiles. Applying settings replaces the listed files. **Undo last change** can restore the previous state while files still match. Game saves, in-game presets and unmanaged plugins are outside the share.

Drop the profile ZIP onto BeastManager or use **Import ZIP** for the same one-file workflow. No extraction is needed. For ordinary mod ZIPs or a mods-only bundle, select a matching pending profile, create a profile or add to an existing one. A direct bulk install keeps the other mods in the selected profile and activates it.

**Compare party** checks a friend's JSON for version differences on mods marked everyone. It does not check host requirements, configuration differences or the live lobby.

## Creating a mod

Read the [BeastManager mod author guide](MODDING.md) for a working package layout, manifest examples, multiplayer and dependency rules, update providers, and a release checklist.

## Scrolling and mod changes

Middle-click a scrollable panel and move vertically to scroll. Click again or press Escape to stop. You can also hold the middle button, move and release. The toggle and enabled count update immediately. If deployment fails, the previous state returns with an explanation.

## Managing updates

BeastManager checks for updates to itself and your installed mods at startup unless you turn this off in Settings. In the Windows build or Linux AppImage, choose **Update to** in the sidebar and confirm. BeastManager downloads the stable release from GitHub, verifies its SHA-256 checksum and restarts in place. The original executable name stays the same for shortcuts. Check the sidebar for the running version. **Check updates** also reports provider errors. Confirm downloads individually or use **Update all** for direct downloads. For local or Nexus mods, download the new ZIP and import it with the same mod ID. Updates apply across profiles.

## Development

The release executable runs Rust and Qt 6 Widgets. The C++ adapter in `native/ui.cpp` handles Qt widgets, painting, and platform dialogs. The Rust code in `native/src` owns the library, transaction log, archive handling, config parser, sharing, downloads, and updater. The Python app remains available for comparison. Both implementations use the original state, storage, backup, and undo formats. Close one before opening the other against the same data.

### Build

Use stable Rust, a C++17 compiler, and Qt 6 development packages for Widgets and SVG. Set `QT_ROOT` to the Qt SDK prefix when it is outside the system directories. Qt 6.12.1 was used for the render comparisons. The version comes from `version.py` at build time. The release executable and both packaging scripts run without a Python interpreter.

- Run `cargo build --release --locked` to build the executable. For an unpackaged development run, put the loader pair and the `assets` directory beside the executable in `target/release`. It stores data next to the executable. Run `target/release/BeastManager --preview` for hidden renders of the three pages.
- For packaging, supply `loader.zip` and `loader.sha256` at the repository root. The existing `python bundle.py . path-to-standalone.zip` utility can prepare these from a trusted standalone ZIP containing a Payload directory.
- On x86-64 Linux, run `bash build_linux.sh` with curl, pkg-config, qtpaths6, squashfs-tools, and the Qt XCB dependencies installed. To select a matching runtime distribution, set `QT_LIB_DIR` and `QT_PLUGIN_DIR`. The script verifies the pinned AppImage runtime before packaging.
- On Windows, use an x64 MSVC developer shell with the Windows SDK and set `QT_ROOT` to the Qt MSVC installation. Run `./Build.ps1`. A small Rust launcher keeps the Qt runtime in `_internal` for compatibility with portable updates.

Both release scripts write an artifact and SHA-256 checksum under `dist`.

### Verification

- `cargo test --release --locked` runs the isolated tests. With the game installed and closed, the trusted loader pair in place, and Python available, run `cargo test --release --locked -- --include-ignored --test-threads=1` for deployment, rollback, and two-way profile exchange. The game checks use copies of the assembly and metadata in disposable directories.
- On Linux, install PySide6 Essentials matching the Qt version used for the build. After building, run `python test_standalone.py` to compare the standalone client area with the Python reference at 1140 × 740 and 970 × 650, including empty and populated profiles and both config modes.
- `python benchmark.py` measures the original Python manager followed by the native Rust manager on the same type of disposable installation. It reports first verification separately from 101 warm samples of verification and a one-plugin enable/disable pair. The timings include the process check, file checks, deployment, state writes and undo updates. They exclude UI rendering, startup and network access.

Every game check opens both files, checks their lengths, and reads and verifies every 128 KiB chunk in parallel against BLAKE3 digests compiled into the executable. The two `.b3` files contain only lengths and digests. The `verify::reference_indexes` test checks the full files against the original SHA-256 pins before independently reproducing the indexes. To regenerate them from the supported Steam installation, run `BEAST_GENERATE_INDEX=1 cargo test --release --locked verify::reference_indexes -- --ignored --exact` and rerun the suite without that variable. File timestamps never authorize a deployment. First verification in the benchmark uses freshly copied files and can benefit from the operating system file cache.
