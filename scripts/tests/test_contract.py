import copy
import json
import unittest
from pathlib import Path

from contract import SPEC, breaking, check, validate

ROOT = Path(__file__).parents[2]


class ContractTests(unittest.TestCase):
    def setUp(self):
        self.spec = json.loads((ROOT / SPEC).read_text())
        self.next = copy.deepcopy(self.spec)
        self.schemas = self.next["components"]["schemas"]

    def test_accepts_additions(self):
        self.schemas["ContratosAno"]["properties"]["novo"] = {"type": "string"}
        self.schemas["ContratosAno"]["required"].append("novo")
        self.next["paths"]["/api/v1/novo"] = self.next["paths"]["/health"]
        self.assertEqual(breaking(self.spec, self.spec), [])
        self.assertEqual(breaking(self.spec, self.next), [])

    def test_flags_removed_or_changed_fields(self):
        item = self.schemas["ContratosAno"]
        del item["properties"]["papel"]
        item["properties"]["ano"] = {"type": "string"}
        item["required"].remove("contratos")
        text = "\n".join(breaking(self.spec, self.next))
        for expected in ("papel desapareceu", "ano passou de integer para string",
                         "contratos deixou de ser obrigatório"):
            self.assertIn(expected, text)

    def test_nullable_is_a_break_but_the_opposite_is_not(self):
        nif = self.schemas["ContratosAno"]["properties"]["contratos"]
        nif["type"] = ["integer", "null"]
        self.assertTrue(breaking(self.spec, self.next))
        self.assertEqual(breaking(self.next, self.spec), [])

    def test_deprecated_fields_can_be_removed(self):
        indicators = self.schemas["Indicadores"]
        for name in ("annual", "signing", "extra", "notices", "excluded"):
            self.assertTrue(indicators["properties"][name]["deprecated"])
            del indicators["properties"][name]
            indicators["required"].remove(name)
        self.assertEqual(breaking(self.spec, self.next), [])

    def test_flags_routes_parameters_and_tools(self):
        del self.next["paths"]["/api/v1/search"]
        self.next["paths"]["/api/v1/rankings"]["get"]["parameters"].pop()
        del self.next["x-mcp"]["entity_market"]
        del self.next["x-cli"]["market"]
        text = "\n".join(breaking(self.spec, self.next))
        for expected in ("/api/v1/search desapareceu", "perdeu o parâmetro", "x-mcp perdeu entity_market",
                         "x-cli perdeu market"):
            self.assertIn(expected, text)

    def test_validates_types_missing_and_undocumented_fields(self):
        row = {"ano": 2025, "papel": "adjudicante", "contratos": 1, "valor_total": 2}
        ref = {"$ref": "#/components/schemas/ContratosAno"}
        self.assertEqual(validate(self.spec, ref, row), [])
        for change, expected in [({"ano": "2025"}, "$.ano é string"), ({"papel": "outro"}, "por documentar"),
                                 ({"extra": 1}, "$.extra por documentar")]:
            self.assertIn(expected, validate(self.spec, ref, {**row, **change})[0])
        del row["ano"]
        self.assertEqual(validate(self.spec, ref, row), ["$.ano em falta"])

    def test_enumerations_accept_every_documented_value(self):
        ref = {"$ref": "#/components/schemas/EntityKind"}
        for kind in ("pessoa_coletiva", "administracao_publica", "entidade_coletiva_outros"):
            self.assertEqual(validate(self.spec, ref, kind), [])
        self.assertIn("por documentar", validate(self.spec, ref, "outra")[0])

    def test_not_found_is_only_accepted_where_documented(self):
        missing = {"found": False, "nif": "500000000"}
        check(self.spec, self.spec["x-mcp"]["entity_market"], missing, "entity_market")
        with self.assertRaisesRegex(AssertionError, "diverge do contrato"):
            check(self.spec, self.spec["x-mcp"]["data_sources_status"], missing, "status")
        with self.assertRaises(AssertionError):
            check(self.spec, "NotFound", {**missing, "found": True}, "found")

    def test_every_command_and_tool_has_a_schema(self):
        source = (ROOT / "crates/nifrs-cli/src/mcp.rs").read_text()
        for name in self.spec["x-mcp"]:
            self.assertIn(f'"{name}" =>', source)
        self.assertEqual(source.count('" => {\n            let ') + source.count('" => {\n            let\n'),
                         len(self.spec["x-mcp"]) + 2)
        for names in [*self.spec["x-cli"].values(), *self.spec["x-mcp"].values()]:
            for name in [names] if isinstance(names, str) else names:
                self.assertIn(name, self.spec["components"]["schemas"])


if __name__ == "__main__":
    unittest.main()
