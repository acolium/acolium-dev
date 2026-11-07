#!/usr/bin/env python3
"""Run a bounded, pinned feature slice with QuickJS-NG's Test262 runner."""

from __future__ import annotations

import argparse
import datetime as dt
import platform
import re
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path
from typing import Iterable


TEST262_REVISION = "d53ebc8b1931d9f1541e43d59650776e4b766248"
QUICKJS_REVISION = "6d46d07d04041b40f4f49eaa7fdebe44c314c699"
MAX_FILES_PER_BUCKET = 120
MAX_TOTAL_FILES = 800
BUCKET_TIMEOUT_SECONDS = 30
CONFIGURE_TIMEOUT_SECONDS = 120
BUILD_TIMEOUT_SECONDS = 180
LOG_TAIL_BYTES = 16 * 1024
MAX_FRONTMATTER_BYTES = 64 * 1024


@dataclass(frozen=True)
class FeatureBucket:
    slug: str
    label: str
    test262_tag: str
    paths: tuple[str, ...]


@dataclass(frozen=True)
class BucketResult:
    bucket: FeatureBucket
    files: int
    passed: int
    failed: int
    skipped: int

    @property
    def executions(self) -> int:
        return self.passed + self.failed


BUCKETS = (
    FeatureBucket("math-sum-precise", "Math.sumPrecise", "Math.sumPrecise", ("built-ins/Math/sumPrecise",)),
    FeatureBucket("iterator-concat", "Iterator.concat", "iterator-sequencing", ("built-ins/Iterator/concat",)),
    FeatureBucket("array-from-async", "Array.fromAsync", "Array.fromAsync", ("built-ins/Array/fromAsync",)),
    FeatureBucket("error-is-error", "Error.isError", "Error.isError", ("built-ins/Error/isError",)),
    FeatureBucket(
        "map-default-retrieval",
        "Map default retrieval",
        "upsert",
        ("built-ins/Map/prototype/getOrInsert", "built-ins/Map/prototype/getOrInsertComputed"),
    ),
    FeatureBucket(
        "weakmap-default-retrieval",
        "WeakMap default retrieval",
        "upsert",
        ("built-ins/WeakMap/prototype/getOrInsert", "built-ins/WeakMap/prototype/getOrInsertComputed"),
    ),
    FeatureBucket(
        "uint8array-hex-base64",
        "Uint8Array hexadecimal/Base64",
        "uint8array-base64",
        (
            "built-ins/Uint8Array/fromHex",
            "built-ins/Uint8Array/fromBase64",
            "built-ins/Uint8Array/prototype/toHex",
            "built-ins/Uint8Array/prototype/setFromHex",
            "built-ins/Uint8Array/prototype/toBase64",
            "built-ins/Uint8Array/prototype/setFromBase64",
        ),
    ),
    FeatureBucket(
        "json-reviver-source",
        "JSON reviver source access",
        "json-parse-with-source",
        ("built-ins/JSON/parse",),
    ),
    FeatureBucket(
        "json-raw-json",
        "JSON.rawJSON",
        "json-parse-with-source",
        ("built-ins/JSON/rawJSON", "built-ins/JSON/isRawJSON"),
    ),
    FeatureBucket(
        "set-difference",
        "Set.prototype.difference",
        "set-methods",
        ("built-ins/Set/prototype/difference",),
    ),
    FeatureBucket(
        "set-intersection",
        "Set.prototype.intersection",
        "set-methods",
        ("built-ins/Set/prototype/intersection",),
    ),
    FeatureBucket(
        "set-is-disjoint-from",
        "Set.prototype.isDisjointFrom",
        "set-methods",
        ("built-ins/Set/prototype/isDisjointFrom",),
    ),
    FeatureBucket(
        "set-is-subset-of",
        "Set.prototype.isSubsetOf",
        "set-methods",
        ("built-ins/Set/prototype/isSubsetOf",),
    ),
    FeatureBucket(
        "set-is-superset-of",
        "Set.prototype.isSupersetOf",
        "set-methods",
        ("built-ins/Set/prototype/isSupersetOf",),
    ),
    FeatureBucket(
        "set-symmetric-difference",
        "Set.prototype.symmetricDifference",
        "set-methods",
        ("built-ins/Set/prototype/symmetricDifference",),
    ),
    FeatureBucket(
        "set-union",
        "Set.prototype.union",
        "set-methods",
        ("built-ins/Set/prototype/union",),
    ),
)


