"""Verifica as interfaces públicas numa base real, sem contactar serviços externos."""
import json
import re
import sqlite3
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request
from contextlib import closing, contextmanager
from pathlib import Path

from contract import check as check_contract

SPEC = json.loads((Path(__file__).parent.parent / "crates/nifrs-cli/src/openapi.json").read_text())
# Válido, mas sem registos em nenhuma das bases publicadas.
MISSING = "599999993"


@contextmanager
def serve(command):
    # A porta 0 é escolhida pelo SO, evitando conflitos com um servidor já ativo.
    with subprocess.Popen([*command, "serve", "--port", "0"], stderr=subprocess.PIPE,
                          text=True) as server:
        try:
            line = server.stderr.readline()
            match = re.search(r"http://127\.0\.0\.1:[1-9][0-9]*", line)
            if not match:
                raise RuntimeError(f"Falha ao iniciar a API local. {line}")
            yield match.group(0)
        finally:
            if server.poll() is None:
                server.terminate()


def mcp(command, nif, extra=()):
    return call_tools(command, [("entity_indicators", {"nif": nif}), ("database_diagnostics", {}),
                                ("data_sources_status", {}), *extra])


def call_tools(command, calls):
    requests = [{"method": "tools/list", "params": {}}]
    for name, args in calls:
        requests.append({"method": "tools/call", "params": {"name": name, "arguments": args}})
    body = "".join(json.dumps(dict(req, id=i, jsonrpc="2.0")) + "\n"
                   for i, req in enumerate(requests, 1))
    output = subprocess.check_output([*command, "mcp"], input=body, text=True, timeout=60)
    results = [json.loads(line)["result"] for line in output.splitlines()]
    names = {tool["name"] for tool in results[0]["tools"]}
    assert not any("watch" in name or "changes" in name for name in names)
    assert all(item["params"]["name"] in names for item in requests[1:])
    assert not any(r["isError"] for r in results[1:])
    assert names == {*SPEC["x-mcp"], "generate_entity_report"}
    answers = [json.loads(r["content"][0]["text"]) for r in results[1:]]
    for (name, _), answer in zip(calls, answers):
        check_contract(SPEC, SPEC["x-mcp"][name], answer, name)
    return answers


def check_errors(command, base, opener):
    """Todos os erros da API vêm em JSON e a ausência de registo é igual nas três interfaces."""
    entity = "/api/v1/entities/"
    for path, code in [
            ("/api/v1/inexistente", 404), (entity + "506811913?limit=x", 400), (entity + "abc", 400),
            (entity + "%FF", 400), ("/api/v1/search", 400), ("/api/v1/search?q=porto&pme=x", 400),
            ("/api/v1/rankings?ano=x", 400), ("/api/v1/sectors/62010/ine/x", 400), ("/api/v1/sectors/x", 400),
            ("/api/v1/compare?nifs=506811913", 400), (entity + "506811913/market?cpv=x", 400),
            ("/api/v1/funding-calls?q=---", 400), ("/api/v1/funding-calls/xpto", 400),
            ("/api/v1/funding-calls/planned?q=---", 400),
            ("/api/v1/funding-calls/planned?desde=2026-02-29", 400),
            ("/api/v1/funding-calls/planned?beneficiario=abc", 400),
            ("/api/v1/funding-calls/XPTO-2000-1", 404),
            ("/api/v1/funding-operations/---", 400),
            ("/api/v1/funding-operations/NIFRS-AUSENTE-0", 404),
            *[(entity + MISSING + suffix, 404) for suffix in ("", "/analytics", "/indicators", "/market", "/report")]]:
        try:
            opener.open(base + path, timeout=60)
        except urllib.error.HTTPError as error:
            assert error.code == code, (path, error.code)
            assert error.headers["Content-Type"].startswith("application/json"), path
            check_contract(SPEC, "Error", json.load(error), path)
        else:
            raise AssertionError(f"{path} devia falhar")
    try:
        opener.open(urllib.request.Request(base + "/api/v1/status", data=b""), timeout=60)
    except urllib.error.HTTPError as error:
        assert error.code == 405
        check_contract(SPEC, "Error", json.load(error), "POST")
    else:
        raise AssertionError("POST aceite")
    missing = {"found": False, "nif": MISSING}
    for name in ("lookup", "analyze", "indicators", "market"):
        assert json.loads(subprocess.check_output([*command, name, MISSING, "--json"])) == missing, name
    tools = ("lookup_nif", "analyze_entity", "entity_indicators", "entity_market")
    assert call_tools(command, [(name, {"nif": MISSING}) for name in tools]) == [missing] * len(tools)
    failed = subprocess.run([*command, "lookup", "abc", "--json"], capture_output=True, text=True)
    assert failed.returncode == 1 and not failed.stdout
    check_contract(SPEC, "Error", json.loads(failed.stderr), "CLI")
    print("OK · Erros e entidades sem registo coerentes")


