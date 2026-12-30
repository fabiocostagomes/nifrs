"""Compara fichas da API local com as fontes de uma edição completa do nifrs.

O relatório agrega apenas categorias de divergência. As consultas ficam no
loopback e os resultados individuais não são escritos em ficheiro.
"""
import argparse
import http.client
import json
import re
import sqlite3
import time
from collections import Counter
from contextlib import closing
from pathlib import Path
from urllib.parse import urlparse

from audit_batch import SOURCES, ordered_values, reconcile, stamp
from check_interfaces import SPEC, serve
from contract import check


# A ficha tem detalhe que não existe no resumo de batch. O histórico da
# entidade e a soma dos anos cobertos pelo recorte dos contratos são distintos.
EXTRA = [
    ("fornecedor_count fornecedor_eur", """
        SELECT nif,sum(num_contratos),sum(valor_total) FROM base_nif_papel_ano_resumo
        WHERE ano>0 AND papel='adjudicatario' GROUP BY nif ORDER BY nif"""),
    ("comprador_count comprador_eur", """
        SELECT nif,sum(num_contratos),sum(valor_total) FROM base_nif_papel_ano_resumo
        WHERE ano>0 AND papel='adjudicante' GROUP BY nif ORDER BY nif"""),
    ("prr_pago_eur", """
        SELECT nif,sum(valor_pago) FROM prr_entidades
        WHERE papel_entidade='Beneficiário Final' GROUP BY nif ORDER BY nif"""),
    ("pt2030_pago_eur pt2030_executado_eur", """
        SELECT nif,sum(fundo_pago),sum(fundo_executado) FROM pt2030_entidades
        GROUP BY nif ORDER BY nif"""),
    ("pt2020_executado_eur pt2020_sem_execucao_count pt2020_sem_percentagem_count", """
        SELECT nif,sum(valor),sum(valor IS NULL),sum(sem_quota) FROM (
            SELECT b.nif,b.codigo_operacao,max(b.percentagem IS NULL) sem_quota,
                   CASE WHEN min(b.percentagem IS NOT NULL)
                        THEN sum(o.apoio_executado * (b.percentagem / 100.0)) END AS valor
            FROM pt2020_beneficiarios b LEFT JOIN pt2020_operacoes o USING(codigo_operacao)
            GROUP BY b.nif,b.codigo_operacao
        ) GROUP BY nif ORDER BY nif"""),
    ("igf_concedido_count igf_concedido_eur", """
        SELECT nif_concedente,count(*),sum(valor) FROM subvencoes
        WHERE nif_concedente IS NOT NULL GROUP BY 1 ORDER BY 1"""),
]


def totals(p):
    prr = next((row for row in p["prr"]["totais_por_papel"]
                if row["papel"] == "Beneficiário Final"), {})
    base, pt30, pt20 = p["portal_base"], p["pt2030"], p["pt2020"]
    hist = base.get("resumo_historico") or {}
    return {
        "nif": p["nif"],
        "is_startup": p.get("startup") is not None,
        "is_consignacao_irs": p.get("consignacao_irs") is not None,
        "prr_projetos_count": prr.get("num_projetos", 0),
        "prr_beneficiario_final_eur": prr.get("valor_contratado", 0),
        "prr_pago_eur": prr.get("valor_pago", 0),
        "pt2030_operacoes_count": pt30["total_operacoes"],
        "pt2030_fundo_aprovado_eur": pt30["entidade_fundo_aprovado_total"],
        "pt2030_executado_eur": pt30["entidade_fundo_executado_total"],
        "pt2030_pago_eur": pt30["entidade_fundo_pago_total"],
        "pt2020_operacoes_count": pt20["total_operacoes"],
        "pt2020_quota_estimada_eur": pt20["apoio_aprovado_proporcional_estimado"],
        "pt2020_executado_eur": pt20["apoio_executado_proporcional_estimado"],
        "pt2020_sem_estimativa_count": pt20.get("operacoes_sem_aprovado_estimado", 0),
        "pt2020_sem_execucao_count": pt20.get("operacoes_sem_executado_estimado", 0),
        "pt2020_sem_percentagem_count": pt20.get("operacoes_sem_percentagem", 0),
        "eu_fts_registos_count": p["eu_fts"]["total_registos"],
        "eu_fts_contratado_eur": p["eu_fts"]["montante_contratado_total"],
        "eu_fts_consumido_eur": p["eu_fts"]["montante_consumido_total"],
        "base_hist_adjudicatario_count": hist.get("tot_adjudicatario", 0),
        "base_hist_adjudicatario_eur": hist.get("tot_valor_adjudicatario", 0),
        "base_hist_adjudicante_count": hist.get("tot_adjudicante", 0),
        "base_hist_adjudicante_eur": hist.get("tot_valor_adjudicante", 0),
        "base_mod_count": base["modificacoes"]["total_modificacoes"],
        "base_mod_delta_preco_eur": base["modificacoes"]["delta_preco_total"],
        "base_anuncios_count": base["anuncios"]["total_anuncios"],
        "base_anuncios_preco_base_eur": base["anuncios"]["preco_base_total"],
        "fornecedor_count": base["como_adjudicatario"]["total_no_periodo"],
        "fornecedor_eur": base["como_adjudicatario"]["valor_total_contratos_no_periodo"],
        "comprador_count": base["como_adjudicante"]["total_no_periodo"],
        "comprador_eur": base["como_adjudicante"]["valor_total_contratos_no_periodo"],
        "igf_recebido_count": p["subvencoes"]["total_recebidas"],
        "igf_recebido_eur": p["subvencoes"]["valor_total_recebido"],
        "igf_concedido_count": p["subvencoes"]["total_concedidas"],
        "igf_concedido_eur": p["subvencoes"]["valor_total_concedido"],
        "bf_registos_count": p["beneficios_fiscais"]["total_registos"],
        "bf_total_eur": p["beneficios_fiscais"]["valor_total"],
    }


