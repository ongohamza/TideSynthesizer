import unittest

from loop import passing_report
from night import JOBS, next_job, ready


class ValidatorReport(unittest.TestCase):
    def test_ansi_colored_numbers(self):
        report = ("44 tests run, \033[1;32m35\033[0m passed, \033[1;31m0\033[0m failed, "
                  "\033[33m0\033[0m warnings, 9 skipped\r\n")
        self.assertIn("35 passed, 0 failed", passing_report(report))

    def test_invalid_reports(self):
        for text in ("44 tests run, 34 passed, 1 failed, 0 warnings, 9 skipped",
                     "44 tests run, 0 passed, 0 failed, 0 warnings, 44 skipped",
                     "44 tests run, 35 passed, 0 failed, 0 warnings, 7 skipped",
                     "validator exited with no report"):
            with self.subTest(text=text), self.assertRaises(RuntimeError):
                passing_report(text)


class CheckpointScheduling(unittest.TestCase):
    def test_core_and_polish_have_distinct_tolerances(self):
        loss = dict.fromkeys(JOBS, 0.0)
        loss["frame2"] = .03
        self.assertTrue(ready(loss))
        self.assertIsNone(next_job(loss, 100, False))
        self.assertEqual(next_job(loss, 100, True), "frame2")

    def test_unfinished_visual_gate_is_rescheduled(self):
        loss = dict.fromkeys(JOBS, 0.0)
        loss["layout"] = .12
        self.assertFalse(ready(loss))
        for turn in range(2*len(JOBS)):
            self.assertEqual(next_job(loss, turn, False), "layout")
