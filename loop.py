#!/usr/bin/env python3
"""Windows builds, CLAP validation and the local model gateway used by Tide."""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
from urllib.request import Request, urlopen

ROOT = Path(__file__).resolve().parent
CACHE = ROOT / "work"
STATE = ROOT / "runs"
WIN = "x86_64-pc-windows-gnu"
MODELS = {"bonsai": "qwen-bonsai", "inkling": "inkling-2-mini",
          "inkling-uncensored": "inkling-2-mini-uncensored", "bonsai25": "qwen-bonsai25-uncensored"}
DSP_TESTS = ("bright", "blend", "attack", "release", "lowpass")
ENV = dict(os.environ, RUSTUP_HOME=str(CACHE/"toolchain"), CARGO_HOME=str(CACHE/"cargo"),
           CARGO_TARGET_DIR=str(CACHE/"target"), RUSTUP_TOOLCHAIN="stable")
WINE = dict(ENV, WINEPREFIX=str(CACHE/"wine-test"), WINEDEBUG="-all", WGPU_BACKEND="vulkan")
VALIDATOR = CACHE/"validator/bin/clap-validator.exe"

def run(args, cwd, env=ENV, timeout=600):
    # Wine helpers may inherit stdout and outlive the executable.
    with tempfile.TemporaryFile() as capture:
        p = subprocess.run(list(map(str,args)), cwd=cwd, env=env, stdout=capture,
                           stderr=subprocess.STDOUT, timeout=timeout)
        capture.seek(0)
        output=capture.read().decode(errors="replace")
    if p.returncode:
        raise RuntimeError(f"{args[0]} exited {p.returncode}\n{output[-4500:]}")
    return output

def ask(model,prompt,properties):
    body = {"model": MODELS[model], "messages":[{"role":"user","content":prompt}],
            "temperature":0.25, "reasoning_effort":"none", "reasoning_budget_tokens":64, "max_tokens":1024, "response_format":{"type":"json_schema","json_schema":{"name":"patch","schema":{"type":"object","properties":properties,"required":list(properties),"additionalProperties":False}}},
            "chat_template_kwargs":{"enable_thinking":False}}
    key = (Path.home()/"ai/local-models/profiles/api-key").read_text().strip()
    req=Request("http://127.0.0.1:4097/v1/chat/completions",data=json.dumps(body).encode(),
                headers={"Content-Type":"application/json","Authorization":"Bearer "+key})
    with urlopen(req,timeout=360) as r:
        reply = json.load(r)["choices"][0]
    content = (reply["message"].get("content") or "").strip()
    if content.startswith("```") and content.endswith("```"):
        content = re.sub(r"^```(?:json)?\s*|\s*```$", "", content)
    try:
        return json.loads(content)
    except ValueError as exc:
        raise ValueError(f"Invalid model JSON (finish={reply.get('finish_reason')}, "
                         f"reply={content[:160]!r})") from exc

def passing_report(output):
    report = re.sub(r"\x1b\[[0-?]*[ -/]*[@-~]", "", output)
    summary = re.search(r"(?m)^\s*(\d+) tests run, (\d+) passed, (\d+) failed, (\d+) warnings?, (\d+) skipped\s*$", report)
    if summary:
        total, passed, failed, warnings, skipped = map(int, summary.groups())
        if passed > 0 and failed == 0 and total == passed + warnings + skipped:
            return report
    raise RuntimeError("Missing passing CLAP report: " + report[-1200:])

def verify(project, folder):
    test=folder/"audio-tests"
    run(["rustc","--edition=2024","--test","checks/audio.rs","-o",test],project)
    for name in DSP_TESTS:
        report = run([test,"--exact",name],project)
        if "1 passed; 0 failed;" not in report:
            raise RuntimeError(f"Missing passing Rust test for {name}: {report}")
    common=["cargo","build","--locked","--offline","--release","--target",WIN]
    run(common+["--lib"],project)
    built=CACHE/"target"/WIN/"release"
    plugin=folder/"Tide.clap"
    shutil.copy2(built/"tide.dll",plugin)
    run(common+["--features","standalone","--bin","tide"],project)
    shutil.copy2(built/"tide.exe",folder/"Tide.exe")
    winpath="Z:"+str(plugin).replace("/","\\")
    validation=run(["/usr/bin/wine",VALIDATOR,"validate","--in-process","--only-failed",winpath],
                   project,env=WINE,timeout=120)
    (folder/"validation.txt").write_text(passing_report(validation))
    helptext=run(["/usr/bin/wine",folder/"Tide.exe","--help"],project,env=WINE,timeout=60)
    if "--backend" not in helptext: raise RuntimeError("Standalone help did not reach the audio CLI")
    test.unlink()

def publish(current):
    link=ROOT/".latest-next"
    link.unlink(missing_ok=True)
    link.symlink_to(current.relative_to(ROOT),target_is_directory=True)
    link.replace(ROOT/"latest")

if __name__ == "__main__":
    from night import main
    try:
        main()
    except KeyboardInterrupt:
        sys.exit("Stopped. Rerun to resume from the last verified build.")
