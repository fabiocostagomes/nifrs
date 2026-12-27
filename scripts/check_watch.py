"""Verifica o acompanhamento privado com edições sintéticas e avisos simulados."""
import argparse
import json
import os
import re
import sqlite3
import subprocess
import sys
import tempfile
import urllib.error
import urllib.request
from contextlib import closing
from pathlib import Path

from check_interfaces import serve
from check_update import build

NIF = "516010085"


def check_http(cmd, expected, web):
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))

    def request(url, code=200, **headers):
        try:
            with opener.open(urllib.request.Request(url, headers=headers), timeout=10) as response:
                assert response.status == code
                assert response.headers["Cache-Control"] == "no-store"
                assert not response.headers.get("Access-Control-Allow-Origin")
                return json.load(response)
        except urllib.error.HTTPError as error:
            assert error.code == code, (error.code, code)

    with serve(cmd) as base:
        request(base + "/local/watch", 404)
    result = subprocess.run([*cmd, "serve", "--port", "0", "--host", "0.0.0.0", "--watch"],
                            timeout=10, capture_output=True)
    assert result.returncode and b"loopback" in result.stderr

    with subprocess.Popen([*cmd, "serve", "--port", "0", "--watch"],
                          stderr=subprocess.PIPE, text=True) as server:
        try:
            match = re.search(r"(http://127\.0\.0\.1:[0-9]+)/ui#watch=([a-f0-9]{64})",
                              server.stderr.readline())
            assert match
            base, token = match.groups()
            auth = {"Authorization": "Bearer " + token}
            url = base + "/local/watch"
            with opener.open(base + "/ui", timeout=10) as page:
                html = page.read()
                assert b'code' in html and b'id="watch-history" hidden' in html
                assert token.encode() not in html and page.headers["X-Frame-Options"] == "DENY"
            request(url, 404)
            request(url, 404, Authorization="Bearer invalid")
            request(url, 404, Host="example.org", **auth)
            request(url, 404, Origin="https://example.org", **auth)
            request(url, 404, **auth, **{"Sec-Fetch-Site": "cross-site"})
            request(url + "?days=0", 400, **auth)
            request(url + "?nif=123456789", 400, **auth)
            request(base + "/api/v1/watch", 404, **auth)
            data = request(url + "?days=7&nif=" + NIF, Origin=base, **auth)
            assert data["summary"]["total"] == len(expected)
            assert data["changes"] == expected
            assert len(data["watched"]) == int(bool(expected))
            assert not request(url + "?nif=506811913", **auth)["changes"]
            if web:
                subprocess.run(["node", Path(__file__).with_name("check_watch_web.cjs")],
                               input=json.dumps(dict(base=base, token=token, count=len(expected))),
                               text=True, timeout=60, check=True)
        finally:
            server.terminate()


def check_migration(binary, root):
    db = root / "legacy.sqlite"
    history = Path(str(db) + ".watch.sqlite")
    cmd = [binary, "--db", db, "--json", "watch", "list"]
    # O índice da data falha a meio da preparação. As alterações anteriores
    # à falha também têm de ser revertidas.
    with closing(sqlite3.connect(history)) as conn:
        conn.executescript("PRAGMA application_id=0x4E465257; CREATE TABLE changes(id INTEGER PRIMARY KEY,nif);")
    assert subprocess.run(cmd, capture_output=True, timeout=15).returncode
    with closing(sqlite3.connect(history)) as conn:
        assert conn.execute("PRAGMA user_version").fetchone()[0] == 0
        assert conn.execute("SELECT name FROM sqlite_schema").fetchall() == [("changes",)]
        conn.execute("DROP TABLE changes")
    assert json.loads(subprocess.check_output(cmd, timeout=15)) == []
    with closing(sqlite3.connect(history)) as conn:
        assert conn.execute("PRAGMA user_version").fetchone()[0] == 1
        conn.execute("PRAGMA user_version=999")
    before = history.read_bytes()
    assert subprocess.run(cmd, capture_output=True, timeout=15).returncode
    assert history.read_bytes() == before


