import unittest

from benchmark import compare


def report(ms, digest="ok", db="same"):
    return {"sqlite_sha256": db, "cases": {"lookup": {"median_ms": ms, "result_sha256": digest}}}


class BenchmarkTests(unittest.TestCase):
    def test_require_the_same_queries(self):
        baseline = report(10)
        baseline["cases"]["indicators 508085888"] = {}
        with self.assertRaisesRegex(ValueError, "consultas"):
            compare(baseline, report(10), 25)

    def test_different_snapshots_are_not_comparable(self):
        with self.assertRaises(ValueError):
            compare(report(100), report(101, db="other"), 25)

    def test_flags_result_changes_even_if_faster(self):
        self.assertTrue(compare(report(100), report(50, "changed"), 25))

    def test_limits_relative_and_absolute_noise(self):
        self.assertFalse(compare(report(4), report(8), 25))
        self.assertFalse(compare(report(100), report(125), 25))
        self.assertTrue(compare(report(100), report(126), 25))
