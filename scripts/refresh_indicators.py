#!/usr/bin/env python3
"""Preparar apenas os campos públicos validados para a construção do nifrs."""
import argparse
import csv
import datetime as dt
import hashlib
import io
import json
import re
import tempfile
import time
import urllib.parse
import urllib.request
import zipfile
from collections import defaultdict
from pathlib import Path

from import_indicators import collective

ROOT = Path(__file__).resolve().parent
FILE = "public-indicators-v1.json"
CATALOG = "https://data.europa.eu/api/hub/search/datasets/"
SNS = "https://transparencia.sns.gov.pt/api/explore/v2.1/catalog/datasets/exames-convencionados-e-area-mcdt"
ACSS = SNS + "/exports/csv?select=data,nif,area_mcdt,atos_aceites,requisicoes_aceites"
CORDIS = "https://cordis.europa.eu/data/cordis-HORIZONprojects-csv.zip"
TED = "https://publications.europa.eu/webapi/rdf/sparql"
GRAPH = re.compile(r"http://data\.europa\.eu/a4g/resource/(\d{4})/(\d{6,8})_\1")
CONTRACT = re.compile(r"http://data\.europa\.eu/a4g/resource/id_[0-9a-f-]{36}_SettledContract_(CON-\d+)")
CC_BY = "https://creativecommons.org/licenses/by/4.0/"


def get(url, limit=2_000_000, accept="*/*"):
    request = urllib.request.Request(url, headers={"Accept": accept, "User-Agent": "nifrs/0.13"})
    for attempt in range(3):
        try:
            with urllib.request.urlopen(request, timeout=100) as response:
                data = response.read(limit + 1)
                if len(data) > limit or not data:
                    raise ValueError("Recurso vazio ou acima do limite de tamanho")
                return data
        except OSError:
            if attempt == 2:
                raise
            time.sleep(2**attempt)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def encode(obj):
    return json.dumps(obj, ensure_ascii=False, sort_keys=True, separators=(",", ":")).encode()


def distribution(slug, url, license_id, *, direct=False):
    catalog = json.loads(get(CATALOG + slug))["result"]
    for entry in catalog["distributions"]:
        targets = entry.get("access_url" if direct else "download_url") or []
        if url in targets:
            if entry.get("license", {}).get("id") != license_id or entry.get("rights"):
                raise ValueError(f"{slug} mudou as condições de reutilização")
            return
    raise ValueError(f"Recurso não identificado no catálogo europeu de {slug}")


def acss(raw, metadata):
    if metadata["publisher"] != "ACSS" or metadata.get("license") not in (None, "", CC_BY):
        raise ValueError("Origem ou licença ACSS inesperada")
    counts = defaultdict(lambda: [0, 0])
    months = set()
    total = 0
    for row in csv.DictReader(io.TextIOWrapper(io.BytesIO(raw), encoding="utf-8-sig"), delimiter=";"):
        total += 1
        month, area = row["data"], row["area_mcdt"]
        if not re.fullmatch(r"20\d\d-(0[1-9]|1[012])", month) or not re.fullmatch(r"[A-ZÀ-Ü -]{2,90}", area):
            raise ValueError("Período ou área ACSS inválidos")
        months.add(month)
        acts, requests = int(row["atos_aceites"]), int(row["requisicoes_aceites"])
        if min(acts, requests) < 0:
            raise ValueError("Contagem negativa na ACSS")
        if nif := collective(row["nif"]):
            pair = counts[nif, month[:4], area]
            pair[0] += acts
            pair[1] += requests
    if not months or total != metadata["records_count"]:
        raise ValueError("Exportação ACSS incompleta")
    first, last = min(months), max(months)
    def index(month):
        return int(month[:4]) * 12 + int(month[-2:])

    if len(months) != index(last) - index(first) + 1:
        raise ValueError("Faltam meses na série ACSS")
    values = defaultdict(list)
    for (nif, year, area), (acts, requests) in sorted(counts.items()):
        values[nif].append(dict(ano=year, area=area, atos=acts, requisicoes=requests))
    return dict(sha256=digest(raw), date=metadata["modified"][:10], period=f"{first}/{last}",
                rows=total, values=values)


def cordis(raw):
    participation = defaultdict(set)
    total = 0
    with zipfile.ZipFile(io.BytesIO(raw)) as archive:
        info = archive.getinfo("organization.csv")
        if info.file_size > 256_000_000 or archive.namelist().count(info.filename) != 1:
            raise ValueError("Distribuição CORDIS inesperada")
        with archive.open(info) as data:
            for row in csv.DictReader(io.TextIOWrapper(data, encoding="utf-8-sig"), delimiter=";"):
                if row["country"] != "PT":
                    continue
                total += 1
                if nif := collective(row["vatNumber"]):
                    project, role = row["projectID"], row["role"]
                    if (not re.fullmatch(r"[0-9]{6,12}", project)
                            or role not in {"participant", "coordinator", "thirdParty", "associatedPartner"}):
                        raise ValueError("Projeto ou papel CORDIS inválido")
                    participation[nif].add((project, role))
    values = {nif: [dict(projeto=p, papel=r) for p, r in sorted(items)] for nif, items in participation.items()}
    return dict(sha256=digest(raw), date=dt.date(*info.date_time[:3]).isoformat(),
                period="Horizonte Europa 2021–2027", rows=total, values=values)


