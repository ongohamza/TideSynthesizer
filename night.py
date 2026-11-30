"""Improve Tide's audible wavetable and Vulkan editor against the last verified Windows build."""
import argparse
from contextlib import contextmanager
import fcntl
import json
import math
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from datetime import datetime

import loop as build
import visuals
import patches
from quiet_display import wine_display

ROOT, STATE = build.ROOT, build.STATE
# Normalized partial amplitudes in the Windows plugin's output, measured on held A4.
BRIEFS = [
    ("warm octave", [.79, .16, .03, .01, .01]),
    ("rounded reed", [.62, .05, .25, .02, .06]),
    ("bright brass", [.46, .24, .15, .09, .06]),
    ("hollow pipe", [.53, .015, .31, .015, .13]),
    ("glass", [.51, .10, .10, .06, .23]),
]
JOBS = ["palette", "frame1", "layout", "frame2", "frame3", "frame4", "frame5"]
ERRORS = (ValueError, TypeError, AttributeError, IndexError, KeyError, RuntimeError,
          OSError, subprocess.TimeoutExpired)


def read(path):
    return json.loads(path.read_text())


def write(path, value):
    tmp = path.with_suffix(".new")
    tmp.write_text(json.dumps(value, indent=2, allow_nan=False) + "\n")
    tmp.replace(path)


def winpath(path):
    return "Z:" + str(path.resolve()).replace("/", "\\")


def scores(spectra, design):
    # Zero means the design brief is satisfied. Every accepted step reduces one loss.
    contrast = lambda name: visuals.contrast(design[name], "18232c")
    palette = sum(max(0, target - contrast(name)) / target
                  for name, target in [("accent", 13), ("muted", 9), ("trace", 7)])
    layout = (18 - design["label"]) / 18 + (14 - design["thumb"]) / 14
    result = {"palette": palette, "layout": layout}
    for i, (_, target) in enumerate(BRIEFS, 1):
        result[f"frame{i}"] = sum(abs(a-b) for a, b in zip(spectra[i], target))
    return result


def clone_sources(previous, project):
    shutil.copytree(ROOT / "src", project / "src")
    # Compiler, UI and test updates travel forward while preserving accepted model edits.
    for file in ("src/dsp.rs", "src/frames.rs", "src/editor/design.rs", "src/presets.rs"):
        if (previous/file).is_file():
            shutil.copyfile(previous/file, project/file)
    shutil.copytree(ROOT / "checks", project / "checks")
    for name in ("Cargo.toml", "Cargo.lock", "bank.json", "design.json", "presets.json"):
        source = previous/name if name.endswith(".json") and (previous/name).is_file() else ROOT/name
        shutil.copyfile(source, project/name)


def verify(project, helpers):
    build.verify(project, project)
    presets = read(project/"presets.json")
    patch_input = project/"patch-test.txt"
    patch_input.write_text("".join(" ".join(map(str,row)) + "\n" for row in presets.values()))
    output = build.run(["/usr/bin/wine", helpers/"playback.exe", winpath(project/"Tide.clap")],
                       project, build.WINE, 75)
    patch_input.unlink()
    spectra = []
    patch_features = {}
    names = list(presets)
    for line in output.splitlines():
        if line.startswith("patch "):
            _, index, *numbers = line.split()
            values = list(map(float, numbers))
            if int(index) != len(patch_features) or len(values) != 8 or not all(map(math.isfinite, values)):
                raise ValueError("Invalid factory patch measurement: " + line)
            patch_features[names[int(index)]] = values
        if line.startswith("frame "):
            _, frame, *numbers = line.split()
            values = list(map(float, numbers))
            if int(frame) != len(spectra) or len(values) != 5 or not all(map(math.isfinite, values)):
                raise ValueError("Invalid playback spectra: " + line)
            spectra.append(values)
    if len(spectra) != 7:
        raise ValueError("Missing Windows playback measurements")
    if len(patch_features) != len(presets):
        raise ValueError("Factory patch playback checks incomplete")
    (project/"playback.txt").write_text(output)
    build.run(["cargo", "build", "--offline", "--locked", "--release", "--target", build.WIN,
               "--features", "preview", "--bin", "tide-preview"], project)
    build.run(["/usr/bin/wine", build.CACHE/"target"/build.WIN/"release/tide-preview.exe"],
              project, build.WINE, 90)
    design = read(project/"design.json")
    pixels = visuals.check(project, design)
    bottom = max(y for x,y in pixels["slider_handles"])
    detail = {
        "palette-finish": 1 / visuals.contrast(design["accent"], design["trace"]) +
                          .25 / visuals.contrast(design["accent"], design["muted"]),
        # Balance the space below the visible bottom handles with the panel's outer margin.
        "layout-finish": abs((pixels["size"][1] - bottom - 14) - (design["pad"] + 12)),
    }
    window = build.run(["/usr/bin/wine", helpers/"window.exe", winpath(project/"Tide.exe")],
                       project, build.WINE, 60)
    (project/"window.txt").write_text(window)
    return {"spectra": spectra, "loss": scores(spectra, design), "patch_features": patch_features,
            "patch_score": patches.score(patch_features), "detail": detail}


