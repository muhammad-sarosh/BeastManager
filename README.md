# Chained Beasts Mod Manager 0.1.2

Open BeastManager-0.1.2.exe from the complete dist/BeastManager-0.1.2 directory on a writable drive. Keep its data directory when upgrading. Back up that directory before rebuilding, since PyInstaller replaces the distribution folder. The supported game is Chained Beasts 1.2.0, Steam build 27542405, with BepInEx 6.0.0-be.794 IL2CPP. Close the game before making changes.

## First session

1. Confirm the detected installation in Settings. Choose the directory containing ChainedBeasts.exe if necessary.
2. Visit Discover. Manage adopts an exact match for a bundled plugin. Install enables a new one. On first install, accept the loader prompt if needed. Installation changes the game directory. Only install software you trust.
3. Use Library to toggle or remove plugins. Disabling retains their contents in local storage. Removal takes them out of all profiles. Configs and cached backups remain.
4. Launch modded or Play vanilla through Steam. Vanilla disables Unity Doorstop until the next modded launch. Other loaders are outside the manager's control.
5. Settings edits generated BepInEx .cfg files as text. Launch a plugin at least once to generate its settings. In-game preset data is separate.
6. Undo last change restores the previous managed files and profile state if the files still match. It does not back up game saves. Make independent save backups before trying gameplay mods.

## Playing together

Duplicate a profile, rename it and toggle mods in Library. Export shares JSON without executables. Import checks for the exact installed versions first. Compare party reads a friend's export and reports differences for mods marked everyone. This is a manual preflight, without live lobby integration. Host requirements and configuration differences must be checked separately. Unmanaged plugins are outside profiles. Each installed mod has one version shared across profiles.

## Publishing a mod

Use a ZIP with mod.json at the root and your files inside BepInEx/plugins/. Prefer a unique folder like BepInEx/plugins/example.weapon-recall/ containing your DLL, resources and libraries. The plugin can handle UI, cosmetics, gameplay or networking. The manager deploys plugin files only. Never include a loader, save, executable installer or game replacements. Uninstall removes only tracked plugin files. Keep generated user data in BepInEx/config.

Example mod.json

```json
{
  "format": 1,
  "gameBuild": 27542405,
  "id": "example.weapon-recall",
  "name": "Weapon Recall",
  "version": "1.0.0",
  "scope": "everyone",
  "description": "Recall a thrown weapon.",
  "configs": ["example.weapon-recall.cfg"],
  "requires": {}
}
```

The optional configs array lists generated .cfg filenames relative to BepInEx/config. For example, Couch Online declares chainedbeasts.couchonline.cfg. The plugin creates its own defaults on first launch. Close the game to edit the file via Configure on its card or Settings. Configs are shared between profiles and preserved on updates and removal. Keep personal settings out of ZIPs. Presets stores its loadouts as separate JSON managed in the game.

Choose a permanent lowercase ID using letters, digits, dots and hyphens. Use three numeric version components. Set scope to local, host or everyone. The optional requires object maps mod IDs to exact versions. Install and enable dependencies first. Conflicts block deployment. Limit descriptions to 300 characters and package size to 160 MB compressed and under 600 MB expanded. Files must use simple relative paths. The format supports BepInEx plugins, without patchers or arbitrary root files.

Import ZIP works offline. For catalog inclusion, open a pull request adding the manifest fields plus repo (owner/repository) and asset (for example WeaponRecall-{version}.zip) to registry.json. Include a public GitHub release, source and testing notes. Tag releases v1.0.0 or 1.0.0 and match the asset name. The dll property is reserved for the two original bundled versions. New releases need mod.json. Catalog additions ship in subsequent manager builds. Check updates queries the latest GitHub release and offers matching newer packages. Release digests are checked when provided. Review code and distribution permissions before publishing builds.

## Development

Build.ps1 uses Python 3.14, a project-local virtual environment, PySide6 Essentials and PyInstaller. It expects the sibling Chained Beasts Mod 2 and Chained Beasts Presets folders with the release archives named in bundle.py and registry.json. That conversion step produces standard ZIPs and a separate loader archive. Game assets and release binaries are excluded from Git.

Run python -B test_manager.py after bundling with the supported game installed. Tests copy two files from the detected game into a disposable folder and exercise deployment there. Run manager.py --preview for a hidden UI smoke test.

Linux is experimental. Copy the source, registry, generated ZIPs and loader.sha256 together, install PySide6 Essentials and run python3 manager.py. Use the Windows game in Proton with Steam launch options WINEDLLOVERRIDES="winhttp.dll=n,b" %command%. No Linux binary is included.
