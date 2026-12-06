#!/usr/bin/env bash
# Download busybox-w32 into src-tauri/busybox/ for the Windows installer.
# Usage: BUSYBOX_URL=<release url to busybox64.exe> BUSYBOX_SHA256=<hash> scripts/fetch-busybox.sh
# Then build with: pnpm tauri build --config src-tauri/tauri.busybox.conf.json (Windows only).
# The binary is GPLv2 and is not kept in git; see THIRD_PARTY.md.
set -euo pipefail
: "${BUSYBOX_URL:?set BUSYBOX_URL to the busybox-w32 release asset (https://frippery.org/busybox/)}"
: "${BUSYBOX_SHA256:?set BUSYBOX_SHA256 to the expected sha256 of that file}"
dest="$(dirname "$0")/../src-tauri/busybox"
mkdir -p "$dest"
curl -fsSL "$BUSYBOX_URL" -o "$dest/busybox.exe"
echo "$BUSYBOX_SHA256  $dest/busybox.exe" | sha256sum -c -
