# Lodestone — Master Project Handoff & Architecture Guide

> **For Antigravity / AI Assistant in VS Code on SteamOS:**
> This document provides 100% complete architectural, cryptographic, and system context for **Lodestone**. Read this file first when picking up development on SteamOS.

---

## 1. Executive Summary & Purpose

**Lodestone** is an ultra-fast, 100% native Linux GTK3 desktop application (`src/gtk_gui.rs`) and CLI utility (`src/main.rs`) designed to organize, solve load orders, detect binary record conflicts, and verify mod archives for **The Elder Scrolls V: Skyrim Special Edition** running on Valve's **SteamOS / Steam Deck** and desktop Linux distributions under **Proton**.

### Why Not Mod Organizer 2 (MO2)?
Mod Organizer 2 relies on `usvfs.dll` (User Space Virtual File System) which hooks Windows Win32 API functions (`CreateFile`, `FindFirstFile`) via DLL injection inside the Wine prefix. Under Proton on SteamOS, `usvfs` frequently crashes, desyncs, or corrupts prefixes upon Proton updates. Lodestone replaces MO2 natively on Linux without any Wine DLL injection, using either direct `Data/` management, Proton `Plugins.txt` synchronization, or kernel-native `fuse-overlayfs` / zero-copy hardlink staging.

---

## 2. Core Architecture & Modules

| Module | Source File | Purpose |
| :--- | :--- | :--- |
| **CLI & Dispatcher** | [`src/main.rs`](src/main.rs) | CLI entrypoint, local HTTP API (`127.0.0.1:8420`), global panic hooks, desktop launcher integration (`install-desktop`). |
| **GTK3 + WebKit2GTK GUI** | [`src/gtk_gui.rs`](src/gtk_gui.rs), [`src/ui.html`](src/ui.html) | Native Linux GTK3 window embedding WebKit2GTK HUD (with native GTK3 fallback). Renders 5 tabs, telemetry cards, and dark Command Center palette. |
| **Real Skyrim Scanner** | [`src/real_skyrim.rs`](src/real_skyrim.rs) | Discovers Skyrim SE/Oblivion and Proton prefixes across internal SSDs and Steam Deck MicroSD cards (`/run/media/*`), parses real `Plugins.txt`, computes load orders, and writes backups. |
| **Real Patch Synthesizer** | [`src/real_patch.rs`](src/real_patch.rs) | Plain-English TES4 overlap picker and binary `Ostryx_Lodestone_Patch.esp` generator with `Plugins.txt` integration. |
| **Ed25519 Licensing** | [`src/licensing.rs`](src/licensing.rs) | Asymmetric offline Ed25519 JWT verification via `libcrypto.so` FFI. Hardware fingerprinting (`/etc/machine-id` + DMI UUID + CPU model). |
| **TES4 Binary Engine** | [`src/esp_binary.rs`](src/esp_binary.rs) | Pure-Rust Bethesda binary plugin parser. Decodes FormIDs, master tables (MAST), Form 44 headers, subrecords (EDID, FULL), and hashes record bodies. |
| **Conflict Detector** | [`src/conflicts.rs`](src/conflicts.rs) | Identifies Rule-of-One conflicts, split-brain desyncs (VFS loose files vs. ESP records), and synthesizes 3-way patch plugins. |
| **Linux VFS Engine** | [`src/vfs.rs`](src/vfs.rs) | `fuse-overlayfs` composition and atomic hardlink staging engine replacing MO2's `usvfs.dll`. |
| **Nexus Archive Verifier**| [`src/nexus.rs`](src/nexus.rs) | 10-point mod archive verifier (normalizes Windows case for ext4/btrfs, unwraps nested folders, upgrades Form 43 to 44, blocks broken Oldrim BSAs, `.hkx` Havok conversion, `archive_library/` stash). |
| **LoversLab Shield** | [`src/loverslab.rs`](src/loverslab.rs) | Verifies complex animation/skeleton stacks (XP32/Nemesis/FNIS/OAR/DAR) and blocks broken 1.5.97 SKSE DLLs from crashing modern 1.6.x Skyrim SE. |
| **CrashLogger SKSE DLL** | [`crashlogger/lodestone_crashlogger.c`](crashlogger/lodestone_crashlogger.c) | Cross-compiled Windows SKSE64 plugin (`LodestoneCrashLogger.dll`) capturing SEH backtraces and loaded module/DLL context on crash. |
| **Licensing Microservice**| [`server/`](server/) | Axum + PostgreSQL microservice for Paddle Sandbox checkout, webhook processing, and Ed25519 JWT signing. |

