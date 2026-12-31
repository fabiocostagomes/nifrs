import sqlite3
import unittest
from collections import Counter
from unittest.mock import Mock, patch

import audit_profiles as audit


def fixture():
    op = {"total_operacoes": 1, "operacoes": [{"codigo_operacao": "ABC"}]}
    contracts = {"contratos": [], "total_no_periodo": 0, "valor_total_contratos_no_periodo": 0}
    return {
        "nif": "500100144",
        "prr": {"totais_por_papel": [
            {"papel": "Beneficiário Final", "num_projetos": 1, "valor_contratado": 20,
             "valor_pago": 15},
            {"papel": "Fornecedor", "num_projetos": 1, "valor_contratado": 50}],
            "projetos": [{"cd_projeto": "P", "papel_entidade": "Beneficiário Final"},
                         {"cd_projeto": "P", "papel_entidade": "Fornecedor"}]},
        "pt2030": {**op, "entidade_fundo_aprovado_total": 100,
                   "entidade_fundo_executado_total": 10, "entidade_fundo_pago_total": 0},
        "pt2020": {**op, "apoio_aprovado_proporcional_estimado": 5,
                   "apoio_executado_proporcional_estimado": 0, "operacoes_sem_executado_estimado": 1},
        "eu_fts": {"total_registos": 0, "montante_contratado_total": 0,
                   "montante_consumido_total": 0, "registos": []},
        "subvencoes": {"total_recebidas": 0, "total_concedidas": 0, "recebidas": [],
                       "valor_total_recebido": 0, "valor_total_concedido": 0},
        "beneficios_fiscais": {"total_registos": 0, "valor_total": 0, "registos": []},
        "portal_base": {
            "modificacoes": {"total_modificacoes": 0, "delta_preco_total": 0},
            "anuncios": {"total_anuncios": 0, "preco_base_total": 0, "registos": []},
            "como_adjudicatario": contracts, "como_adjudicante": contracts,
        },
    }


class TestProfileAudit(unittest.TestCase):
    def test_summary_covers_indicators_and_separates_roles_and_missing_values(self):
        summary = audit.totals(fixture())
        fields = [k for names, _ in audit.SOURCES + audit.EXTRA for k in names.split()]
        self.assertCountEqual(set(summary) - {"nif"}, fields)
        self.assertEqual(summary["prr_beneficiario_final_eur"], 20)
        self.assertEqual(summary["pt2020_sem_estimativa_count"], 0)
        self.assertEqual(summary["pt2020_sem_execucao_count"], 1)
        self.assertEqual(summary["base_hist_adjudicante_count"], 0)

    def test_details_check_each_list_and_use_project_with_role_as_key(self):
        p = fixture()
        errors = Counter()
        audit.details(p, audit.totals(p), 2, errors)
        self.assertFalse(errors)
        p["prr"]["projetos"][1] = p["prr"]["projetos"][0]
        p["pt2030"]["operacoes"] = []
        audit.details(p, audit.totals(p), 2, errors)
        self.assertEqual(errors, {"repetido_prr": 1, "tamanho_pt2030": 1})
        errors.clear()
        p["prr"]["projetos"].pop()
        p["pt2030"]["operacoes"] = [{"codigo_operacao": "ABC"}]
        audit.details(p, audit.totals(p), 1, errors)
        self.assertFalse(errors)

    def test_partial_or_missing_quotas_in_sql(self):
        db = sqlite3.connect(":memory:")
        self.addCleanup(db.close)
        db.executescript("""
            CREATE TABLE pt2020_operacoes(codigo_operacao TEXT, apoio_executado REAL);
            CREATE TABLE pt2020_beneficiarios(nif TEXT, codigo_operacao TEXT, percentagem REAL);
            INSERT INTO pt2020_operacoes VALUES ('A',100),('B',NULL),('C',250),('D',0);
            INSERT INTO pt2020_beneficiarios VALUES
              ('X','A',25),('X','A',10),('X','B',5),('X','C',10),('X','C',NULL),('Y','D',50);
        """)
        sql = next(sql for fields, sql in audit.EXTRA if "pt2020_executado_eur" in fields)
        self.assertEqual(db.execute(sql).fetchall(), [("X", 35, 2, 1), ("Y", 0, 0, 0)])

    def test_contracts_without_valid_year_count_for_both_roles(self):
        db = sqlite3.connect(":memory:")
        self.addCleanup(db.close)
        db.executescript("""
            CREATE TABLE base_nif_papel_ano_resumo(papel, ano, nif, num_contratos, valor_total);
            INSERT INTO base_nif_papel_ano_resumo VALUES
              ('adjudicatario',2026,'X',1,100),('adjudicatario',0,'X',2,150),
              ('adjudicante',2026,'X',1,10),('adjudicante',0,'X',3,30);
        """)
        for key, expected in (("fornecedor_eur", ("X", 2, 150)), ("comprador_eur", ("X", 3, 30))):
            sql = next(sql for fields, sql in audit.EXTRA if key in fields)
            self.assertEqual(db.execute(sql).fetchall(), [expected])

    def test_invalid_input_and_faults_are_aggregated_without_response_content(self):
        conn = Mock()
        errors = Counter()
        audit.verify(conn, "A/B", 30, [], errors)
        conn.request.assert_not_called()
        response = conn.getresponse.return_value
        response.read.return_value = b'{"detail":"texto reservado"}'
        response.status = 404
        audit.verify(conn, "500100144", 30, [], errors)
        response.status = 200
        audit.verify(conn, "500100144", 30, [], errors)
        with patch.object(audit, "check", side_effect=AssertionError("texto reservado")):
            audit.verify(conn, "500100144", 30, [], errors)
        self.assertEqual(errors, {"identificacao": 1, "http_404": 1, "contrato": 2})


if __name__ == "__main__":
    unittest.main()