def check_outputs(command, get, nif):
    """A CLI, a API e o MCP devolvem o mesmo e cumprem o contrato, sem campos por documentar."""
    other = "500391670"
    cases = [
        ("lookup", [nif, "--limit", "15"], "lookup_nif", {"nif": nif}, f"/api/v1/entities/{nif}"),
        ("analyze", [nif], "analyze_entity", {"nif": nif}, f"/api/v1/entities/{nif}/analytics"),
        ("compare", [nif, other], "compare_entities", {"nifs": [nif, other]}, f"/api/v1/compare?nifs={nif},{other}"),
        ("search", ["Porto"], "search_entities", {"query": "Porto"}, "/api/v1/search?q=Porto"),
        ("top", ["base", "--limit", "20"], "top_entities", {"fonte": "base"}, "/api/v1/rankings?fonte=base"),
        ("sector <CAE>", ["62"], "sector_summary", {"cae": "62"}, "/api/v1/sectors/62"),
        ("sector", ["--top", "20"], "sector_summary", {"top": 20}, "/api/v1/sectors"),
        ("region <SEDE>", ["Lisboa"], "region_summary", {"sede": "Lisboa"}, "/api/v1/regions/Lisboa"),
        ("region", ["--top", "20"], "region_summary", {"top": 20}, "/api/v1/regions"),
        ("aviso", [], "funding_call", {}, "/api/v1/funding-calls"),
    ]
    tools = call_tools(command, [(tool, args) for _, _, tool, args, _ in cases])
    for (name, args, tool, _, path), answer in zip(cases, tools):
        value = json.loads(subprocess.check_output([*command, name.split()[0], *args, "--json"]))
        check_contract(SPEC, SPEC["x-cli"][name], value, name)
        assert value == answer, tool
        assert value == get(path), path
    compared = json.loads(subprocess.check_output(
        [*command, "compare", "--cobertura", nif, other, "--json"]))
    check_contract(SPEC, "Comparison", compared, "compare --cobertura")
    assert compared == get(f"/api/v1/compare?nifs={nif},{other}&cobertura=true")
    args = {"nifs": [nif, other], "cobertura": True}
    assert [compared] == call_tools(command, [("compare_entities", args)])
    for item in compared:
        if not item["found"]:
            continue
        p = get("/api/v1/entities/" + item["nif"] + "?limit=1")
        assert item["cobertura"] == {
            "anuncios_sem_preco_base": p["portal_base"]["anuncios"].get("sem_preco_base", 0),
            "eu_fts_sem_contratado_ou_estimado": p["eu_fts"].get("sem_contratado_ou_estimado", 0),
            "eu_fts_sem_consumido": p["eu_fts"].get("sem_consumido", 0),
        }
    group = json.loads(subprocess.check_output(
        [*command, "grupo", "--cae", "62", "--concelho", "Porto", "--json"]))
    check_contract(SPEC, "EntityCohort", group, "grupo")
    members = group["entidades"]
    assert [r["nif"] for r in members] == sorted(set(r["nif"] for r in members))
    assert all(r["cae"].startswith("62") and r["sede"].casefold() == "porto" for r in members)
    assert len(members) <= group["com_sede_e_cae"] <= min(group["com_cae"], group["com_sede"])
    doctor = json.loads(subprocess.check_output([*command, "doctor", "--json"]))
    check_contract(SPEC, "Doctor", doctor, "doctor")
    batch = json.loads(subprocess.check_output([*command, "batch", "--json"], text=True,
                                               input=f"{nif}\n{MISSING}\n123456789\nabc\n"))
    check_contract(SPEC, "Batch", batch, "batch")
    print(f"OK · {len(cases)} consultas iguais na CLI, na API e no MCP")