def parse_frontmatter_features(source: str) -> set[str]:
    """Read Test262's feature list without requiring a YAML dependency."""
    match = re.search(r"/\*---\s*(.*?)\s*---\*/", source, re.DOTALL)
    if not match:
        return set()
    lines = match.group(1).splitlines()
    for index, line in enumerate(lines):
        property_match = re.match(r"^\s*features\s*:\s*(.*)$", line)
        if not property_match:
            continue
        value = property_match.group(1).strip()
        if value.startswith("["):
            parts = [value]
            while "]" not in "\n".join(parts) and index + 1 < len(lines):
                index += 1
                parts.append(lines[index].strip())
            joined = "\n".join(parts)
            if "]" not in joined:
                raise ValueError("unterminated Test262 features list")
            joined = joined[joined.find("[") + 1 : joined.rfind("]")]
            return {token.strip().strip("'\"") for token in joined.split(",") if token.strip()}
        if value:
            return {token.strip().strip("'\"") for token in value.split(",") if token.strip()}

        features_indent = len(line) - len(line.lstrip())
        values: set[str] = set()
        for next_line in lines[index + 1 :]:
            if next_line.strip() and not next_line.lstrip().startswith("-"):
                indent = len(next_line) - len(next_line.lstrip())
                if indent <= features_indent:
                    break
            item = re.match(r"^\s*-\s*([^#]+?)\s*(?:#.*)?$", next_line)
            if item:
                values.add(item.group(1).strip().strip("'\""))
        return values
    return set()


def select_bucket_files(test262_root: Path, bucket: FeatureBucket, limit: int = MAX_FILES_PER_BUCKET) -> list[str]:
    selected: list[str] = []
    for relative_dir in bucket.paths:
        candidate_dir = Path(relative_dir)
        if candidate_dir.is_absolute() or ".." in candidate_dir.parts:
            raise ValueError(f"unsafe Test262 selection path: {relative_dir}")
        directory = test262_root / "test" / candidate_dir
        if not directory.is_dir():
            raise ValueError(f"missing Test262 feature directory: {directory}")
        for test_path in sorted(directory.rglob("*.js")):
            try:
                source = test_path.read_bytes()[:MAX_FRONTMATTER_BYTES].decode("utf-8")
                features = parse_frontmatter_features(source)
            except (OSError, UnicodeError, ValueError) as error:
                raise ValueError(f"cannot inspect Test262 metadata in {test_path}: {error}") from error
            if bucket.test262_tag in features:
                selected.append(test_path.relative_to(test262_root).as_posix())
    selected = sorted(set(selected))
    if not selected:
        raise ValueError(f"no tests selected for {bucket.label} ({bucket.test262_tag})")
    if len(selected) > limit:
        raise ValueError(f"{bucket.label} selects {len(selected)} files; cap is {limit}")
    return selected


def feature_section(config: str) -> str:
    lines = config.splitlines()
    inside = False
    section: list[str] = []
    for line in lines:
        stripped = line.strip()
        if stripped.startswith("[") and stripped.endswith("]"):
            if inside:
                break
            inside = stripped == "[features]"
            continue
        if inside:
            section.append(line)
    if not section:
        raise ValueError("pinned QuickJS test262.conf has no [features] section")
    return "\n".join(section).strip()


def configured_features(section: str) -> tuple[set[str], set[str]]:
    supported: set[str] = set()
    skipped: set[str] = set()
    for line in section.splitlines():
        entry = line.split("#", 1)[0].strip()
        if not entry:
            continue
        name, separator, value = entry.partition("=")
        name = name.strip()
        value = value.strip() if separator else ""
        if not value or value == "yes" or value == "!tcc":
            supported.add(name)
        else:
            skipped.add(name)
    return supported, skipped


def make_runner_config(harness_dir: Path, features: str) -> str:
    return (
        "[config]\n"
        "mode=all\n"
        "async=yes\n"
        "module=yes\n"
        "verbose=no\n"
        "local=no\n"
        f"harnessdir={harness_dir.resolve()}\n\n"
        "[features]\n"
        f"{features}\n"
    )


def parse_runner_summary(output: str) -> tuple[int, int, int]:
    matches = list(
        re.finditer(
            r"Result:\s*(\d+)\s*/\s*(\d+)\s+errors?(?:,\s*(\d+)\s+excluded)?(?:,\s*(\d+)\s+skipped)?",
            output,
        )
    )
    if not matches:
        raise ValueError("QuickJS Test262 runner did not print a Result summary")
    match = matches[-1]
    failed, executions, _excluded, skipped = match.groups()
    return int(failed), int(executions), int(skipped or 0)


def runner_test_list(test262_root: Path, files: Iterable[str]) -> list[str]:
    return [str((test262_root / filename).resolve()) for filename in files]


