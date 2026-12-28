"""Interromper um publicador real entre operações, com o GitHub simulado por ID."""
import json
import os
import sqlite3
import subprocess
import tempfile
import unittest
from contextlib import ExitStack, closing
from copy import deepcopy
from pathlib import Path
from unittest.mock import patch

import publish_snapshot as sync
import snapshot_release as remote


class RecoveryTests(unittest.TestCase):
    def setUp(self):
        stack = ExitStack()
        self.addCleanup(stack.close)
        self.root = Path(stack.enter_context(tempfile.TemporaryDirectory()))
        self.tag = "data-full"
        self.out = self.root / "current.sqlite"
        self.bundle = self.root / "live"
        self.pending = sync.pending_dir(self.tag, self.out)
        stack.enter_context(patch.dict(os.environ, dict(RELEASE_TAG=self.tag, OUT_DB=str(self.out),
                                  BUNDLE_DIR=str(self.bundle), CACHE_DIR=str(self.root / "cache")), clear=True))
        stack.enter_context(patch.object(remote, "release", lambda tag: deepcopy(self.info)))
        stack.enter_context(patch.object(sync, "release", lambda tag: deepcopy(self.info)))
        stack.enter_context(patch.object(remote, "gh", self.gh))
        stack.enter_context(patch.object(sync, "check_diagnosis"))
        stack.enter_context(patch.object(sync, "refresh", side_effect=AssertionError("Nova descarga inesperada")))
        stack.enter_context(patch.object(sync, "check_replica", side_effect=lambda *args: self.hit("local")))
        stack.enter_context(patch.object(sync.subprocess, "run", side_effect=self.notes))
        self.sleep = stack.enter_context(patch.object(remote.time, "sleep"))
        self.work = self.root / "work"
        self.work.mkdir()
        self.info = dict(id=45, body="old", assets=[])
        self.previous = dict(sources=[], total_entities=1, zst_sha256="a" * 64)
        baseline = self.work / "previous.json"
        baseline.write_text(json.dumps(self.previous))
        for i, name in enumerate(remote.NAMES, 1):
            digest = remote.sha256(baseline) if name == remote.MANIFEST else self.previous["zst_sha256"]
            self.info["assets"].append(dict(id=i, name=name, digest="sha256:" + digest, state="uploaded"))
        self.original = deepcopy(self.info)
        self.out.write_bytes(b"old")
        db = self.work / "nifrs.sqlite"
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
        folder = self.work / "bundle"
        folder.mkdir()
        archive = folder / remote.BUNDLE
        archive.write_bytes(b"new")
        keys = ("acss", "cordis", "ted")
        self.candidate = dict(bundle_file=remote.BUNDLE, schema_version=11, inputs_sha256="abc",
                              total_entities=1, sqlite_size_bytes=db.stat().st_size,
                              sqlite_sha256=remote.sha256(db), zst_size_bytes=3, zst_sha256=remote.sha256(archive),
                              sources=[dict(fonte=k, last_modified="2026-12-27") for k in keys],
                              indicator_coverage=[dict(source=k) for k in keys])
        (folder / remote.MANIFEST).write_text(json.dumps(self.candidate))
        self.uploads = []
        self.stop = self.fault = None
        self.moves = 0

    @staticmethod
    def notes(args, stdout, check):
        if args[0] != "scripts/snapshot-notes.sh":
            raise AssertionError(args)
        stdout.write(b"new notes")

    def hit(self, point):
        if self.stop == point:
            (self.root / "server.json").write_text(json.dumps([self.info, self.uploads]))
            os._exit(143)  # Sem finally, limpeza automática ou rollback da aplicação.

    def gh(self, *args):
        entries = self.info["assets"]
        if args[:2] == ("release", "upload"):
            for path in args[3:]:
                self.assertNotIn(path.name, remote.assets(self.info))
                self.uploads.append(path.name)
                entries.append(dict(id=10 + len(self.uploads), name=path.name, state="uploaded",
                                    digest="sha256:" + remote.sha256(path)))
                self.hit("upload" + str(len(self.uploads)))
                if self.fault:
                    fault, self.fault = self.fault, None
                    raise subprocess.CalledProcessError(1, args, stderr=fault)
        elif args[:2] == ("release", "edit"):
            self.info["body"] = args[-1].read_text() if "--notes-file" in args else args[-1]
            self.hit("notes")
        elif args[0] == "api":
            asset_id = int(args[1].rsplit("/", 1)[1])
            entry = next(a for a in entries if a["id"] == asset_id)
            if "DELETE" in args:
                entries.remove(entry)
                self.hit("cleanup" + str(asset_id))
                return
            name = args[-1].split("=", 1)[1]
            self.assertNotIn(name, remote.assets(self.info))
            entry["name"] = name
            self.moves += 1
            self.hit("rename" + str(self.moves))
            return json.dumps(entry)
        else:
            self.fail(f"unexpected call {args}")

    def start(self):
        sync.publish_candidate(self.tag, self.out, self.bundle, self.work, self.original, self.previous)

    def interrupt(self, point):
        pid = os.fork()
        if pid == 0:
            try:
                self.stop = point
                self.start()
            finally:
                os._exit(1)
        self.assertEqual(os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1]), 143)
        self.info, self.uploads = json.loads((self.root / "server.json").read_text())
        self.assertTrue(self.pending.is_dir())

    def check_result(self):
        self.assertEqual(len(self.uploads), 2)
        self.assertFalse(self.pending.exists())
        self.assertFalse(list(self.root.rglob(".nifrs-install-*")))
        self.assertEqual(remote.sha256(self.out), self.candidate["sqlite_sha256"])
        self.assertEqual(self.info["body"], "new notes")
        self.assertEqual(set(remote.assets(self.info)), set(remote.NAMES))
        remote.verify(remote.assets(self.info), {n: remote.sha256(self.bundle / n) for n in remote.NAMES})

    def test_only_upload_missing_files_after_lost_response(self):
        self.fault = b"HTTP 503"
        self.start()
        self.sleep.assert_called_once_with(1)
        self.check_result()

    def test_manifest_arrived_first_and_large_file_has_an_empty_slot(self):
        self.interrupt("upload1")
        # O GitHub pode aceitar primeiro o manifesto e deixar o pacote em "starter".
        entry = self.info["assets"][-1]
        prefix = entry["name"].removesuffix(remote.BUNDLE)
        self.uploads[0] = entry["name"] = prefix + remote.MANIFEST
        entry["digest"] = "sha256:" + remote.sha256(self.pending / "bundle" / remote.MANIFEST)
        self.info["assets"].append(dict(id=99, name=prefix + remote.BUNDLE, state="starter"))
        sync.main()
        self.assertEqual(self.uploads[-1], prefix + remote.BUNDLE)
        self.check_result()

    def test_only_the_compressed_copy_stays_after_a_complete_publication(self):
        with patch.dict(os.environ, KEEP_DB="false"):
            with patch.object(remote, "cleanup"), self.assertRaisesRegex(RuntimeError, "por confirmar"):
                self.start()
            self.assertTrue(self.out.is_file())
            sync.main()
        self.assertFalse(self.out.exists())
        self.assertEqual(remote.sha256(self.bundle / remote.BUNDLE), self.candidate["zst_sha256"])

    def test_retry_cleanup_without_rolling_back_a_complete_installation(self):
        with patch.object(remote, "cleanup"):
            with self.assertRaisesRegex(RuntimeError, "por confirmar"):
                self.start()
        self.assertEqual(remote.sha256(self.out), self.candidate["sqlite_sha256"])
        self.assertTrue(self.pending.is_dir())
        sync.main()
        self.check_result()

    def test_refused_upload_stops_then_dry_run_does_not_change_anything(self):
        self.fault = b"HTTP 403"
        with self.assertRaises(subprocess.CalledProcessError):
            self.start()
        self.sleep.assert_not_called()
        before = deepcopy(self.info)
        with patch.dict(os.environ, DRY_RUN="true"):
            sync.main()
        self.assertEqual(self.info, before)
        self.assertEqual(self.out.read_bytes(), b"old")
        sync.main()
        self.check_result()

    def test_invalid_candidate_or_changed_destinations_prevent_recovery(self):
        self.interrupt("upload1")
        before = deepcopy(self.info)
        with patch.dict(os.environ, ONLY_EXPLICIT="true"), self.assertRaisesRegex(RuntimeError, "seleção"):
            sync.main()
        (self.pending / "bundle" / remote.BUNDLE).write_bytes(b"bad")
        with self.assertRaisesRegex(RuntimeError, "SHA-256"):
            sync.main()
        self.assertEqual(self.info, before)

    def test_refuse_another_publishers_changes(self):
        self.interrupt("rename2")
        remote.assets(self.info)[remote.BUNDLE]["id"] = 987
        before = deepcopy(self.info)
        with self.assertRaisesRegex(RuntimeError, "alheio"):
            sync.main()
        self.assertEqual(self.info, before)
        self.assertEqual(self.out.read_bytes(), b"old")

    def test_second_interruption_restores_original_local_files(self):
        self.interrupt("local")
        with patch.object(sync, "check_replica", side_effect=RuntimeError("local")):
            with self.assertRaisesRegex(RuntimeError, "local"):
                sync.main()
        self.assertEqual(self.out.read_bytes(), b"old")
        self.assertFalse((self.bundle / remote.BUNDLE).exists())
        sync.main()
        self.check_result()

    def test_staged_upload_reused_after_installation_failure(self):
        with patch.object(sync, "check_replica", side_effect=RuntimeError("local")):
            with self.assertRaisesRegex(RuntimeError, "local"):
                self.start()
        self.assertEqual(self.out.read_bytes(), b"old")
        self.assertEqual(self.info["body"], "old")
        self.assertEqual([remote.assets(self.info)[k]["id"] for k in remote.NAMES], [1, 2])
        sync.main()
        self.check_result()


def recovery_test(point):
    def test(self):
        self.interrupt(point)
        sync.main()
        self.check_result()
    return test


for phase in ("upload1", "upload2", "rename1", "rename2", "rename3", "rename4",
              "notes", "local", "cleanup1", "cleanup2"):
    setattr(RecoveryTests, "test_resume_after_" + phase, recovery_test(phase))
