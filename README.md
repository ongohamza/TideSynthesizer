# Tide

Tide is an eight-voice Rust wavetable instrument for Windows. The CLAP plugin and standalone EXE share the oscillator, parameters, factory patches and Iced Vulkan editor. Position scans seven frames. Attack, release, low-pass cutoff and output level are automatable. Factory patches are selectable in the editor and set the same five host parameters.

## Run overnight on this Arch workstation

```bash
cd "$HOME/Desktop/Tide"
./overnight --model inkling-uncensored
```

This launches a systemd user service and holds an idle/sleep inhibitor during the run. You can close the terminal. The Wine tests have their own virtual display. The service uses the existing local llama.cpp gateway. Model choices are `inkling-uncensored`, `inkling`, `bonsai` and `bonsai25`. Use `./start --model bonsai` for the same runner in the foreground.

```bash
journalctl --user -u tide-overnight -f
systemctl --user stop tide-overnight
```

The first command follows progress. Ctrl-C leaves the service running. The second stops the service. Relaunch the same start command to resume. `runs/progress.json` records the last activity and model feedback. `latest/quality.json` records the measurements of the published build.

## What the loop does

Each session rebuilds and verifies its starting point. Inkling or Bonsai then works on one audible frame, editor change or playable factory preset at a time. The loop measures five harmonic amplitudes in the compiled plugin for each of the five interior frames. The brief spans octave, reed, brass, hollow pipe and glass timbres between the sine and odd-harmonic endpoints. The oscillator and oscilloscope use the same frame data.

Editor proposals change colors, type size, spacing and handles. Each candidate renders the real Windows UI through Vulkan at two wavetable positions. Tests count visible controls, check text and waveform visibility, and compare color contrast and spacing. Additional polishing looks for clearer accent/trace separation and better-balanced lower margins. You can judge the visual result in `latest/editor.png`.

The loop also designs twelve factory patches across bass, keys, lead and pad. It interleaves patches with the sound and editor work, then spends more rounds on the bank once those release targets pass. It plays every patch through the Windows CLAP file, measuring attack, release, level and harmonic content. A new patch must differ audibly under these measurements. Once all slots are filled, replacements must improve the measured spread of the bank. The measurements represent this project's musical and visual briefs.

Every published build passes the native DSP tests, the Windows clap-validator, a Windows test host that checks note timing, stereo output, A4, polyphonic playback, morph automation, release to silence and the embedded Win32 editor, and a separate launch of the standalone EXE with a visible editor and dummy audio backend. Test hosts run in a private Wine prefix on a cookie-protected Xvfb display with a separate runtime directory and no connection to the KDE notification bus. The two previews, CLAP report, playback measurements, source, patch bank and executables accompany each accepted checkpoint.

The default polishing window is eight hours from launch. The runner continues beyond that if its sound or visual release targets are still missing. It can finish sooner with `--hours 0` once all release targets pass. `--rounds 3` is a hard stop for a short trial. Malformed model output, gateway outages, failed tests and non-improving changes feed diagnostics into retries with a bounded cooldown. `--attempts` controls the longer cooldown threshold. Only verified builds replace the `latest` link. The two most recent verified checkpoints are retained; old numbered stages and the supplied Inkling build are preserved. The base Rust workspace includes a working seed.

## Play it

From this directory, run the standalone with the Wine prefix and audio device of your choice.

```bash
wine "$PWD/latest/Tide.exe" --backend wasapi
```

Pass `--help` for audio and MIDI options. To install for 64-bit FL Studio in your default Wine prefix, close FL Studio and run:

```bash
install -Dm644 latest/Tide.clap "$HOME/.wine/drive_c/Program Files/Common Files/CLAP/Tide.clap"
```

Open **Options → Manage plugins → Find installed plugins**, then load Tide as a generator. The unattended checks exercise a real Win32 CLAP host in Wine. Scanning, audio device playback and saving an FL Studio project are separate host checks.

## Build dependencies

The launcher uses the prepared Rust toolchain, crate cache, pinned validator and private Wine prefix in this project’s `work/` directory. It uses Xvfb (Arch package `xorg-server-xvfb`, also cached locally under `work/tide-xvfb`), Arch's MinGW compiler, Wine, Python and Pillow, the installed NVIDIA Vulkan driver and the existing model gateway at 127.0.0.1:4097. Cargo fetches the lockfile offline first. The small Windows playback host builds against the included official CLAP 1.2.7 headers and license under `checks/sdk/`.
