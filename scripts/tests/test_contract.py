import copy
import json
import unittest
from pathlib import Path

from contract import CLI, SPEC, breaking, breaking_cli, check, validate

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

    def test_flags_new_enum_on_free_form_http_parameter(self):
        self.next["components"]["parameters"]["fonte"]["schema"]["enum"] = ["prr", "base"]
        self.assertEqual(breaking(self.spec, self.next), ["/api/v1/search restringiu o parâmetro fonte"])

    def test_boolean_http_parameter_domain(self):
        schema = self.next["components"]["parameters"]["pme"]["schema"]
        schema["enum"] = [True, False]
        self.assertEqual(breaking(self.spec, self.next), [])
        for values in ([True], [False], [0, 1]):
            with self.subTest(values=values):
                schema["enum"] = values
                self.assertEqual(breaking(self.spec, self.next), [
                    "/api/v1/rankings restringiu o parâmetro pme",
                    "/api/v1/search restringiu o parâmetro pme",
                ])

    def test_flags_shrinking_http_parameter_enum(self):
        self.next["components"]["parameters"]["format"]["schema"]["enum"].remove("html")
        self.assertEqual(breaking(self.spec, self.next),
                         ["/api/v1/entities/{nif}/report restringiu o parâmetro format"])

    def test_accepts_expanding_http_parameter_enum(self):
        self.next["components"]["parameters"]["format"]["schema"]["enum"].append("pdf")
        self.assertEqual(breaking(self.spec, self.next), [])

    def test_accepts_removing_http_parameter_enum(self):
        del self.next["components"]["parameters"]["format"]["schema"]["enum"]
        self.assertEqual(breaking(self.spec, self.next), [])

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
        for names in [*self.spec["x-cli"].values(), *self.spec["x-mcp"].values()]:
            for name in [names] if isinstance(names, str) else names:
                self.assertIn(name, self.spec["components"]["schemas"])

        cli = json.loads((ROOT / CLI).read_text())
        for label in self.spec["x-cli"]:
            level = cli
            for word in label.split():
                if word.startswith("<"):
                    break
                if word.startswith("--"):
                    self.assertIn(word[2:], {name for o in level["options"] for name in o.get("long", [])})
                else:
                    self.assertIn(word, level["commands"])
                    level = level["commands"][word]


class CliTests(unittest.TestCase):
    def setUp(self):
        self.old = json.loads((ROOT / CLI).read_text())
        self.new = copy.deepcopy(self.old)
        self.commands = self.new["commands"]

    def option(self, command, name):
        return next(o for o in self.commands[command]["options"] if name in o["long"])

    def errors(self):
        return "\n".join(breaking_cli(self.old, self.new))

    def test_accepts_additions(self):
        self.commands["novo"] = self.commands["status"]
        self.commands["status"]["options"].append({"long": ["novo"], "min": 0, "max": 0})
        self.commands["status"]["positionals"].append({"min": 1, "max": 1})
        self.option("top", "ano")["long"].append("year")
        self.commands["watch"]["commands"]["notify"]["positionals"][0]["values"].append("daily")
        self.commands["compare"]["positionals"][0]["max"] = 20
        self.commands["market"]["positionals"][0].pop("required")
        self.assertEqual(self.errors(), "")

    def test_flags_removed_commands_and_options(self):
        del self.commands["market"]
        del self.commands["watch"]["commands"]["sync"]
        self.commands["top"]["options"].remove(self.option("top", "ano"))
        self.option("report", "output").pop("short")
        self.new["options"] = [o for o in self.new["options"] if "json" not in o["long"]]
        self.commands["analyze"]["positionals"].clear()
        self.assertEqual(self.errors().splitlines(), [
            "nifrs analyze, argumento 1, desapareceu", "nifrs market desapareceu", "nifrs perdeu --json",
            "nifrs report perdeu -o", "nifrs top perdeu --ano", "nifrs watch sync desapareceu"])

    def test_flags_narrower_arguments(self):
        self.option("top", "ano")["required"] = True
        self.option("top", "startup").update(min=1, max=1)
        self.option("serve", "port")["default"] = ["9090"]
        self.option("build", "igf-years").pop("delimiter")
        self.option("search", "pme")["values"].remove("false")
        self.option("search", "fonte")["values"] = ["prr"]
        self.commands["compare"]["positionals"][0]["max"] = 4
        self.commands["status"]["options"].append({"long": ["base"], "min": 1, "max": 1, "required": True})
        self.commands["doctor"]["positionals"].append({"min": 1, "max": 1, "required": True})
        next(o for o in self.new["options"] if "db" in o["long"]).pop("global")
        self.assertEqual(self.errors().splitlines(), [
            "nifrs --db deixou de servir para todos os comandos",
            "nifrs build --igf-years mudou o separador",
            "nifrs compare, argumento 1, mudou o número de valores",
            "nifrs doctor passou a exigir mais um argumento",
            "nifrs search --fonte restringiu os valores", "nifrs search --pme restringiu os valores",
            "nifrs serve --port mudou o valor por omissão", "nifrs status passou a exigir --base",
            "nifrs top --ano passou a ser obrigatório", "nifrs top --startup mudou o número de valores"])

    def test_renames_need_an_alias(self):
        self.commands["mercado"] = self.commands.pop("market")
        self.assertIn("nifrs market desapareceu", self.errors())
        self.commands["mercado"]["aliases"] = ["market"]
        self.assertEqual(self.errors(), "")
        self.assertIn("nifrs mercado desapareceu", breaking_cli(self.new, self.old))

    def test_option_can_become_global(self):
        self.new["options"].append({**self.option("doctor", "deep"), "global": True})
        self.commands["doctor"]["options"].clear()
        self.assertEqual(self.errors(), "")

    def test_hidden_options_and_commands_can_be_removed(self):
        for option in self.old["commands"]["top"]["options"]:
            option["hidden"] = True
        self.old["commands"]["market"]["hidden"] = True
        self.commands["top"]["options"].clear()
        del self.commands["market"]
        self.assertEqual(self.errors(), "")


if __name__ == "__main__":
    unittest.main()
