#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$SCRIPT_DIR"
RELEASE_BIN="$ROOT_DIR/target/release/lodestone"
DIST_DIR="$ROOT_DIR/dist"
VERSION="0.1.0"

rm -rf "$DIST_DIR"
mkdir -p "$DIST_DIR"

# 1. Strip copy of release binary for compact distribution
STRIPPED_BIN="$DIST_DIR/lodestone"
cp "$RELEASE_BIN" "$STRIPPED_BIN"
/usr/bin/strip "$STRIPPED_BIN"
chmod 0755 "$STRIPPED_BIN"

# 2. Write SVG Brand Icon
ICON_SVG="$DIST_DIR/lodestone.svg"
cat > "$ICON_SVG" << 'EOF'
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" width="256" height="256">
  <defs>
    <linearGradient id="bgGrad" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#1A1A1A"/>
      <stop offset="100%" stop-color="#252932"/>
    </linearGradient>
    <linearGradient id="gemGrad" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#2A8C7E"/>
      <stop offset="100%" stop-color="#1E4C8F"/>
    </linearGradient>
  </defs>
  <rect width="256" height="256" rx="48" fill="url(#bgGrad)" stroke="#3A3F4A" stroke-width="6"/>
  <polygon points="128,28 214,78 214,178 128,228 42,178 42,78" fill="none" stroke="#2A8C7E" stroke-width="6" opacity="0.45"/>
  <polygon points="128,44 196,128 128,212 60,128" fill="url(#gemGrad)" stroke="#6EE7B7" stroke-width="5"/>
  <polygon points="128,44 162,128 128,212 94,128" fill="#2A8C7E" opacity="0.45"/>
  <circle cx="128" cy="128" r="16" fill="#F3F4F6"/>
</svg>
EOF

# 3. Build Portable Tarball Bundle (`lodestone-0.1.0-linux-x86_64.tar.gz`)
TAR_STAGE="$DIST_DIR/lodestone-$VERSION-linux-x86_64"
mkdir -p "$TAR_STAGE"
cp "$STRIPPED_BIN" "$TAR_STAGE/lodestone"
cp "$ICON_SVG" "$TAR_STAGE/lodestone.svg"

cat > "$TAR_STAGE/install.sh" << 'EOF'
#!/usr/bin/env bash
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
"$SCRIPT_DIR/lodestone" install-desktop
echo ""
echo "Lodestone is now installed in your Linux Application Menu!"
echo "You can launch it from your desktop app launcher or run: ~/.local/bin/lodestone app"
EOF
chmod 0755 "$TAR_STAGE/install.sh"

cat > "$TAR_STAGE/uninstall.sh" << 'EOF'
#!/usr/bin/env bash
set -euo pipefail
rm -f "$HOME/.local/bin/lodestone"
rm -f "$HOME/.local/share/applications/lodestone.desktop"
rm -f "$HOME/.local/share/icons/hicolor/scalable/apps/lodestone.svg"
echo "Removed Lodestone desktop integration."
EOF
chmod 0755 "$TAR_STAGE/uninstall.sh"

cat > "$TAR_STAGE/README.md" << 'EOF'
# Lodestone (v0.1.0 for Linux x86_64)

Sovereign Gaming Mod Organizer, Load-Order Solver, Subrecord Merger, Crash Debugger & Nexus Archive Verifier for **The Elder Scrolls V: Skyrim Special Edition** on Linux / Steam Proton.

## Quick Install on Any Linux Computer (Ubuntu, Fedora, Arch, SteamOS / Steam Deck, Mint, Pop!_OS)

```bash
./install.sh
```

Or run directly without installing:

```bash
./lodestone app
```

## Features
- **Automatic Steam & Multi-Drive Discovery**: Automatically finds your Steam *Skyrim Special Edition* `Data/` folder and Proton `Plugins.txt` across native Steam, Flatpak Steam, Snap Steam, and secondary drives (`libraryfolders.vdf`).
- **7-Point Nexus Archive Pre-Flight Verifier (`~/Downloads/Skyrim-Mods` & `~/Downloads`)**: Unwraps nested `Data/` and FOMOD folders, normalizes Windows `Meshes/`/`Textures/`/`Scripts/` case for Linux ext4/btrfs, upgrades Form 43 headers to Form 44, and blocks broken Oldrim v103 BSAs.
- **Plain-English Health Check, Conflict Merger & Crash Doctor**: Solves load-order issues, merges overlapping mod records, and diagnoses CrashLogger dumps in plain English.

