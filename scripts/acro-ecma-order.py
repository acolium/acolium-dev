#!/usr/bin/env python3
"""Prints an order for the functions of a program, for the --symbol-ordering-file of the linker.

    scripts/acro-ecma-order.py PROGRAM RUN...

PROGRAM still has its symbols. Each RUN is the arguments of one run of it, as one string. The kernel
maps 64 KB of a program around each place that is first touched, so the order is:

1. What most runs enter, most common first.
2. What few runs enter, by which of them do, so that the functions of one feature are together.
3. Small functions that no run entered. Any script needs a few of them, each of which would
   otherwise keep 64 KB of the program in memory.
"""

import collections
import os
import re
import shlex
import subprocess
import sys
import tempfile

COMMON = 1 / 4  # the share of the runs from which a function is common
SMALL = 400  # bytes


def entered(program, arguments):
    """The symbols of the functions that a run enters."""
    with tempfile.TemporaryDirectory() as folder:
        report = os.path.join(folder, "calls")
        command = ["valgrind", "--tool=callgrind", "--demangle=no", f"--callgrind-out-file={report}"]
        done = subprocess.run(
            [*command, program, *shlex.split(arguments)], capture_output=True, text=True
        )
        if done.returncode:
            sys.exit(f"{program} {arguments} failed:\n{done.stderr}")
        with open(report, errors="replace") as file:
            # A function is named where its number is first used, as `fn=(1) name` or `cfn=(1) name`.
            # The functions that recurse have a number after their name.
            names = re.findall(r"^c?fn=\(\d+\) (\S+)", file.read(), re.M)
    return {re.sub(r"'\d+$", "", name) for name in names}


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    program, runs = sys.argv[1], sys.argv[2:]
    users = collections.defaultdict(set)
    sizes = []
    for run, arguments in enumerate(runs):
        functions = entered(program, arguments)
        sizes.append(len(functions))
        for function in functions:
            users[function].add(run)

    def place(function):
        used_by = users[function]
        if len(used_by) >= COMMON * len(runs):
            return 0, -len(used_by), (), function
        return 1, 0, sorted((-sizes[run], run) for run in used_by), function

    small = []
    listing = subprocess.run(["nm", "-S", program], capture_output=True, text=True, check=True)
    for line in listing.stdout.splitlines():
        parts = line.split()
        if len(parts) == 4 and parts[2] in "tTwW" and int(parts[1], 16) <= SMALL:
            if parts[3] not in users:
                small.append(parts[3])
    # The entry point runs before anything that is recorded.
    print("\n".join(["_start", *sorted(users, key=place), *small]))


if __name__ == "__main__":
    main()
