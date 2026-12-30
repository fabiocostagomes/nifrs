import datetime as dt
import json
import os
import sqlite3
import tempfile
import unittest
from contextlib import ExitStack, closing
from copy import deepcopy
from pathlib import Path
from unittest.mock import patch

import publish_snapshot as sync
import snapshot_release as remote


def source(name, count=100, modified="2026-12-01"):
    return dict(fonte=name, rows_kept=count, rows_total=count, last_modified=modified)


class SnapshotTests(unittest.TestCase):
    def setUp(self):
        env = patch.dict(os.environ, {}, clear=True)
        env.start()
        self.addCleanup(env.stop)
        self.old = dict(sources=[source("base_entidades")], total_entities=100)

    def test_loss_threshold_and_disappearing_resource(self):
        with patch.object(sync, "warn") as warn:
            sync.check_coverage(self.old, dict(sources=[source("base_entidades", 90)], total_entities=90))
            self.assertTrue(warn.called)
            for record in (source("base_entidades", 89), source("other")):
                new = dict(sources=[record], total_entities=100)
                with self.assertRaises(RuntimeError):
                    sync.check_coverage(self.old, new)
                with patch.dict(os.environ, ALLOW_COVERAGE_LOSS="true"):
                    sync.check_coverage(self.old, new)
            with self.assertRaises(RuntimeError):
                sync.check_coverage(self.old, dict(sources=[], total_entities=0))
            with self.assertRaises(RuntimeError):
                sync.check_coverage(self.old, dict(sources=self.old["sources"], total_entities=89))

    def test_encoded_names_suspend_publication(self):
        good = ["Barata & Marcelino", "INOVAÇÃO, ÂNGELO & CÂMARA; LDA", "“MENTE SÃ”"]
        with closing(sqlite3.connect(":memory:")) as conn, patch.object(sync, "warn") as warn:
            conn.execute("CREATE TABLE entidades(nif, nome_principal)")
            conn.executemany("INSERT INTO entidades VALUES ('1', ?)", [(name,) for name in good])
            sync.check_names(conn)
            warn.assert_not_called()
            bad = ["A &amp; B", "CONSTRUÃ‡Ã•ES"] * 50
            conn.executemany("INSERT INTO entidades VALUES ('2', ?)", [(name,) for name in bad])
            sync.check_names(conn)
            warn.assert_called_once()
            conn.execute("INSERT INTO entidades VALUES ('3', 'C &#38; D')")
            with self.assertRaisesRegex(RuntimeError, "mal codificados"):
                sync.check_names(conn)
            with patch.dict(os.environ, ALLOW_BAD_NAMES="true"):
                sync.check_names(conn)

    def test_plano_aceita_menos_avisos_apenas_numa_nova_edicao_completa(self):
        old = dict(sources=[source("pt2030_plano")], total_entities=100)
        next_plan = source("pt2030_plano", 74, "2027-01-03")
        with patch.object(sync, "warn") as warn:
            sync.check_coverage(old, dict(sources=[next_plan], total_entities=100))
            self.assertTrue(warn.called)
            for record in [dict(next_plan, last_modified="2026-12-01"),
                           dict(next_plan, rows_kept=60), dict(next_plan, rows_total=0, rows_kept=0)]:
                with self.assertRaises(RuntimeError):
                    sync.check_coverage(old, dict(sources=[record], total_entities=100))

    def test_validate_rejects_damaged_bundle_and_incomplete_index(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            db, bundle = folder / "test.sqlite", folder / remote.BUNDLE
            bundle.write_bytes(b"test")
            with closing(sqlite3.connect(db)) as conn:
                conn.executescript("""
                    CREATE TABLE meta(key, value);
                    INSERT INTO meta VALUES
                      ('schema_version','11'), ('inputs_sha256','abc'), ('base_resumo_ready','1');
                    CREATE TABLE entidades(nif, nome_principal);
                    CREATE VIRTUAL TABLE entidades_fts USING fts5(nome);
                    INSERT INTO entidades VALUES ('500000000', 'A');
                    INSERT INTO entidades_fts VALUES ('A');
                """)
            candidate = dict(bundle_file=remote.BUNDLE, schema_version=11,
                             inputs_sha256="abc", total_entities=1,
                             sqlite_size_bytes=db.stat().st_size, sqlite_sha256=remote.sha256(db),
                             zst_size_bytes=4, zst_sha256=remote.sha256(bundle))
            (folder / remote.MANIFEST).write_text(json.dumps(candidate))
            self.assertEqual(sync.validate(db, folder, candidate)[remote.BUNDLE], remote.sha256(bundle))
            bundle.write_bytes(b"oops")
            with self.assertRaisesRegex(RuntimeError, "SHA-256"):
                sync.validate(db, folder, candidate)
            bundle.write_bytes(b"test")
            with closing(sqlite3.connect(db)) as conn:
                conn.executescript("DELETE FROM entidades_fts;")
            candidate.update(sqlite_size_bytes=db.stat().st_size, sqlite_sha256=remote.sha256(db))
            with self.assertRaisesRegex(RuntimeError, "entidades_fts"):
                sync.validate(db, folder, candidate)

    def test_annual_history_and_live_sources_have_different_deadlines(self):
        sources = [source("base_contratos_2012"), source("base_contratos_2026"),
                   source("gleif_lei", modified="Sun, 27 Dec 2026 01:20:25 GMT"),
                   source("prr_projetos", modified="2024-12-01")]
        with patch.object(sync, "warn") as warn:
            sync.check_freshness(sources, dt.date(2027, 1, 2))
            warn.assert_called_once()
            self.assertIn("prr_projetos", warn.call_args.args[0])
            warn.reset_mock()
            sync.check_freshness(sources, dt.date(2027, 5, 1))
            self.assertIn("base_contratos sem edição posterior a 2026", str(warn.call_args_list))

    def test_local_rollback_preserves_previous_and_removes_partial_output(self):
        with tempfile.TemporaryDirectory() as tmp:
            src, target, added = [Path(tmp) / s for s in ("src", "target", "added")]
            src.write_bytes(b"new")
            target.write_bytes(b"old")
            with self.assertRaises(RuntimeError):
                with sync.install(src, target), sync.install(src, added, copy=True):
                    self.assertEqual(target.read_bytes(), b"new")
                    raise RuntimeError("interrupt")
            self.assertEqual(target.read_bytes(), b"old")
            self.assertFalse(added.exists())

    def test_sync_respects_variant_even_after_unchanged_build(self):
        compact = ["base_contratos_2024", "at_beneficios_fiscais_2019", "eu_fts_2019"]
        full = compact + ["base_contratos_2012", "at_beneficios_fiscais_2015", "eu_fts_2007"]

        def database(path, names):
            with closing(sqlite3.connect(path)) as conn:
                conn.execute("CREATE TABLE fontes_sync(fonte TEXT)")
                conn.executemany("INSERT INTO fontes_sync VALUES(?)", [(n,) for n in names])
                conn.commit()

        for tag, incoming in (("data-full", full), ("data-latest", compact)):
            for names in (None, compact, full, ["startup"], compact + ["custom"]):
                with self.subTest(tag=tag, names=names), tempfile.TemporaryDirectory() as tmp, \
                        patch.dict(os.environ, XDG_DATA_HOME=tmp, SYNC_LOCAL_DB="true"):
                    db = Path(tmp) / "new"
                    dest = Path(tmp) / "nifrs/nifrs.sqlite"
                    dest.parent.mkdir()
                    database(db, incoming + ["base_contratos_2027"])
                    if names is not None:
                        database(dest, names)
                    before = dest.read_bytes() if dest.exists() else None
                    manifest = dict(sources=[source(n) for n in incoming + ["base_contratos_2027"]],
                                    sqlite_sha256=remote.sha256(db))
                    with ExitStack() as stack:
                        sync.sync_local(stack, db, manifest, tag)
                    after = dest.read_bytes() if dest.exists() else None
                    replace = names == incoming or (names is None and tag == "data-latest")
                    self.assertEqual(after, db.read_bytes() if replace else before)
                    if replace:
                        # Uma semana sem nova edição também pode ter avisos por entregar.
                        with ExitStack() as stack:
                            same = sync.sync_local(stack, db, manifest, tag)
                        self.assertEqual(same, dest)
                        with patch.object(sync.subprocess, "run") as run:
                            sync.sync_watch(same)
                            run.assert_not_called()
                            Path(str(dest) + ".watch.sqlite").touch()
                            sync.sync_watch(same)
                            run.assert_called_once_with([sync.BIN, "--db", dest, "watch", "sync"], check=True)

    def test_partial_copy_restores_selected_database(self):
        names = ["base_contratos_2024", "at_beneficios_fiscais_2019", "eu_fts_2019"]
        with tempfile.TemporaryDirectory() as tmp, \
                patch.dict(os.environ, XDG_DATA_HOME=tmp, SYNC_LOCAL_DB="true"):
            dest = Path(tmp) / "nifrs/nifrs.sqlite"
            dest.parent.mkdir()
            with closing(sqlite3.connect(dest)) as conn:
                conn.execute("CREATE TABLE fontes_sync(fonte TEXT)")
                conn.executemany("INSERT INTO fontes_sync VALUES(?)", [(n,) for n in names])
                conn.commit()
            original = dest.read_bytes()
            db = Path(tmp) / "new"
            db.write_bytes(original + b"new")
            manifest = dict(sources=[source(n) for n in names], sqlite_sha256=remote.sha256(db))
            with patch.object(sync.shutil, "copyfile",
                              side_effect=lambda src, dst: dst.write_bytes(b"incomplete")), \
                    self.assertRaisesRegex(RuntimeError, "Cópia incompleta"), ExitStack() as stack:
                sync.sync_local(stack, db, manifest, "data-latest")
            self.assertEqual(dest.read_bytes(), original)
            self.assertFalse(list(dest.parent.glob(".nifrs-install-*")))

    def test_unchanged_timer_checks_hash_and_diagnosis_before_local_sync(self):
        with tempfile.TemporaryDirectory() as tmp, patch.dict(os.environ, SYNC_LOCAL_DB="true"), \
                patch.object(sync, "release"), patch.object(sync, "sync_local") as install, \
                patch.object(sync, "check_freshness"), patch.object(sync, "publish") as publish:
            root = Path(tmp)
            out = root / "db"
            out.write_bytes(b"snapshot")
            manifest = dict(self.old, sqlite_sha256=remote.sha256(out), schema_version=11)
            report = dict(ok=True, total_entities=100, sources=1, schema_version=11, variant="custom")
            args = ("data-latest", root, out, root / "bundle", root)
            with patch.object(sync, "previous_manifest", return_value=manifest), \
                    patch.object(sync.subprocess, "check_output") as run:
                run.side_effect = [b'{"unchanged":true}', json.dumps(dict(report, sources=2))]
                with self.assertRaisesRegex(RuntimeError, "diagnóstico"):
                    sync.run(*args)
                install.assert_not_called()
                run.side_effect = [b'{"unchanged":true}', json.dumps(report)]
                out.write_bytes(b"truncated")
                with self.assertRaisesRegex(RuntimeError, "não corresponde"):
                    sync.run(*args)
                install.assert_not_called()
                out.write_bytes(b"snapshot")
                run.side_effect = [b'{"unchanged":true}', json.dumps(report)]
                install.return_value = None
                sync.run(*args)
                install.assert_called_once()
                publish.assert_not_called()

    def test_compressed_copy_replaces_the_database_between_editions(self):
        with tempfile.TemporaryDirectory() as tmp, \
                patch.dict(os.environ, SYNC_LOCAL_DB="true", KEEP_DB="false"):
            root = Path(tmp)
            archive = root / sync.BUNDLE
            archive.write_bytes(b"snapshot")
            manifest = dict(self.old, zst_sha256=remote.sha256(archive))
            args = ("data-full", root / "db", root, manifest)
            sync.check_replica(*args)
            for damage in (lambda: archive.write_bytes(b"truncated"), archive.unlink):
                damage()
                with self.assertRaisesRegex(RuntimeError, "pacote"):
                    sync.check_replica(*args)
            with patch.dict(os.environ, KEEP_DB="true"):
                sync.check_replica(*args)

    def test_explicit_years_and_full(self):
        with tempfile.TemporaryDirectory() as tmp:
            baseline = Path(tmp) / "old.json"
            baseline.touch()
            with patch.dict(os.environ, BASE_YEARS="2012,2027", BF_YEARS=""):
                args = sync.build_args("data-full", tmp, tmp, tmp, baseline)
            self.assertIn("--full", args)
            self.assertEqual(args[args.index("--base-years") + 1], "2012,2027")
            self.assertNotIn("--bf-years", args)
            self.assertIn("--if-changed-from", args)
            with patch.dict(os.environ, FORCE_UPLOAD="true"):
                args = sync.build_args("data-latest", tmp, tmp, tmp, baseline)
            self.assertNotIn("--full", args)
            self.assertNotIn("--if-changed-from", args)

    def test_unchanged_checks_freshness_without_touching_destinations(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(sync, "release"), \
                patch.object(sync, "previous_manifest", return_value=self.old), \
                patch.object(sync.subprocess, "check_output", return_value=b'{"unchanged":true}'), \
                patch.object(sync, "check_freshness") as check, patch.object(sync, "publish") as publish:
            root = Path(tmp)
            sync.run("data-latest", root, root / "db", root / "bundle", root)
            check.assert_called_once()
            publish.assert_not_called()
            self.assertEqual(list(root.iterdir()), [])


class PublicationTests(unittest.TestCase):
    """Simula a API por ID. Uma resposta pode perder-se depois de o servidor mudar o nome."""

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name)
        self.expected = {}
        self.entries = {}
        for idx, name in enumerate(remote.NAMES, 1):
            (self.path / name).write_bytes(b"new")
            self.expected[name] = remote.sha256(self.path / name)
            self.entries[idx] = dict(name=name, id=idx, state="uploaded", digest="sha256:old")
        self.notes = "old"
        (self.path / "notes").write_text("new")
        self.original = self.release()
        self.fault = None
        self.renames = 0

    def release(self, *args):
        return dict(id=45, body=self.notes, assets=deepcopy(list(self.entries.values())))

    def gh(self, *args):
        if args[:2] == ("release", "upload"):
            for i, path in enumerate(args[3:], 3):
                digest = "wrong" if self.fault == "digest" else remote.sha256(path)
                self.entries[i] = dict(name=path.name, id=i, state="uploaded", digest="sha256:" + digest)
                if self.fault == "upload":
                    raise RuntimeError("interrupted upload")
        elif args[:2] == ("release", "edit"):
            self.notes = "new" if "--notes-file" in args else args[-1]
            if self.fault == "notes" and self.notes == "new":
                raise RuntimeError("notes failed")
        elif args[0] == "api":
            asset_id = int(args[1].rsplit("/", 1)[1])
            if "DELETE" in args:
                del self.entries[asset_id]
                return
            name = args[-1].split("=", 1)[1]
            self.assertNotIn(name, remote.assets(self.release()))
            self.entries[asset_id]["name"] = name
            self.renames += 1
            if self.fault == self.renames:
                raise RuntimeError("lost response")
            return json.dumps(self.entries[asset_id])
        else:
            self.fail(f"unexpected arguments {args}")

    def execute(self):
        with patch.object(remote, "release", self.release), patch.object(remote, "gh", self.gh):
            with remote.publish("data-latest", self.original, self.path, self.path / "notes", self.expected):
                if self.fault == "local":
                    raise RuntimeError("local installation failed")

    def test_publish(self):
        self.execute()
        self.assertEqual(self.notes, "new")
        self.assertEqual(set(self.entries), {3, 4})
        remote.verify(remote.assets(self.release()), self.expected)

    def test_first_release_stays_draft_on_bad_digest(self):
        draft = dict(self.original, draft=True)
        with patch.object(remote, "gh", side_effect=[b"", b'{"databaseId":45}', json.dumps(draft)]) as gh:
            with self.assertRaisesRegex(RuntimeError, "SHA-256"):
                with remote.publish("data-full", None, self.path, self.path / "notes", self.expected):
                    self.fail("Um rascunho inválido não deve ser instalado")
            self.assertIn("--draft", gh.call_args_list[0].args)
            self.assertEqual(gh.call_count, 3)

    def test_rollback(self):
        for fault in ("upload", "digest", 1, 2, 3, 4, "notes", "local"):
            with self.subTest(fault=fault):
                self.fault, self.renames = fault, 0
                with self.assertRaises(RuntimeError):
                    self.execute()
                self.assertEqual(self.release(), self.original)