## Recommended Optional System Packages for `.rar` & `.7z` Mod Archives
- Debian / Ubuntu / Mint / Pop!_OS: `sudo apt install unar p7zip-full unzip`
- Fedora: `sudo dnf install unar p7zip unzip`
- Arch / SteamOS: `sudo pacman -S unarchiver p7zip unzip`
EOF

/usr/bin/tar -C "$DIST_DIR" -czf "$DIST_DIR/lodestone-$VERSION-linux-x86_64.tar.gz" "lodestone-$VERSION-linux-x86_64"

# 4. Build Single-File Self-Extracting Portable `.run` App (`Lodestone-0.1.0-x86_64.run`)
RUN_FILE="$DIST_DIR/Lodestone-$VERSION-x86_64.run"
cat > "$RUN_FILE" << 'EOF'
#!/usr/bin/env bash
set -euo pipefail
echo "================================================================================"
echo " Lodestone v0.1.0 — Portable Linux App & Desktop Installer"
echo "================================================================================"
TMP_EXTRACT="$(mktemp -d /tmp/lodestone_lodestone_run.XXXXXX)"
trap 'rm -rf "$TMP_EXTRACT"' EXIT

ARCHIVE_LINE="$(awk '/^__LODESTONE_PAYLOAD_BELOW__/ {print NR + 1; exit 0; }' "$0")"
tail -n +"$ARCHIVE_LINE" "$0" | tar -xz -C "$TMP_EXTRACT"

BIN="$TMP_EXTRACT/lodestone-0.1.0-linux-x86_64/lodestone"
chmod 0755 "$BIN"

# Always install/update user desktop launcher & ~/.local/bin/lodestone
"$BIN" install-desktop

if [[ "${1:-}" == "--install-only" ]]; then
  exit 0
fi