def details(profile, summary, limit, errors):
    def group(label, rows, expected, *keys):
        if len(rows) != min(limit, expected):
            errors["tamanho_" + label] += 1
        if keys and len({tuple(r[k] for k in keys) for r in rows}) != len(rows):
            errors["repetido_" + label] += 1

    base = profile["portal_base"]
    prr = profile["prr"]
    group("prr", prr["projetos"], sum(r["num_projetos"] for r in prr["totais_por_papel"]),
          "cd_projeto", "papel_entidade")
    for source in ("pt2030", "pt2020"):
        group(source, profile[source]["operacoes"], summary[source + "_operacoes_count"],
              "codigo_operacao")
    group("fornecedor", base["como_adjudicatario"]["contratos"], summary["fornecedor_count"],
          "id_contrato")
    group("comprador", base["como_adjudicante"]["contratos"], summary["comprador_count"],
          "id_contrato")
    group("anuncios", base["anuncios"]["registos"], summary["base_anuncios_count"])
    group("igf", profile["subvencoes"]["recebidas"], summary["igf_recebido_count"])
    group("eu", profile["eu_fts"]["registos"], summary["eu_fts_registos_count"])
    group("bf", profile["beneficios_fiscais"]["registos"], summary["bf_registos_count"])


def verify(conn, nif, limit, checks, errors):
    if not re.fullmatch(r"[0-9]{9}", nif):
        errors["identificacao"] += 1
        return
    conn.request("GET", f"/api/v1/entities/{nif}?limit={limit}")
    response = conn.getresponse()
    raw = response.read()
    if response.status != 200:
        errors["http_" + str(response.status)] += 1
        return
    try:
        profile = json.loads(raw)
        check(SPEC, "EntityProfile", profile, "ficha")
        summary = totals(profile)
        details(profile, summary, limit, errors)
    except (ValueError, KeyError, TypeError, AssertionError, AttributeError):
        errors["contrato"] += 1
        return
    row = {"status": "ok", "nif": profile["nif"], "summary": summary}
    reconcile([nif], [row], checks, errors)


def audit(binary, database, offset, limit, per_list):
    errors = Counter()
    start = time.monotonic()
    files = (database, binary)
    original = list(map(stamp, files))
    with closing(sqlite3.connect(database.as_uri() + "?mode=ro", uri=True)) as db:
        db.execute("PRAGMA query_only=ON")
        version = db.execute("PRAGMA data_version").fetchone()

        def stable():
            if (list(map(stamp, files)) != original
                    or db.execute("PRAGMA data_version").fetchone() != version):
                raise RuntimeError("A base ou o executável mudou durante a verificação.")

        total = db.execute("SELECT count(*) FROM entidades").fetchone()[0] - offset
        if limit is not None:
            total = min(limit, total)
        if total < 1:
            raise ValueError("Não há entidades no intervalo indicado.")
        checks = [(keys.split(), ordered_values(db.execute(sql), len(keys.split())))
                  for keys, sql in SOURCES + EXTRA]
        print(f"A verificar {total} fichas a partir da posição {offset + 1}.", flush=True)
        rows = db.execute("SELECT nif FROM entidades ORDER BY nif LIMIT ? OFFSET ?", (total, offset))
        with serve([str(binary), "--db", str(database)]) as address:
            url = urlparse(address)
            if url.scheme != "http" or url.hostname != "127.0.0.1" or not url.port:
                raise RuntimeError("A API não está em loopback.")
            with closing(http.client.HTTPConnection(url.hostname, url.port, timeout=120)) as conn:
                seen = 0
                for seen, (nif,) in enumerate(rows, 1):
                    verify(conn, nif, per_list, checks, errors)
                    if seen % 5000 == 0 or seen == total:
                        stable()
                        print(f"{seen}/{total} · {sum(errors.values())} diferenças "
                              f"· {time.monotonic() - start:.1f} s", flush=True)
        if seen != total:
            raise RuntimeError("A leitura das fichas ficou incompleta.")
        stable()
    print(json.dumps({"fichas": seen, "offset": offset, "limite_por_lista": per_list,
                      "indicadores": sum(len(keys) for keys, _ in checks),
                      "divergencias": dict(sorted(errors.items()))}, ensure_ascii=False))
    return not errors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("database", type=Path)
    parser.add_argument("--offset", type=int, default=0, help="NIFs iniciais a saltar")
    parser.add_argument("--limit", type=int, help="número máximo de fichas")
    parser.add_argument("--per-list", type=int, default=30, help="registos por lista da ficha")
    args = parser.parse_args()
    if args.offset < 0 or (args.limit is not None and args.limit < 1):
        parser.error("--offset deve ser não negativo e --limit deve ser positivo")
    if not 1 <= args.per_list <= 200:
        parser.error("--per-list deve estar entre 1 e 200")
    ok = audit(args.binary.resolve(strict=True), args.database.resolve(strict=True),
               args.offset, args.limit, args.per_list)
    raise SystemExit(0 if ok else 1)


if __name__ == "__main__":
    main()