def check_market(command, get, nif, reports, cpv="452"):
    """A CLI, a API e o MCP concordam entre si e com a análise."""
    market, chosen = reports
    path = f"/api/v1/entities/{nif}/market"
    run = lambda *args: json.loads(subprocess.check_output([*command, *args, "--json"]))
    assert run("market", nif) == market == get(path)
    assert run("market", nif, "--cpv", cpv) == chosen == get(f"{path}?cpv={cpv}00000-0")
    assert chosen["comparacao"] and all(c["cpv"] == cpv for c in chosen["comparacao"])
    analysis = run("analyze", nif)["analise"]
    for role in market["concentracao"]:
        total, signals = role["periodo"], analysis["base_como_" + role["papel"]]
        assert total["contratos"] == signals["total_contratos"] == sum(y["contratos"] for y in role["anos"])
        assert total["top1_pct"] == signals.get("concentracao_top1_pct")
        assert total["top3_pct"] == signals.get("concentracao_top3_pct")
    for comparison in chosen["comparacao"]:
        assert 1 <= comparison["posicao"] <= comparison["entidades"]
        assert nif not in [peer["nif"] for peer in comparison["semelhantes"]]
    try:
        get(path + "?cpv=x")
    except urllib.error.HTTPError as error:
        assert error.code == 400
    else:
        raise AssertionError("Categoria inválida aceite")
    print("OK · Concentração e comparação concordam com a análise")


def check_calls(command, db, get):
    """O retrato de um aviso coincide com a base, é igual nas três interfaces e não revela projetos."""
    route = "/api/v1/funding-calls"

    def run(text, limit=10, path=None):
        """Resposta da CLI, depois de confirmar que o MCP e a API devolvem o mesmo."""
        answer = json.loads(subprocess.check_output([*command, "aviso", text, "--limit", str(limit), "--json"]))
        assert call_tools(command, [("funding_call", {"aviso": text, "limit": limit})]) == [answer], text
        if path:
            assert get(f"{route}{path}{urllib.parse.quote(text, safe='')}{'&' if '?' in path else '?'}limit={limit}") == answer
        return answer

    with closing(sqlite3.connect(Path(db).resolve().as_uri() + "?mode=ro", uri=True)) as conn:
        pt2030 = conn.execute(
            "SELECT aviso_codigo,COUNT(*),SUM(fundo_aprovado) FROM pt2030_operacoes "
            "WHERE aviso_codigo<>'' GROUP BY 1 ORDER BY 2 DESC,1 LIMIT 1").fetchone()
        states = conn.execute("SELECT COUNT(*) FROM pt2030_operacoes WHERE aviso_codigo=? AND estado<>''",
                              pt2030[:1]).fetchone()[0]
        # O PRR só identifica o aviso no início do código do projeto.
        prr = conn.execute(
            "SELECT substr(cd_projeto,1,instr(cd_projeto,'.P')-1),COUNT(*),SUM(valor_aprovado) FROM prr_projetos "
            "WHERE cd_projeto GLOB '[0-9]*/C*/20[0-9][0-9].P*' GROUP BY 1 ORDER BY 2 DESC,1 LIMIT 1").fetchone()
        samples = [
            ("pt2030", *pt2030, "SELECT nome FROM pt2030_operacoes WHERE aviso_codigo=?1",
             "SELECT COUNT(DISTINCT e.nif) FROM pt2030_entidades e JOIN pt2030_operacoes o "
             "USING(codigo_operacao) WHERE o.aviso_codigo=?1")]
        if prr:
            samples.append(
                ("prr", *prr, "SELECT ds_projeto FROM prr_projetos WHERE cd_projeto LIKE ?1||'.%'",
                 "SELECT COUNT(DISTINCT nif) FROM prr_entidades WHERE cd_projeto LIKE ?1||'.%' "
                 "AND papel_entidade='Beneficiário Final'"))
        samples = [(*s[:4], {n for n, in conn.execute(s[4], [s[1]]) if n and len(n) > 20},
                    conn.execute(s[5], [s[1]]).fetchone()[0]) for s in samples]
    for source, code, count, fund, names, entities in samples:
        call = run(code.lower(), 3, "/")
        check_contract(SPEC, SPEC["x-cli"]["aviso <CÓDIGO>"], call, "aviso")
        assert (call["fonte"], call["codigo"], call["total_operacoes"], call["total_entidades"]) == (
            source, code, count, entities)
        assert abs(call["fundo_aprovado"] - fund) < 0.01 and len(call["entidades"]) == min(3, entities)
        assert sum(a["operacoes"] for a in call["estados"]) == (states if source == "pt2030" else 0)
        # As designações e os nomes das entidades são públicos e podem coincidir com o de um projeto.
        rest = {k: v for k, v in call.items() if k not in ("designacao", "entidades", "avisos_relacionados")}
        rest["entidades"] = [{k: v for k, v in e.items() if k != "nome"} for e in call["entidades"]]
        rest["avisos_relacionados"] = [
            {**r, "aviso": {k: v for k, v in r["aviso"].items() if k != "designacao"}}
            for r in call["avisos_relacionados"]]
        text = json.dumps(rest, ensure_ascii=False)
        assert not any(name in text for name in names), "O retrato revela o nome de um projeto"
        found = run(code.rsplit("-" if source == "pt2030" else "/", 1)[0], 200, "?q=")
        check_contract(SPEC, SPEC["x-cli"]["aviso <TEXTO>"], found, "aviso")
        assert min(found["total"], 200) == len(found["avisos"])
        # Um código completo encontra só o seu aviso.
        [same] = get(f"{route}?q={urllib.parse.quote(code)}")["avisos"]
        assert same["codigo"] == code and (found["total"] > 200 or same in found["avisos"])
        assert all(call[key] == value for key, value in same.items() if key != "fundo_mediano")
        assert same["fundo_mediano"] == call["fundo_por_operacao"]["mediana"]
        print(f"OK · Aviso {code} com {count} operações")
    for missing in ("XPTO-2000-1", "99/C99-i99/2000")[:len(samples)]:
        assert run(missing) == {"found": False, "aviso": missing}
    return samples[-1][1]


