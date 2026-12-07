# Tide Windows installer

Builds `Tide-<version>-win64-setup.exe`, a per-machine (admin) installer that places:

| Payload | Destination |
|---|---|
| `Tide.exe` (standalone) | `C:\Program Files\Tide\Tide.exe` |
| `tide-engine-worker.exe` (Protected helper) | `C:\Program Files\Tide\tide-engine-worker.exe` |
| `Tide.clap` (CLAP plugin) | `C:\Program Files\Common Files\CLAP\Tide.clap` |
| `LICENSE.txt`, `NOTICE.txt`, `licenses\` | `C:\Program Files\Tide\` |

It creates a Start-menu group "Tide" (app + uninstall), a desktop shortcut, and an
Add/Remove-Programs entry. The uninstaller removes the app folder, `Tide.clap`,
shortcuts and registry keys (it leaves the shared `CLAP` folder for other plugins).

## Build (on the Linux host)

```bash
bash packaging/build-windows-installer.sh
```

Steps: ensure Windows release-candidate binaries → ensure NSIS 3.10 (`makensis.exe`,
downloaded ZIP, cached in `work/tools/`) → stage `packaging/payload/` (renames
`tide.dll` → `Tide.clap`) → compile `packaging/Tide.nsi` with `makensis.exe` under
Wine → output `work/release-candidate/windows/installer/Tide-<ver>-win64-setup.exe`
(+ `.sha256`). `dist/` is never modified.

## Test (under Wine)

```bash
bash packaging/test-windows-installer.sh
```

Silent install → asserts install paths, licenses, Start-menu shortcut, ARP entry →
silent uninstall → asserts app dir, `Tide.clap`, and ARP key removed. **12/12 PASS.**
The installed `Tide.clap` also passes clap-validator (35/0/9 under Wine).

## Why NSIS (and the Inno alternative)

The plan first targeted Inno Setup. `ISCC.exe` (Inno 6.2.2, extracted with
`innoextract` because Inno's own GUI installer fails under Wine) compiles fine, and
`packaging/Tide.iss` is kept as a **real-Windows alternative**. However, the resulting
Inno installer hits an unimplemented Wine API at runtime (`System Error 120`), so it
cannot be verified on this host. NSIS installers run reliably under Wine, so NSIS is
the primary, fully-verified build. Both produce equivalent EXE installers with the
same layout. On real Windows either works; the Inno artifact is valid but untested here.

To build the Inno variant instead (real Windows / a Wine that supports it):
`wine work/tools/inno6/app/ISCC.exe packaging/Tide.iss`.

## Requirements & limitations

- **Windows 10+ x64**, administrator rights (Program Files / Common Files).
- Binaries are self-contained (only Windows system DLLs / UCRT); no VC++ redist or
  runtime DLLs bundled. Fonts/themes/factory data are embedded in the binaries.
- **Unsigned** installer → Windows SmartScreen will warn (no code-signing cert).
- The Wine install/uninstall test is **not** native-Windows-hardware proof; real-hardware
  install is UNVERIFIED here. The desktop shortcut under Wine maps to the host desktop.
- The Protected worker is bundled for the tested transport; live Protected mode/helper
  discovery is not yet wired (forward-looking, harmless).