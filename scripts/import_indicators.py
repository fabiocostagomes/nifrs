#!/usr/bin/env python3
"""Importa uma edição oficial para consulta local, fora dos pacotes públicos."""
import argparse
import csv
import io
import json
import re
import sqlite3
import subprocess
import unicodedata
import zipfile
from collections import defaultdict
from contextlib import closing
from pathlib import Path

SOURCES = {
    "dgal": "https://portalautarquico.dgal.gov.pt/pt-PT/financas-locais/endividamento/municipios/prazo-medio-de-pagamentos/",
    "acss": "https://transparencia.sns.gov.pt/explore/dataset/exames-convencionados-e-area-mcdt/",
    "cordis": "https://cordis.europa.eu/projects",
    "apa": "https://apambiente.pt/residuos/lista-de-produtores",
    "ted": "https://data.ted.europa.eu/",
}


def collective(raw):
    nif = raw.strip().upper().removeprefix("PT").replace(" ", "")
    if not re.fullmatch(r"(?:[56][0-9]|7[12789]|9[0189])[0-9]{7}", nif):
        return None
    digit = (11 - sum(int(n)*w for n, w in zip(nif, range(9, 1, -1))) % 11) % 11
    return nif if int(nif[-1]) == digit % 10 else None


def key(text):
    return "".join(c for c in unicodedata.normalize("NFD", text.lower()) if c.isalnum())


def payments(text, towns):
    if "LISTA DO PRAZO MÉDIO DE PAGAMENTO REGISTADO POR MUNICÍPIO" not in text:
        raise ValueError("É necessária a lista anual completa da DGAL.")
    date = re.search(r"EM DEZEMBRO DE (\d{4})", text)
    if not date or f"31/12/{date[1]}" not in text:
        raise ValueError("Data de referência DGAL em falta")
    aliases = {"calhetamadeira": "calhetaram", "calhetasaojorge": "calhetaraa",
               "lagoaalgarve": "lagoa", "lagoasaomiguel": "lagoaraa",
               "praiadavitoria": "viladapraiadavitoria"}
    rows = {}
    for line in text.splitlines():
        match = re.fullmatch(r"(.+?)\s+(?:(?:\d+|N\.d\.)\s+){4}(\d+|N\.d\.)\s*", line)
        if not match or key(match[1]) == "pmpmedio":
            continue
        name = key(match[1])
        nif = towns[aliases.get(name, name)]
        if nif in rows:
            raise ValueError("Município repetido")
        rows[nif] = {"data": date[1]+"-12-31", "prazo_medio_dias":
                     int(match[2]) if match[2].isdigit() else None}
    if len(rows) != 308:
        raise ValueError(f"Só foram identificados {len(rows)} municípios")
    return rows


def producers(text):
    if "Produtores nacionais enquadrados" not in text:
        raise ValueError("Formato APA desconhecido")
    result = defaultdict(set)
    # Não atribuir o texto do fluxo se abranger mais de uma linha.
    for line in text.splitlines():
        match = re.search(r"(?<!\d)([0-9]{9})\s+.+?\s+(PT[0-9]{5,12})\s*$", line)
        if match and (nif := collective(match[1])):
            result[nif].add(match[2])
    return {nif: {"registos": sorted(values)} for nif, values in result.items()}


def exams(data):
    counts = defaultdict(lambda: [0, 0])
    for row in csv.DictReader(data, delimiter=";"):
        nif = collective(row["nif"])
        if not nif:
            continue
        month = row["data"]
        if not re.fullmatch(r"\d{4}-(0[1-9]|1[012])", month):
            raise ValueError("Período inválido na ACSS")
        pair = counts[nif, month[:4], row["area_mcdt"]]
        pair[0] += int(row["atos_aceites"])
        pair[1] += int(row["requisicoes_aceites"])
    result = defaultdict(list)
    for (nif, year, area), (acts, requests) in sorted(counts.items()):
        result[nif].append(dict(ano=year, area=area, atos=acts, requisicoes=requests))
    return result


