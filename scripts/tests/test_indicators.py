import io
import unittest

from import_indicators import collective, contracts, exams, payments, producers, projects


class IndicatorTests(unittest.TestCase):
    def test_exact_identifiers_only(self):
        self.assertEqual(collective("PT 506811913"), "506811913")
        for raw in ("123456789", "506811914", "ES506811913", "", "NIF 506811913"):
            self.assertIsNone(collective(raw))

    def test_annual_dgal_missing_values_are_unknown(self):
        with self.assertRaises(ValueError):
            payments("Lista dos municípios com prazo superior a 60 dias", {})
        text = "LISTA DO PRAZO MÉDIO DE PAGAMENTO REGISTADO POR MUNICÍPIO\nEM DEZEMBRO DE 2025\n31/12/2025\n"
        text += "".join(f"Vila {i}  2 3 4 5 N.d.\n" for i in range(308))
        records = payments(text, {f"vila{i}": str(i) for i in range(308)})
        self.assertIsNone(records["1"]["prazo_medio_dias"])

    def test_acts_separate_from_requests(self):
        rows = exams(io.StringIO("data;nif;area_mcdt;atos_aceites;requisicoes_aceites\n"
                                 "2025-01;506811913;A;10;3\n2025-02;506811913;A;2;1\n"
                                 "2025-01;123456789;A;999;999\n"))
        self.assertEqual(dict(rows), {"506811913": [dict(ano="2025", area="A", atos=12, requisicoes=4)]})

    def test_registrations_only_on_same_line(self):
        self.assertEqual(producers("Produtores nacionais enquadrados\nA 506811913 Pneus PT01234567\n"
                                   "B 123456789 Pneus PT00987654\nC 500391670\nPT03345678\n"),
                         {"506811913": {"registos": ["PT01234567"]}})

    def test_european_records_require_matching_country(self):
        rows = projects(io.StringIO("country;vatNumber;projectID;projectAcronym;role\n"
                                    "PT;PT506811913;01;A;partner\nES;506811913;02;B;lead\n"))
        self.assertEqual(len(rows["506811913"]), 1)
        ted = contracts(io.StringIO("nif,contract,country\nPT506811913,A,ESP\nPT506811913,B,PRT\n"))
        self.assertEqual(ted["506811913"], [dict(pais_comprador="ESP", contrato="A")])
