"""Mede o acompanhamento em bases temporárias com uma alteração por entidade."""
import argparse
import json
import sqlite3
import statistics
import subprocess
import tempfile
import time
from contextlib import closing
from pathlib import Path

from check_update import build


def sample_nif(n):
    digits = str(50000000 + n)
    check = 11 - sum(int(d) * (9 - i) for i, d in enumerate(digits)) % 11
    return digits + str(check if check < 10 else 0)


def fixture(binary, root, size):
    db = build(binary, root, "Atual")
    history = Path(str(db) + ".watch.sqlite")
    ids = [sample_nif(i) for i in range(size)]
    with closing(sqlite3.connect(db)) as conn, conn:
        conn.executemany("INSERT INTO entidades(nif,kind,nome_principal) VALUES(?,'pessoa_coletiva',?)",
                         [(nif, f"Entidade {i}") for i, nif in enumerate(ids)])
        conn.executemany("INSERT INTO base_contratos(id_contrato,ano,preco_contratual) VALUES(?,2025,10)",
                         [(nif,) for nif in ids])
        conn.executemany("INSERT INTO base_contrato_partes(id_contrato,nif,papel) VALUES(?,?,'adjudicatario')",
                         [(nif, nif) for nif in ids])
        conn.execute("UPDATE meta SET value='2000-01-01T00:00:00Z' WHERE key='built_at'")
    cmd = [binary, "--db", db, "--json", "watch"]
    subprocess.check_output([*cmd, "add", ids[0]])
    # Evita medir a criação de milhares de processos de configuração.
    with closing(sqlite3.connect(history)) as conn, conn:
        conn.executemany("INSERT INTO watched(nif,name,since) VALUES(?,?,'2000-01-01T00:00:00Z')",
                         [(nif, nif) for nif in ids[1:]])
    subprocess.check_output([*cmd, "sync"])
    return cmd, db, history


def measure(binary, root, size, runs):
    cmd, db, history = fixture(binary, root, size)
    timings = {"new_edition": [], "same_edition": [], "summary": []}
    for i in range(runs + 1):
        with closing(sqlite3.connect(history)) as conn, conn:
            conn.execute("DELETE FROM changes")
        with closing(sqlite3.connect(db)) as conn, conn:
            conn.execute("UPDATE meta SET value=? WHERE key='built_at'", (f"{2001+i}-01-01T00:00:00Z",))
            conn.execute("UPDATE base_contratos SET preco_contratual=preco_contratual+1")
        for key in timings:
            start = time.perf_counter_ns()
            data = subprocess.check_output([*cmd, "summary" if key == "summary" else "sync"])
            elapsed = (time.perf_counter_ns() - start) / 1e6
            report = json.loads(data)
            if key == "summary":
                groups = report["groups"]
                if (report["total"] != size or len({g["nif"] for g in groups}) != size
                        or any(g["kind"] != "contract_changed" or g["count"] != 1 for g in groups)):
                    raise ValueError("Resumo incorreto")
            elif report["changes"] != (size if key == "new_edition" else 0):
                raise ValueError("Contagem de alterações incorreta")
            if i:
                timings[key].append(elapsed)
    return {key: dict(median_ms=statistics.median(samples), samples_ms=samples)
            for key, samples in timings.items()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/release/nifrs")
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--sizes", type=int, nargs="+", default=[100, 1000, 10000])
    args = parser.parse_args()
    if not 1 <= args.runs <= 100 or not all(1 <= n <= 100000 for n in args.sizes):
        parser.error("Usa 1 a 100 repetições e 1 a 100 000 entidades")
    results = {}
    for size in args.sizes:
        with tempfile.TemporaryDirectory() as tmp:
            results[size] = measure(args.binary, Path(tmp), size, args.runs)
    version = subprocess.check_output([args.binary, "--version"], text=True).strip()
    print(json.dumps(dict(version=version, runs=args.runs, results=results), indent=2))


if __name__ == "__main__":
    main()
