#!/usr/bin/env python3
"""Compares acro-ecma with QuickJS-NG, one cell for each script and metric.

Each engine has a program of its own (`cell_acro`, `cell_quickjs`), and each sample is a process of
its own. The engines alternate, and the ratio of a cell is the median of the ratios of the pairs,
acro-ecma / QuickJS-NG, so below 1 is better for every metric:

  eval   time of the evaluation in a fresh runtime
  total  the same with the creation of the runtime
  rss    peak resident memory of a process that runs the script once
  heap   peak of live malloc bytes of such a process

    scripts/acro-ecma-cells.py [--rounds N] [--seconds S] [--filter TEXT] [--csv FILE]
                               [--base PROGRAM] [--jobs N] [SCRIPT...]

`--base` compares with another build of `cell_acro` instead of QuickJS-NG. Without scripts, it
takes the workloads of the speed gate, all of crates/acro-ecma/benches/cells and the large scripts
that this program generates.
"""

import argparse
import concurrent.futures
import csv
import math
import os
import pathlib
import re
import shutil
import statistics
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
BENCHES = ROOT / "crates/acro-ecma/benches"
PROGRAMS = ROOT / "target/release/examples"
METRICS = ["eval", "total", "rss", "heap"]




def joined(count, part, separator="\n"):
    return separator.join(part(i) for i in range(count))


def body(code):
    return "(()=>{\n" + code + "\n})()"


def generated():
    """The large scripts, by name. They measure mostly the compiler."""
    return {
        "large_functions": body(
            joined(3000, lambda i: f"function f{i}(x){{return x+{i};}}") + "\nreturn f0(1)+f2999(2);"
        ),
        "large_longer_functions": body(
            joined(
                1500,
                lambda i: f"function f{i}(a,b){{let s=0;for(let j=a;j<b;j++){{if(j%2===0)s+=j*{i};"
                f"else s-=a.v{i % 50}||1;}}return {{total:s,name:'n{i}'}};}}",
            )
            + "\nreturn f2(1,9).total;"
        ),
        "large_class": body(
            "class C{\n" + joined(2500, lambda i: f"m{i}(){{return {i};}}") + "}return new C().m2499();"
        ),
        "large_accessors": body(
            "const o={" + joined(2000, lambda i: f"get a{i}(){{return {i};}}", ",") + "};return o.a1999;"
        ),
        "large_nested_closures": body(
            "function outer(x){return [" + joined(3000, lambda i: f"()=>x+{i}", ",") + "];}"
            "const a=outer(4);globalThis.held=a;return a[2999]();"
        ),
        "large_object_literal": body(
            "const o={" + joined(10000, lambda i: f"p{i}:{i}", ",") + "};"
            "globalThis.held=o;return Object.keys(o).length;"
        ),
        "large_array_literal": body(
            "const a=[" + joined(20000, lambda i: f"[{i},'s{i}']", ",") + "];return a[19999][0];"
        ),
        "large_body": body(
            "let s=0;\n" + joined(5000, lambda i: f"s=(s*3+{i})%1000003;if(s>{i})s-=1;") + "return s;"
        ),
        "large_strict_module_style": body(
            "'use strict';const m={};\n"
            + joined(
                800,
                lambda i: f"m.k{i}=(function(e){{const t=e+{i};function u(n){{return n?u(n-1)+t:0;}}"
                f"return{{u,t,get w(){{return t;}}}};}})({i});",
            )
            + "return m.k799.u(3)+m.k5.w;"
        ),
    }


def prepared(program, folder, side):
    """A copy of the program that the kernel has read in one way. How a file came into the page cache
    decides how much of it a process maps, which changes the peak by up to 15%."""
    copy = pathlib.Path(folder, f"program{side}")
    shutil.copy(program, copy)
    with open(copy, "rb") as file:
        os.fsync(file.fileno())
        os.posix_fadvise(file.fileno(), 0, 0, os.POSIX_FADV_DONTNEED)
    copy.read_bytes()
    return copy


def run(program, script, seconds, env=None):
    done = subprocess.run(
        [program, script, str(seconds)], capture_output=True, text=True, env=env, timeout=300
    )
    if done.returncode:
        return None
    value, _, setup, evaluation, peak = done.stdout.rstrip("\n").split("\t")
    return value, int(setup), int(evaluation), int(peak)


