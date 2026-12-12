# aVIary

A friendly mod manager for Windows: browse mods, install them with one click, switch them on and off, update and remove them cleanly. No folders, no READMEs, no DLLs to understand.

aVIary reads a curated, signed list of mods ([aVIary-registry](https://github.com/crumblecode/aVIary-registry)). Mods stay hosted by their own authors on GitHub; every download is pinned by SHA-256. aVIary never contains or downloads game files, builds or runners, and never runs the scripts that come with a mod. A mod's own program (such as a co-op launcher) starts only when you press its button, and a mod's own installer only when you install or remove that mod; both only if they are still the exact file that was checked.

> **Status:** early development. Not ready for use yet.

## Stack

- [Tauri 2](https://tauri.app) desktop shell (Rust backend, WebView2)
- React + TypeScript + Vite frontend
- Rust workspace: `crates/core` (engine), `crates/cli` (`aviary-cli`), `registry-tools`

## Layout

```
crates/core/      engine: registry, detection, download, verification, deploy, state
crates/cli/       aviary-cli: every core function on the command line
app/              Tauri 2 app (src-tauri = thin layer over core, src = React UI)
registry-tools/   validator, index builder, signer (used by the registry CI)
fixtures/         fake build folders and test mod zips (no real game files)
```

## Integrations

- **Americas Launcher**: when it is installed, aVIary can read its settings (game folder, runner folders, language) and offer to use them, so you do not have to pick folders again. aVIary only reads them and never changes Americas Launcher's files.

## Disclaimer

Not affiliated with Rockstar Games or Take-Two Interactive. Contains no game files. Use only your own legally obtained copy.