def command_output(args: list[str], timeout: int, *, cwd: Path | None = None) -> str:
    try:
        result = subprocess.run(args, cwd=cwd, check=True, capture_output=True, text=True, timeout=timeout)
    except (OSError, subprocess.CalledProcessError, subprocess.TimeoutExpired) as error:
        raise RuntimeError(f"command failed: {' '.join(args)}: {error}") from error
    return result.stdout.strip()


def revision_at(path: Path) -> str:
    return command_output(["git", "-C", str(path), "rev-parse", "HEAD"], 10)


def assert_clean_worktree(path: Path, label: str, paths: tuple[str, ...] = ()) -> None:
    args = ["git", "-C", str(path), "status", "--porcelain=v1", "--untracked-files=all"]
    if paths:
        args.extend(["--", *paths])
    status = command_output(args, 10)
    unexpected = [line for line in status.splitlines() if line != "?? .cargo-ok"]
    if unexpected:
        raise ValueError(f"{label} source tree has local changes: {unexpected[0]}")


def verify_inputs(test262_root: Path, quickjs_root: Path) -> None:
    if not (test262_root / "test").is_dir() or not (test262_root / "harness").is_dir():
        raise ValueError("Test262 input must contain both test/ and harness/")
    if not (quickjs_root / "CMakeLists.txt").is_file() or not (quickjs_root / "run-test262.c").is_file():
        raise ValueError("QuickJS input must be the pinned source directory containing CMakeLists.txt and run-test262.c")
    test262_revision = revision_at(test262_root)
    if test262_revision != TEST262_REVISION:
        raise ValueError(f"Test262 revision is {test262_revision}; expected {TEST262_REVISION}")
    quickjs_revision = revision_at(quickjs_root)
    if quickjs_revision != QUICKJS_REVISION:
        raise ValueError(f"QuickJS-NG revision is {quickjs_revision}; expected {QUICKJS_REVISION}")
    assert_clean_worktree(quickjs_root, "QuickJS-NG")
    assert_clean_worktree(test262_root, "Test262", ("test", "harness"))


def tail_text(stream, limit: int = LOG_TAIL_BYTES) -> str:
    stream.flush()
    end = stream.seek(0, 2)
    stream.seek(max(0, end - limit))
    return stream.read()


def run_bucket(runner: Path, config_path: Path, test262_root: Path, bucket: FeatureBucket, files: list[str], scratch: Path) -> BucketResult:
    list_path = scratch / f"{bucket.slug}.list"
    absolute_files = runner_test_list(test262_root, files)
    list_path.write_text("\n".join(absolute_files) + "\n", encoding="utf-8")
    args = [str(runner), "-c", str(config_path), "-a", "-t", "1", str(list_path)]
    with tempfile.TemporaryFile(mode="w+t", encoding="utf-8") as log:
        try:
            result = subprocess.run(
                args,
                cwd=test262_root,
                stdout=log,
                stderr=subprocess.STDOUT,
                text=True,
                timeout=BUCKET_TIMEOUT_SECONDS,
            )
        except subprocess.TimeoutExpired as error:
            raise RuntimeError(f"{bucket.label} exceeded {BUCKET_TIMEOUT_SECONDS}s timeout") from error
        output = tail_text(log)
    try:
        failed, executions, skipped = parse_runner_summary(output)
    except ValueError as error:
        raise RuntimeError(f"{bucket.label}: {error}\n{output}") from error
    if failed > executions:
        raise RuntimeError(f"{bucket.label}: runner reported more failures than executions")
    if result.returncode != 0:
        raise RuntimeError(f"{bucket.label}: unexpected runner exit {result.returncode}\n{output}")
    return BucketResult(bucket, len(files), executions - failed, failed, skipped)


def compiler_description(build_dir: Path) -> str:
    cache = (build_dir / "CMakeCache.txt").read_text(encoding="utf-8")
    match = re.search(r"^CMAKE_C_COMPILER:FILEPATH=(.+)$", cache, re.MULTILINE)
    if not match:
        match = re.search(r"^CMAKE_C_COMPILER:STRING=(.+)$", cache, re.MULTILINE)
    if not match:
        return "unknown"
    compiler = match.group(1)
    try:
        version = subprocess.run([compiler, "--version"], check=True, capture_output=True, text=True, timeout=10)
    except (OSError, subprocess.SubprocessError):
        return compiler
    return version.stdout.splitlines()[0] if version.stdout else compiler


