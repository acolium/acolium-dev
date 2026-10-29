#!/usr/bin/env python3
"""Standard-library regression tests for the offline fixture generator."""

from __future__ import annotations

import hashlib
import json
import tempfile
import unittest
from pathlib import Path

try:
    from generate_multitab_fixtures import (
        SCENARIO_TYPES,
        fixture_contents,
        generate,
        make_scenario,
    )
except ModuleNotFoundError:  # python -m unittest scripts/test_generate_multitab_fixtures.py
    from scripts.generate_multitab_fixtures import (
        SCENARIO_TYPES,
        fixture_contents,
        generate,
        make_scenario,
    )


class FixtureTests(unittest.TestCase):
    def test_deterministic_outputs(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            one = Path(temporary) / "one"
            two = Path(temporary) / "two"
            manifest1 = generate(one, (50, 1, 10, 10))
            manifest2 = generate(two, (1, 10, 50))
            self.assertEqual(manifest1, manifest2)
            for item in manifest1["files"]:
                relative = item["path"]
                self.assertFalse(Path(relative).is_absolute())
                self.assertNotIn("..", Path(relative).parts)
                raw = (one / relative).read_bytes()
                self.assertEqual(raw, (two / relative).read_bytes())
                self.assertEqual(hashlib.sha256(raw).hexdigest(), item["sha256"])
                self.assertEqual(len(raw), item["bytes"])
            self.assertEqual(
                (one / "manifest.json").read_bytes(),
                (two / "manifest.json").read_bytes(),
            )

    def test_scenario_ownership_and_capability_flags(self) -> None:
        for count in (1, 10, 50):
            scenario = make_scenario(count)
            self.assertEqual(len(scenario["tabs"]), count)
            self.assertEqual(len({t["id"] for t in scenario["tabs"]}), count)
            self.assertTrue(all(t["workload"] in SCENARIO_TYPES for t in scenario["tabs"]))
            self.assertTrue(all(
                t["requires_future_capability"] == (t["workload"] in ("multi_frame", "worker"))
                for t in scenario["tabs"]
            ))
            self.assertEqual(scenario["origin_a"], "http://site.test:8000/")
            self.assertNotEqual(scenario["origin_a"], scenario["origin_b"])

    def test_unsafe_overwrite_and_bad_counts_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "fixtures"
            generate(root, (1,))
            original = (root / "manifest.json").read_bytes()
            with self.assertRaises(FileExistsError):
                generate(root, (50,))
            self.assertEqual((root / "manifest.json").read_bytes(), original)
            with self.assertRaises(ValueError):
                generate(Path(temporary) / "invalid", (0,))
            self.assertFalse((Path(temporary) / "invalid").exists())

    def test_reference_files_and_size_bounds(self) -> None:
        contents = fixture_contents()
        self.assertTrue(all("\x00" not in body for body in contents.values()))
        self.assertLess(max(len(s.encode("utf-8")) for s in contents.values()), 100_000)
        self.assertIn('src="../frames/same_origin.html"', contents["pages/multi_frame.html"])
        self.assertIn("cross-site.test", contents["pages/multi_frame.html"])
        self.assertIn("Worker", contents["scripts/worker_client.js"])
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "fixtures"
            generate(root, (10,))
            payload = json.loads((root / "scenarios/mixed_10_tabs.json").read_text())
            self.assertEqual(payload["tab_count"], 10)
            self.assertTrue(all((root / tab["page"]).is_file() for tab in payload["tabs"]))


if __name__ == "__main__":
    unittest.main()
