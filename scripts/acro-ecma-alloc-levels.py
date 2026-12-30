#!/usr/bin/env python3
"""Runs long scripts of many kinds while large allocations are refused above one level of memory
after another. The engine has to report that it is out of memory each time. A process that ends by a
signal is a finding. Needs a C compiler and Linux.

    scripts/acro-ecma-alloc-levels.py [--step BYTES] [--least BYTES] [--trace]

--trace shows where each process ended, with gdb. The program has to have its symbols for that:
CARGO_PROFILE_RELEASE_DEBUG=1 CARGO_PROFILE_RELEASE_STRIP=none.
"""

import argparse
import collections
import concurrent.futures
import os
import pathlib
import re
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent


def numbered(count, form, joint=","):
    return joint.join(form.replace("#", str(i)) for i in range(count))


def scripts():
    n = 20_000
    return {
        "arguments": "(function () { return arguments.length })(" + "1," * 60_000 + "1)",
        "arrows": "[" + "() => 1," * 25_000 + "]",
        "blocks": "try {} catch (e) {}" * 12_000,
        "calls": "function f() {};" + "f();" * 50_000,
        "class_fields": "class A {" + numbered(15_000, "f# = 1;", "") + "}",
        "class_methods": "class A {" + numbered(15_000, "m#() {}", "") + "}",
        "class_privates": "class A {" + numbered(15_000, "#p# = 1;".replace("#p", "\\p"), "").replace("\\", "#") + "}",
        "closures": "[" + numbered(n, "() => w#") + "]",
        "conditions": "var a = 1;" + "if (a) a; else a = 2;" * 15_000,
        "destructuring": "var {" + numbered(n, "a#") + "} = {}",
        "eval": 'var s = "1,".repeat(1e5) + "1"; eval(s); new Function(s)()',
        "functions": numbered(n, "function g#() {}", ""),
        "json_array": 'JSON.parse("[" + "1,".repeat(2e5) + "1]").length',
        "json_objects": 'JSON.stringify(JSON.parse("[" + \'{"a": [1, "x"]},\'.repeat(2e4) + "1]")).length',
        "json_text": 'JSON.parse(JSON.stringify("\\u4e2d\\n".repeat(6e4))).length',
        "lets": "{ let " + numbered(30_000, "v# = #") + "}",
        "locals": "(function () { var " + numbered(200, "v#") + ";" + "v1 = v2 + 3;" * n + "})()",
        "names": numbered(30_000, "typeof n#", ";"),
        "nested_arrays": "[" + "[1, [2]]," * 40_000 + "]",
        "numbers": "[" + numbered(40_000, "#.5") + "]",
        "object": "({" + numbered(40_000, "k#: #") + "})",
        "objects": "[" + "{ a: 1, b: 2 }," * n + "]",
        "ones": "[" + "1," * 150_000 + "]",
        "regexps": "[" + "/a/," * n + "]",
        "sequence": "1," * 100_000 + "1",
        "strings": "[" + numbered(40_000, '"s#"') + "]",
        "sum": "1+" * 100_000 + "1",
        "switch_numbers": "switch (5) {" + numbered(n, "case #: break;", "") + "}",
        "switch_strings": "switch (5) {" + numbered(n, 'case "#": break;', "") + "}",
        "tagged_template": "(() => 1)`" + "${1}x" * 30_000 + "`",
        "template": "`" + "${1}x" * 30_000 + "`",
        "text": '"' + "x" * 200_000 + '"',
        "vars": "var " + numbered(40_000, "v#"),
        "wide_strings": "[" + numbered(n, '"é中#"') + "]",
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    parser.add_argument("--program", type=pathlib.Path, help="a built cell_acro")
    parser.add_argument("--step", type=int, default=300_000)
    parser.add_argument("--most", type=int, default=9_000_000)
    parser.add_argument("--least", type=int, default=65_536, help="smaller blocks are never refused")
    parser.add_argument("--trace", action="store_true")
    options = parser.parse_args()
    program = options.program
    if program is None:
        build = ["cargo", "build", "--quiet", "--release", "-p", "acro-ecma", "--example", "cell_acro"]
        subprocess.run(build, cwd=ROOT, check=True)
        program = pathlib.Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "release/examples/cell_acro"

    with tempfile.TemporaryDirectory() as folder:
        library = f"{folder}/fail.so"
        source = ROOT / "scripts/acro-ecma-alloc-fail.c"
        subprocess.run(
            [os.environ.get("CC", "cc"), "-O2", "-shared", "-fPIC", "-o", library, source, "-ldl"], check=True
        )
        runs = []
        for name, text in scripts().items():
            path = pathlib.Path(folder, f"{name}.js")
            path.write_text(text)
            # The program has to be able to read the script.
            first = 200_000 + 2 * path.stat().st_size
            runs += [(path, level) for level in range(first, options.most, options.step)]

        def run(job):
            path, level = job
            limits = {"LD_PRELOAD": library, "ALLOC_FAIL_BYTES": str(options.least), "ALLOC_FAIL_ABOVE": str(level)}
            command = [str(program), str(path), "0"]
            result = subprocess.run(command, env={**os.environ, **limits}, capture_output=True, text=True, check=False)
            if result.returncode >= 0:
                return "out of memory" if "out of memory" in result.stdout + result.stderr else "ends"
            place = ""
            if options.trace:
                gdb = ["gdb", "-q", "-batch", "-ex", "set debuginfod enabled off"]
                for key, value in limits.items():
                    gdb += ["-ex", f"set env {key} {value}"]
                gdb += ["-ex", "run", "-ex", "bt 40", "--args", *command]
                trace = subprocess.run(gdb, capture_output=True, text=True, check=False).stdout
                frames = [line for line in trace.splitlines() if line.startswith("#") and "acro-ecma/src" in line]
                place = " < ".join(re.sub(r"^#\d+ +(0x\w+ in )?", "", frame) for frame in frames[:2])
            return f"ENDED BY A SIGNAL: {path.stem} {place}"

        with concurrent.futures.ThreadPoolExecutor(os.cpu_count()) as pool:
            results = collections.Counter(pool.map(run, runs))
    for result, count in results.most_common():
        print(f"{count:6} {result}")
    return any(result.startswith("ENDED") for result in results)


if __name__ == "__main__":
    sys.exit(main())
