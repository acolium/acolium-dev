#!/usr/bin/env python3
"""Generate deterministic, offline browser multi-tab fixtures.

This does NOT launch Acrolium or claim iframe/worker support. Scenarios describe
future harness actions. All emitted content is static and suitable for checking
into an external test-artifact store after reviewing privacy/security policy.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path

SCHEMA_VERSION = 1
DEFAULT_TAB_COUNTS = (1, 10, 50)
SCENARIO_TYPES = ("simple", "dense", "long_text", "multi_frame", "worker")


def _page(title: str, body: str, script: str = "") -> str:
    script_tag = f'<script src="{script}"></script>' if script else ""
    return (
        "<!doctype html>\n<html lang=\"en\"><head>"
        '<meta charset="utf-8"><meta name="viewport" '
        'content="width=device-width,initial-scale=1">'
        f"<title>Acrolium fixture: {title}</title>"
        "<style>body{font:16px/1.5 sans-serif;max-width:720px;margin:auto;}"
        ".tile{padding:2px;border-bottom:1px solid #ddd}</style>"
        f"</head><body><h1>{title}</h1>{body}{script_tag}</body></html>\n"
    )


def fixture_contents() -> dict[str, str]:
    """Pure function returning relative paths and stable UTF-8 contents."""
    dense = "\n".join(
        f'<div id="node-{i}" class="tile" data-index="{i}">Row {i:04d}</div>'
        for i in range(1024)
    )
    long_text = " ".join(f"word{i:04d}" for i in range(6000))
    contents = {
        "pages/simple.html": _page(
            "Simple", '<button id="tap">Tap</button><p id="status">idle</p>',
            "../scripts/interactions.js",
        ),
        "pages/dense.html": _page("Dense DOM", f'<main id="rows">{dense}</main>'),
        "pages/long_text.html": _page(
            "Long wrapped text", f'<div id="long-text">{long_text}</div>'
        ),
        "pages/multi_frame.html": _page(
            "Frame isolation", '<iframe title="same origin" '
            'src="../frames/same_origin.html"></iframe>'
            '<iframe title="cross site" '
            'src="http://cross-site.test:8001/frames/cross_origin.html"></iframe>',
        ),
        "pages/worker.html": _page(
            "Workers", '<button id="start-worker">Start worker</button>'
            '<pre id="worker-result">not started</pre>',
            "../scripts/worker_client.js",
        ),
        "frames/same_origin.html": _page("Same-origin child", "<p>same-origin</p>"),
        "frames/cross_origin.html": _page("Cross-site child", "<p>cross-site</p>"),
        "scripts/interactions.js": (
            'document.getElementById("tap").addEventListener("click",()=>{'
            'document.getElementById("status").textContent="tapped";});\n'
        ),
        "scripts/worker_client.js": (
            'document.getElementById("start-worker").addEventListener("click",()=>{'
            'const w=new Worker("../workers/dedicated.js");'
            'w.onmessage=e=>document.getElementById("worker-result").textContent=e.data;'
            'w.postMessage("ping");});\n'
        ),
        "workers/dedicated.js": 'onmessage=e=>postMessage("dedicated:"+e.data);\n',
        "workers/shared.js": (
            'onconnect=e=>{const p=e.ports[0];'
            'p.onmessage=m=>p.postMessage("shared:"+m.data);p.start();};\n'
        ),
        "workers/service.js": (
            'self.addEventListener("install",()=>self.skipWaiting());'
            'self.addEventListener("fetch",()=>{});\n'
        ),
    }
    return dict(sorted(contents.items()))


def make_scenario(tab_count: int) -> dict[str, object]:
    """Describe tabs/windows to open; no browser- or OS-specific API assumed."""
    tabs: list[dict[str, object]] = []
    for index in range(tab_count):
        kind = SCENARIO_TYPES[index % len(SCENARIO_TYPES)]
        tabs.append(
            {
                "id": f"tab-{index + 1:03d}",
                "window_id": "window-1" if index % 2 == 0 else "window-2",
                "page": f"pages/{kind}.html",
                "workload": kind,
                "requires_future_capability": kind in ("multi_frame", "worker"),
            }
        )
    return {
        "schema_version": SCHEMA_VERSION,
        "name": f"mixed_{tab_count}_tabs",
        "tab_count": tab_count,
        "origin_a": "http://site.test:8000/",
        "origin_b": "http://cross-site.test:8001/",
        "notes": (
            "Two distinct hostnames and ports must map to controlled test servers. "
            "Do not mark frame/worker cases as passing until implemented. "
            "The second window is used only when a tab refers to window-2."
        ),
        "tabs": tabs,
    }


def _write_contents(root: Path, relative: str, contents: str) -> dict[str, object]:
    destination = root / relative
    destination.parent.mkdir(parents=True, exist_ok=True)
    raw = contents.encode("utf-8")
    destination.write_bytes(raw)
    return {"path": relative, "bytes": len(raw), "sha256": hashlib.sha256(raw).hexdigest()}


def generate(root: Path, tab_counts: tuple[int, ...]) -> dict[str, object]:
    if root.exists():
        raise FileExistsError(f"refusing to overwrite an existing directory: {root}")
    if not tab_counts or any(n < 1 or n > 500 for n in tab_counts):
        raise ValueError("tab counts must be between 1 and 500")

    root.mkdir(parents=True)
    generated = fixture_contents()
    for count in sorted(set(tab_counts)):
        generated[f"scenarios/mixed_{count}_tabs.json"] = (
            json.dumps(make_scenario(count), sort_keys=True, indent=2) + "\n"
        )
    entries = [_write_contents(root, relative, value) for relative, value in sorted(generated.items())]
    manifest: dict[str, object] = {
        "schema_version": SCHEMA_VERSION,
        "generator": "scripts/generate_multitab_fixtures.py",
        "tab_counts": sorted(set(tab_counts)),
        "capability_note": "Fixtures only; not evidence of runtime support or correctness.",
        "files": entries,
    }
    (root / "manifest.json").write_text(json.dumps(manifest, sort_keys=True, indent=2) + "\n", encoding="utf-8")
    return manifest


def _parse_counts(value: str) -> tuple[int, ...]:
    try:
        values = tuple(int(part.strip()) for part in value.split(","))
    except ValueError as exc:
        raise argparse.ArgumentTypeError("expected comma-separated integers") from exc
    if not values or any(n < 1 or n > 500 for n in values):
        raise argparse.ArgumentTypeError("each tab count must be from 1 to 500")
    return values


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True, help="new output directory")
    parser.add_argument(
        "--tab-counts", type=_parse_counts, default=DEFAULT_TAB_COUNTS,
        help="comma-separated counts (default 1,10,50; range 1..500)",
    )
    args = parser.parse_args()
    try:
        manifest = generate(args.out, args.tab_counts)
    except (OSError, ValueError) as exc:
        parser.error(str(exc))
    print(f"Wrote {len(manifest['files'])} deterministic fixture files into {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