def sparql(query):
    raw = get(TED + "?" + urllib.parse.urlencode({"query": query}), 8_000_000, "text/csv")
    rows = list(csv.DictReader(io.StringIO(raw.decode("utf-8-sig"))))
    if not rows or len(rows) >= 10_000:
        raise ValueError("Resposta TED vazia ou possivelmente truncada")
    return rows


def ted(rows, fetch=sparql):
    graphs = sorted({row["graph"] for row in rows})
    if not graphs or any(not GRAPH.fullmatch(g) for g in graphs):
        raise ValueError("Identificador de publicação TED inválido")
    query = (ROOT / "ted_notices.sparql").read_text()
    notices, excluded = {}, set()
    for i in range(0, len(graphs), 20):
        batch = graphs[i:i + 20]
        for item in fetch(query.replace("#GRAPHS", " ".join(f"<{g}>" for g in batch))):
            graph = item["g"]
            match = GRAPH.fullmatch(graph)
            if graph not in batch or item["number"] != f"{match[2]}-{match[1]}":
                raise ValueError("Ligação ao anúncio TED inválida")
            # Um anúncio de alteração não é um novo resultado.
            if item["rights"] or item["type"] != "http://data.europa.eu/a4g/ontology#ResultNotice":
                excluded.add(graph)
            pair = (item["number"], dt.date.fromisoformat(item["date"]).isoformat())
            if notices.setdefault(graph, pair) != pair:
                raise ValueError("Anúncio TED com datas contraditórias")
    if set(graphs) != notices.keys():
        raise ValueError("Anúncios TED em falta")
    result = defaultdict(set)
    for row in rows:
        graph = row["graph"]
        if graph in excluded or not (nif := collective(row["nif"])):
            continue
        country = row["country"].removeprefix("http://publications.europa.eu/resource/authority/country/")
        contract = CONTRACT.fullmatch(row["contract"])
        if (row["supplier_country"] != "PRT" or not contract or country == "PRT"
                or not re.fullmatch("[A-Z]{3}", country)):
            raise ValueError("País ou referência TED inválidos")
        result[nif].add((*notices[graph], country, contract[1]))
    values = {nif: [dict(anuncio=a, data=d, pais_comprador=c, contrato=v) for a, d, c, v in sorted(records)]
              for nif, records in result.items()}
    dates = [d for entries in result.values() for _, d, _, _ in entries]
    if not dates:
        raise ValueError("Nenhum anúncio TED elegível")
    # A ordem das respostas SPARQL não identifica uma nova edição.
    return dict(sha256=digest(encode([sorted(rows, key=encode), notices, sorted(excluded)])),
                date=dt.datetime.now(dt.timezone.utc).date().isoformat(),
                period=f"{min(dates)}/{max(dates)}", rows=len(rows), values=values)


def download():
    distribution("649a5ecd078190f897e77151",
                 "https://transparencia.sns.gov.pt/explore/dataset/exames-convencionados-e-area-mcdt/"
                 "download?format=csv&timezone=Europe/Berlin&use_labels_for_header=true", CC_BY)
    distribution("cordis-eu-research-projects-under-horizon-europe-2021-2027", CORDIS, "COM_REUSE", direct=True)
    metadata = json.loads(get(SNS))["metas"]["default"]
    return {"acss": acss(get(ACSS, 64_000_000), metadata),
            "cordis": cordis(get(CORDIS, 128_000_000)),
            "ted": ted(sparql((ROOT / "ted.sparql").read_text()))}


def save(cache, editions):
    dest = cache / FILE
    previous = json.loads(dest.read_bytes()) if dest.is_file() else {}
    if set(editions) != {"acss", "cordis", "ted"}:
        raise ValueError("Conjunto de fontes públicas incompleto")
    for key, current in editions.items():
        old = previous.get(key)
        dt.date.fromisoformat(current["date"])
        if not current["values"] or min(len(v) for v in current["values"].values()) == 0:
            raise ValueError(f"{key} sem indicadores")
        if old:
            if key == "ted" and current["sha256"] == old["sha256"]:
                current["date"] = old["date"]
            if current["date"] < old["date"] or len(current["values"]) * 10 < len(old["values"]) * 9:
                raise ValueError(f"{key} perdeu cobertura ou recuou de edição")
        print(f"{key} · {current['date']} · {current['period']} · {len(current['values'])} NIF elegíveis")
    if editions != previous:
        cache.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=cache) as tmp:
            candidate = Path(tmp) / FILE
            candidate.write_bytes(encode(editions))
            candidate.replace(dest)


def refresh(cache):
    save(cache, download())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache-dir", type=Path, required=True)
    refresh(parser.parse_args().cache_dir)
