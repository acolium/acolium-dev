#!/usr/bin/env python3
"""Sample one macOS process tree without adding polling to Acrolium."""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any, Callable

FOOTPRINT = "/usr/bin/footprint"
PS = "/bin/ps"
VMMAP = "/usr/bin/vmmap"
MEASUREMENT_SOURCE = "macOS footprint process tree"


def _parse_ps_rows(output: str) -> dict[int, dict[str, Any]]:
    rows: dict[int, dict[str, Any]] = {}
    pattern = re.compile(r"^\s*(\d+)\s+(\d+)\s+(\d+)\s+(\d+)\s+(.+?)\s*$")
    for line in output.splitlines():
        match = pattern.match(line)
        if match is None:
            continue
        pid, parent_pid, rss_kib, virtual_kib = map(int, match.groups()[:4])
        rows[pid] = {
            "parent_pid": parent_pid,
            "resident_rss_kib": rss_kib,
            "virtual_vsz_kib": virtual_kib,
            "command": match.group(5),
        }
    return rows


def _parse_vmmap_footprint(output: str) -> int | None:
    match = re.search(
        r"^Physical footprint:\s*([0-9]+(?:\.[0-9]+)?)\s*([KMGT]?)\s*$",
        output,
        flags=re.MULTILINE | re.IGNORECASE,
    )
    if match is None:
        return None
    unit = match.group(2).upper()
    multiplier = 1024 ** ("KMGT".find(unit) + 1) if unit else 1
    return int(float(match.group(1)) * multiplier)


def _record(
    *, pid: int, expected_name: str, run_id: str, scenario: str,
    build: str, phase: str, tab_count: int,
) -> dict[str, Any]:
    return {
        "schema_version": 1,
        "run_id": run_id,
        "scenario": scenario,
        "tab_count": tab_count,
        "platform": "macos",
        "build": build,
        "timestamp_ns": time.monotonic_ns(),
        "phase": phase,
        "metric": "process_tree_footprint",
        "value": None,
        "unit": "bytes",
        "measurement_source": MEASUREMENT_SOURCE,
        "status": "unavailable",
        "root_pid": pid,
        "expected_process_name": expected_name,
        "processes": [],
        "errors": [],
    }


def _unavailable(record: dict[str, Any], reason: str) -> dict[str, Any]:
    record["errors"].append(reason)
    record["status"] = "unavailable"
    record["value"] = None
    return record


