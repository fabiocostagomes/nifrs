"""Reconcilia os indicadores de nifrs batch com a base completa em modo de leitura.

A entrada de cada lote é enviada por stdin. O relatório nunca inclui NIFs,
nomes, montantes, linhas da base ou os resultados individuais.
"""
import argparse
import json
import math
import sqlite3
import subprocess
import time
from collections import Counter
from contextlib import closing
from itertools import islice
from pathlib import Path


# Uma leitura ordenada por fonte. Ninguém agrega os valores entre fontes ou
# entre entidades, pois a mesma operação pode ter vários beneficiários.
# As contagens usam operações distintas. Se a fonte repetir um NIF na mesma
# operação, a diferença face ao motor deve aparecer no relatório.
SOURCES = [
    ("prr_projetos_count prr_beneficiario_final_eur", """
        SELECT nif, count(*), sum(parcela) FROM (
            SELECT nif, cd_projeto, sum(valor_contratado) parcela FROM prr_entidades
            WHERE papel_entidade='Beneficiário Final' GROUP BY nif, cd_projeto
        ) GROUP BY nif ORDER BY nif"""),
    ("pt2030_operacoes_count pt2030_fundo_aprovado_eur", """
        SELECT nif, count(DISTINCT codigo_operacao), sum(fundo_aprovado)
        FROM pt2030_entidades GROUP BY nif ORDER BY nif"""),
    ("pt2020_operacoes_count pt2020_quota_estimada_eur pt2020_sem_estimativa_count", """
        SELECT nif,count(*),sum(parte),sum(parte IS NULL) FROM (
            SELECT b.nif,b.codigo_operacao,
                   CASE WHEN min(b.percentagem IS NOT NULL)
                        THEN sum(o.apoio_aprovado * (b.percentagem / 100.0)) END AS parte
            FROM pt2020_beneficiarios b LEFT JOIN pt2020_operacoes o USING(codigo_operacao)
            GROUP BY b.nif,b.codigo_operacao
        ) GROUP BY nif ORDER BY nif"""),
    ("eu_fts_registos_count eu_fts_contratado_eur eu_fts_consumido_eur", """
        SELECT nif, count(*), sum(coalesce(montante_contratado, montante_estimado)),
               sum(montante_consumido) FROM eu_fts_grants GROUP BY nif ORDER BY nif"""),
    ("base_hist_adjudicatario_count base_hist_adjudicatario_eur "
     "base_hist_adjudicante_count base_hist_adjudicante_eur", """
        SELECT nif, tot_adjudicatario, tot_valor_adjudicatario,
               tot_adjudicante, tot_valor_adjudicante
        FROM base_entidades_resumo ORDER BY nif"""),
    ("base_mod_count base_mod_delta_preco_eur", """
        WITH partes AS (
            SELECT DISTINCT p.nif, m.id, m.id_contrato, m.data_modificacao, m.preco_alterado
            FROM base_modificacoes m JOIN base_contrato_partes p USING(id_contrato)
        ), ultimas AS (
            SELECT *, row_number() OVER (
                PARTITION BY nif, id_contrato
                ORDER BY preco_alterado IS NULL, coalesce(data_modificacao,'') DESC, id DESC
            ) ordem FROM partes
        )
        SELECT u.nif, count(*), sum(u.preco_alterado - c.preco_contratual) FILTER (WHERE ordem=1)
        FROM ultimas u LEFT JOIN base_contratos c USING(id_contrato)
        GROUP BY u.nif ORDER BY u.nif"""),
    ("base_anuncios_count base_anuncios_preco_base_eur", """
        SELECT nif_entidade, count(*), sum(preco_base)
        FROM base_anuncios WHERE nif_entidade IS NOT NULL GROUP BY 1 ORDER BY 1"""),
    ("igf_recebido_count igf_recebido_eur", """
        SELECT nif_beneficiario, count(*), sum(valor)
        FROM subvencoes WHERE nif_beneficiario IS NOT NULL GROUP BY 1 ORDER BY 1"""),
    ("bf_registos_count bf_total_eur", """
        SELECT nif, count(*), sum(valor) FROM beneficios_fiscais GROUP BY nif ORDER BY nif"""),
    ("is_startup", "SELECT DISTINCT nif, 1 FROM startups ORDER BY nif"),
    ("is_consignacao_irs", "SELECT DISTINCT nif, 1 FROM at_consignacao ORDER BY nif"),
]