def measure(pair, script, rounds, seconds, shim, folder):
    """The samples of one script: {metric: ([first engine], [second engine])}."""
    samples = {metric: ([], []) for metric in METRICS}
    values = [None, None]
    for index in range(rounds):
        for side in (0, 1) if index % 2 == 0 else (1, 0):
            timed = run(pair[side], script, seconds)
            once = run(pair[side], script, 0)
            if timed is None or once is None:
                return None, f"{pair[side].name} failed"
            values[side] = timed[0]
            samples["eval"][side].append(timed[2] / 1e6)
            samples["total"][side].append((timed[1] + timed[2]) / 1e6)
            samples["rss"][side].append(once[3] / 1024)
    for side in (0, 1):
        report = os.path.join(folder, f"{os.getpid()}-{abs(hash(script))}-{side}")
        env = dict(os.environ, LD_PRELOAD=shim, HEAP_PEAK_FILE=report)
        run(pair[side], script, 0, env)
        samples["heap"][side].append(int(pathlib.Path(report).read_text()) / 2**20)
    note = "" if values[0] == values[1] else f"RESULTS DIFFER: {values}"
    return samples, note


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    parser.add_argument("--rounds", type=int, default=5)
    parser.add_argument("--seconds", type=float, default=0.1)
    parser.add_argument("--filter", default="")
    parser.add_argument("--csv")
    parser.add_argument("--acro", type=pathlib.Path, default=PROGRAMS / "cell_acro")
    parser.add_argument("--base", type=pathlib.Path, default=PROGRAMS / "cell_quickjs")
    parser.add_argument("--jobs", type=int, default=1, help="cells at once, at most half the cores")
    parser.add_argument("scripts", nargs="*")
    options = parser.parse_args()

    scripts = list(options.scripts)
    if not scripts:
        gate = re.findall(r'^        "(\w+)",$', (BENCHES / "support/workloads.rs").read_text(), re.M)
        scripts = ["--idle"] + [f"gate:{name}" for name in gate]
        scripts += sorted(str(path) for path in (BENCHES / "cells").glob("*.js"))

    rows, lost = [], 0
    with tempfile.TemporaryDirectory() as folder:
        if not options.scripts:
            for name, text in generated().items():
                path = pathlib.Path(folder, f"{name}.js")
                path.write_text(text)
                scripts.append(str(path))
        scripts = [script for script in scripts if options.filter in script]
        shim = os.path.join(folder, "heap_peak.so")
        source = ROOT / "scripts/acro-ecma-heap-peak.c"
        subprocess.run(["cc", "-O2", "-shared", "-fPIC", "-o", shim, source], check=True)
        pair = [prepared(path, folder, side) for side, path in enumerate((options.acro, options.base))]

        def cell(script):
            return measure(pair, script, options.rounds, options.seconds, shim, folder)

        print(f"{'ratio, below 1 is better':32}" + "".join(f"{metric:>8}" for metric in METRICS))
        with concurrent.futures.ThreadPoolExecutor(options.jobs) as pool:
            for script, (samples, note) in zip(scripts, pool.map(cell, scripts)):
                name = "idle" if script == "--idle" else pathlib.Path(script).stem.removeprefix("gate:")
                if samples is None:
                    print(f"{name:32}  {note}")
                    lost += 1
                    continue
                line = f"{name:32}"
                for metric in METRICS:
                    first, second = samples[metric]
                    ratio = statistics.median(a / b for a, b in zip(first, second))
                    row = [name, metric, statistics.median(first), statistics.median(second), ratio]
                    rows.append(row)
                    line += f"{ratio:7.2f}" + ("*" if ratio >= 1 else " ")
                print(line + (f"  {note}" if note else ""), flush=True)
    for metric in METRICS:
        ratios = [row[4] for row in rows if row[1] == metric]
        if ratios:
            mean = math.exp(statistics.fmean(map(math.log, ratios)))
            behind = sum(ratio >= 1 for ratio in ratios)
            print(f"{metric:6} mean {mean:.3f}, not below 1: {behind} of {len(ratios)}")
    if lost:
        print(f"{lost} cells failed")
    if options.csv:
        with open(options.csv, "w", newline="") as file:
            writer = csv.writer(file)
            writer.writerow(["cell", "metric", "first", "second", "ratio"])
            writer.writerows([*row[:2], *(f"{value:.6g}" for value in row[2:])] for row in rows)


if __name__ == "__main__":
    main()
