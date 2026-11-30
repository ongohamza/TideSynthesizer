"""Factory-patch refinement. Perceptual distance uses held-note spectra and envelope times."""
import json
import math

# shape %, attack ms, release ms, cutoff Hz, volume %. All ranges are plain knob values.
PROFILES = {
    "Bass": [(5,80),(1,18),(25,230),(180,3000),(55,90)],
    "Keys": [(8,95),(3,65),(90,680),(700,10000),(50,86)],
    "Lead": [(22,100),(1,45),(60,430),(1100,17000),(45,85)],
    "Pad": [(12,96),(70,480),(380,1450),(450,12500),(48,88)],
}
NAMES = [f"{style} {variant}" for variant in ("I","II","III") for style in PROFILES]
KEYS = ("position_pct","attack_ms","release_ms","cutoff_hz","level_pct")


def distances(features):
    if len(features) < 2:
        return {name: 0.0 for name in features}
    return {name: min(math.dist(row, other) for key,other in features.items() if key != name)
            for name,row in features.items()}


def score(features):
    nearest = list(distances(features).values())
    return min(nearest) + .25 * sum(nearest)/len(nearest)


def propose(project, ask, model, feedback, features):
    presets = json.loads((project/"presets.json").read_text())
    missing = [key for key in NAMES if key not in presets]
    nearest = distances(features)
    name = missing[0] if missing else min(NAMES, key=lambda key: nearest[key])
    bounds = PROFILES[name.split()[0]]
    props = {key: {"type":"integer","minimum":lo,"maximum":hi}
             for key,(lo,hi) in zip(KEYS,bounds)}
    current = {key: [round(p[0]*100),p[1],p[2],p[3],round(p[4]*100)] for key,p in presets.items()}
    prompt = (f"Design a playable {name} factory patch for a seven-frame morphing wavetable synth. "
              "Position scans sine, octave, reed, brass, pipe, glass, and odd harmonics. "
              f"Allowed ranges: {dict(zip(KEYS, bounds))}. Values in current bank, ordered "
              f"position %, attack ms, release ms, cutoff Hz, level %: {current}. "
              "Give this patch its own sound and articulation. The bank is judged by the distance "
              "between recorded spectra, level and envelope times. Return the five integer values. "
              f"Previous result: {feedback or 'none'}.")
    result = ask(model, prompt, props)
    vals = [result[k] for k in KEYS]
    if not all(type(x) is int and lo <= x <= hi for x,(lo,hi) in zip(vals,bounds)):
        raise ValueError(f"Patch {name} outside its musical brief: {vals}")
    pos, att, rel, cutoff, level = vals
    row = [pos/100, att, rel, cutoff, level/100]
    if row in presets.values():
        raise ValueError(f"{name} duplicates an existing patch: {row}")
    presets[name] = row
    lines = [f'    ("{key}", [' + ", ".join(str(float(v)) for v in values) + "]),"
             for key,values in presets.items()]
    (project/"src/presets.rs").write_text("pub const PRESETS: &[(&str, [f32; 5])] = &[\n"
                                          + "\n".join(lines) + "\n];\n")
    (project/"presets.json").write_text(json.dumps(presets,indent=2)+"\n")
    return {"preset":name,"knobs":row}
