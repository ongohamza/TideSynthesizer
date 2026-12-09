#!/usr/bin/env bash
# Verify the Tide Windows installer end-to-end under Wine:
# silent install -> assert install paths + ARP -> silent uninstall -> assert removal.
# Usage: bash packaging/test-windows-installer.sh
set -uo pipefail
R="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$R"
export WINEPREFIX="$R/work/wine-install-test"
export WINEDEBUG=-all
VERSION="$(grep -m1 '^version' Cargo.toml | sed -E 's/.*"(.*)".*/\1/')"
SETUP="$R/work/release-candidate/windows/installer/Tide-${VERSION}-win64-setup.exe"
PF="$WINEPREFIX/drive_c/Program Files"
PASS=0; FAIL=0
chk() { if eval "$2"; then echo "PASS $1"; PASS=$((PASS+1)); else echo "FAIL $1"; FAIL=$((FAIL+1)); fi; }

[[ -f "$SETUP" ]] || { echo "installer missing: $SETUP"; exit 1; }
mkdir -p "$WINEPREFIX"
timeout 200 wine wineboot -u >/dev/null 2>&1

echo "== silent install =="
timeout 300 wine "$SETUP" /S >/dev/null 2>&1
sleep 2
chk "standalone Tide.exe installed"      "[[ -f '$PF/Tide/Tide.exe' ]]"
chk "Protected worker installed"         "[[ -f '$PF/Tide/tide-engine-worker.exe' ]]"
chk "CLAP Tide.clap in Common Files"     "[[ -f '$PF/Common Files/CLAP/Tide.clap' ]]"
chk "LICENSE installed"                  "[[ -f '$PF/Tide/LICENSE.txt' ]]"
chk "NOTICE installed"                   "[[ -f '$PF/Tide/NOTICE.txt' ]]"
chk "font/CLAP licenses installed"       "[[ -f '$PF/Tide/licenses/Barlow-OFL.txt' ]]"
chk "uninstaller present"                "[[ -f '$PF/Tide/uninstall.exe' ]]"
chk "Start-menu shortcut"                "find '$WINEPREFIX/drive_c/users' -path '*Start Menu*Tide*' -name 'Tide.lnk' 2>/dev/null | grep -q ."
chk "factory presets installed"          "ls '$WINEPREFIX'/drive_c/users/*/Documents/Tide/Presets/*.json >/dev/null 2>&1"
chk "preset folder override written"     "find '$WINEPREFIX/drive_c/users' -name 'preset_folder.txt' -path '*tide*' 2>/dev/null | grep -q ."
chk "ARP DisplayName registered"         "timeout 60 wine reg query 'HKLM\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Tide' /v DisplayName 2>/dev/null | grep -q 'Tide ${VERSION}'"

echo "== silent uninstall =="
timeout 200 wine "$PF/Tide/uninstall.exe" /S >/dev/null 2>&1
sleep 2
chk "app dir removed"                    "[[ ! -d '$PF/Tide' ]]"
chk "Tide.clap removed"                  "[[ ! -f '$PF/Common Files/CLAP/Tide.clap' ]]"
chk "ARP key removed"                    "! timeout 60 wine reg query 'HKLM\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Tide' >/dev/null 2>&1"

echo "== installer test: $PASS PASS / $FAIL FAIL =="
[[ $FAIL -eq 0 ]]