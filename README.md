# Lodestone

**Native Linux & SteamOS Mod Organizer, Binary TES4 Conflict Synthesizer, Pre-Flight Mod Verifier, and Crash Doctor for Skyrim Special Edition (plus experimental TES IV: Oblivion support) under Proton.**

Lodestone replaces Windows-only `usvfs.dll` mod managers natively on Linux with zero Wine DLL injection—combining direct `Data/` & `Plugins.txt` management, a 10-point archive pre-flight verifier, a binary TES4 record conflict synthesizer, and an integrated SKSE crash logger.

---

## Features

- **Dashboard (Command Center):** Live modlist health summary (Missing Masters, Load Order optimization, Shared TES4 Records, Active Plugins) and one-click **Fix All Issues Automatically**.
- **Nexus Mods & Pre-Flight Verifier:**
  - Automatically scans `~/Downloads/Skyrim-Mods`, `~/Downloads/zip_files/Skyrim-Mods`, and `~/Downloads` (`.zip`, `.7z`, `.rar`).
  - Runs a **10-point Pre-Flight Check** before extraction: folder structure normalization, Linux case-sensitivity (`ext4`/`btrfs`), Form 44 & BSA v105 validation, missing master detection with Nexus lookup links, SKSE64 `.dll` ABI/Address Library checks, 32-bit Oldrim `.hkx` animation detection (with optional Creation Kit `HavokBehaviorPostProcess.exe` conversion), and `facegenmorphs/` SKEE checks.
  - **Archive Library Stash:** Stash installed/partially-extracted archives into `~/.local/share/lodestone/archive_library/` to keep the active tab clean while keeping files available for future master/script recovery.
  - **Atomic Rollback Manifest:** Tracks installed files in `lodestone_nexus_manifest.json` for clean 1-click uninstalls.
- **Synthesizer (`Ostryx_Lodestone_Patch.esp`):**
  - Scans binary TES4 records across user plugins to detect overlapping edits (leveled lists, form lists, cells, NPCs, etc.).
  - Plain-English conflict picker (with optional Technical Mode) that generates `Ostryx_Lodestone_Patch.esp` at the bottom of `Plugins.txt`.
- **Crash Doctor & `LodestoneCrashLogger.dll`:**
  - Inspects `skse64.log`, `Papyrus.0.log`, Proton logs, and `journalctl` GPU/OOM events.
  - Includes a custom cross-compiled SKSE64 crash logger (`crashlogger/lodestone_crashlogger.c` → `LodestoneCrashLogger.dll`) and automatic script/master recovery from local archives.
- **Engine & VFS (Load Order Editor):**
  - Directly reorder or toggle plugins in Proton's `Plugins.txt` with automatic `.lodestone.bak` backups and dependency-aware sorting.

---

## Requirements

- **OS:** Linux (`x86_64`) or SteamOS / Steam Deck
- **Runtime:** GTK 3 (`libgtk-3`), WebKit2GTK (optional, for the embedded HUD; falls back to native GTK3 widgets otherwise), `7z` / `p7zip` for `.7z`/`.rar` extraction
- **Game:** Steam + Proton installation of *Skyrim Special Edition* (AppID `489830`), or *TES IV: Oblivion* (experimental)
- **Build from source:** Rust (`cargo`), `clang` / `gcc`, and `x86_64-w64-mingw32-gcc` (only needed if recompiling `crashlogger/LodestoneCrashLogger.dll`)

---

## Installation & Quick Start

### From a Release Bundle
```bash
tar -xzf lodestone-0.1.0-linux-x86_64.tar.gz
cd lodestone-0.1.0-linux-x86_64
./install.sh
```
This installs the binary to `~/.local/bin/lodestone` and adds a desktop launcher to `~/.local/share/applications/` (safe across SteamOS rootfs updates).

### From Source
```bash
cargo build --release
./target/release/lodestone install-desktop
./target/release/lodestone app
```

---

## First Run Experience

1. **Automatic Steam/Proton Discovery:** On first launch, Lodestone reads Steam's `libraryfolders.vdf` and Proton `compatdata/489830` to locate `Data/` and `Plugins.txt`, parses installed plugins, and caches the scan in `~/.local/share/lodestone/real_skyrim_scan.json`.
2. **Demo Sandbox Fallback:** If no Skyrim SE installation is found yet, Lodestone automatically opens in **Demo Sandbox Mode** with a sample workspace so you can explore every tab safely without modifying game files.
3. **Downloads Scanning:** Drop downloaded `.zip`, `.7z`, or `.rar` mod archives into `~/Downloads/Skyrim-Mods` or `~/Downloads` and Lodestone will automatically verify them in the **Nexus Mods** tab.

---

## CLI Commands

```bash
lodestone app               # Launch desktop GUI (default)
lodestone scan-real         # Scan Steam Skyrim SE Data/ and Plugins.txt
lodestone doctor            # Run Crash Doctor diagnostics in terminal
lodestone fix-real          # Apply automatic load-order & Proton fixes
lodestone nexus-scan        # Run Pre-Flight Verifier on local archives
lodestone install-desktop   # Install ~/.local/bin + desktop entry
lodestone license-status    # Show local license status
```

---

## Packaging a Distribution

```bash
cargo build --release
bash package_linux_dist.sh
```
Outputs portable tarballs and SteamOS installers into `dist/`.
# lodestone
