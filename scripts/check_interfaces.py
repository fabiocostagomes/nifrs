"""Verifica as interfaces públicas numa base real, sem contactar serviços externos."""
import json
import re
import sqlite3
import subprocess
import sys
import urllib.error
import urllib.request
from contextlib import closing, contextmanager
from pathlib import Path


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
    requests = [{"method": "tools/list", "params": {}}]
    for name, args in [("entity_indicators", {"nif": nif}), ("database_diagnostics", {}),
                       ("data_sources_status", {}), *extra]:
        requests.append({"method": "tools/call", "params": {"name": name, "arguments": args}})
    body = "".join(json.dumps(dict(req, id=i, jsonrpc="2.0")) + "\n"
                   for i, req in enumerate(requests, 1))
    output = subprocess.check_output([*command, "mcp"], input=body, text=True, timeout=60)
    results = [json.loads(line)["result"] for line in output.splitlines()]
    names = {tool["name"] for tool in results[0]["tools"]}
    assert not any("watch" in name or "changes" in name for name in names)
    assert all(item["params"]["name"] in names for item in requests[1:])
    assert not any(r["isError"] for r in results[1:])
    return [json.loads(r["content"][0]["text"]) for r in results[1:]]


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
        assert get("/api/v1/status") == status
        assert get(entity + "/indicators") == report
        check_market(command, get, nif, market)
        if status.get("indicator_coverage"):
            with closing(sqlite3.connect(Path(db).resolve().as_uri() + "?mode=ro", uri=True)) as conn:
                sample, count = conn.execute(
                    "SELECT nif,COUNT(*) FROM public_indicators GROUP BY nif ORDER BY 2 DESC,nif LIMIT 1"
                ).fetchone()
            cli = json.loads(subprocess.check_output([*command, "indicators", sample, "--json"]))
            assert len(cli["extra"]) >= count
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
            if path.endswith(("/vies", "/ine-cae", "/ine/{revisao}")):
                continue
            url = path.replace("{nif}", nif).replace("{cae}", "62").replace("{sede}", "Lisboa")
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
            schema = spec["components"]["schemas"][name]
            if schema["type"] == "array":
                assert isinstance(val, list) and val, url
                assert all(row.keys() >= set(schema["items"]["required"]) for row in val), url
            else:
                assert val.keys() >= set(schema["required"]), url
            print(f"OK · {path}")
        if web:
            subprocess.run(["node", Path(__file__).with_name("check_network_web.cjs"), base], check=True, timeout=120)
    print("OK · CLI, HTTP e MCP concordam. Histórico privado isolado.")


if __name__ == "__main__":
    options = [arg for arg in sys.argv[1:] if arg != "--web"]
    check(*options, web="--web" in sys.argv)
