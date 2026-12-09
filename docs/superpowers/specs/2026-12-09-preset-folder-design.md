# Preset Folder + Installer Choice — Design

**Intent:** Let the user scroll/play all 626 Serum 2 factory presets as real files in a Tide preset folder, change that folder in Settings, and choose it in the Windows installer.

**Goals:**
- 626 factory presets exist as `.json` files in `~/Documents/Tide/Presets` (default), seeded from the embedded bank on first run.
- Browser loads presets by scanning the folder (factory + user saves); Save As writes to disk.
- Settings: preset-folder text field + Browse picker, persisted; changing it rescans.
- Windows installer: choose preset folder (default `Documents\Tide`), install presets there, record the choice for the app.

**Non-goals:** CLAP preset-discovery provider (in-app browser is the surface); redistributing presets publicly (personal-use build only — Xfer permission needed for public redistribution).

**Anti-goals:** clobbering user-edited preset files on re-seed; breaking Init sound or the RT path; fatal errors on a corrupt preset file.

**Constraints:** PatchV2 JSON ≤256 KiB; invalid files skipped; folder IO off-RT; original host param IDs preserved; both platforms + installer updated.

**Approaches considered:**
1. *Folder scan + seed from embedded bank* (chosen): real files, configurable, installer-friendly; reuses theme-store scan/atomic-write + rfd picker patterns.
2. Keep embedded-only browser + add a separate user folder: rejected — user explicitly wants the factory presets *in* the folder.
3. Re-run the Serum converter against the Serum install at runtime: rejected — requires Serum present and is slower; the embedded bank is already converted.

**Decisions (builder calls):**
- Default dir `~/Documents/Tide/Presets`; `TIDE_PRESET_DIR` env override; prefs `preset_folder` overrides default.
- Config dir gains a Windows branch (`%APPDATA%\tide` else `%USERPROFILE%\.config\tide`).
- Installer writes `preset_folder` into the app's `appearance.json` so the app honors the chosen folder.
- Seeding writes only missing files (idempotent).

**Left to builder:** exact NSIS page layout; panel styling consistent with existing settings panels.
