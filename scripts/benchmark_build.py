#!/usr/bin/env python3
"""Mede uma construção offline isolada, incluindo o pacote zstd, em Linux ou macOS."""

import argparse
import json
import os
import resource
import subprocess
import sys
import tempfile
import time
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/release/nifrs")
    parser.add_argument("--cache-dir", type=Path, required=True)
    parser.add_argument("--work-dir", type=Path, default=Path("target"))
    parser.add_argument("--full", action="store_true")
    args = parser.parse_args()
    if not args.cache_dir.is_dir():
        parser.error("Indica um diretório de cache existente")
    args.work_dir.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=args.work_dir, prefix="benchmark-build-") as temp:
        work = Path(temp).resolve()
        bundle = work / "bundle"
        cmd = [args.binary, "build", "--json", "--cache-dir", args.cache_dir,
               "--output", work / "db.sqlite", "--bundle-dir", bundle]
        if args.full:
            cmd.append("--full")
        # Este processo lança um único filho. ru_maxrss mede o pico do nifrs,
        # incluindo as fases em que o processo não escreve no terminal.
        start = time.monotonic()
        result = subprocess.check_output(cmd, env=dict(os.environ, SQLITE_TMPDIR=str(work)))
        elapsed = time.monotonic() - start
        peak = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
        manifest = json.loads((bundle / "manifest.json").read_text())
        report = json.loads(result)
        print(json.dumps({
            "version": manifest["nifrs_version"],
            "full": args.full,
            "inputs_sha256": manifest["inputs_sha256"],
            "seconds": round(elapsed, 3),
            "peak_rss_mib": round(peak / (1048576 if sys.platform == "darwin" else 1024), 2),
            "sqlite_bytes": manifest["sqlite_size_bytes"],
            "zst_bytes": manifest["zst_size_bytes"],
            **{k: v for k, v in report.items() if k.startswith("total_") or k == "sources_ingested"},
        }, indent=2))


if __name__ == "__main__":
    main()