def propose(project, job, model, report, feedback):
    if job == "patch":
        return patches.propose(project, build.ask, model, feedback, report["patch_features"])
    design = read(project/"design.json")
    stage = job.removesuffix("-finish")
    if stage in visuals.STAGES:
        goal = ("Reach contrast ratios accent >=13, muted >=9 and trace >=7 against 18232c. "
                "Keep restrained colors, a lighter accent than muted, and distinct hues."
                if stage == "palette" else
                "Aim for 18 px control labels and 14 px handles. All five rows must fit the window. "
                "If controls clip, reduce padding or group spacing.")
        if stage == "palette":
            hints = {}
            for field, target in [("accent", 13), ("trace", 7), ("muted", 9)]:
                channels = visuals.rgb(design[field])
                for tint in range(101):
                    color = "".join(f"{round(v+(255-v)*tint/100):02x}" for v in channels)
                    if visuals.contrast(color, "18232c") >= target + .05:
                        hints[field] = color
                        break
            goal += f" A tint of the current colors that meets those ratios is {hints}."
        if job == "palette-finish":
            goal += " Improve accent-to-trace brightness separation while keeping all three contrast targets."
        elif job == "layout-finish":
            goal += " Balance bottom whitespace against the outer padding plus the 12 px panel inset."
        choice = visuals.proposal(build.ask, model, stage, design, goal + " " + feedback)
        new_loss = scores(report["spectra"], choice)[stage]
        if job != stage and new_loss > report["loss"][stage] + .0001:
            raise ValueError(f"Preserve the verified {stage} legibility. {goal}")
        if job == stage and new_loss >= report["loss"][job] - 1e-6:
            raise ValueError(f"Design {choice} does not improve {job}. {goal}")
        visuals.apply(project, choice)
        return choice

    index = int(job.removeprefix("frame"))
    name, target = BRIEFS[index-1]
    rows = read(project/"bank.json")
    old = rows[index-1]
    keys = ["fundamental", "second", "third", "fourth", "fifth"]
    measured = report["spectra"][index]
    corrected = [w*t/m if m > .0001 and w > 0 else t
                 for w,t,m in zip(old, target, measured)]
    hint = [round(10000*w/sum(corrected)) for w in corrected]
    prompt = (f"Design the {name} oscillator frame of a wavetable synth. "
              f"The Windows instrument measured harmonic fractions {measured}. "
              f"The musical brief calls for {target}. Choose weights for the five harmonics. "
              f"A filter-compensated estimate in integer units is {dict(zip(keys,hint))}. "
              "Return a JSON object with the five named integer weights in 0..10000. "
              f"Their total should be close to 10000. Previous feedback: {feedback or 'none'}.")
    choice = build.ask(model, prompt, {k: {"type": "integer", "minimum": 0, "maximum": 10000} for k in keys})
    raw = [choice[k] for k in keys]
    if not all(type(x) is int and 0 <= x <= 10000 for x in raw):
        raise ValueError(f"Invalid partial weights: {raw}")
    if sum(raw) < .1:
        raise ValueError("Provide audible harmonic amplitudes")
    row = [round(x/sum(raw), 7) for x in raw]
    if row == old:
        raise ValueError(f"Repeated frame {row}; use the measured harmonic error to adjust it")
    rows[index-1] = row
    write(project/"bank.json", rows)
    lines = ["    [" + ", ".join(str(float(v)) for v in r) + "]," for r in rows]
    (project/"src/frames.rs").write_text("pub const FRAMES: [[f32; 5]; 5] = [\n"
                                         + "\n".join(lines) + "\n];\n")
    return row