---

## 3. Cryptography & Offline Licensing Model

1. **Asymmetric Ed25519 Keypair**:
   * **Server**: Holds the Private Key PEM in `.env` (`JWT_SIGNING_SECRET_PEM`). Signs JWT tokens on purchase/activation.
   * **Client**: Hardcodes **ONLY** the Public Key in `src/licensing.rs` (`LODESTONE_JWT_VERIFICATION_SECRET_PEM`). Cryptographically verifies tokens completely offline via `libcrypto.so.3` / `libcrypto.so.1.1` dynamic FFI.
2. **Offline Personal License**:
   * SteamOS users receive a pre-signed Non-Commercial Lifetime Pro license (`license.jwt`).
   * The token contains claims: `sub: "steamos-user@lodestone.local"`, `tier: "non-commercial-pro"`, `hw: "*"`.
   * The client explicitly supports wildcard hardware claims (`claims.hw == "*"`) so non-commercial tokens work on any personal machine without network connection.
   * Location: `~/.config/lodestone/license.jwt`.

---

## 4. Key Lessons & SteamOS Specifics (DO NOT RE-INTRODUCE THESE BUGS)

1. **Never Call `ensure_sample_workspace` on GUI Startup**:
   * `ensure_sample_workspace` writes 10 dummy mods to `~/.local/share/lodestone/sample_workspace` for CLI testing.
   * Calling it on GUI launch will cause crashes or I/O permission failures if the path is not immediately writable or under certain Steam sandbox conditions.
2. **Never Parse Official Base Game ESMs or Creation Club as User Mods**:
   * `Skyrim.esm` is 350+ MB with 1,000,000 records. Parsing it and 74 Creation Club ESMs into memory will trigger the SteamOS OOM (Out-of-Memory) killer.
   * In `scan_real_skyrim_installation`, always skip `Skyrim.esm`, `Update.esm`, `Dawnguard.esm`, `HearthFires.esm`, `Dragonborn.esm`, `_ResourcePack.esl`, and `cc*.esm`/`cc*.esl`.
3. **SteamOS Multi-Drive Mount Layout**:
   * MicroSD cards mount at `/run/media/mmcblk0p1` or `/run/media/deck/<UUID>`.
   * Internal Steam root: `/home/deck/.local/share/Steam`.
   * Proton Prefix for Skyrim SE (AppID 489830): `steamapps/compatdata/489830/pfx/drive_c/users/steamuser/AppData/Local/Skyrim Special Edition/Plugins.txt` (or lowercase `plugins.txt`).
   * Note: The game data often lives on the MicroSD card while the Proton prefix lives on internal storage. Lodestone discovers both independently!
4. **Display Server Initialization**:
   * Always use `gtk_init_check` instead of `gtk_init`. If `$DISPLAY` or Wayland is unavailable, log to `~/.local/share/lodestone/display_error.log` instead of terminating with a core dump.

---

## 5. Development & Testing Commands

```bash
# Build release binary locally
cargo build --release

# Run the native GTK3 GUI
./target/release/lodestone app

# Check license status
./target/release/lodestone license-status

# Activate non-commercial Pro license
./target/release/lodestone activate-noncommercial

# Scan real Skyrim SE installation
./target/release/lodestone scan-real

# Rebuild all portable distribution packages & SteamOS installer
bash package_linux_dist.sh
```

---

## 6. Directory Layout of `dist/`

* `Lodestone-SteamOS-NonCommercial-0.1.0.tar.gz`: Self-contained SteamOS bundle containing the stripped binary, `install_steamos.sh`, brand icon, and pre-signed lifetime license.
* `install_steamos.sh`: Installs strictly to `~/.local/bin`, `~/.local/share/applications`, and `~/.config` so SteamOS immutable rootfs updates will never overwrite or erase the installation.