def check(binary, root, previous, web):
    db = build(binary, root, "Atual")
    history = Path(str(db) + ".watch.sqlite")
    cmd = [binary, "--db", db]
    notices = root / "notices"
    # Nunca enviar avisos reais a partir dos testes.
    simulate = sys.platform.startswith("linux")
    if simulate:
        fake = root / "notify-send"
        fake.write_text('#!/bin/sh\necho "$*" >> "$NOTICES"\n')
        fake.chmod(0o700)
    env = dict(os.environ, PATH=str(root) + os.pathsep + os.environ["PATH"], NOTICES=str(notices))

    def cli(*args):
        return json.loads(subprocess.check_output([*cmd, "--json", *args], env=env, timeout=15))

    check_migration(binary, root)
    if simulate:
        assert cli("watch", "notify", "test") == {"sent": True}
        assert "Teste local" in notices.read_text()
        notices.unlink()
    assert cli("watch", "notify") == {"mode": "off"}
    assert cli("watch", "summary") == dict(days=7, total=0, groups=[])
    assert cli("watch", "notify", "deliver") == {"sent": False}
    check_http(cmd, [], web)
    assert not history.exists()
    with closing(sqlite3.connect(db)) as conn:
        conn.executescript(f"""
            INSERT INTO base_contratos(id_contrato,ano,preco_contratual) VALUES('C1',2025,5);
            INSERT INTO base_contrato_partes(id_contrato,nif,papel) VALUES('C1','{NIF}','adjudicante');
        """)
        if previous:
            subprocess.run([previous, "--db", db, "watch", "add", NIF], check=True)
        else:
            assert cli("watch", "add", NIF)["added"]
        assert cli("watch", "sync")["changes"] == 0
        if simulate:
            assert cli("watch", "notify", "on")["mode"] == "on"
        conn.executescript(f"""
            UPDATE meta SET value='2099-01-01T00:00:00Z' WHERE key='built_at';
            INSERT INTO base_contratos(id_contrato,ano) VALUES('C2',2025),('C3',2025);
            INSERT INTO base_contrato_partes(id_contrato,nif,papel) VALUES
                ('C2','{NIF}','adjudicatario'),('C3','{NIF}','adjudicante');
            UPDATE public_indicators SET payload=json_set(payload,'$[0].atos',6) WHERE source='acss';
            UPDATE public_indicators SET payload=json_set(payload,'$[0].papel','coordinator') WHERE source='cordis';
            UPDATE public_indicators SET payload=json_set(payload,'$[0].pais_comprador','ITA') WHERE source='ted';
        """)
        assert cli("watch", "sync") == {"changes": 5}
        assert cli("watch", "sync") == {"changes": 0}
        if simulate:
            text = notices.read_text()
            assert len(text.splitlines()) == 1 and "5" in text and NIF not in text and "Atual" not in text
        assert cli("watch", "notify", "weekly")["mode"] == "weekly"
        conn.executescript("""
            UPDATE meta SET value='2099-01-02T00:00:00Z' WHERE key='built_at';
            UPDATE base_contratos SET preco_contratual=99 WHERE id_contrato='C1';
            INSERT INTO base_modificacoes(id_contrato,ano,tipo_ato) VALUES('C1',2026,'Modificação');
        """)
    report = cli("watch", "summary", "--nif", NIF)
    assert report["total"] == 7 and len(report["groups"]) == 7
    items = cli("changes")
    assert set(item["kind"] for item in items) == {
        "award", "purchase", "indicator_changed", "contract_changed", "amendment"}
    assert items[1]["previous"][0]["preco"] == 5 and items[1]["current"][0]["preco"] == 99
    before = history.read_bytes()
    check_http(cmd, items, web)
    assert history.read_bytes() == before
    if simulate:
        assert notices.read_text() == text
        with closing(sqlite3.connect(history)) as conn:
            conn.executescript("UPDATE changes SET detected_at='2000-01-01T00:00:00Z'")
        # Entregar o resumo com a base principal temporariamente indisponível.
        moved = db.rename(db.with_suffix(".offline"))
        fake.write_text("#!/bin/sh\nexit 1\n")
        failed = subprocess.run([*cmd, "watch", "notify", "deliver"], env=env, capture_output=True, timeout=15)
        assert failed.returncode != 0 and notices.read_text() == text
        fake.write_text('#!/bin/sh\necho "$*" >> "$NOTICES"\n')
        assert cli("watch", "notify", "deliver") == {"sent": True}
        assert cli("watch", "notify", "deliver") == {"sent": False}
        moved.rename(db)
        assert len(notices.read_text().splitlines()) == 2 and "2" in notices.read_text().splitlines()[1]
    assert cli("watch", "notify", "off")["mode"] == "off"
    assert cli("watch", "remove", NIF)["removed"] and not cli("changes", "--days", "36500")
    print("OK · contratos, indicadores, resumo, avisos e acesso privado em loopback")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary")
    parser.add_argument("previous", nargs="?")
    parser.add_argument("--web", action="store_true", help="Executar a interface com Playwright e Chrome")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        check(args.binary, Path(tmp), args.previous, args.web)