def check_operations(command, db, get):
    """Os totais pertencem ao projeto. Cada entidade conserva os seus próprios valores."""
    queries = [
        ("pt2030", "SELECT codigo_operacao, fundo_aprovado FROM pt2030_operacoes "
         "WHERE instr(codigo_operacao, '+') AND codigo_operacao IN ("
         "SELECT codigo_operacao FROM pt2030_entidades GROUP BY 1 HAVING count(*)>1) "
         "ORDER BY 1 LIMIT 1"),
        ("pt2030", "SELECT codigo_operacao, fundo_aprovado FROM pt2030_operacoes o "
         "WHERE NOT EXISTS (SELECT 1 FROM pt2030_entidades e WHERE e.codigo_operacao=o.codigo_operacao) "
         "ORDER BY 1 LIMIT 1"),
        ("prr", "SELECT cd_projeto, valor_aprovado FROM prr_projetos "
         "WHERE instr(cd_projeto,'/') ORDER BY 1 LIMIT 1"),
        ("pt2020", "SELECT codigo_operacao, apoio_aprovado FROM pt2020_operacoes "
         "WHERE programa_fonte='PT2020' ORDER BY 1 LIMIT 1"),
        ("mar2020", "SELECT codigo_operacao, apoio_aprovado FROM pt2020_operacoes "
         "WHERE programa_fonte='MAR2020' ORDER BY 1 LIMIT 1"),
    ]
    with closing(sqlite3.connect(Path(db).resolve().as_uri() + "?mode=ro", uri=True)) as conn:
        samples = [(source, *row) for source, sql in queries if (row := conn.execute(sql).fetchone())]
    assert samples
    missing = "NIFRS-AUSENTE-0"
    codes = [item[1] for item in samples] + [missing]
    answers = [json.loads(subprocess.check_output([*command, "operacao", code, "--json"])) for code in codes]
    assert answers == call_tools(command, [("funding_operation", {"codigo": code}) for code in codes])
    assert answers[-1] == {"found": False, "operacao": missing}
    for (source, code, value), result in zip(samples, answers[:-1], strict=True):
        check_contract(SPEC, SPEC["x-cli"]["operacao"], result, "operacao")
        url = "/api/v1/funding-operations/" + urllib.parse.quote(code, safe="")
        assert get(url) == result
        assert (result["fonte"], result["codigo"], result["aprovado"]) == (source, code, value)
        if source == "mar2020":
            assert result["edicao_entidades"] == result["edicao"]
        people = result["participacoes"]
        assert len({p["nif"] for p in people}) == result["total_entidades"]
        assert len({(p["nif"], p["papel"]) for p in people}) == len(people)
        assert all(p["parcelas"] > 0 for p in people)
        if not result["beneficiario_identificado"]:
            assert result["designacao"] is None
    print("OK · Operações e participações por papel concordam nas três interfaces")
    return codes[:-1]