def render_report(results: Iterable[BucketResult], compiler: str) -> str:
    rows = list(results)
    total_files = sum(row.files for row in rows)
    total_passed = sum(row.passed for row in rows)
    total_failed = sum(row.failed for row in rows)
    total_skipped = sum(row.skipped for row in rows)
    today = dt.datetime.now().date().isoformat()
    lines = [
        "# Scoped Test262 feature report",
        "",
        f"Run date: {today}",
        f"Test262 revision: `{TEST262_REVISION}`",
        f"QuickJS-NG revision: `{QUICKJS_REVISION}`",
        f"Runner: QuickJS-NG `run-test262` C runner, one worker thread per bucket",
        f"Environment: {platform.platform()}; Python {platform.python_version()}; {compiler}",
        "",
        "| Feature bucket | Test262 tag | Selected files | Executions | Passed | Failed | Skipped |",
        "| --- | --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for row in rows:
        lines.append(
            f"| {row.bucket.label} | `{row.bucket.test262_tag}` | {row.files} | {row.executions} | "
            f"{row.passed} | {row.failed} | {row.skipped} |"
        )
    lines.extend(
        [
            f"| **Total** | | **{total_files}** | **{total_passed + total_failed}** | "
            f"**{total_passed}** | **{total_failed}** | **{total_skipped}** |",
            "",
            "Selection includes only tests carrying the listed Test262 feature tag beneath the corresponding built-in method directories. The `all` mode runs each eligible test in strict and non-strict modes; strict-only, non-strict-only and module tests can produce fewer than two executions per file.",
            "",
            "The generated runner configuration copies only the pinned engine config's `[features]` section. It does not load an upstream error file, exclude list or full-suite test list. Skipped feature-tag dependencies are counted by the runner. Each bucket is capped at 120 selected files and 30 seconds; the complete selected set is capped at 800 files.",
            "",
            "These results exercise QuickJS-NG through its upstream C runner. They do not exercise Acrolium's `ScriptRuntime`, browser task scheduling, DOM/WebIDL, native interaction, security isolation or full ECMAScript 2026 conformance.",
            "",
        ]
    )
    return "\n".join(lines)


def run_report(test262_root: Path, quickjs_root: Path) -> tuple[str, int]:
    verify_inputs(test262_root, quickjs_root)
    config_path = quickjs_root / "test262.conf"
    source_config = config_path.read_text(encoding="utf-8")
    features = feature_section(source_config)
    supported, _skipped = configured_features(features)
    for bucket in BUCKETS:
        if bucket.test262_tag not in supported:
            raise ValueError(f"pinned engine config does not enable required feature tag {bucket.test262_tag}")
    selections = [(bucket, select_bucket_files(test262_root, bucket)) for bucket in BUCKETS]
    total_files = sum(len(files) for _bucket, files in selections)
    if total_files > MAX_TOTAL_FILES:
        raise ValueError(f"selected {total_files} files; total cap is {MAX_TOTAL_FILES}")

    cmake = shutil.which("cmake")
    if not cmake:
        raise RuntimeError("cmake is required to build the pinned QuickJS Test262 runner")
    with tempfile.TemporaryDirectory(prefix="acrolium-test262-") as temporary:
        scratch = Path(temporary)
        build_dir = scratch / "build"
        command_output([cmake, "-S", str(quickjs_root), "-B", str(build_dir), "-DCMAKE_BUILD_TYPE=Release"], CONFIGURE_TIMEOUT_SECONDS)
        command_output([cmake, "--build", str(build_dir), "--target", "run-test262", "--parallel", "2"], BUILD_TIMEOUT_SECONDS)
        runner = build_dir / "run-test262"
        if not runner.is_file():
            raise RuntimeError(f"QuickJS Test262 runner was not produced at {runner}")
        runner_config = scratch / "test262-feature-report.conf"
        runner_config.write_text(make_runner_config(test262_root / "harness", features), encoding="utf-8")
        compiler = compiler_description(build_dir)
        results = [run_bucket(runner, runner_config, test262_root, bucket, files, scratch) for bucket, files in selections]
    report = render_report(results, compiler)
    return report, sum(row.failed for row in results)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--test262-dir", type=Path, required=True, help="checkout of the pinned Test262 revision")
    parser.add_argument("--quickjs-source", type=Path, required=True, help="pinned QuickJS-NG source directory")
    parser.add_argument("--output", type=Path, help="write Markdown report to this path instead of stdout")
    args = parser.parse_args()
    try:
        report, total_failed = run_report(args.test262_dir.resolve(strict=True), args.quickjs_source.resolve(strict=True))
        if args.output:
            args.output.write_text(report, encoding="utf-8")
        else:
            sys.stdout.write(report)
    except (OSError, ValueError, RuntimeError) as error:
        print(f"error: {error}", file=sys.stderr)
        return 2
    return 1 if total_failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
