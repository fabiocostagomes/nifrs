import copy
import io
import json
import os
import tempfile
import unittest
import zipfile
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

import refresh_indicators as public
from import_indicators import contracts
from publish_snapshot import check_coverage, check_diagnosis


NIF = "506811913"
GRAPH = "http://data.europa.eu/a4g/resource/2025/00123456_2025"
SUPPLIER = dict(nif="PT" + NIF, graph=GRAPH, country="FRA", supplier_country="PRT",
                contract="http://data.europa.eu/a4g/resource/id_12345678-1234-1234-1234-123456789abc_SettledContract_CON-01")
NOTICE = dict(g=GRAPH, number="00123456-2025", date="2025-02-01", rights="",
              type="http://data.europa.eu/a4g/ontology#ResultNotice")


class PublicIndicators(unittest.TestCase):
    def test_acss_series_and_completeness(self):
        meta = dict(publisher="ACSS", records_count=3, modified="2026-03-05T00:00:00Z")
        data = (f"data;nif;area_mcdt;atos_aceites;requisicoes_aceites\n"
                f"2026-01;{NIF};RADIOLOGIA;1;2\n2026-02;{NIF};RADIOLOGIA;3;4\n"
                "2026-02;123456789;RADIOLOGIA;5;6\n").encode()
        edition = public.acss(data, meta)
        self.assertEqual(edition["period"], "2026-01/2026-02")
        self.assertEqual(edition["values"], {NIF: [dict(ano="2026", area="RADIOLOGIA", atos=4, requisicoes=6)]})
        for raw, metadata in [(data, dict(meta, records_count=4)), (data, dict(meta, license="alterada")),
                              (data.replace(b"2026-02", b"2026-03"), meta), (data.replace(b";1;", b";-1;"), meta)]:
            with self.assertRaises(ValueError):
                public.acss(raw, metadata)

    def test_cordis_deduplication_and_field_selection(self):
        def read(role):
            stream = io.BytesIO()
            info = zipfile.ZipInfo("organization.csv", (2026, 11, 27, 0, 0, 0))
            with zipfile.ZipFile(stream, "w") as archive:
                archive.writestr(info, "country;vatNumber;projectID;role;name;projectAcronym\n"
                                 + f"PT;PT{NIF};101012345;{role};contacto;designação\n" * 2
                                 + f"ES;PT{NIF};101012341;participant;x;y\n"
                                 + "PT;123456789;101012342;participant;x;y\n")
            return public.cordis(stream.getvalue())

        edition = read("participant")
        self.assertEqual(edition["date"], "2026-11-27")
        self.assertEqual(edition["rows"], 3)
        self.assertEqual(edition["values"], {NIF: [dict(projeto="101012345", papel="participant")]})
        with self.assertRaises(ValueError):
            read("unknown")

    def test_ted_publications_and_exclusions(self):
        other = GRAPH.replace("123456", "123457")
        rows = [SUPPLIER, dict(SUPPLIER, graph=other), dict(SUPPLIER, nif="123456789")]
        for exclusion in (dict(rights="reserva"), dict(type=NOTICE["type"].replace("Result", "ContractModification"))):
            def fetch(query):
                self.assertIn(f"<{other}>", query)
                return [NOTICE, dict(NOTICE, g=other, number="00123457-2025", **exclusion)]

            edition = public.ted(rows, fetch)
            self.assertEqual(edition["values"], {NIF: [dict(anuncio=NOTICE["number"], data=NOTICE["date"],
                                                           pais_comprador="FRA", contrato="CON-01")]})
            self.assertEqual(edition["sha256"], public.ted(rows[::-1], fetch)["sha256"])
        with self.assertRaises(ValueError):
            public.ted(rows, lambda _: [NOTICE])
        for row in [dict(SUPPLIER, graph="http://example.org/"), dict(SUPPLIER, country="PRT"),
                    dict(SUPPLIER, supplier_country="ESP"), dict(SUPPLIER, contract="outro")]:
            with self.assertRaises(ValueError):
                public.ted([row], lambda _: [NOTICE])
        for notice in [dict(NOTICE, number="outro"), dict(NOTICE, rights="reserva")]:
            with self.assertRaises(ValueError):
                public.ted([SUPPLIER], lambda _: [notice])

    def test_truncated_ted_response(self):
        csv = "nif,country,contract\n" + f"PT{NIF},ESP,CON-1\n" * 10000
        with patch.object(public, "get", return_value=csv.encode()), self.assertRaises(ValueError):
            public.sparql("query")
        with self.assertRaises(ValueError):
            contracts(io.StringIO(csv))

    def test_catalogue_checks_rights_and_origin(self):
        item = {"download_url": [public.ACSS], "license": {"id": public.CC_BY}}
        for changes in (dict(rights="reserva"), dict(license={"id": "outra"}), dict(download_url=["outro"])):
            result = json.dumps({"result": {"distributions": [dict(item, **changes)]}})
            with patch.object(public, "get", return_value=result), self.assertRaises(ValueError):
                public.distribution("sns", public.ACSS, public.CC_BY)

    def test_atomic_editions_and_stable_date(self):
        initial = {s: dict(sha256="b" * 64, period="2025", date="2026-01-02", rows=2,
                           values={NIF: [{}], "508085888": [{}]}) for s in ("acss", "cordis", "ted")}
        with tempfile.TemporaryDirectory() as folder, redirect_stdout(io.StringIO()):
            target = Path(folder) / public.FILE
            public.save(target.parent, initial)
            before = target.read_bytes()
            unchanged = copy.deepcopy(initial)
            unchanged["ted"]["date"] = "2026-01-03"
            public.save(target.parent, unchanged)
            self.assertEqual(before, target.read_bytes())
            with self.assertRaises(ValueError):
                public.save(target.parent, {"acss": initial["acss"]})
            for changes in (dict(date="2025-12-01"), dict(values={NIF: [{}]}), dict(values={NIF: []})):
                invalid = copy.deepcopy(initial)
                invalid["ted"]["sha256"] = "c" * 64
                invalid["cordis"].update(changes)
                with self.assertRaises(ValueError):
                    public.save(target.parent, invalid)
                self.assertEqual(before, target.read_bytes())

    @patch.dict(os.environ, ALLOW_COVERAGE_LOSS="false")
    @patch("publish_snapshot.warn")
    def test_coverage_loss_by_source(self, warn):
        previous = dict(total_entities=100, sources=[dict(fonte="ted", rows_total=100, rows_kept=100)],
                        indicator_coverage=[dict(source="ted", eligible_entities=100, matched_entities=100)])
        for field in ("eligible_entities", "matched_entities"):
            candidate = copy.deepcopy(previous)
            candidate["indicator_coverage"][0][field] = 90
            check_coverage(previous, candidate)
            candidate["indicator_coverage"][0][field] = 89
            with self.assertRaises(RuntimeError):
                check_coverage(previous, candidate)
            self.assertIn(field, warn.call_args.args[0])

    @patch("publish_snapshot.subprocess.check_output")
    def test_refuse_inconsistent_manifest_before_publication(self, command):
        manifest = dict(total_entities=100, schema_version=11, sources=[dict(fonte="ted")],
                        indicator_coverage=[dict(source="ted", matched_entities=20)])
        command.return_value = json.dumps(dict(ok=True, total_entities=100, sources=1, schema_version=11,
                                               variant="custom", indicator_coverage=[dict(source="ted", matched_entities=19)]))
        with self.assertRaisesRegex(RuntimeError, "diagnóstico"):
            check_diagnosis("data-latest", Path("test.sqlite"), manifest)
