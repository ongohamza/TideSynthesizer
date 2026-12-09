#!/usr/bin/env bash
# Build the Tide Windows installer (NSIS EXE) on the Linux build host.
#
# Pipeline:
#   1. Ensure the Windows release-candidate binaries exist (standalone, CLAP, worker).
#   2. Ensure NSIS 3 (makensis.exe) is available under Wine. Acquisition (one-time,
#      cached in work/tools): download the NSIS 3.10 ZIP distribution and unzip it
#      (no GUI installer needed). makensis.exe is a console compiler that runs under
#      Wine; the resulting NSIS installer also runs under Wine, so install/uninstall
#      can be fully verified here. (Inno Setup was tried first: ISCC compiles fine,
#      but Inno's installer hits an unimplemented Wine API at runtime; NSIS avoids
#      that. packaging/Tide.iss is kept as a real-Windows alternative.)
#   3. Stage payload (rename tide.dll -> Tide.clap) + license files.
#   4. Compile packaging/Tide.nsi with makensis.exe under Wine.
#   5. Output: work/release-candidate/windows/installer/Tide-<ver>-win64-setup.exe
#      (+ SHA-256). dist/ is never touched.
#
# Usage: bash packaging/build-windows-installer.sh
set -euo pipefail

R="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$R"

export RUSTUP_HOME="$R/work/toolchain"
export CARGO_HOME="$R/work/cargo"
export RUSTUP_TOOLCHAIN=stable
export CARGO_TARGET_DIR="$R/work/target"
export WINEPREFIX="$R/work/wine-test"
export WINEDEBUG=-all

RC="$R/work/release-candidate"
MAKENSIS="$R/work/tools/nsis/nsis-3.10/makensis.exe"
VERSION="$(grep -m1 '^version' Cargo.toml | sed -E 's/.*"(.*)".*/\1/')"

echo "==> [1/5] Windows release-candidate binaries"
if [[ ! -f "$RC/windows/standalone/tide.exe" || ! -f "$RC/windows/clap/tide.dll" || ! -f "$RC/worker/tide-engine-worker-windows.exe" ]]; then
  echo "building Windows release binaries..."
  cargo build --release --locked --target x86_64-pc-windows-gnu --bin tide --features standalone
  cargo build --release --locked --target x86_64-pc-windows-gnu --lib
  cargo build --release --locked --target x86_64-pc-windows-gnu --bin tide-engine-worker --features protected-worker
  mkdir -p "$RC/windows/standalone" "$RC/windows/clap" "$RC/worker"
  cp "$R/work/target/x86_64-pc-windows-gnu/release/tide.exe" "$RC/windows/standalone/tide.exe"
  cp "$R/work/target/x86_64-pc-windows-gnu/release/tide.dll" "$RC/windows/clap/tide.dll"
  cp "$R/work/target/x86_64-pc-windows-gnu/release/tide-engine-worker.exe" "$RC/worker/tide-engine-worker-windows.exe"
fi
ls -la "$RC/windows/standalone/tide.exe" "$RC/windows/clap/tide.dll" "$RC/worker/tide-engine-worker-windows.exe"

echo "==> [2/5] NSIS compiler (makensis.exe under Wine)"
if [[ ! -f "$MAKENSIS" ]]; then
  echo "makensis.exe absent — acquiring NSIS 3.10 ZIP..."
  mkdir -p "$R/work/tools"
  ( cd "$R/work/tools"
    [[ -f nsis-3.10.zip ]] || curl -sL -o nsis-3.10.zip \
      "https://sourceforge.net/projects/nsis/files/NSIS%203/3.10/nsis-3.10.zip/download"
    unzip -q -o nsis-3.10.zip -d nsis
  )
fi
[[ -f "$MAKENSIS" ]] || { echo "ERROR: makensis.exe not available"; exit 1; }

echo "==> [3/5] Stage payload"
PAY="$R/packaging/payload"
rm -rf "$PAY"; mkdir -p "$PAY/licenses"
cp "$RC/windows/standalone/tide.exe"            "$PAY/Tide.exe"
cp "$RC/windows/clap/tide.dll"                  "$PAY/Tide.clap"
cp "$RC/worker/tide-engine-worker-windows.exe"  "$PAY/tide-engine-worker.exe"
cp "$R/packaging/LICENSE.txt"                   "$PAY/LICENSE.txt"
cp "$R/packaging/NOTICE.txt"                    "$PAY/NOTICE.txt"
cp "$R/packaging/licenses/"*                    "$PAY/licenses/"

# Factory preset JSON files for the installer's preset-folder page.
mkdir -p "$PAY/presets"
echo "    exporting factory presets into payload/presets..."
TIDE_PRESET_OUT="$PAY/presets" cargo test --release --locked --lib export_factory_preset_files -- --ignored >/dev/null 2>&1
PRESET_COUNT="$(find "$PAY/presets" -name '*.json' | wc -l)"
echo "    staged $PRESET_COUNT preset files"
[[ "$PRESET_COUNT" -ge 600 ]] || { echo "ERROR: preset payload incomplete ($PRESET_COUNT)"; exit 1; }

echo "==> [4/5] Compile installer with makensis under Wine"
mkdir -p "$RC/windows/installer"
( cd "$R/packaging" && timeout 600 wine "$MAKENSIS" -V2 Tide.nsi )

echo "==> [5/5] Output + checksum"
OUT="$RC/windows/installer/Tide-${VERSION}-win64-setup.exe"
[[ -f "$OUT" ]] || { echo "ERROR: installer not produced"; exit 1; }
( cd "$RC/windows/installer" && sha256sum "Tide-${VERSION}-win64-setup.exe" > "Tide-${VERSION}-win64-setup.exe.sha256" )
ls -la "$OUT"
cat "$OUT.sha256"
echo "DONE: $OUT"