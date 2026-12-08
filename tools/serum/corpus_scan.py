#!/usr/bin/env python3
"""Serum 2 factory-preset corpus scanner for Tide (P0 baseline tool).

Decodes every .SerumPreset under <root>/Presets/Factory (XferJson container +
zstd CLI + minimal stdlib CBOR decoder), aggregates feature-usage statistics,
and checks that all referenced content (wavetables, samples, SFZ refs, IRs)
resolves under <root>. Dependency-free: python3 stdlib + /usr/bin/zstd.

Usage:
  python3 tools/serum/corpus_scan.py [--root DIR] [--json OUT] [--check]

--check asserts the P0 baseline expectations (626 presets, 0 decode failures,
0 missing wavetables/samples after path normalization) and exits non-zero on
violation. No Xfer content is copied or emitted; only statistics and paths.
"""
import argparse
import collections
import json
import os
import re
import struct
import subprocess
import sys

DEFAULT_ROOT = os.path.expanduser("~/Documents/Xfer/Serum 2 Presets")


def decode_preset(path):
    data = open(path, "rb").read()
    if data[:9] != b"XferJson\x00":
        raise ValueError("bad magic")
    jlen = struct.unpack("<Q", data[9:17])[0]
    meta = json.loads(data[17:17 + jlen])
    off = 17 + jlen
    usize, enc = struct.unpack("<II", data[off:off + 8])
    if enc != 2:
        raise ValueError("encoding %d" % enc)
    raw = subprocess.run(["zstd", "-dc"], input=data[off + 8:],
                         capture_output=True).stdout
    if len(raw) != usize:
        raise ValueError("size mismatch %d != %d" % (len(raw), usize))
    return meta, Cbor(raw).decode()


class Cbor:
    """Minimal CBOR decoder (definite lengths; Serum's subset)."""

    def __init__(self, raw):
        self.raw = raw
        self.pos = 0

    def rd(self, n):
        b = self.raw[self.pos:self.pos + n]
        self.pos += n
        if len(b) != n:
            raise ValueError("truncated CBOR")
        return b

    def arg(self, ai):
        if ai < 24:
            return ai
        if ai == 24:
            return self.rd(1)[0]
        if ai == 25:
            return struct.unpack(">H", self.rd(2))[0]
        if ai == 26:
            return struct.unpack(">I", self.rd(4))[0]
        if ai == 27:
            return struct.unpack(">Q", self.rd(8))[0]
        raise ValueError("indefinite/reserved ai %d" % ai)

    def decode(self):
        b = self.rd(1)[0]
        mt, ai = b >> 5, b & 31
        if mt == 7:
            if ai == 25:
                return struct.unpack(">e", self.rd(2))[0]
            if ai == 26:
                return struct.unpack(">f", self.rd(4))[0]
            if ai == 27:
                return struct.unpack(">d", self.rd(8))[0]
            if ai == 20:
                return False
            if ai == 21:
                return True
            if ai == 22:
                return None
            raise ValueError("simple %d" % ai)
        n = self.arg(ai)
        if mt == 0:
            return n
        if mt == 1:
            return -1 - n
        if mt == 2:
            return self.rd(n)
        if mt == 3:
            return self.rd(n).decode("utf-8", "replace")
        if mt == 4:
            return [self.decode() for _ in range(n)]
        if mt == 5:
            d = {}
            for _ in range(n):
                k = self.decode()
                d[k] = self.decode()
            return d
        if mt == 6:
            return self.decode()
        raise ValueError("major type %d" % mt)


def pp(mod):
    """plainParams dict, or {} for the 'default' sentinel / absent."""
    if not isinstance(mod, dict):
        return {}
    p = mod.get("plainParams")
    return p if isinstance(p, dict) else {}


def norm_rel(p):
    return re.sub(r"/+", "/", p.replace("\\", "/")).lstrip("/")


