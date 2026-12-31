# BeastManager for Chained Beasts

[Download BeastManager for Windows or Linux](https://github.com/muhammad-sarosh/BeastManager/releases/latest) and check the release notes for the supported Chained Beasts build and bundled BepInEx loader.

![BeastManager Library with Loadout Presets and Couch Online enabled](assets/library.png)

**Linux (x86-64)** — Download the AppImage from the release, save it in a writable folder and enable **Allow executing file as program** in its properties (or run `chmod +x BeastManager-*-Linux-x86_64.AppImage`). Open the AppImage. Python is bundled. Use a modern desktop distribution with glibc at least 2.39, such as Ubuntu 24.04. If FUSE is unavailable, run the AppImage with `--appimage-extract-and-run`.

Run the Windows game in Steam using Proton. Copy the launch option in **Settings → Steam Play / Proton** to the game's Steam properties under **General → Launch Options**.

```
WINEDLLOVERRIDES="winhttp.dll=n,b" %command%
```

The AppImage keeps profiles and mod storage in `~/.local/share/BeastManager/data` (or under `$XDG_DATA_HOME`). If Steam detection misses a library, select the folder containing `ChainedBeasts.exe` in Settings.

**Windows** — Extract the complete Windows ZIP to a writable folder outside the game directory. Run the BeastManager executable from that folder. Close the game before changing mods.

**Upgrading manually from an older build?** Close BeastManager, back up its `data` folder and copy that folder beside the new executable before launching it. Keep a backup outside the build directory if you build from source.

## First session

1. Confirm the detected installation in Settings. Choose the directory containing ChainedBeasts.exe if necessary.
2. Drop one ZIP into Library or choose Import ZIP. A matching installed plugin can be adopted by importing its package. Unmanaged mods can still load even when the library is empty. On first install, accept the loader prompt if needed. Installation changes the game directory. Only install software you trust.
3. Use Library to toggle or remove plugins. Disabling retains their contents in local storage. Removal takes them out of all profiles. Configs and cached backups remain.
4. Launch modded or Play vanilla through Steam. Play vanilla sends --doorstop-enabled false to Steam for that launch only. Enabling a mod re-enables the loader for direct Steam launches. Other loaders are outside the manager's control.
5. Launch a plugin once to generate its settings, then close the game. Choose **Configure** in Library or **Edit** in Settings. Search by name or description, browse sections, adjust values and select **Save changes**. Use **Edit as text** for unsupported entries. Files without recognized settings open in text mode. Settings are shared across profiles. In-game preset data is separate.
6. Undo last change restores the previous managed files and profile state if the files still match. It does not back up game saves. Make independent save backups before trying gameplay mods.

## Importing a manually installed mod

If a new package conflicts with an unmanaged plugin, review the listed files. **Cancel** leaves them alone. **Back up and replace** verifies a ZIP of the originals in `data/backups` before installing the new files. Use **Settings → Undo last change** immediately after import to reverse it. The backup ZIP stays available after later changes. Files already tracked by BeastManager remain protected from unexpected external edits.

## Playing together

Duplicate a profile, rename it and toggle mods in Library. Export shares JSON without executables. Import checks for the exact installed versions first. Compare party reads a friend's export and reports differences for mods marked everyone. This is a manual preflight, without live lobby integration. Host requirements and configuration differences must be checked separately. Unmanaged plugins are outside profiles. Each installed mod has one version shared across profiles.

## Creating a mod

Read the [BeastManager mod author guide](MODDING.md) for a working package layout, manifest examples, multiplayer and dependency rules, update providers, and a release checklist.

## Scrolling and mod changes

Middle-click a scrollable panel and move vertically to scroll. Click again or press Escape to stop. You can also hold the middle button, move and release. The toggle and enabled count update immediately. If deployment fails, the previous state returns with an explanation.

## Managing updates

BeastManager checks for updates to itself and your installed mods at startup unless you turn this off in Settings. In the Windows build or Linux AppImage, choose **Update to** in the sidebar and confirm. BeastManager downloads the stable release from GitHub, verifies its SHA-256 checksum and restarts in place. The original executable name stays the same for shortcuts. Check the sidebar for the running version. **Check updates** also reports provider errors. Confirm downloads individually or use **Update all** for direct downloads. For local or Nexus mods, download the new ZIP and import it with the same mod ID. Updates apply across profiles.

## Development

Build.ps1 uses Python, a project-local virtual environment, Qt for Python and PyInstaller. Provide loader.zip and loader.sha256 in the project root. To prepare those files from a trusted compatible standalone ZIP with a Payload directory run python bundle.py . path-to-standalone.zip. Build.ps1 excludes plugin packages from the portable distribution. Set the application version in `version.py` only. The build creates the Windows ZIP and a SHA-256 checksum under `dist`. The mod package format and game build are independent of the application version.

Run `python -B test_manager.py`, `python -B test_ui.py` and `python -B test_release.py` in the project environment after bundling, with the supported game installed and closed. Tests copy two files from the detected game into a disposable folder and exercise deployment there. Run manager.py --preview for a hidden UI smoke test.

For Linux builds, run `bash build_linux.sh` on x86-64 Linux with the same verified loader files. Use Python 3.12 with PySide6 Essentials 6.9.3 and PyInstaller 6.22.3, curl, binutils, squashfs-tools and the Qt XCB dependencies installed. The script verifies the AppImage runtime checksum and writes the image and checksum to `dist`. If the upstream continuous runtime changes, review it before updating the pinned hash.
