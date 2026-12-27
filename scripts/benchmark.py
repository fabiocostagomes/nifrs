#!/usr/bin/env python3
"""Mede a latência da CLI e compara resultados no mesmo ficheiro SQLite."""

import argparse
import hashlib
import json
import math
import statistics
import subprocess
import sys
import time
from pathlib import Path

from snapshot_release import sha256

CASES = (
    "506362299",
    "analyze 506362299",
    "indicators 508085888",
    "indicators 506811913",
    "market 506362299",
    "market 500051070 --cpv 452",
    "search --fonte startup",
    "top base",
    "top base --ano 2025",
    "top base --pme true",
    "top base-anuncios",
    "top bf --ano 2025 --imposto IRC",
    "top igf",
    "compare 506362299 503933813",
    "sector 62",
    "region Lisboa",
)


def measure(binary, db, case, repeats):
    cmd = [binary, "--db", db, "--json", *case.split()]
    warmup = subprocess.check_output(cmd)
    if not json.loads(warmup):
        raise ValueError(f"{case} sem resultado")
    samples = []
    for _ in range(repeats):
        start = time.perf_counter_ns()
        output = subprocess.check_output(cmd)
        samples.append((time.perf_counter_ns() - start) / 1e6)
        if output != warmup:
            raise ValueError(f"{case} devolveu JSON diferente entre execuções")
    return {"median_ms": statistics.median(samples), "samples_ms": samples,
            "result_sha256": hashlib.sha256(warmup).hexdigest()}


def compare(previous, current, percent):
    if previous["sqlite_sha256"] != current["sqlite_sha256"]:
        raise ValueError("As bases são diferentes. Medir a referência na mesma base.")
    if previous["cases"].keys() != current["cases"].keys():
        raise ValueError("As consultas mudaram. Repetir a medição de referência com o mesmo script.")
    failures = []
    for case, new in current["cases"].items():
        old = previous["cases"][case]
        if old["result_sha256"] != new["result_sha256"]:
            failures.append(f"{case} alterou o resultado JSON")
        limit = old["median_ms"] + max(5.0, old["median_ms"] * percent / 100)
        if new["median_ms"] > limit:
            failures.append(f"{case} passou de {old['median_ms']:.2f} para {new['median_ms']:.2f} ms")
    return failures


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/release/nifrs")
    parser.add_argument("--db", type=Path, default=Path("data/nifrs.sqlite"))
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--baseline", type=Path)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--threshold", type=float, default=25.0, help="Tolerância em percentagem")
    args = parser.parse_args()
    if args.runs < 1 or args.threshold < 0 or not math.isfinite(args.threshold):
        parser.error("Indica um número positivo de execuções e uma tolerância não negativa.")
    if args.output and args.output.resolve() in {
        p.resolve() for p in (args.db, args.baseline, Path(args.binary)) if p
    }:
        parser.error("O relatório não pode substituir um ficheiro de entrada.")
    before = args.db.stat()
    result = {"version": subprocess.check_output([args.binary, "--version"], text=True).strip(),
              "sqlite_sha256": sha256(args.db), "cases": {}}
    print(result["version"], args.db, flush=True)
    for case in CASES:
        metric = measure(args.binary, args.db, case, args.runs)
        print(f"{case:<35} {metric['median_ms']:9.2f} ms", flush=True)
        result["cases"][case] = metric
    after = args.db.stat()
    if (before.st_ino, before.st_mtime_ns) != (after.st_ino, after.st_mtime_ns):
        parser.error("A base mudou durante a medição.")
    if args.output:
        args.output.write_text(json.dumps(result, indent=2) + "\n")
    if args.baseline:
        failures = compare(json.loads(args.baseline.read_text()), result, args.threshold)
        for failure in failures:
            print(failure, file=sys.stderr)
        if failures:
            return 1
        print("Resultados idênticos e tempos dentro da tolerância.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