def ready(loss):
    return all(v <= (.06 if k.startswith("frame") else .018) for k,v in loss.items())


def next_job(loss, turn, polishing):
    # Continue refining after the musical and visual release gates clear.
    # The floor is lower than the release gate, but above measurement noise.
    order = JOBS[turn % len(JOBS):] + JOBS[:turn % len(JOBS)]
    for job in order:
        threshold = (.001 if job.startswith("frame") else .0001) if polishing else (
            .06 if job.startswith("frame") else .018)
        if loss[job] > threshold:
            return job
    return None


@contextmanager
def wine_session():
    original = build.WINE
    with wine_display(original, build.CACHE) as private:
        build.WINE = private
        try:
            yield
        finally:
            # Stop only this prefix's Wine helpers before their private X server exits.
            try:
                subprocess.run(["/usr/bin/wineserver", "-k"], env=private,
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=10)
            except (OSError, subprocess.TimeoutExpired):
                pass
            finally:
                build.WINE = original


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--model", choices=build.MODELS, default="inkling-uncensored")
    parser.add_argument("--hours", type=float, default=8,
                        help="polish for this many hours; keep working past this until release gates pass")
    parser.add_argument("--attempts", type=int, default=4, choices=range(1,11),
                        help="consecutive failures before the longer retry cooldown")
    parser.add_argument("--rounds", type=int, help="optional cap for a short trial, including baseline verification")
    args = parser.parse_args()
    if not math.isfinite(args.hours) or args.hours < 0 or (args.rounds is not None and args.rounds < 1):
        parser.error("hours must be finite and nonnegative, rounds positive")
    STATE.mkdir(exist_ok=True)
    lock = (STATE/"lock").open("a")
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        parser.exit(75, "A Tide loop is already running.\n")

    archive = STATE/"verified"
    archive.mkdir(exist_ok=True)
    progress = STATE/"progress.json"
    state = read(progress) if progress.exists() else {"turn": 0, "feedback": {}}
    def say(message):
        line = datetime.now().astimezone().isoformat(timespec="seconds") + " " + message
        print(line, flush=True)
        with (STATE/"loop.log").open("a") as log:
            print(line, file=log)
    def status(message):
        state["status"] = message
        state["model"] = args.model
        write(progress, state)

    # latest is the single commit point; interrupted work cannot replace a champion.
    latest = (ROOT/"latest").resolve()
    previous = latest if latest.parent == archive and (latest/"quality.json").is_file() else None
    if previous is None and latest.is_dir() and (latest/"design.json").is_file():
        legacy = latest
    else:
        legacy = None
    deadline = time.monotonic() + args.hours * 3600
    failures = rounds = 0
    checked_this_session = False
    def stop(signum, frame):
        raise KeyboardInterrupt
    signal.signal(signal.SIGTERM, stop)
    with tempfile.TemporaryDirectory(prefix="session-", dir=STATE) as workspace, wine_session():
        helpers = Path(workspace)
        while True:
            report = read(previous/"quality.json") if previous else None
            current_report = report if checked_this_session else None
            core_ready = bool(current_report and ready(report["loss"]))
            if core_ready and time.monotonic() >= deadline:
                status("ready"); say("Release gates passed. Overnight polishing window complete."); return
            if current_report is None:
                job = "baseline" if previous is None else "recheck"
            else:
                job = next_job(report["loss"], state["turn"], core_ready)
                if not core_ready and state["turn"] % 5 == 0 and len(report["patch_features"]) <= len(patches.NAMES):
                    job = "patch"
                if core_ready:
                    phase = state["turn"] % 8
                    if phase % 2 == 0:
                        job = "patch"
                    elif phase in (3, 7):
                        job = "palette-finish" if phase == 3 else "layout-finish"
                    elif job is None:
                        job = "patch"
            if args.rounds is not None and rounds >= args.rounds:
                status("trial limit reached"); return
            rounds += 1
            state["turn"] += 1
            status("checking " + job)
            say(f"{job} | {args.model} | round {rounds}")
            try:
                for name in ("playback", "window"):
                    exe = helpers/(name + ".exe")
                    if not exe.exists():
                        build.run(["x86_64-w64-mingw32-gcc", "-O2", "-Ichecks/sdk",
                                   f"checks/{name}.c", "-o", exe, "-lm"], ROOT)
                with tempfile.TemporaryDirectory(dir=helpers) as scratch:
                    candidate = Path(scratch)/"project"
                    clone_sources(previous or ROOT, candidate)
                    if legacy and not previous:
                        shutil.copyfile(legacy/"src/dsp.rs", candidate/"src/dsp.rs")
                        visuals.apply(candidate, read(legacy/"design.json"))
                    change = None
                    if current_report:
                        change = propose(candidate, job, args.model, report,
                                         state["feedback"].get(job, ""))
                    quality = verify(candidate, helpers)
                    if current_report:
                        before, after = report["loss"], quality["loss"]
                        if job == "patch":
                            previous_count = len(report["patch_features"])
                            features = quality["patch_features"]
                            if len(features) > previous_count:
                                if patches.distances(features)[change["preset"]] < .07:
                                    raise ValueError(f"Patch {change} sounds too close to an existing patch")
                            elif quality["patch_score"] <= report["patch_score"] + .0001:
                                raise ValueError(f"Patch {change} did not improve measured bank diversity "
                                                 f"({quality['patch_score']:.4f} vs {report['patch_score']:.4f})")
                        elif job.endswith("-finish"):
                            if quality["detail"][job] >= report["detail"][job] - .0001:
                                raise ValueError(f"{change} did not improve {job}: "
                                                 f"{quality['detail'][job]:.4f} vs {report['detail'][job]:.4f}")
                        elif after[job] >= before[job] - .00001:
                            raise ValueError(f"Proposal {change} measured loss {after[job]:.5f}; "
                                             f"must improve {before[job]:.5f}")
                        if any(after[k] > before[k] + .0001 for k in JOBS if k != job):
                            raise ValueError(f"Another measured target regressed: {after}")
                    generation = report["generation"] + 1 if report else 0
                    quality.update(generation=generation, job=job, model=args.model, change=change,
                                   ready=ready(quality["loss"]))
                    write(candidate/"quality.json", quality)
                    # Unique destination also tolerates a crash between rename and publish.
                    dest = archive / f"build-{generation:05}-{time.time_ns()}"
                    candidate.rename(dest)
                    build.publish(dest)
                    previous = dest
                    checked_this_session = True
                failures = 0
                state["feedback"].pop(job, None)
                status("release gates passed; polishing" if quality["ready"] else "improving")
                label = change["preset"] if job == "patch" else job
                say(f"Accepted build {generation} ({label}); {len(quality['patch_features'])} presets. Loss: " +
                    " ".join(f"{k}={v:.3f}" for k,v in quality["loss"].items()))
                # Keep the current and immediately preceding release in this runner's archive.
                for old in sorted(archive.glob("build-*"), reverse=True)[2:]:
                    if old != previous:
                        shutil.rmtree(old)
            except ERRORS as exc:
                failures += 1
                diagnostic = str(exc)[-2000:]
                state["feedback"][job] = diagnostic
                delay = min(300, 5 * 2 ** min(failures-1, 6))
                if failures >= args.attempts:
                    delay = max(60, delay)
                status("retrying")
                say(f"Rejected {job}: {diagnostic}. Resuming automatically.")
                if args.rounds is None or rounds < args.rounds:
                    time.sleep(delay)


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        sys.exit("Stopped. The last verified build is available in latest/.")