def check_plan(command, get, sources):
    """Compara as previsões nas três interfaces e abre uma edição do histórico."""
    route = "/api/v1/funding-calls/planned"
    args = [*command, "aviso", "--previstos", "--json"]
    plan = next((s for s in sources if s["fonte"] == "pt2030_plano"), None)
    if not plan:
        result = subprocess.run(args, capture_output=True, text=True)
        assert result.returncode == 1 and "nifrs update" in json.loads(result.stderr)["error"]
        try:
            get(route)
        except urllib.error.HTTPError as error:
            assert error.code == 503 and "nifrs update" in json.load(error)["error"]
        else:
            raise AssertionError("Plano disponível numa base sem o recurso")
        print("OK · Base sem plano indica como atualizar")
        return
    result = json.loads(subprocess.check_output([*args, "--limit", "200"]))
    check_contract(SPEC, SPEC["x-cli"]["aviso --previstos"], result, "aviso --previstos")
    assert result["total"] == plan["rows_kept"] and result["fonte"] == plan["resource_url"]
    assert len({p["id"] for p in result["avisos"]}) == min(200, result["total"])
    item = next((p for p in result["avisos"] if p["historico"]), result["avisos"][0])
    query = {"q": item["id"], "limit": 1}
    if item["inicio_previsto"]:
        query["desde"] = item["inicio_previsto"]
        args += ["--desde", query["desde"]]
    answer = get(route + "?" + urllib.parse.urlencode(query))
    assert answer["avisos"] == [item]
    assert answer == json.loads(subprocess.check_output([*args, item["id"], "--limit", "1"]))
    query["aviso"] = query.pop("q")
    assert [answer] == call_tools(command, [("planned_funding_calls", query)])
    if item["historico"]:
        history = item["historico"][0]
        call = history["aviso"]
        full = get("/api/v1/funding-calls/" + call["codigo"] + "?limit=3")
        assert call["total_operacoes"] == full["total_operacoes"]
        assert call["fundo_mediano"] == (full["fundo_por_operacao"] or {}).get("mediana")
        assert history["entidades"] == full["entidades"]
    # O quarto beneficiário já não aparece nos exemplos. Uma consulta anterior
    # na mesma rota não pode contaminar a cache dos outros NIFs.
    full = json.loads(subprocess.check_output([*command, "aviso", "--previstos",
                                              "--todos-beneficiarios", "--limit", "200", "--json"]))
    exact = [h for p in full["avisos"] for h in p["historico"]
             if h["correspondencia"] == "mesma_designacao"]
    assert all(len(h["entidades"]) == h["total_entidades"] for h in exact)
    if any(h["total_entidades"] > 3 for h in exact):
        chosen = next(h for h in exact if h["total_entidades"] > 3)["entidades"][3]["nif"]
        for nif in (chosen, MISSING, chosen):
            params = {"beneficiario": nif, "limit": 200}
            match = get(route + "?" + urllib.parse.urlencode(params))
            assert match == json.loads(subprocess.check_output(
                [*command, "aviso", "--previstos", "--beneficiario", nif, "--limit", "200", "--json"]))
            assert [match] == call_tools(command, [("planned_funding_calls", params)])
            assert bool(match["total"]) == (nif == chosen)
            for entry in match["avisos"]:
                assert entry["historico"]
                for h in entry["historico"]:
                    assert h["correspondencia"] == "mesma_designacao"
                    assert [e["nif"] for e in h["entidades"]] == [nif]
    print("OK · Plano Anual de Avisos na CLI, na API e no MCP")


def check_comparison_web(base, db):
    # Uma entidade sem preços, outra com preços parciais e uma com cobertura
    # incompleta na gestão direta. Estas situações podem faltar noutras edições.
    with closing(sqlite3.connect(Path(db).resolve().as_uri() + "?mode=ro", uri=True)) as conn:
        samples = []
        for source, key, clause in (
            ("base_anuncios", "nif_entidade", "COUNT(preco_base) = 0"),
            ("base_anuncios", "nif_entidade", "COUNT(preco_base) BETWEEN 1 AND COUNT(*)-1"),
            ("eu_fts_grants", "nif", "COUNT(montante_consumido) < COUNT(*)"),
        ):
            row = conn.execute(f"""
                SELECT {source}.{key} FROM {source} JOIN entidades e ON e.nif={source}.{key}
                GROUP BY {source}.{key} HAVING {clause} ORDER BY COUNT(*) DESC,{source}.{key} LIMIT 1
            """).fetchone()
            if row:
                samples.append(row[0])
    known = len(set(samples))
    ids = list(dict.fromkeys([*samples, "506811913", "508085888"]))
    subprocess.run(["node", Path(__file__).with_name("check_comparison_web.cjs"), base,
                    str(known), *ids],
                   check=True, timeout=100)


