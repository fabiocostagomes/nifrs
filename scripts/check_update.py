"""Verifica a atualização e a recuperação da CLI com uma publicação local descartável."""

import json
import subprocess
import sys
import tempfile
import threading
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from check_interfaces import mcp
from snapshot_release import sha256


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


def check(binary, dest, bundle, url):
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
    for updated in (True, False):
        report = json.loads(subprocess.check_output(cmd))
        if report["updated"] != updated or sha256(dest) != manifest["sqlite_sha256"]:
            raise RuntimeError("Falha na recuperação ou na segunda atualização")
    subprocess.run([binary, "--db", dest, "doctor", "--deep"], check=True, stdout=subprocess.DEVNULL)
    sample = json.loads(subprocess.check_output([binary, "--db", dest, "--json", "indicators", "516010085"]))
    if {s["source"] for s in sample["extra"] if s["origin"] == "public"} != {"acss", "cordis", "ted"}:
        raise RuntimeError("Atualização sem os indicadores esperados")
    indicators, diagnosis, status = mcp([binary, "--db", dest], "516010085")
    if indicators != sample or any(report.get("indicator_coverage") != manifest["indicator_coverage"]
                                   for report in (diagnosis, status)):
        raise RuntimeError("O MCP diverge da CLI ou do manifesto após a atualização")


def main(binary, previous):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        dest = build(previous, root, "Anterior")
        bundle = build(binary, root, "Atual").parent / "bundle"
        handler = partial(SimpleHTTPRequestHandler, directory=str(bundle))
        with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()
            try:
                check(binary, dest, bundle, f"http://127.0.0.1:{server.server_port}")
            finally:
                server.shutdown()
                thread.join()
    print("Atualização, preservação da base anterior e recuperação verificadas.")


if __name__ == "__main__":
    main(*sys.argv[1:])
