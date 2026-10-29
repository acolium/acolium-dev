"""Tests for the opt-in macOS process-tree footprint sampler."""

from __future__ import annotations

import json
import subprocess
import unittest
from pathlib import Path
from unittest.mock import patch

try:
    import sample_macos_process_tree as sampler
except ModuleNotFoundError:
    from scripts import sample_macos_process_tree as sampler


ROOT_PID = 123
CHILD_PID = 124
REPORT = {
    "unit": "byte",
    "summary": {"dirty": 8192},
    "errors": [],
    "total footprint": 8192,
    "processes": [
        {"pid": ROOT_PID, "name": "AcroliumPreview", "footprint": 6144},
        {"pid": CHILD_PID, "name": "AcroliumGPU", "footprint": 2048},
    ],
}
PS_OUTPUT = (
    f"{ROOT_PID} 1 100 2000 /Applications/AcroliumPreview.app/Contents/MacOS/AcroliumPreview\n"
    f"{CHILD_PID} {ROOT_PID} 50 1000 /Applications/AcroliumGPU.app/Contents/MacOS/AcroliumGPU\n"
)


def successful_runner(*, report: dict[str, object] | None = None,
                      ps_output: str = PS_OUTPUT,
                      calls: list[list[str]] | None = None):
    def run(args: list[str], **_kwargs: object) -> subprocess.CompletedProcess[str]:
        if calls is not None:
            calls.append(args)
        if args[0] == sampler.FOOTPRINT:
            output_path = Path(args[args.index("--json") + 1])
            output_path.write_text(json.dumps(report or REPORT), encoding="utf-8")
            return subprocess.CompletedProcess(args, 0, "", "")
        if args[0] == sampler.PS:
            return subprocess.CompletedProcess(args, 0, ps_output, "")
        if args[0] == sampler.VMMAP:
            return subprocess.CompletedProcess(
                args, 0, "Physical footprint: 6K\nPhysical footprint (peak): 7K\n", ""
            )
        raise AssertionError(f"unexpected command: {args[0]}")

    return run


def sample(*, runner, pid: int = ROOT_PID) -> dict[str, object]:
    with patch.object(sampler.sys, "platform", "darwin"):
        return sampler.sample_process_tree(
            pid=pid,
            expected_name="AcroliumPreview",
            run_id="run-01",
            scenario="single_page",
            build="source-head",
            phase="after_idle",
            runner=runner,
        )


class SampleProcessTreeTests(unittest.TestCase):
    def test_footprint_command_requests_the_exact_root_and_its_children(self) -> None:
        calls: list[list[str]] = []

        sample(runner=successful_runner(calls=calls))

        footprint_args = calls[0]
        self.assertEqual(footprint_args[:2], [sampler.FOOTPRINT, "--pid"])
        self.assertEqual(footprint_args[2], str(ROOT_PID))
        self.assertIn("-t", footprint_args)
        self.assertEqual(footprint_args[footprint_args.index("--format") + 1], "bytes")

    def test_records_footprint_rss_vsz_and_vmmap_as_separate_metrics(self) -> None:
        result = sample(runner=successful_runner())

        self.assertEqual(result["status"], "available")
        self.assertEqual(result["value"], 8192)
        self.assertEqual(result["unit"], "bytes")
        processes = result["processes"]
        assert isinstance(processes, list)
        root, child = processes
        self.assertEqual(root["footprint_bytes"], 6144)
        self.assertEqual(root["resident_rss_kib"], 100)
        self.assertEqual(root["virtual_vsz_kib"], 2000)
        self.assertEqual(root["vmmap_physical_footprint_bytes"], 6144)
        self.assertEqual(child["resident_rss_kib"], 50)
        json.dumps(result, allow_nan=False)

    def test_footprint_permission_failure_is_unavailable_not_zero(self) -> None:
        def denied(args: list[str], **_kwargs: object) -> subprocess.CompletedProcess[str]:
            return subprocess.CompletedProcess(args, 66, "", "Operation not permitted")

        result = sample(runner=denied)

        self.assertEqual(result["status"], "unavailable")
        self.assertIsNone(result["value"])
        self.assertIn("Operation not permitted", result["errors"])

    def test_partial_footprint_report_error_is_unavailable_not_zero(self) -> None:
        report = {**REPORT, "errors": ["Operation not permitted"]}

        result = sample(runner=successful_runner(report=report))

        self.assertEqual(result["status"], "unavailable")
        self.assertIsNone(result["value"])
        self.assertIn("Operation not permitted", result["errors"][0])

    def test_missing_root_from_process_tree_is_unavailable_not_zero(self) -> None:
        report = {**REPORT, "processes": [REPORT["processes"][1]]}

        result = sample(runner=successful_runner(report=report))

        self.assertEqual(result["status"], "unavailable")
        self.assertIsNone(result["value"])
        self.assertIn("requested root process", result["errors"][0])

    def test_rejects_a_pid_that_does_not_match_expected_identity(self) -> None:
        report = {
            **REPORT,
            "processes": [
                {"pid": ROOT_PID, "name": "OtherApp", "footprint": 8192},
            ],
        }
        ps_output = f"{ROOT_PID} 1 100 2000 /Applications/AcroliumPreview\n"

        result = sample(runner=successful_runner(report=report, ps_output=ps_output))

        self.assertEqual(result["status"], "unavailable")
        self.assertIsNone(result["value"])
        self.assertIn("does not match", result["errors"][0])

    def test_missing_child_ps_row_remains_null_instead_of_zero(self) -> None:
        root_only = f"{ROOT_PID} 1 100 2000 /Applications/AcroliumPreview\n"

        result = sample(runner=successful_runner(ps_output=root_only))

        self.assertEqual(result["status"], "available")
        processes = result["processes"]
        assert isinstance(processes, list)
        child = processes[1]
        self.assertEqual(child["ps_status"], "exited_or_unavailable")
        self.assertIsNone(child["resident_rss_kib"])
        self.assertIsNone(child["virtual_vsz_kib"])

    def test_non_macos_platform_is_unavailable_without_running_tools(self) -> None:
        def unexpected(*_args: object, **_kwargs: object) -> subprocess.CompletedProcess[str]:
            raise AssertionError("platform check must happen before invoking macOS tools")

        with patch.object(sampler.sys, "platform", "linux"):
            result = sampler.sample_process_tree(
                pid=ROOT_PID,
                expected_name="AcroliumPreview",
                run_id="run-01",
                scenario="single_page",
                build="source-head",
                phase="after_idle",
                runner=unexpected,
            )

        self.assertEqual(result["status"], "unavailable")
        self.assertIsNone(result["value"])


if __name__ == "__main__":
    unittest.main()
