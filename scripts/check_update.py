"""Verifica a atualização e a recuperação da CLI com uma publicação local descartável."""

import json
import subprocess
import sys
import tempfile
import threading
from collections import Counter
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from check_interfaces import SPEC, mcp
from contract import check as check_contract
from snapshot_release import BUNDLE, MANIFEST, sha256


class Fixture(SimpleHTTPRequestHandler):
    def do_GET(self):
        name = self.path.lstrip("/")
        self.server.calls[name] += 1
        faults = self.server.failures.get(name, [])
        if not faults:
            return super().do_GET()
        fault = faults.pop(0)
        if fault == "cut":
            content = (Path(self.directory) / name).read_bytes()
            self.send_response(200)
            self.send_header("Content-Length", str(len(content)))
            self.end_headers()
            self.wfile.write(content[:len(content) // 2])
            self.close_connection = True
        else:
            self.send_error(fault)


def build(binary, root, name):
    cache = root / name
    cache.mkdir()
    (cache / "startup.json").write_text(json.dumps([{"titularNipc": "516010085", "titularFirma": name}]))
    if name == "Atual":
        def edition(record):
            return dict(sha256="b" * 64, date="2026-01-02", period="2025", rows=1,
                        values={"516010085": [record]})

        editions = dict(acss=edition(dict(ano="2025", area="RADIOLOGIA", atos=2, requisicoes=1)),
                        cordis=edition(dict(projeto="101012345", papel="participant")),
                        ted=edition(dict(anuncio="00123456-2025", data="2025-03-01",
                                         pais_comprador="FRA", contrato="CON-01")))
        (cache / "public-indicators-v1.json").write_text(json.dumps(editions))
    db = cache / "db.sqlite"
    subprocess.run([binary, "build", "--cache-dir", cache, "--output", db,
                    "--bundle-dir", cache / "bundle"], check=True, stdout=subprocess.DEVNULL)
    return db


def check(binary, dest, bundle, server, test_retries):
    url = f"http://127.0.0.1:{server.server_port}"
    cmd = [binary, "--json", "--db", dest, "update", "--release-url", url]
    expected = sha256(dest)
    path = bundle / "manifest.json"
    manifest = json.loads(path.read_bytes())
    archive = bundle / manifest["bundle_file"]
    content = archive.read_bytes()
    if len(manifest["indicator_coverage"]) != 3:
        raise RuntimeError("Manifesto de teste sem indicadores públicos")
    for change in ({"total_entities": 99}, {"indicator_coverage": []},
                   {"sqlite_sha256": "0" * 64}, {"zst_sha256": "0" * 64}, {}):
        path.write_text(json.dumps({**manifest, **change}))
        archive.write_bytes(content if change else content[:-1])
        result = subprocess.run(cmd, capture_output=True)
        if result.returncode == 0 or sha256(dest) != expected or list(dest.parent.glob(".nifrs-*.tmp")):
            raise RuntimeError(f"Falha ao preservar a base anterior com {change or 'pacote truncado'}")
    archive.write_bytes(content)
    path.write_text(json.dumps(manifest))
    if test_retries:
        for filename, code, attempts in [(MANIFEST, 404, 1), (BUNDLE, 503, 3)]:
            server.calls.clear()
            server.failures = {filename: [code] * 4}
            result = subprocess.run(cmd, capture_output=True, timeout=20)
            if (not result.returncode or server.calls[filename] != attempts or sha256(dest) != expected
                    or list(dest.parent.glob(".nifrs-*.tmp"))):
                raise RuntimeError(f"Falha no limite de tentativas para {filename} (HTTP {code})")
        server.calls.clear()
        server.failures = {MANIFEST: [503], BUNDLE: ["cut"]}
    for updated in (True, False):
        report = json.loads(subprocess.check_output(cmd, timeout=30))
        check_contract(SPEC, "Update", report, "update")
        if report["updated"] != updated or sha256(dest) != manifest["sqlite_sha256"]:
            raise RuntimeError("Falha na recuperação ou na segunda atualização")
    if test_retries and (server.calls[MANIFEST] != 3 or server.calls[BUNDLE] != 2
                         or list(dest.parent.glob(".nifrs-*.tmp"))):
        raise RuntimeError("Falha na recuperação após um erro HTTP ou uma ligação interrompida")
    subprocess.run([binary, "--db", dest, "doctor", "--deep"], check=True, stdout=subprocess.DEVNULL)
    sample = json.loads(subprocess.check_output([binary, "--db", dest, "--json", "indicators", "516010085"]))
    if {s["fonte"] for s in sample["fontes"] if s["origem"] == "publica"} != {"acss", "cordis", "ted"}:
        raise RuntimeError("Atualização sem os indicadores esperados")
    indicators, diagnosis, status = mcp([binary, "--db", dest], "516010085")
    if indicators != sample or any(report.get("indicator_coverage") != manifest["indicator_coverage"]
                                   for report in (diagnosis, status)):
        raise RuntimeError("O MCP diverge da CLI ou do manifesto após a atualização")


def main(binary, *versions):
    if not versions:
        raise SystemExit("Indica o executável atual e pelo menos uma versão de origem.")
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        bundle = build(binary, root, "Atual").parent / "bundle"
        handler = partial(Fixture, directory=str(bundle))
        with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
            server.calls = Counter()
            server.failures = {}
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()
            try:
                for i, previous in enumerate(versions):
                    dest = build(previous, root, f"Anterior-{i}")
                    check(binary, dest, bundle, server, i == 0)
                    print("Atualização verificada a partir de", subprocess.check_output(
                        [previous, "--version"], text=True).strip())
            finally:
                server.shutdown()
                thread.join()
    print("Atualização, preservação da base anterior e recuperação verificadas.")


if __name__ == "__main__":
    main(*sys.argv[1:])
