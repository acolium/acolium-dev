#!/usr/bin/env python3
"""Compare recorded browser JSONL metrics, without inventing significance.

Inputs are separate baseline and candidate runs of the *same* scenarios and
platform measurement sources. No claim of product performance follows solely
from this descriptive report. Each record must identify its measurement phase.
"""

from __future__ import annotations

import argparse
import json
import math
from collections import defaultdict
from pathlib import Path
from typing import Any

REQUIRED = (
    "schema_version", "run_id", "scenario", "tab_count", "platform",
    "build", "timestamp_ns", "phase", "metric", "value", "unit",
    "measurement_source",
)
GROUP_KEYS = ("scenario", "tab_count", "platform", "phase", "metric", "unit", "measurement_source")
LATENCY_UNITS = {"ms", "us", "ns"}


def read_metrics(path: Path) -> dict[tuple[Any, ...], list[dict[str, Any]]]:
    groups: dict[tuple[Any, ...], list[dict[str, Any]]] = defaultdict(list)
    builds: set[str] = set()
    with path.open(encoding="utf-8") as file:
        for line_number, line in enumerate(file, 1):
            if not line.strip():
                continue
            try:
                record = json.loads(line)
                if not isinstance(record, dict):
                    raise ValueError("not an object")
                missing = set(REQUIRED) - set(record)
                if missing:
                    raise ValueError(f"missing required fields {sorted(missing)}")
                if (type(record["schema_version"]) is not int
                        or record["schema_version"] != 1):
                    raise ValueError("unsupported schema_version")
                if (type(record["tab_count"]) is not int
                        or record["tab_count"] < 1):
                    raise ValueError("tab_count must be a positive integer")
                if (type(record["timestamp_ns"]) is not int
                        or record["timestamp_ns"] < 0):
                    raise ValueError("timestamp_ns must be a nonnegative integer")
                value = record["value"]
                if type(value) not in (int, float):
                    raise ValueError("value must be a finite number")
                try:
                    finite = math.isfinite(value)
                except OverflowError:
                    finite = False
                if not finite:
                    raise ValueError("value must be a finite number")
                if any(not isinstance(record[field], str) or not record[field].strip()
                       for field in ("run_id", "scenario", "platform", "build",
                                     "phase", "metric", "unit", "measurement_source")):
                    raise ValueError("metadata strings must be non-empty")
                if record["unit"] in LATENCY_UNITS and value < 0:
                    raise ValueError("latency values must be nonnegative")
                key = tuple(record[field] for field in GROUP_KEYS)
                builds.add(record["build"])
                groups[key].append(record)
            except (ValueError, TypeError, json.JSONDecodeError) as exc:
                raise ValueError(f"{path}:{line_number}: {exc}") from exc
    if not groups:
        raise ValueError(f"{path}: no metric records")
    if len(builds) != 1:
        raise ValueError(f"{path}: multiple build labels in one comparison input")
    return dict(groups)


def _percentile(values: list[float], fraction: float) -> float:
    """Nearest-rank percentile (defined only above a conservative sample floor)."""
    return sorted(values)[max(0, math.ceil(fraction * len(values)) - 1)]


def _median(values: list[float]) -> float:
    ordered = sorted(values)
    middle = len(ordered) // 2
    if len(ordered) % 2:
        return ordered[middle]
    lower, upper = ordered[middle - 1], ordered[middle]
    total = lower + upper
    if math.isfinite(total):
        return total / 2
    return lower / 2 + upper / 2


def _median_change_percent(baseline: float, candidate: float) -> tuple[float | None, str | None]:
    if baseline == 0:
        return None, "zero_baseline"

    change = (candidate - baseline) / abs(baseline) * 100
    if math.isfinite(change):
        return change, None

    scaled_change = candidate / abs(baseline) - baseline / abs(baseline)
    change = scaled_change * 100
    if math.isfinite(change):
        return change, None
    return None, "overflow"


def _summary(records: list[dict[str, Any]], unit: str) -> dict[str, Any]:
    values = [float(record["value"]) for record in records]
    result: dict[str, Any] = {
        "observations": len(values),
        "independent_run_ids": len({record["run_id"] for record in records}),
        "min": min(values),
        "median": _median(values),
        "max": max(values),
    }
    if unit in LATENCY_UNITS:
        # These are descriptive only; sufficient interactions != independent runs.
        result["p95"] = _percentile(values, .95) if len(values) >= 20 else None
        result["p99"] = _percentile(values, .99) if len(values) >= 100 else None
    return result


def compare(baseline_path: Path, candidate_path: Path) -> dict[str, Any]:
    baseline = read_metrics(baseline_path)
    candidate = read_metrics(candidate_path)
    if baseline.keys() != candidate.keys():
        missing_candidate = sorted(set(baseline) - set(candidate))
        missing_baseline = sorted(set(candidate) - set(baseline))
        raise ValueError(
            f"incomparable scenario/phase/metric/units/source groups: "
            f"missing candidate={missing_candidate}; missing baseline={missing_baseline}"
        )
    report: list[dict[str, Any]] = []
    for key in sorted(baseline):
        left = _summary(baseline[key], key[5])
        right = _summary(candidate[key], key[5])
        delta, delta_status = _median_change_percent(left["median"], right["median"])
        row = {name: value for name, value in zip(GROUP_KEYS, key)}
        row.update({
            "baseline": left,
            "candidate": right,
            "median_change_percent": delta,
            "interpretation": (
                "descriptive only; no significance, regression threshold or "
                "cross-platform equivalence is inferred"
            ),
        })
        if delta_status is not None:
            row["median_change_status"] = delta_status
        report.append(row)
    return {
        "schema_version": 1,
        "method": "per-group descriptive nearest-rank; p95>=20, p99>=100 observations",
        "note": (
            "Match hardware/profile/feature flags and inspect independent runs. "
            "Differences are not proof of superiority, performance significance or safety."
        ),
        "comparisons": report,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", type=Path, required=True, help="baseline JSONL")
    parser.add_argument("--candidate", type=Path, required=True, help="candidate JSONL")
    args = parser.parse_args()
    try:
        result = compare(args.baseline, args.candidate)
        output = json.dumps(result, indent=2, sort_keys=True, allow_nan=False)
    except (ValueError, OSError) as exc:
        parser.error(str(exc))
    print(output)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