def exists_ci(path):
    """Case-insensitive filename fallback: the library was authored on Windows."""
    if os.path.exists(path):
        return True
    head, tail = os.path.split(os.path.normpath(path))
    if not tail:
        return False
    try:
        matches = [e for e in os.listdir(head) if e.lower() == tail.lower()]
    except OSError:
        return False
    return len(matches) == 1 and os.path.exists(os.path.join(head, matches[0]))


def sfz_sample_refs(sfz):
    """SFZ convention: sample= value runs to end of line (spaces allowed)."""
    refs = []
    for line in sfz.splitlines():
        i = line.find("sample=")
        if i >= 0:
            refs.append(line[i + 7:].strip())
    return refs


def scan(root):
    factory = os.path.join(root, "Presets", "Factory")
    tables = os.path.join(root, "Tables")
    samples = os.path.join(root, "Samples")
    multi = os.path.join(root, "Multisamples")
    impulses = os.path.join(root, "Impulses")
    sfz_bases = []
    for dp, _, _ in os.walk(multi):
        sfz_bases.append(dp)

    presets, fails = [], []
    agg = {k: collections.Counter() for k in (
        "versions", "tags", "osc_types", "engines", "engine_combos", "filters",
        "fx", "fx_type_ids", "dist_modes", "reverb_types", "lfo_modes",
        "lfo_types", "sub_shapes", "noise_types", "warp_keys", "warp_modes",
        "sources", "dests", "slots", "envs", "lfos", "mono", "poly", "routing",
        "arp", "categories")}
    wt_paths, samp_paths, sfz_refs, ir_paths = set(), set(), set(), set()
    fx_heaviest = (0, None)

    for dp, _, files in os.walk(factory):
        for f in sorted(files):
            if not f.endswith(".SerumPreset"):
                continue
            path = os.path.join(dp, f)
            rel = os.path.relpath(path, factory)
            try:
                meta, t = decode_preset(path)
            except Exception as e:
                fails.append({"file": rel, "error": str(e)})
                continue
            rec = {"file": rel, "name": meta.get("presetName", ""),
                   "author": meta.get("presetAuthor", ""),
                   "tags": meta.get("tags", []),
                   "version": meta.get("productVersion", "?")}
            agg["versions"][rec["version"]] += 1
            agg["tags"][tuple(sorted(rec["tags"]))] += 1
            agg["categories"][rel.split(os.sep)[0]] += 1
            eng, osctypes = set(), []
            wts, samps, sfzs, irs = [], [], [], []
            for i in range(3):
                o = t.get("Oscillator%d" % i, {})
                ty = pp(o).get("kParamType", "kOsc_Wavetable")
                osctypes.append(ty)
                agg["osc_types"][ty] += 1
                wt = o.get("WTOsc%d" % i, {})
                if isinstance(wt, dict):
                    for k, v in pp(wt).items():
                        agg["warp_keys"][k] += 1
                        if isinstance(v, str) and "Warp" in k:
                            agg["warp_modes"]["%s=%s" % (k, v)] += 1
                    if wt.get("relativePathToWT"):
                        rp = norm_rel(wt["relativePathToWT"])
                        wts.append(rp)
                        wt_paths.add(rp)
                        eng.add("WT")
                so = o.get("SampleOsc%d" % i, {})
                if isinstance(so, dict) and so.get("samplePathRelative"):
                    rp = norm_rel(so["samplePathRelative"])
                    samps.append(rp)
                    samp_paths.add(rp)
                    eng.add("Sample")
                ms = o.get("MultiSampleOsc%d" % i, {})
                if isinstance(ms, dict) and ms.get("embedded_sfz"):
                    eng.add("MultiSample")
                    for r in sfz_sample_refs(ms["embedded_sfz"]):
                        rr = norm_rel(r)
                        sfzs.append(rr)
                        sfz_refs.add(rr)
                if ty == "kOsc_Granular" or pp(o.get("GranularOsc%d" % i, {})):
                    eng.add("Granular")
                if ty == "kOsc_Spectral" or pp(o.get("SpectralOsc%d" % i, {})):
                    eng.add("Spectral")
            noise = t.get("Oscillator3", {}).get("NoiseOsc3", {})
            if pp(t.get("Oscillator3", {})).get("kParamEnable", 0) or pp(noise):
                eng.add("Noise")
                nt = pp(noise).get("kParamNoiseType")
                if nt:
                    agg["noise_types"][nt] += 1
            if pp(t.get("Oscillator4", {})):
                eng.add("Sub")
                sh = pp(t.get("Oscillator4", {}).get("SubOsc4", {})).get("kParamShape")
                if sh:
                    agg["sub_shapes"][sh] += 1
            agg["engine_combos"][tuple(sorted(eng))] += 1
            for e in eng:
                agg["engines"][e] += 1
            rec["engines"] = sorted(eng)
            rec["osc_types"] = osctypes
            rec["wt"], rec["samples"], rec["sfz"], rec["ir"] = wts, samps, sfzs, irs
            for i in range(2):
                agg["filters"][pp(t.get("VoiceFilter%d" % i, {})).get("kParamType", "(default)")] += 1
            nfx = 0
            for r in range(3):
                for fx in (t.get("FXRack%d" % r, {}).get("FX") or []):
                    if not isinstance(fx, dict):
                        continue
                    for k, v in fx.items():
                        if k.startswith("FX") and isinstance(v, dict):
                            nfx += 1
                            agg["fx"][k] += 1
                            if "type" in fx:
                                agg["fx_type_ids"]["%s=%s" % (k, fx["type"])] += 1
                            fp = pp(v)
                            if k == "FXDistortion" and fp.get("kParamMode"):
                                agg["dist_modes"][fp["kParamMode"]] += 1
                                rec.setdefault("dist_drives", []).append(fp.get("kParamDrive", 0))
                            if k == "FXReverb" and fp.get("kParamType"):
                                agg["reverb_types"][str(fp["kParamType"])] += 1
                            if k == "FXConv" and v.get("relativePathToIR"):
                                rp = norm_rel(v["relativePathToIR"])
                                irs.append(rp)
                                ir_paths.add(rp)
            rec["fx_count"] = nfx
            if nfx > fx_heaviest[0]:
                fx_heaviest = (nfx, rel)
            act, srcs, dsts = 0, [], []
            for i in range(64):
                ms = t.get("ModSlot%d" % i, {})
                if isinstance(ms, dict) and ms.get("source"):
                    act += 1
                    s = ms["source"]
                    sid = s[0] if isinstance(s, list) else s
                    srcs.append(sid)
                    agg["sources"][sid] += 1
                    d = (ms.get("destModuleTypeString", "?"), ms.get("destModuleParamName", "?"))
                    dsts.append(d)
                    agg["dests"][d] += 1
            agg["slots"][act] += 1
            rec["slots"], rec["sources"] = act, srcs
            ne = sum(1 for i in range(4) if pp(t.get("Env%d" % i, {})))
            agg["envs"][ne] += 1
            nl = 0
            for i in range(10):
                lfo = t.get("LFO%d" % i, {})
                if pp(lfo) or (isinstance(lfo, dict) and lfo.get("curveData")):
                    nl += 1
                    agg["lfo_modes"][pp(lfo).get("kParamMode", "(default)")] += 1
                    if pp(lfo).get("kParamType"):
                        agg["lfo_types"][pp(lfo)["kParamType"]] += 1
            agg["lfos"][nl] += 1
            rec["envs"], rec["lfos"] = ne, nl
            g = pp(t.get("Global0", {}))
            agg["mono"][g.get("kParamMonoToggle", 0)] += 1
            agg["poly"][g.get("kParamPolyCount", "(default)")] += 1
            rec["mono"] = g.get("kParamMonoToggle", 0)
            for i in range(7):
                agg["routing"][pp(t.get("RoutingSlot%d" % i, {})).get("kParamRoutingDest", "(default)")] += 1
            arp_on = bool(pp(t.get("Arp0", {})).get("kParamEnabled", 0))
            agg["arp"][arp_on] += 1
            rec["arp"] = arp_on
            presets.append(rec)

    def resolves(rp, bases):
        return any(exists_ci(os.path.normpath(os.path.join(b, rp))) for b in bases)

    wt_missing = sorted(p for p in wt_paths if not exists_ci(os.path.join(tables, p)))
    samp_missing = sorted(p for p in samp_paths if not exists_ci(os.path.join(samples, p)))
    sfz_missing = sorted(p for p in sfz_refs if not resolves(p, sfz_bases))
    ir_missing = sorted(p for p in ir_paths if not exists_ci(os.path.join(impulses, p)))
    maze = []
    for dp, _, fs in os.walk(impulses):
        for f in fs:
            if "maze" in f.lower():
                maze.append(os.path.relpath(os.path.join(dp, f), impulses))

    picked = set()

    def pick(pred, exclude_cats=()):
        for r in sorted(presets, key=lambda r: r["file"]):
            if r["file"] in picked or r["file"].split(os.sep)[0] in exclude_cats:
                continue
            if pred(r):
                picked.add(r["file"])
                return r["file"]
        return None

    listening = {}
    listening["808-bass"] = pick(lambda r: r["file"].startswith("Bass/808/")) or pick(lambda r: r["file"].startswith("Bass/"))
    listening["wt-morph-pad"] = pick(lambda r: r["file"].startswith("Pad/") and set(r["engines"]) <= {"WT", "Sub", "Noise"} and r["slots"] >= 15)
    listening["multisample-piano"] = pick(lambda r: r["file"].startswith("Piano/") and "MultiSample" in r["engines"])
    listening["mono-lead"] = pick(lambda r: r["file"].startswith("Lead/") and "Mono" in r["tags"])
    listening["granular"] = pick(lambda r: "Granular" in r["engines"], ("Arp",))
    listening["spectral"] = pick(lambda r: "Spectral" in r["engines"], ("Arp",))
    listening["arp"] = pick(lambda r: r["arp"] or "Arp" in r["tags"])
    listening["fx-heavy"] = fx_heaviest[1] or pick(lambda r: r["fx_count"] >= 8)
    if fx_heaviest[1]:
        picked.add(fx_heaviest[1])
    listening["sub-heavy"] = pick(lambda r: r["file"].startswith("Bass/") and "Sub" in r["engines"] and "WT" in r["engines"])
    listening["dist-heavy"] = pick(lambda r: any(d > 20 for d in r.get("dist_drives", [])), ("Arp",))
    listening["conv-reverb"] = pick(lambda r: r["ir"], ("Arp",))

    def fx_pick(want_all):
        for r in sorted(presets, key=lambda r: r["file"]):
            if r["file"] in picked or r["file"].split(os.sep)[0] == "Arp":
                continue
            try:
                _, t = decode_preset(os.path.join(factory, r["file"]))
            except Exception:
                continue
            keys = set()
            for rack in range(3):
                for fx in (t.get("FXRack%d" % rack, {}).get("FX") or []):
                    if isinstance(fx, dict):
                        keys.update(k for k in fx if k.startswith("FX"))
            if want_all <= keys:
                picked.add(r["file"])
                return r["file"]
        return None
    listening["chorus-wide"] = fx_pick({"FXChorus", "FXHyperD"})

    return {
        "root": root, "decoded": len(presets), "fails": fails,
        "presets": presets,
        "aggregates": {k: {str(kk): vv for kk, vv in v.items()} for k, v in agg.items()},
        "resolution": {
            "wt_unique": len(wt_paths), "wt_missing": wt_missing,
            "sample_unique": len(samp_paths), "sample_missing": samp_missing,
            "sfz_unique": len(sfz_refs), "sfz_missing": sfz_missing,
            "ir_unique": len(ir_paths), "ir_missing": ir_missing,
            "maze_search": maze,
        },
        "listening": listening,
    }


