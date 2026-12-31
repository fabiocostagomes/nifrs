import sqlite3
import tempfile
import unittest
from collections import Counter
from contextlib import closing
from pathlib import Path

from audit_batch import SOURCES, connect, data_version, matches, ordered_values, reconcile


class TestBatchAudit(unittest.TestCase):
    def test_merge_skips_orphans_and_checks_each_field(self):
        values = ordered_values([(None, 42, 0), ("A", 9, 2), ("C", 1, None), ("D", 1, 7)], 2)
        checks = [(["x_count", "x_eur"], values)]
        response = [
            {"nif": nif, "status": "ok",
             "summary": {"nif": nif, "x_count": n, "x_eur": amount}}
            for nif, n, amount in [("B", 0, 0.0), ("C", 1, 0), ("D", 1, 7.000001), ("E", 0, 0)]
        ]
        errors = Counter()
        reconcile(["B", "C", "D", "E"], response, checks, errors)
        self.assertEqual(errors, {})
        reconcile(["F"], [{"nif": "X"}], checks, errors)
        reconcile(["G"], [{"nif": "G", "status": "ok", "summary": {"nif": "G"}}],
                  checks, errors)
        self.assertEqual(errors, {"identificacao": 1, "x_count": 1, "x_eur": 1})
        with self.assertRaisesRegex(ValueError, "respostas"):
            reconcile(["H"], [], checks, errors)

    def test_change_in_wal_is_seen_while_sources_are_still_open(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder).resolve() / "base.sqlite"
            with closing(sqlite3.connect(path)) as writer:
                writer.execute("PRAGMA journal_mode=WAL")
                writer.executescript("CREATE TABLE t(n); INSERT INTO t VALUES (1),(2),(3);")
                with closing(connect(path)) as db, closing(connect(path)) as guard:
                    version = data_version(guard)
                    source = db.execute("SELECT n FROM t")
                    source.fetchone()
                    self.assertEqual(data_version(guard), version)
                    writer.execute("INSERT INTO t VALUES (4)")
                    writer.commit()
                    self.assertNotEqual(data_version(guard), version)
                    source.close()

    def test_null_types_and_rounding(self):
        self.assertFalse(matches("is_flag", 1, 1))
        self.assertTrue(matches("is_flag", True, 1))
        self.assertFalse(matches("x_count", True, 1))
        self.assertFalse(matches("x_eur", None, 0))
        self.assertFalse(matches("x_eur", 10000000.01, 10000000))
        self.assertFalse(matches("x_eur", float("nan"), 0))

    def test_independent_sums_for_projects_and_contracts(self):
        db = sqlite3.connect(":memory:")
        self.addCleanup(db.close)
        db.executescript("""
            CREATE TABLE prr_entidades(nif,cd_projeto,papel_entidade,valor_contratado);
            INSERT INTO prr_entidades VALUES ('A','P','Beneficiário Final',50),
                ('A','P','Beneficiário Final',50), ('A','Q','Fornecedor',600);
            CREATE TABLE base_modificacoes(id,id_contrato,data_modificacao,preco_alterado);
            INSERT INTO base_modificacoes VALUES
                (1,10,'2026-03-01',180), (2,10,'2026-03-01',160), (3,10,'2026-04-10',NULL),
                (4,20,'2025-02-01',220), (5,40,NULL,100);
            CREATE TABLE base_contrato_partes(nif,id_contrato);
            INSERT INTO base_contrato_partes VALUES ('A',10), ('A',10), ('A',20), ('A',40);
            CREATE TABLE base_contratos(id_contrato,preco_contratual);
            INSERT INTO base_contratos VALUES(10,100), (20,250);
        """)
        queries = {fields.split()[0]: sql for fields, sql in SOURCES}
        self.assertEqual(db.execute(queries["prr_projetos_count"]).fetchall(), [("A", 1, 100)])
        self.assertEqual(db.execute(queries["base_mod_count"]).fetchall(), [("A", 5, 30)])

    def test_incomplete_percentages_and_amounts(self):
        db = sqlite3.connect(":memory:")
        self.addCleanup(db.close)
        db.executescript("""
            CREATE TABLE pt2020_beneficiarios(nif,codigo_operacao,percentagem);
            INSERT INTO pt2020_beneficiarios VALUES
              ('A','X',NULL),('A','X',15),('A','Y',10),('A','Y',30),('A','Z',50),('B','X',0);
            CREATE TABLE pt2020_operacoes(codigo_operacao,apoio_aprovado);
            INSERT INTO pt2020_operacoes VALUES ('X',3000),('Y',400),('Z',NULL);
        """)
        sql = next(q for fields, q in SOURCES if fields.startswith("pt2020_"))
        self.assertEqual(db.execute(sql).fetchall(), [("A", 3, 160, 2), ("B", 1, 0, 0)])

    def test_incomplete_count_has_implicit_zero_only_if_coverage_is_complete(self):
        field = "pt2020_sem_estimativa_count"
        checks = [([field], ordered_values([("A", 0), ("B", 1)], 1))]
        response = [{"nif": n, "status": "ok", "summary": {"nif": n}} for n in ("A", "B")]
        errors = Counter()
        reconcile(["A", "B"], response, checks, errors)
        self.assertEqual(errors, {field: 1})
