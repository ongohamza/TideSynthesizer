#!/usr/bin/env python3
"""Regression tests for corpus_scan.py (P0 final-review fix pass).

Run: python3 tools/serum/test_corpus_scan.py
Covers: SFZ opcode parsing rules, hostile-but-decodable preset handling,
and --check baseline assertions (Review Focus 1 & 2 for the P0 tool).
"""
import json
import os
import struct
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import corpus_scan as cs


def cbor(obj):
    """Minimal CBOR encoder for small synthetic fixtures (lengths < 24)."""
    if isinstance(obj, dict):
        assert len(obj) < 24
        out = bytes([0xA0 | len(obj)])
        for k, v in obj.items():
            out += cbor(k) + cbor(v)
        return out
    if isinstance(obj, list):
        assert len(obj) < 24
        return bytes([0x80 | len(obj)]) + b"".join(cbor(x) for x in obj)
    if isinstance(obj, str):
        b = obj.encode()
        assert len(b) < 24
        return bytes([0x60 | len(b)]) + b
    if isinstance(obj, bytes):
        assert len(obj) < 24
        return bytes([0x40 | len(obj)]) + obj
    if isinstance(obj, int):
        assert 0 <= obj < 24
        return bytes([obj])
    raise TypeError(type(obj))


def preset_bytes(meta, tree):
    j = json.dumps(meta).encode()
    payload = subprocess.run(["zstd", "-c"], input=tree, capture_output=True).stdout
    return (b"XferJson\x00" + struct.pack("<Q", len(j)) + j
            + struct.pack("<II", len(tree), 2) + payload)


GOOD_META = {"fileType": "SerumPreset", "presetName": "T", "tags": ["Poly"]}


class SfzParsing(unittest.TestCase):
    def test_trailing_opcodes_terminate_value(self):
        self.assertEqual(
            cs.sfz_sample_refs("<region> sample=foo bar.flac pitch_keycenter=60 lokey=0"),
            ["foo bar.flac"])

    def test_comment_lines_ignored(self):
        self.assertEqual(
            cs.sfz_sample_refs("// sample=notreal.flac\n<region> sample=real.flac"),
            ["real.flac"])

    def test_opcode_boundary_anchor(self):
        self.assertEqual(
            cs.sfz_sample_refs("mysample=x.flac\n<region> sample=y.flac"),
            ["y.flac"])

    def test_spaces_and_parent_paths_preserved(self):
        self.assertEqual(
            cs.sfz_sample_refs("<region> sample=../Pack/My Sample.flac"),
            ["../Pack/My Sample.flac"])

    def test_line_final_value(self):
        self.assertEqual(
            cs.sfz_sample_refs("<group> amp_veltrack=0\n<region> hikey=23 sample=Baby Grand Samples/XF 04 A-1.flac"),
            ["Baby Grand Samples/XF 04 A-1.flac"])


class HostilePresets(unittest.TestCase):
    def test_decode_rejects_non_dict_meta(self):
        with self.assertRaises(ValueError):
            cs.decode_preset_bytes(preset_bytes([1, 2], cbor({"a": {}})))

    def test_decode_rejects_non_dict_tree(self):
        with self.assertRaises(ValueError):
            cs.decode_preset_bytes(preset_bytes(GOOD_META, cbor([1])))

    def test_scan_records_hostile_presets_as_failures(self):
        cases = {
            "meta_list": preset_bytes([1], cbor({})),
            "tree_list": preset_bytes(GOOD_META, cbor([1])),
            "tags_int": preset_bytes({"presetName": "x", "tags": 5}, cbor({})),
            "sfz_bytes": preset_bytes(GOOD_META, cbor(
                {"Oscillator0": {"MultiSampleOsc0": {"embedded_sfz": b"sample=x.flac"}}})),
            "fxrack_str": preset_bytes(GOOD_META, cbor({"FXRack0": "nope"})),
        }
        with tempfile.TemporaryDirectory() as root:
            factory = os.path.join(root, "Presets", "Factory")
            os.makedirs(factory)
            for sub in ("Tables", "Samples", "Multisamples", "Impulses"):
                os.makedirs(os.path.join(root, sub))
            for name, data in cases.items():
                with open(os.path.join(factory, name + ".SerumPreset"), "wb") as fh:
                    fh.write(data)
            res = cs.scan(root)
        self.assertEqual(res["decoded"], 0)
        self.assertEqual(len(res["fails"]), len(cases),
                         "every hostile preset must be a recorded failure, not a crash")


class CheckBaseline(unittest.TestCase):
    def _good_res(self):
        return {
            "decoded": 626, "fails": [],
            "resolution": {"wt_unique": 191, "wt_missing": [],
                           "sample_unique": 100, "sample_missing": [],
                           "sfz_unique": 2709, "sfz_missing": [],
                           "ir_unique": 75, "ir_missing": []},
        }

    def test_clean_baseline_passes(self):
        self.assertEqual(cs.check_baseline(self._good_res()), [])

    def test_sfz_missing_flagged(self):
        res = self._good_res()
        res["resolution"]["sfz_missing"] = ["a.flac"]
        self.assertTrue(cs.check_baseline(res))

    def test_ir_missing_flagged(self):
        res = self._good_res()
        res["resolution"]["ir_missing"] = ["b.flac"]
        self.assertTrue(cs.check_baseline(res))

    def test_unique_counts_pinned(self):
        res = self._good_res()
        res["resolution"]["wt_unique"] = 190
        self.assertTrue(cs.check_baseline(res))


class CrossCheck(unittest.TestCase):
    def _res(self):
        return {"aggregates": {
            "fx": {"FXEQ": 1}, "filters": {"MgL24": 1, "(default)": 5},
            "warp_modes": {"kParamWarpMenu=kSync": 1},
            "reverb_types": {"kHall": 1}, "osc_types": {"kOsc_Wavetable": 1},
            "sub_shapes": {"kRoundRect": 1}, "noise_types": {"White": 1},
            "dist_modes": {"kOverdrive": 1}}}

    def test_missing_string_reported(self):
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "inv.md")
            with open(p, "w") as fh:
                fh.write("FXEQ MgL24 kSync kHall kOsc_Wavetable kRoundRect White\n")
            missing = cs.crosscheck_inventory(self._res(), p)
        self.assertEqual(missing, ["kOverdrive"])

    def test_complete_inventory_passes(self):
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "inv.md")
            with open(p, "w") as fh:
                fh.write("FXEQ MgL24 kSync kHall kOsc_Wavetable kRoundRect White kOverdrive\n")
            self.assertEqual(cs.crosscheck_inventory(self._res(), p), [])


if __name__ == "__main__":
    unittest.main(verbosity=2)