def ordered_values(rows, width):
    """Faz a junção pela ordem dos NIFs, sem criar um dicionário de toda a base."""
    source = iter(rows)
    current = next(source, None)
    empty = (0,) * width

    def lookup(nif):
        nonlocal current
        while current and (current[0] is None or current[0] < nif):
            current = next(source, None)
        if current and current[0] == nif:
            return tuple(x if x is not None else 0 for x in current[1:])
        return empty

    return lookup


def matches(key, found, expected):
    if key.startswith("is_"):
        return isinstance(found, bool) and found == bool(expected)
    if key.endswith("_count"):
        return type(found) is int and found == expected
    # A ordem de soma de números de vírgula flutuante pode mudar entre os dois motores.
    return (type(found) in (int, float) and math.isfinite(found)
            and abs(found - expected) < 0.005)


def reconcile(ids, response, checks, errors):
    if len(response) != len(ids):
        raise ValueError("Número de respostas diferente do número de entidades.")
    for nif, row in zip(ids, response, strict=True):
        data = row.get("summary") or {}
        if row.get("nif") != nif or data.get("nif") != nif or row.get("status") != "ok":
            errors["identificacao"] += 1
            continue
        for keys, values in checks:
            for key, expected in zip(keys, values(nif), strict=True):
                # Só o contador de lacunas tem zero implícito no contrato JSON.
                value = data.get(key, 0) if key == "pt2020_sem_estimativa_count" else data.get(key)
                if not matches(key, value, expected):
                    errors[key] += 1


def stamp(path):
    stat = path.stat()
    return stat.st_dev, stat.st_ino, stat.st_size, stat.st_mtime_ns


def connect(database):
    return sqlite3.connect(database.as_uri() + "?mode=ro", uri=True)


def data_version(guard):
    """Usa uma ligação sem cursores abertos. Em modo WAL, um cursor por esgotar
    prende a leitura anterior e esconde as alterações entretanto gravadas."""
    return guard.execute("PRAGMA data_version").fetchone()[0]


def audit(binary, database, limit, batch_size):
    errors = Counter()
    start = time.monotonic()
    files = (database, binary)
    original = list(map(stamp, files))
    with closing(connect(database)) as db, closing(connect(database)) as guard:
        db.execute("PRAGMA query_only=ON")
        version = data_version(guard)
        total, = db.execute("SELECT count(*) FROM entidades").fetchone()
        if limit:
            total = min(limit, total)
        if not total:
            raise ValueError("A base não contém entidades.")
        checks = []
        print(f"A ler as fontes para {total} entidades.", flush=True)
        for fields, sql in SOURCES:
            keys = fields.split()
            checks.append((keys, ordered_values(db.execute(sql), len(keys))))
        rows = db.execute("SELECT nif FROM entidades ORDER BY nif LIMIT ?", (total,))
        seen = 0
        while ids := [row[0] for row in islice(rows, batch_size)]:
            if list(map(stamp, files)) != original:
                raise RuntimeError("A base ou o executável mudou durante a verificação.")
            run = subprocess.run([binary, "--db", database, "--json", "batch"],
                                 capture_output=True, text=True, timeout=180, check=True,
                                 input="\n".join(ids) + "\n")
            reconcile(ids, json.loads(run.stdout), checks, errors)
            seen += len(ids)
            if seen % 10000 < len(ids) or seen == total:
                print(f"{seen}/{total} · {sum(errors.values())} diferenças "
                      f"· {time.monotonic() - start:.1f} s", flush=True)
        if (seen != total or list(map(stamp, files)) != original
                or data_version(guard) != version):
            raise RuntimeError("A consulta terminou sem uma leitura estável e completa.")
    print(json.dumps({"entidades": seen, "indicadores": sum(len(k) for k, _ in checks),
                      "divergencias": dict(sorted(errors.items()))}, ensure_ascii=False))
    return not errors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("database", type=Path)
    parser.add_argument("--limit", type=int, help="verificar só os primeiros N NIFs da base")
    parser.add_argument("--batch-size", type=int, default=500)
    args = parser.parse_args()
    if args.limit is not None and args.limit < 1:
        parser.error("--limit tem de ser positivo")
    if not 1 <= args.batch_size <= 5000:
        parser.error("--batch-size tem de estar entre 1 e 5000")
    ok = audit(args.binary.resolve(strict=True), args.database.resolve(strict=True),
               args.limit, args.batch_size)
    raise SystemExit(0 if ok else 1)


if __name__ == "__main__":
    main()