def check(binary, db, previous=None, web=False):
    command = [binary, "--db", db]
    nif = "506811913"
    entity = f"/api/v1/entities/{nif}"
    status = json.loads(subprocess.check_output([*command, "status", "--json"]))
    if previous:
        older = json.loads(subprocess.check_output([previous, "--db", db, "status", "--json"]))
        assert all(status[k] == v for k, v in older.items()), "Campos anteriores de status alterados"
    report = json.loads(subprocess.check_output([*command, "indicators", nif, "--json"]))
    indicators, diagnosis, sources, *market = mcp(command, nif, [
        ("entity_market", {"nif": nif}), ("entity_market", {"nif": nif, "cpv": "452"})])
    assert indicators == report and sources == status
    assert diagnosis["ok"] and diagnosis["total_entities"] == status["total_entities"]
    assert diagnosis.get("indicator_coverage", []) == status.get("indicator_coverage", [])

    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    with serve(command) as base:
        def get(path):
            with opener.open(base + path, timeout=60) as response:
                return json.load(response)

        spec = get("/api/v1/openapi.json")
        assert spec == SPEC, "O executável tem outra edição do contrato"
        assert get("/api/v1/status") == status
        assert get(entity + "/indicators") == report
        check_market(command, get, nif, market)
        check_outputs(command, get, nif)
        call = check_calls(command, db, get)
        operations = check_operations(command, db, get)
        check_plan(command, get, status["sources"])
        check_errors(command, base, opener)
        if status.get("indicator_coverage"):
            with closing(sqlite3.connect(Path(db).resolve().as_uri() + "?mode=ro", uri=True)) as conn:
                sample, count = conn.execute(
                    "SELECT nif,COUNT(*) FROM public_indicators GROUP BY nif ORDER BY 2 DESC,nif LIMIT 1"
                ).fetchone()
            cli = json.loads(subprocess.check_output([*command, "indicators", sample, "--json"]))
            assert len(cli["fontes"]) >= count
            assert get(f"/api/v1/entities/{sample}/indicators") == cli == mcp(command, sample)[0]
            print(f"OK · {count} fontes de indicadores para {sample}")
        assert get("/health")["status"] == "ok"
        for path in ("/api/v1/watch", "/api/v1/changes", "/local/watch"):
            try:
                get(path)
            except urllib.error.HTTPError as error:
                assert error.code == 404
            else:
                raise AssertionError(f"Histórico exposto em {path}")
        for path, meta in spec["paths"].items():
            if path.endswith("/funding-calls/planned") and not any(
                    s["fonte"] == "pt2030_plano" for s in status["sources"]):
                continue  # check_plan já confirmou a resposta 503 nesta base.
            if path.endswith(("/vies", "/ine-cae", "/ine/{revisao}")):
                continue
            url = path.replace("{nif}", nif).replace("{cae}", "62").replace("{sede}", "Lisboa")
            code = operations[0] if "/funding-operations/" in path else call
            url = url.replace("{codigo}", urllib.parse.quote(code, safe=""))
            url += {"search": "?q=Porto", "compare": f"?nifs={nif},500391670"}.get(
                meta["get"]["operationId"], "")
            if path.endswith("/report"):
                for fmt in ["md", "html"]:
                    with opener.open(base + url + "?format=" + fmt, timeout=60) as response:
                        assert "Evolução da contratação" in response.read().decode()
                continue
            val = get(url)
            content = meta["get"]["responses"]["200"]["content"]
            name = content["application/json"]["schema"]["$ref"].split("/")[-1]
            check_contract(SPEC, name, val, url)
            assert val, url
            print(f"OK · {path}")
        if web:
            check_comparison_web(base, db)
            subprocess.run(["node", Path(__file__).with_name("check_operations_web.cjs"), base, *operations],
                           check=True, timeout=120)
            for script in ("check_network_web.cjs", "check_calls_web.cjs"):
                subprocess.run(["node", Path(__file__).with_name(script), base], check=True, timeout=120)
    print("OK · CLI, HTTP e MCP concordam. Histórico privado isolado.")


if __name__ == "__main__":
    options = [arg for arg in sys.argv[1:] if arg != "--web"]
    check(*options, web="--web" in sys.argv)