---

## 7. Crash Doctor Core & Script Remediation Library

* **Core Diagnostics (`src/doctor.rs`)**: Inspects actual Skyrim installation (`Data/`, Proton `Plugins.txt`, `skse64.log`). Detects failed/rejected SKSE plugins, legacy 1.5.97 DLLs (`SKSEPlugin_Query`-only), missing Address Library `.bin`, corrupt/0-byte ESPs, missing/disabled masters, out-of-order masters, and duplicate folder case issues.
* **Evidence & Telemetry (`src/doctor_extra.rs`)**: Parses `Papyrus.0.log` (class open store errors, unbound properties, type mismatches, None calls) while filtering vanilla/CC noise. BSA v104/v105 fast script header indexing (`bsa_script_names_from_bytes`). Kernel OOM kills and AMDGPU driver resets/hangs from `journalctl`. Low system RAM warning (<11.5 GB).
* **Doctor Script & Remediation Library (`src/doctor_scripts.rs`)**:
  - `resolve_missing_master`: Sweeps local downloads (`~/Downloads/Skyrim-Mods`, `~/Downloads`, `nexus_downloads/`). Unpacks valid archives or reports exact Nexus download links for missing or corrupt stubs (<50KB).
  - `recover_missing_scripts`: Scans `.7z`, `.zip`, `.rar` archives across download directories and extracts missing `.pex` scripts directly to `Data/scripts/` using recursive 7z unpacker. Identifies parent mods without opening browser windows.
  - `enable_plugin`: Enables disabled master dependencies in `Plugins.txt` with automatic `.lodestone.bak` backup.
  - `reorder_plugins`: Topologically re-sorts `Plugins.txt` so all master dependencies load before dependent plugins.
  - `rebuild_plugins_txt`: Generates a clean, sorted `Plugins.txt` from installed `Data/` plugins if missing or empty.
  - `resolve_crash_logger`: Unpacks `CrashLogger.dll` into `Data/SKSE/Plugins/` or provides Nexus mod details.
  - `resolve_skse`: Unpacks `skse64_loader.exe` into Skyrim root or provides official Silverlock installer link.
  - `tune_display_and_vram`: Enforces borderless windowed mode (`bFull Screen=0`, `bBorderless=1`), clamps `uLargeRefLODGridSize=5`, and sets DXVK VRAM memory limit to 3500MB to avoid dual-GPU multi-monitor X11 DCN mode-switch hangs.
* **HTTP Server Body Buffering (`src/main.rs`)**:
  - Full `Content-Length` stream parsing in `handle_client`: buffers incoming TCP chunks so WebKit / browser multi-packet POST payloads are never truncated.
  - Resilient finding resolver for `/api/doctor-fix`: matches finding ID or gracefully targets primary issue.

---

## 8. Cyberpunk HUD & Command Rail UI Design

* **Visual Aesthetic**: Deep Obsidian (`#07080B`), Translucent Acrylic Glass (`rgba(14, 18, 27, 0.75)` with `backdrop-filter: blur(16px)`), Neon Cyan (`#00F0FF`), Electric Violet (`#A855F7`), Neon Mint (`#00FF88`), Neon Crimson (`#FF0055`), and Neon Amber (`#F59E0B`).
* **Command Rail Navigation**: Discord / Battle.net-style vertical sidebar (`.hud-sidebar`) with status pill, glowing active tab indicators, and responsive collapse to 72px icon rail on narrower viewports.
* **Persistent Top Telemetry Bar (`.hud-top-bar`)**:
  - **VRAM Budget Gauge**: Dedicated AMD RX 6400 (4GB) clamped to 3.5GB safe limit.
  - **RAM Headroom Meter**: Live memory & swap telemetry from Linux `/proc/meminfo` via `/api/telemetry`.
  - **Active Loadout Gauge**: Real mod and plugin count.
  - **Proton Quick Launch Pill**: In-game status monitor & one-click Steam launch (`▶ LAUNCH GAME`).