if [[ $# -gt 0 ]]; then
  exec "$HOME/.local/bin/lodestone" "$@"
else
  exec "$HOME/.local/bin/lodestone" app
fi
__LODESTONE_PAYLOAD_BELOW__
EOF
cat "$DIST_DIR/lodestone-$VERSION-linux-x86_64.tar.gz" >> "$RUN_FILE"
chmod 0755 "$RUN_FILE"

# 5. Build Native Debian/Ubuntu/Mint/Pop!_OS `.deb` Package (`lodestone_0.1.0_amd64.deb`)
DEB_STAGE="/tmp/lodestone_deb_stage"
rm -rf "$DEB_STAGE"
mkdir -p "$DEB_STAGE/DEBIAN"
mkdir -p "$DEB_STAGE/usr/bin"
mkdir -p "$DEB_STAGE/usr/share/applications"
mkdir -p "$DEB_STAGE/usr/share/icons/hicolor/scalable/apps"
chmod -R 0755 "$DEB_STAGE"

cp "$STRIPPED_BIN" "$DEB_STAGE/usr/bin/lodestone"
chmod 0755 "$DEB_STAGE/usr/bin/lodestone"
cp "$ICON_SVG" "$DEB_STAGE/usr/share/icons/hicolor/scalable/apps/lodestone.svg"

cat > "$DEB_STAGE/usr/share/applications/lodestone.desktop" << 'EOF'
[Desktop Entry]
Type=Application
Name=Lodestone
GenericName=Skyrim SE Mod Organizer & Debugger
Comment=Sovereign Gaming Mod Organizer, Load-Order Solver, Conflict Merger & Nexus Verifier for Linux/Proton
Exec=/usr/bin/lodestone app %u
TryExec=/usr/bin/lodestone
Icon=lodestone
Terminal=false
Categories=Game;Utility;
MimeType=x-scheme-handler/nxm;
Keywords=Skyrim;Mods;Nexus;MO2;LOOT;Proton;Lodestone;Lodestone;
StartupWMClass=lodestone
EOF

cat > "$DEB_STAGE/DEBIAN/control" << 'EOF'
Package: lodestone
Version: 0.1.0
Section: games
Priority: optional
Architecture: amd64
Depends: libgtk-3-0
Recommends: unar, p7zip-full, unzip, xdg-utils
Maintainer: Lodestone Team <dev@lodestone.local>
Description: Sovereign Gaming Mod Organizer, Load-Order Solver & Nexus Verifier
 Lodestone is a developer-grade, plain-English gaming mod organizer,
 binary TES4 conflict merger, load-order solver, crash debugger, and 7-point
 Nexus archive verifier built natively for Linux and Steam Proton.
EOF

/usr/bin/dpkg-deb --root-owner-group --build "$DEB_STAGE" "$DIST_DIR/lodestone_${VERSION}_amd64.deb"

# 6. Build Dedicated SteamOS Non-Commercial Bundle (`Lodestone-SteamOS-NonCommercial-0.1.0.tar.gz`)
STEAMOS_STAGE="$DIST_DIR/Lodestone-SteamOS-NonCommercial-$VERSION"
mkdir -p "$STEAMOS_STAGE"
cp "$STRIPPED_BIN" "$STEAMOS_STAGE/lodestone"
cp "$ICON_SVG" "$STEAMOS_STAGE/lodestone.svg"

cat > "$STEAMOS_STAGE/license.jwt" << 'EOF'
eyJhbGciOiAiRWREU0EiLCAidHlwIjogIkpXVCJ9.eyJpc3MiOiAib3N0cnl4LWxpY2Vuc2luZy1zZXJ2aWNlIiwgInN1YiI6ICJzdGVhbW9zLXVzZXJAb3N0cnl4LmxvY2FsIiwgImxpYyI6ICJPU1RSWVgtTk9OQ09NTUVSQ0lBTC1TVEVBTU9TLUxJRkVUSU1FIiwgImh3IjogIioiLCAidGllciI6ICJOb24tQ29tbWVyY2lhbCBQcm8iLCAibW9kdWxlcyI6IFsiYXV0b19wYXRjaGVyIiwgImNyYXNoX2RvY3RvciIsICJ2ZnNfb3ZlcmxheWZzIiwgInVubGltaXRlZF9wbHVnaW5zIiwgIjdfcG9pbnRfdmVyaWZpZXIiLCAibG92ZXJzbGFiX3N0YWNrX3NoaWVsZCJdLCAiaWF0IjogMTc5MzIyODQ0OCwgImV4cCI6IDI1ODE2Mjg0NDh9.4pExEUgR59_OGrnO5YgWrk4jffo2fUPL4OQNAC3qWvzLKU4WL8i-9SUINYEK4yvJbKD4oH6jJkCH72GWowf6Dg
EOF

cat > "$STEAMOS_STAGE/install_steamos.sh" << 'EOF'
#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="$HOME/.local/bin"
APP_DIR="$HOME/.local/share/applications"
ICON_DIR="$HOME/.local/share/icons/hicolor/scalable/apps"
CONFIG_DIR="$HOME/.config/lodestone"

echo "================================================================================"
echo " LODESTONE — STEAMOS / STEAM DECK NON-COMMERCIAL INSTALLER"
echo "================================================================================"

mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR" "$CONFIG_DIR"

# 1. Install portable binary
echo "[1/4] Installing portable binary to $BIN_DIR/lodestone..."
cp -f "$SCRIPT_DIR/lodestone" "$BIN_DIR/lodestone"
chmod 0755 "$BIN_DIR/lodestone"

# 2. Install High-DPI Brand Icon
echo "[2/4] Installing scalable desktop icon..."
cp -f "$SCRIPT_DIR/lodestone.svg" "$ICON_DIR/lodestone.svg"

# 3. Install SteamOS / Desktop Mode .desktop Launcher
echo "[3/4] Creating SteamOS application launcher..."
cat > "$APP_DIR/lodestone.desktop" << DESK_EOF
[Desktop Entry]
Type=Application
Name=Lodestone
GenericName=Skyrim SE Mod Organizer & Debugger
Comment=Sovereign Gaming Mod Organizer, Load-Order Solver, Conflict Merger & Nexus Verifier for SteamOS / Proton
Exec=$BIN_DIR/lodestone app %u
TryExec=$BIN_DIR/lodestone
Icon=lodestone
Terminal=false
Categories=Game;Utility;
MimeType=x-scheme-handler/nxm;
Keywords=Skyrim;Mods;Nexus;MO2;LOOT;Proton;SteamDeck;Lodestone;Lodestone;
StartupWMClass=lodestone
DESK_EOF
chmod 0644 "$APP_DIR/lodestone.desktop"

# 4. Provision Pre-Signed Lifetime Non-Commercial Pro License
echo "[4/4] Provisioning Non-Commercial Pro Lifetime License..."
cp -f "$SCRIPT_DIR/license.jwt" "$CONFIG_DIR/license.jwt"

# Verify license
"$BIN_DIR/lodestone" license-status

echo "================================================================================"
echo " INSTALLATION SUCCESSFUL!"
echo "================================================================================"
echo "🎮 SteamOS Usage:"
echo "  * Desktop Mode : Launch 'Lodestone' from the Application Menu (Games/Utilities)"
echo "  * Gaming Mode  : Open Steam in Desktop Mode -> 'Games' menu ->"
echo "                   'Add a Non-Steam Game to My Library...' -> Check 'Lodestone' -> Add."
echo "                   You can then return to Gaming Mode and launch it with your Steam Deck controller!"
echo "  * Terminal     : ~/.local/bin/lodestone app"
echo "================================================================================"
EOF
chmod 0755 "$STEAMOS_STAGE/install_steamos.sh"

cat > "$STEAMOS_STAGE/README_STEAMOS.md" << 'EOF'
# Lodestone for SteamOS & Steam Deck (Non-Commercial Edition)

Sovereign Gaming Mod Organizer, Load-Order Solver, Subrecord Merger & Nexus Archive Verifier for **The Elder Scrolls V: Skyrim Special Edition** running on Valve's SteamOS / Steam Deck (Proton).

## What is Included
- **Zero-Dependency Native Binary**: Built specifically to run on SteamOS without disabling the immutable root filesystem (`steamos-readonly`).
- **Offline Non-Commercial Pro License**: Permanently unlocks the 3-Way Binary Auto-Patcher, Crash Doctor, High-Performance OverlayFS VFS, and LoversLab Shield.
- **Steam Deck Controller Friendly**: Supports native GTK3 trackpad and controller navigation.

## 1-Step Installation on Steam Deck

1. Switch your Steam Deck to **Desktop Mode** (Steam button -> Power -> Switch to Desktop).
2. Extract this archive anywhere (e.g. `Downloads` or `Documents`):
   ```bash
   tar -xzf Lodestone-SteamOS-NonCommercial-0.1.0.tar.gz
   cd Lodestone-SteamOS-NonCommercial-0.1.0
   ```
3. Run the installer:
   ```bash
   ./install_steamos.sh
   ```

## Add to Steam Gaming Mode (Handheld)

1. Open the Steam desktop client.
2. In the top menu, click **Games** -> **Add a Non-Steam Game to My Library...**
3. Select **Lodestone** from the list and click **Add Selected Programs**.
4. Double-click the **Return to Gaming Mode** icon on your desktop.
5. In Gaming Mode, find **Lodestone** in your Library under the **Non-Steam** tab!
EOF

/usr/bin/tar -C "$DIST_DIR" -czf "$DIST_DIR/Lodestone-SteamOS-NonCommercial-$VERSION.tar.gz" "Lodestone-SteamOS-NonCommercial-$VERSION"

rm -rf "$DEB_STAGE" "$TAR_STAGE" "$STEAMOS_STAGE"

echo "================================================================================"
echo " BUILT LODESTONE PORTABLE LINUX PACKAGES IN $DIST_DIR:"
echo "================================================================================"
ls -lh "$DIST_DIR"