def sample_process_tree(
    *, pid: int, expected_name: str, run_id: str, scenario: str,
    build: str, phase: str, tab_count: int = 1,
    runner: Callable[..., subprocess.CompletedProcess[str]] = subprocess.run,
) -> dict[str, Any]:
    """Return a strict JSON-compatible process-tree sample for one exact PID."""
    record = _record(
        pid=pid,
        expected_name=expected_name,
        run_id=run_id,
        scenario=scenario,
        build=build,
        phase=phase,
        tab_count=tab_count,
    )
    if sys.platform != "darwin":
        return _unavailable(record, "macOS process sampling is unavailable on this platform")

    try:
        with tempfile.TemporaryDirectory(prefix="acrolium-footprint-") as temporary:
            report_path = Path(temporary) / "footprint.json"
            footprint_result = runner(
                [FOOTPRINT, "--pid", str(pid), "-t", "--format", "bytes",
                 "--json", str(report_path)],
                capture_output=True,
                text=True,
                timeout=30,
                check=False,
            )
            if footprint_result.returncode != 0:
                detail = footprint_result.stderr.strip() or (
                    f"footprint exited with status {footprint_result.returncode}"
                )
                return _unavailable(record, detail[:500])
            if not report_path.is_file():
                return _unavailable(record, "footprint did not produce its JSON report")
            report = json.loads(report_path.read_text(encoding="utf-8"))
    except (OSError, subprocess.SubprocessError, json.JSONDecodeError) as exc:
        return _unavailable(record, f"footprint sampling failed: {exc}")

    if not isinstance(report, dict) or report.get("unit") != "byte":
        return _unavailable(record, "footprint returned an unsupported JSON report")
    report_errors = report.get("errors")
    if not isinstance(report_errors, list):
        return _unavailable(record, "footprint report is missing its error list")
    if report_errors:
        detail = "; ".join(str(error) for error in report_errors)
        return _unavailable(record, f"footprint reported errors: {detail}"[:500])
    summary = report.get("summary")
    total = report.get("total footprint")
    rows = report.get("processes")
    if (not isinstance(summary, dict) or type(total) is not int or total < 0
            or not isinstance(rows, list)):
        return _unavailable(record, "footprint report is missing process-tree totals")

    process_rows: list[dict[str, Any]] = []
    pids: list[int] = []
    for row in rows:
        if not isinstance(row, dict):
            return _unavailable(record, "footprint report contains an invalid process row")
        row_pid = row.get("pid")
        name = row.get("name")
        footprint_bytes = row.get("footprint")
        if (type(row_pid) is not int or row_pid < 1 or not isinstance(name, str)
                or type(footprint_bytes) is not int or footprint_bytes < 0):
            return _unavailable(record, "footprint report contains invalid process data")
        pids.append(row_pid)
        process_rows.append({
            "pid": row_pid,
            "name": name,
            "footprint_bytes": footprint_bytes,
            "ps_status": "unavailable",
            "resident_rss_kib": None,
            "virtual_vsz_kib": None,
            "vmmap_status": "unavailable",
            "vmmap_physical_footprint_bytes": None,
        })
    if len(set(pids)) != len(pids):
        return _unavailable(record, "footprint report contains duplicate process IDs")
    if pid not in pids:
        return _unavailable(record, "footprint report does not contain the requested root process")

    try:
        ps_result = runner(
            [PS, "-o", "pid=,ppid=,rss=,vsz=,comm=", "-p", ",".join(map(str, pids))],
            capture_output=True,
            text=True,
            timeout=10,
            check=False,
        )
    except (OSError, subprocess.SubprocessError) as exc:
        ps_result = None
        record["errors"].append(f"ps sampling failed: {exc}")
    ps_rows = _parse_ps_rows(ps_result.stdout) if ps_result and ps_result.returncode == 0 else {}
    root = next(row for row in process_rows if row["pid"] == pid)
    root_ps = ps_rows.get(pid)
    if root_ps is None:
        detail = ps_result.stderr.strip() if ps_result else ""
        return _unavailable(record, detail[:500] or "requested process exited or is unavailable to ps")
    if root["name"] != expected_name or Path(root_ps["command"]).name != expected_name:
        return _unavailable(record, "requested PID does not match the expected process name")

    for process in process_rows:
        ps_row = ps_rows.get(process["pid"])
        if ps_row is not None:
            process.update({
                "parent_pid": ps_row["parent_pid"],
                "resident_rss_kib": ps_row["resident_rss_kib"],
                "virtual_vsz_kib": ps_row["virtual_vsz_kib"],
                "ps_status": "available",
            })
        else:
            process["ps_status"] = "exited_or_unavailable"

    try:
        vmmap_result = runner(
            [VMMAP, "-summary", str(pid)],
            capture_output=True,
            text=True,
            timeout=30,
            check=False,
        )
        vmmap_bytes = (
            _parse_vmmap_footprint(vmmap_result.stdout)
            if vmmap_result.returncode == 0
            else None
        )
        if vmmap_bytes is not None:
            root["vmmap_status"] = "available"
            root["vmmap_physical_footprint_bytes"] = vmmap_bytes
        else:
            root["vmmap_status"] = "unavailable"
            record["errors"].append(
                vmmap_result.stderr.strip()[:500]
                if vmmap_result.stderr.strip()
                else "vmmap did not report a physical footprint"
            )
    except (OSError, subprocess.SubprocessError) as exc:
        record["errors"].append(f"vmmap sampling failed: {exc}")

    record.update({
        "status": "available",
        "value": total,
        "processes": process_rows,
        "summary_categories": summary,
    })
    return record


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pid", type=int, required=True, help="exact Acrolium root process PID")
    parser.add_argument("--expected-name", required=True, help="exact executable basename to verify")
    parser.add_argument("--run-id", required=True)
    parser.add_argument("--scenario", required=True)
    parser.add_argument("--build", required=True, help="source revision or build label")
    parser.add_argument("--phase", required=True)
    parser.add_argument("--tab-count", type=int, default=1)
    args = parser.parse_args()
    if args.pid < 1 or args.tab_count < 1:
        parser.error("--pid and --tab-count must be positive")

    record = sample_process_tree(
        pid=args.pid,
        expected_name=args.expected_name,
        run_id=args.run_id,
        scenario=args.scenario,
        build=args.build,
        phase=args.phase,
        tab_count=args.tab_count,
    )
    print(json.dumps(record, sort_keys=True, allow_nan=False))
    return 0 if record["status"] == "available" else 2


if __name__ == "__main__":
    raise SystemExit(main())