def projects(data):
    result = defaultdict(set)
    for row in csv.DictReader(data, delimiter=";"):
        if row["country"] == "PT" and (nif := collective(row["vatNumber"])):
            result[nif].add((row["projectID"], row["projectAcronym"], row["role"]))
    return {nif: [dict(projeto=p, acronimo=a, papel=r) for p, a, r in sorted(items)]
            for nif, items in result.items()}


def contracts(data):
    result = defaultdict(set)
    for count, row in enumerate(csv.DictReader(data), 1):
        if count >= 10_000:
            raise ValueError("Resposta TED possivelmente truncada")
        country = row["country"].rsplit("/", 1)[-1]
        nif = collective(row["nif"])
        portuguese = row["nif"].startswith("PT") or row.get("supplier_country") == "PRT"
        if nif and portuguese and country != "PRT" and re.fullmatch("[A-Z]{3}", country):
            result[nif].add((country, row["contract"]))
    return {nif: [dict(pais_comprador=c, contrato=v) for c, v in sorted(items)]
            for nif, items in result.items()}


def read_data(db, source, path):
    if source in ("apa", "dgal"):
        text = subprocess.check_output(["pdftotext", "-layout", str(path.resolve()), "-"], encoding="utf-8")
        if source == "apa":
            return producers(text)
        towns = {key(t): n for t, n in db.execute("SELECT DISTINCT municipio_nome,nif FROM ine_financas_municipais")}
        return payments(text, towns)
    if source == "cordis":
        with zipfile.ZipFile(path) as archive, archive.open("organization.csv") as data:
            return projects(io.TextIOWrapper(data, encoding="utf-8-sig"))
    with path.open(encoding="utf-8-sig", newline="") as data:
        return (exams if source == "acss" else contracts)(data)


def load(db_path, source, path, edition):
    with closing(sqlite3.connect(db_path.resolve().as_uri() + "?mode=ro", uri=True)) as db:
        data = read_data(db, source, path)
        allowed = {nif for nif, in db.execute("SELECT nif FROM entidades") if nif in data and collective(nif)}
    if not allowed or (source == "dgal" and len(allowed) != 308):
        raise ValueError("Sem correspondências suficientes na base de consulta.")
    dest = Path(str(db_path) + ".indicators.sqlite")
    if dest.is_symlink():
        raise ValueError("O ficheiro de indicadores não pode ser uma ligação simbólica.")
    with closing(sqlite3.connect(dest)) as store, store:
        store.execute("CREATE TABLE IF NOT EXISTS editions(source TEXT PRIMARY KEY,edition TEXT,url TEXT)")
        store.execute("CREATE TABLE IF NOT EXISTS indicators(source TEXT,nif TEXT,payload TEXT,PRIMARY KEY(source,nif)) WITHOUT ROWID")
        store.execute("BEGIN IMMEDIATE")
        old = store.execute("SELECT count(*) FROM indicators WHERE source=?", (source,)).fetchone()[0]
        if len(allowed)*10 < old*9:
            raise ValueError("Redução de cobertura superior a 10%. Mantida a edição anterior.")
        store.execute("DELETE FROM indicators WHERE source=?", (source,))
        store.executemany("INSERT INTO indicators VALUES(?,?,?)",
                          ((source, k, json.dumps(data[k], ensure_ascii=False)) for k in sorted(allowed)))
        store.execute("INSERT OR REPLACE INTO editions VALUES(?,?,?)", (source, edition, SOURCES[source]))
    print(f"{source} · {len(allowed)} entidades · {edition}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--db", type=Path, required=True)
    parser.add_argument("--edition", required=True, help="Identificação da edição e período abrangido")
    parser.add_argument("source", choices=SOURCES)
    parser.add_argument("file", type=Path)
    args = parser.parse_args()
    load(args.db, args.source, args.file, args.edition)