def fmt_counter(c, top=None):
    items = sorted(c.items(), key=lambda kv: (-kv[1], str(kv[0])))
    if top:
        items = items[:top]
    return ", ".join("%s:%s" % (k, v) for k, v in items)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--root", default=DEFAULT_ROOT)
    ap.add_argument("--json", metavar="OUT", help="write full results as JSON")
    ap.add_argument("--check", action="store_true", help="assert P0 baseline expectations")
    args = ap.parse_args()
    res = scan(args.root)
    agg, rez = res["aggregates"], res["resolution"]
    print("PRESETS decoded=%d fails=%d" % (res["decoded"], len(res["fails"])))
    for f in res["fails"][:5]:
        print("  FAIL", f)
    print("VERSIONS:", fmt_counter(agg["versions"]))
    print("CATEGORIES:", fmt_counter(agg["categories"]))
    print("OSC TYPES:", fmt_counter(agg["osc_types"]))
    print("ENGINES:", fmt_counter(agg["engines"]))
    print("ENGINE COMBOS:", fmt_counter(agg["engine_combos"], 15))
    print("FILTERS:", fmt_counter(agg["filters"], 30))
    print("FX:", fmt_counter(agg["fx"]))
    print("FX TYPE IDS:", fmt_counter(agg["fx_type_ids"]))
    print("DIST MODES:", fmt_counter(agg["dist_modes"]))
    print("REVERB TYPES:", fmt_counter(agg["reverb_types"]))
    print("LFO MODES:", fmt_counter(agg["lfo_modes"]))
    print("LFO TYPES:", fmt_counter(agg["lfo_types"]))
    print("SUB SHAPES:", fmt_counter(agg["sub_shapes"]))
    print("NOISE TYPES:", fmt_counter(agg["noise_types"]))
    print("WARP KEYS:", fmt_counter(agg["warp_keys"], 20))
    print("WARP MODES:", fmt_counter(agg["warp_modes"], 30))
    print("SOURCES:", fmt_counter(agg["sources"], 35))
    print("DESTS:", fmt_counter(agg["dests"], 25))
    print("SLOTS dist:", fmt_counter(agg["slots"]))
    print("ENVS dist:", fmt_counter(agg["envs"]))
    print("LFOS dist:", fmt_counter(agg["lfos"]))
    print("MONO:", fmt_counter(agg["mono"]), "POLY:", fmt_counter(agg["poly"], 10))
    print("ROUTING:", fmt_counter(agg["routing"]))
    print("ARP:", fmt_counter(agg["arp"]))
    print("RESOLUTION: wt %d/%d missing=%s" % (rez["wt_unique"] - len(rez["wt_missing"]), rez["wt_unique"], rez["wt_missing"][:5]))
    print("  samples %d/%d missing=%s" % (rez["sample_unique"] - len(rez["sample_missing"]), rez["sample_unique"], rez["sample_missing"][:5]))
    print("  sfz %d/%d missing=%s" % (rez["sfz_unique"] - len(rez["sfz_missing"]), rez["sfz_unique"], rez["sfz_missing"][:5]))
    print("  ir %d/%d missing=%s maze_search=%s" % (rez["ir_unique"] - len(rez["ir_missing"]), rez["ir_unique"], rez["ir_missing"], rez["maze_search"]))
    print("LISTENING SET:")
    for k, v in res["listening"].items():
        print("  %-18s %s" % (k, v))
    if args.json:
        with open(args.json, "w") as fh:
            json.dump(res, fh, indent=1, default=str)
        print("JSON written:", args.json)
    if args.check:
        assert res["decoded"] == 626, "decoded %d != 626" % res["decoded"]
        assert not res["fails"], "decode failures: %s" % res["fails"][:3]
        assert not rez["wt_missing"], "missing WT: %s" % rez["wt_missing"][:5]
        assert not rez["sample_missing"], "missing samples: %s" % rez["sample_missing"][:5]
        print("CHECK-OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
