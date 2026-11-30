"""Model-editable visual decisions and checks on the pixels drawn by the Windows renderer."""
import json
import math
from pathlib import Path
import re
from PIL import Image, ImageChops

STAGES = ("palette", "layout")
SEED = dict(accent="def4a2", trace="76c7c1", muted="a6b7bc",
            pad=22, gap=12, label=15, thumb=9)
LIMITS = dict(pad=(18,26), gap=(8,14), label=(15,18), thumb=(9,14))
FIELDS = {"palette": ("accent","trace","muted"), "layout": tuple(LIMITS)}

def rgb(value):
    return tuple(bytes.fromhex(value))

def contrast(a,b):
    def l(hex_color):
        def linear(v):
            v /= 255
            return v/12.92 if v<=0.04045 else ((v+0.055)/1.055)**2.4
        return sum(c*linear(v) for c,v in zip((0.2126,0.7152,0.0722),rgb(hex_color)))
    x,y=sorted((l(a),l(b)))
    return (y+0.05)/(x+0.05)

def proposal(ask, model, stage, current, feedback):
    keys=FIELDS[stage]
    props={k:({"type":"string","pattern":"^[0-9a-fA-F]{6}$"} if stage=="palette" else
              {"type":"integer","minimum":LIMITS[k][0],"maximum":LIMITS[k][1]}) for k in keys}
    brief=("Choose a restrained studio-instrument palette for a charcoal background (18232c). "
           "Accent marks the selected waveform and values, trace marks supporting curves, muted is small text. "
           "Keep all 3 legible (contrast >=4.5), muted neutral and softer than accent, and clearly distinguish accent and trace. "
           "Use six hex digits without #." if stage=="palette" else
           "Refine physical control legibility for a 712x496 plugin. Choose outer padding (pad 18..26), "
           "group spacing (gap 8..14), control label size (label 15..18) and handle width (thumb 9..14). "
           "Increase label or handle size over the seed while retaining room for all five controls.")
    prompt=f"{brief} Current design: {current}. Prior rejection: {feedback or 'none'}. Return one changed design as JSON."
    patch=ask(model,prompt,props)
    if set(patch)!=set(keys): raise ValueError("Return the specified design fields")
    if stage=="palette":
        for k in keys:
            if not isinstance(patch[k],str) or not re.fullmatch("[0-9A-Fa-f]{6}",patch[k]): raise ValueError("Invalid RGB hex color")
            patch[k]=patch[k].lower()
            ratio=contrast(patch[k],"18232c")
            if ratio<4.5: raise ValueError(f"{k} contrast is {ratio:.2f}; brighten it to reach 4.5")
        if math.dist(rgb(patch["accent"]),rgb(patch["trace"]))<60:
            raise ValueError("Accent and trace look too similar. Separate their hues.")
        if contrast(patch["accent"],"18232c")<=contrast(patch["muted"],"18232c"):
            raise ValueError("Make the accent lighter than muted type.")
    else:
        for k,(lo,hi) in LIMITS.items():
            if type(patch[k]) is not int or not lo<=patch[k]<=hi: raise ValueError(f"{k} needs {lo}..{hi}")
        if patch["label"]<=SEED["label"] and patch["thumb"]<=SEED["thumb"]:
            raise ValueError("Increase either label size or handle width.")
    if all(current[k]==patch[k] for k in keys): raise ValueError("Candidate repeated the existing design")
    return current | patch

def apply(project, design):
    rows=[f"pub const {k.upper()}: u32 = 0x{design[k]};" for k in FIELDS["palette"]]
    rows += [f"pub const {k.upper()}: u16 = {design[k]};" for k in LIMITS]
    (project/"src/editor/design.rs").write_text("\n".join(rows)+"\n")
    (project/"design.json").write_text(json.dumps(design,indent=2)+"\n")

def check(project, design):
    size=(712,496)
    images=[]
    for stem in ("editor","endpoint"):
        raw=project/(stem+".rgba")
        im=Image.frombytes("RGBA",size,raw.read_bytes()).convert("RGB")
        raw.unlink()
        images.append(im)
        im.save(project/(stem+".png"))
    im,endpoint=images
    def light(box):
        return sum(1 for r,g,b in im.crop(box).getdata() if min(r,g,b)>160)
    if light((12,10,110,78))<250: raise ValueError("Title text missing in GPU render")
    for box in [(32,247,150,288),(30,345,175,465),(378,345,525,465)]:
        if light(box)<40: raise ValueError(f"Missing parameter text in {box}")
    # The accent-filled rectangular handle yields a solid vertical run of pixels.
    handles=[]
    accent=rgb(design["accent"])
    for left,right,top,bottom in [(24,685,251,325),(30,343,336,486),(370,681,336,486)]:
        for x in range(left,right-design["thumb"]+1):
            start=None
            for y in range(top,bottom+1):
                # Test a rectangle across the handle, so a tall digit in a value
                # readout cannot be mistaken for a second thumb.
                active=(y<bottom and all(
                    math.dist(im.getpixel((x+dx,y)),accent)<10
                    for dx in (0,design["thumb"]//2-1,design["thumb"]-4)))
                if active and start is None: start=y
                if not active and start is not None:
                    if y-start>=12 and not any(abs(x-u)<20 and abs(start-v)<6 for u,v in handles):
                        handles.append((x,start))
                    start=None
    if len(handles)!=5: raise ValueError(f"Expected five visible slider handles, found {len(handles)}; reduce padding/spacing if clipped.")
    scope=(40,138,672,234)
    delta=ImageChops.difference(im.crop(scope),endpoint.crop(scope)).convert("L")
    changed=sum(delta.histogram()[20:])
    if changed<700: raise ValueError("Rendered waveform did not visibly change with wavetable position")
    metrics={"size":size,"slider_handles":handles,"waveform_pixels_changed":changed,
             "contrast":{k:round(contrast(design[k],"18232c"),2) for k in FIELDS["palette"]}}
    (project/"visual-checks.json").write_text(json.dumps(metrics,indent=2)+"\n")
    return metrics
