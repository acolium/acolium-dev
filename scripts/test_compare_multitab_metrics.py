#!/usr/bin/env python3
"""Conservative metric comparison guardrail tests."""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

try:
    from compare_multitab_metrics import compare, read_metrics
except ModuleNotFoundError:
    from scripts.compare_multitab_metrics import compare, read_metrics


def record(value: object, *, build: str = "base", phase: str = "after_open",
           unit: str = "ms", run_id: str = "run-01") -> dict[str, object]:
    return {
        "schema_version": 1, "run_id": run_id, "scenario": "mixed_10_tabs",
        "tab_count": 10, "platform": "linux", "build": build,
        "timestamp_ns": 123456789, "phase": phase,
        "metric": "foreground_input_to_paint", "value": value, "unit": unit,
        "measurement_source": "test_monotonic_clock",
    }


def write_lines(path: Path, records: list[dict[str, object]]) -> None:
    path.write_text("".join(json.dumps(row) + "\n" for row in records), encoding="utf-8")


class CompareTests(unittest.TestCase):
    def test_refuses_incompatible_groups(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            left, right = Path(temporary) / "left", Path(temporary) / "right"
            write_lines(left, [record(10)])
            write_lines(right, [record(10, build="next", phase="after_close")])
            with self.assertRaisesRegex(ValueError, "incomparable"):
                compare(left, right)

    def test_refuses_different_units(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            left, right = Path(temporary) / "left", Path(temporary) / "right"
            write_lines(left, [record(10, unit="ms")])
            write_lines(right, [record(10_000, build="next", unit="us")])
            with self.assertRaisesRegex(ValueError, "incomparable"):
                compare(left, right)

    def test_refuses_negative_latency_samples(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "negative-latency"
            for unit in ("ms", "us", "ns"):
                write_lines(path, [record(-1, unit=unit)])
                with self.assertRaisesRegex(ValueError, "latency values must be nonnegative"):
                    read_metrics(path)

    def test_sparse_samples_do_not_claim_tail_percentiles(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            left, right = Path(temporary) / "left", Path(temporary) / "right"
            write_lines(left, [record(10), record(20)])
            write_lines(right, [record(8, build="next"), record(16, build="next")])
            group = compare(left, right)["comparisons"][0]
            self.assertEqual(group["median_change_percent"], -20)
            self.assertIsNone(group["baseline"]["p95"])
            self.assertIsNone(group["candidate"]["p99"])
            self.assertEqual(group["baseline"]["independent_run_ids"], 1)

    def test_tail_thresholds_and_run_counts(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            left, right = Path(temporary) / "left", Path(temporary) / "right"
            write_lines(left, [record(i + 1, run_id=f"run-{i // 25}") for i in range(100)])
            write_lines(right, [record(i + 2, build="next", run_id=f"run-{i // 25}") for i in range(100)])
            group = compare(left, right)["comparisons"][0]
            self.assertEqual(group["baseline"]["p95"], 95)
            self.assertEqual(group["baseline"]["p99"], 99)
            self.assertEqual(group["baseline"]["independent_run_ids"], 4)

    def test_refuses_nonfinite_and_bad_schema(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "bad"
            write_lines(path, [record(float("nan"))])
            with self.assertRaisesRegex(ValueError, "finite"):
                read_metrics(path)
            for invalid_value in (10**400, True, "10"):
                write_lines(path, [record(invalid_value)])
                with self.assertRaisesRegex(ValueError, "finite"):
                    read_metrics(path)
            broken = record(1)
            broken.pop("phase")
            write_lines(path, [broken])
            with self.assertRaisesRegex(ValueError, "missing required"):
                read_metrics(path)
            bad_version = record(1)
            bad_version["schema_version"] = True
            write_lines(path, [bad_version])
            with self.assertRaisesRegex(ValueError, "unsupported schema"):
                read_metrics(path)

    def test_different_builds_in_one_input_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "mixed"
            write_lines(path, [record(1), record(2, build="other")])
            with self.assertRaisesRegex(ValueError, "multiple build"):
                read_metrics(path)


if __name__ == "__main__":
    unittest.main()
