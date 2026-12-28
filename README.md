# BeastManager for Chained Beasts

[Download BeastManager for Windows](https://github.com/muhammad-sarosh/BeastManager/releases/latest) and check the release notes for the supported Chained Beasts build and bundled BepInEx loader.

![BeastManager Library with Loadout Presets and Couch Online enabled](assets/library.png)

Extract the complete Windows ZIP to a writable folder outside the game directory. Run the BeastManager executable from that folder. Close the game before changing mods.

**Upgrading?** Close BeastManager, back up its `data` folder and copy that folder beside the new executable before launching it. Keep a backup outside the build directory if you build from source.

## First session

1. Confirm the detected installation in Settings. Choose the directory containing ChainedBeasts.exe if necessary.
2. Drop one ZIP into Library or choose Import ZIP. A matching installed plugin can be adopted by importing its package. Unmanaged mods can still load even when the library is empty. On first install, accept the loader prompt if needed. Installation changes the game directory. Only install software you trust.
3. Use Library to toggle or remove plugins. Disabling retains their contents in local storage. Removal takes them out of all profiles. Configs and cached backups remain.
4. Launch modded or Play vanilla through Steam. Play vanilla sends --doorstop-enabled false to Steam for that launch only. Enabling a mod re-enables the loader for direct Steam launches. Other loaders are outside the manager's control.
5. Settings edits generated BepInEx .cfg files as text. Launch a plugin at least once to generate its settings. In-game preset data is separate.
6. Undo last change restores the previous managed files and profile state if the files still match. It does not back up game saves. Make independent save backups before trying gameplay mods.

## Importing a manually installed mod

If a new package conflicts with an unmanaged plugin, review the listed files. **Cancel** leaves them alone. **Back up and replace** verifies a ZIP of the originals in `data/backups` before installing the new files. Use **Settings → Undo last change** immediately after import to reverse it. The backup ZIP stays available after later changes. Files already tracked by BeastManager remain protected from unexpected external edits.

## Playing together

Duplicate a profile, rename it and toggle mods in Library. Export shares JSON without executables. Import checks for the exact installed versions first. Compare party reads a friend's export and reports differences for mods marked everyone. This is a manual preflight, without live lobby integration. Host requirements and configuration differences must be checked separately. Unmanaged plugins are outside profiles. Each installed mod has one version shared across profiles.

## Publishing a mod

Use a ZIP with mod.json at the root and your files inside BepInEx/plugins/. Prefer a unique folder like BepInEx/plugins/example.weapon-recall/ containing your DLL, resources and libraries. The plugin can handle UI, cosmetics, gameplay or networking. The manager deploys plugin files only. Never include a loader, save, executable installer or game replacements. Uninstall removes only tracked plugin files. Keep generated user data in BepInEx/config.

In `mod.json`, include a stable `id`, display `name`, mod `version` and multiplayer `scope`. Set `format` and `gameBuild` to the numeric values in the corresponding BeastManager release notes. You can also include a short `description`, `configs`, `requires` and an `updates` source.

The optional configs array lists generated .cfg filenames relative to BepInEx/config. For example, Couch Online declares chainedbeasts.couchonline.cfg. The plugin creates its own defaults on first launch. Close the game to edit the file via Configure on its card or Settings. Configs are shared between profiles and preserved on updates and removal. Keep personal settings out of ZIPs. Presets stores its loadouts as separate JSON managed in the game.

Choose a permanent lowercase ID using letters, digits, dots and hyphens. Use three numeric version components. Set scope to local, host or everyone. The optional requires object maps mod IDs to exact versions. Install and enable dependencies first. Conflicts block deployment. Limit descriptions to 300 characters and package size to 160 MB compressed and under 600 MB expanded. Files must use simple relative paths. The format supports BepInEx plugins, without patchers or arbitrary root files.

Add an optional icon.png at the ZIP root (up to 1024 × 1024, 2 MB). Use a square image with transparent margins. A generic icon appears when omitted.

## Optional update sources

Offline packages omit updates. To replace any mod manually, import another trusted ZIP with the same ID. For network checks, add one of the following objects as the value of updates in mod.json.

```json
{"provider":"github","repository":"owner/project","asset":"Mod-{version}.zip"}
```
```json
{"provider":"gitlab","repository":"group/subgroup/project","asset":"Mod-{version}.zip"}
```
```json
{"provider":"custom","url":"https://example.com/latest.json"}
```
```json
{"provider":"nexus","game":"example","modId":12}
```

Use public GitHub releases or GitLab.com release links with a matching asset name. Use the mod version as the release tag, optionally prefixed with `v`. For custom feeds return a JSON object with version, download (HTTPS ZIP URL) and sha256 (64 hexadecimal digits). Nexus checks use the optional NEXUS_API_KEY environment variable. The Nexus button opens the website for manual download and ZIP import. No protocol association is registered.

Startup checks contact the configured providers by default. Toggle this in Settings. Check updates also reports provider errors. Confirm downloads individually or use Update all for multiple direct downloads. Full ZIPs are downloaded. The manager verifies the expected ID, version and update source, and checks the SHA-256 digest where provided. Version upgrades apply to every profile. Changes of update source require manual import.

## Development

Build.ps1 uses Python, a project-local virtual environment, Qt for Python and PyInstaller. Provide loader.zip and loader.sha256 in the project root. To prepare those files from a trusted compatible standalone ZIP with a Payload directory run python bundle.py . path-to-standalone.zip. Build.ps1 excludes plugin packages from the portable distribution.

Run python -B test_manager.py after bundling with the supported game installed. Tests copy two files from the detected game into a disposable folder and exercise deployment there. Run manager.py --preview for a hidden UI smoke test.

Linux is experimental. Copy the source, loader.zip and loader.sha256 together, install Qt for Python and run python manager.py. Use the Windows game in Proton with Steam launch options WINEDLLOVERRIDES="winhttp.dll=n,b" %command%. No Linux binary is included.
