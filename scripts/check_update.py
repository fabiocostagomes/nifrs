"""Verifica a atualização e a recuperação da CLI com uma publicação local descartável."""

import json
import subprocess
import sys
import tempfile
import threading
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from snapshot_release import sha256


def build(binary, root, name):
    cache = root / name
    cache.mkdir()
    (cache / "startup.json").write_text(json.dumps([{"titularNipc": "516010085", "titularFirma": name}]))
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
    for change in ({"total_entities": 99}, {"sqlite_sha256": "0" * 64}, {"zst_sha256": "0" * 64}, {}):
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
