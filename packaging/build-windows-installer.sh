#!/usr/bin/env bash
# Build the Tide Windows installer (Inno Setup EXE) on the Linux build host.
#
# Pipeline:
#   1. Ensure the Windows release-candidate binaries exist (standalone, CLAP, worker).
#   2. Ensure the Inno Setup 6 console compiler (ISCC.exe) is available under Wine.
#      Acquisition (one-time, cached in work/tools): the Inno 6.2.2 installer is
#      extracted with innoextract (its GUI installer fails under Wine), yielding
#      work/tools/inno6/app/ISCC.exe. Inno 7 / 6.4 installers fail under Wine; 6.2.2
#      extracts cleanly and ISCC (console) runs fine.
#   3. Stage payload (rename tide.dll -> Tide.clap) + license files.
#   4. Compile packaging/Tide.iss with ISCC.exe under Wine.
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
ISCC="$R/work/tools/inno6/app/ISCC.exe"
VERSION="$(grep -m1 '^version' Cargo.toml | sed -E 's/.*"(.*)".*/\1/')"

echo "==> [1/5] Windows release-candidate binaries"
for f in "$RC/windows/standalone/tide.exe" "$RC/windows/clap/tide.dll" "$RC/worker/tide-engine-worker-windows.exe"; do
  if [[ ! -f "$f" ]]; then
    echo "missing $f — building Windows release binaries..."
    cargo build --release --locked --target x86_64-pc-windows-gnu --bin tide --features standalone
    cargo build --release --locked --target x86_64-pc-windows-gnu --lib
    cargo build --release --locked --target x86_64-pc-windows-gnu --bin tide-engine-worker --features protected-worker
    mkdir -p "$RC/windows/standalone" "$RC/windows/clap" "$RC/worker"
    cp "$R/work/target/x86_64-pc-windows-gnu/release/tide.exe" "$RC/windows/standalone/tide.exe"
    cp "$R/work/target/x86_64-pc-windows-gnu/release/tide.dll" "$RC/windows/clap/tide.dll"
    cp "$R/work/target/x86_64-pc-windows-gnu/release/tide-engine-worker.exe" "$RC/worker/tide-engine-worker-windows.exe"
    break
  fi
done
ls -la "$RC/windows/standalone/tide.exe" "$RC/windows/clap/tide.dll" "$RC/worker/tide-engine-worker-windows.exe"

echo "==> [2/5] Inno Setup compiler (ISCC.exe under Wine)"
if [[ ! -f "$ISCC" ]]; then
  echo "ISCC.exe absent — acquiring Inno Setup 6.2.2 + innoextract..."
  mkdir -p "$R/work/tools"
  ( cd "$R/work/tools"
    [[ -f innosetup-6.2.2.exe ]] || curl -sL -o innosetup-6.2.2.exe \
      "https://github.com/jrsoftware/issrc/releases/download/is-6_2_2/innosetup-6.2.2.exe"
    if [[ ! -x innoextract-1.9-linux/innoextract ]]; then
      curl -sL -o innoextract.tar.xz \
        "https://github.com/dscharrer/innoextract/releases/download/1.9/innoextract-1.9-linux.tar.xz"
      tar xf innoextract.tar.xz
    fi
    rm -rf inno6
    ./innoextract-1.9-linux/innoextract -d inno6 innosetup-6.2.2.exe
  )
fi
[[ -f "$ISCC" ]] || { echo "ERROR: ISCC.exe not available"; exit 1; }

echo "==> [3/5] Stage payload"
PAY="$R/packaging/payload"
rm -rf "$PAY"; mkdir -p "$PAY/licenses"
cp "$RC/windows/standalone/tide.exe"            "$PAY/Tide.exe"
cp "$RC/windows/clap/tide.dll"                  "$PAY/Tide.clap"
cp "$RC/worker/tide-engine-worker-windows.exe"  "$PAY/tide-engine-worker.exe"
cp "$R/packaging/LICENSE.txt"                   "$PAY/LICENSE.txt"
cp "$R/packaging/NOTICE.txt"                    "$PAY/NOTICE.txt"
cp "$R/packaging/licenses/"*                    "$PAY/licenses/"

echo "==> [4/5] Compile installer with ISCC under Wine"
mkdir -p "$RC/windows/installer"
# Wine maps / to Z:. Convert the repo path to a Windows path for ISCC.
WIN_R="Z:$(printf '%s' "$R" | sed 's#/#\\#g')"
( cd "$R/packaging" && timeout 600 wine "$ISCC" "${WIN_R}\\packaging\\Tide.iss" )

echo "==> [5/5] Output + checksum"
OUT="$RC/windows/installer/Tide-${VERSION}-win64-setup.exe"
[[ -f "$OUT" ]] || { echo "ERROR: installer not produced"; exit 1; }
( cd "$RC/windows/installer" && sha256sum "Tide-${VERSION}-win64-setup.exe" > "Tide-${VERSION}-win64-setup.exe.sha256" )
ls -la "$OUT"
cat "$OUT.sha256"
echo "DONE: $OUT"