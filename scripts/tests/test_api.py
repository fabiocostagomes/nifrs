import json
import re
import unittest
from pathlib import Path


class OpenApiTest(unittest.TestCase):
    def test_routes_parameters_and_schema_references(self):
        src = Path(__file__).resolve().parents[2] / "crates/nifrs-cli/src"
        spec = json.loads((src / "openapi.json").read_text())
        paths = spec["paths"]
        routes = re.findall(r'\.route\(\s*"(/(?:api/v1/[^"]+|health))"', (src / "serve.rs").read_text())
        self.assertEqual(set(routes), set(paths))
        self.assertEqual(len({entry["get"]["operationId"] for entry in paths.values()}), len(paths))
        for path, entry in paths.items():
            params = [spec["components"]["parameters"][p["$ref"].split("/")[-1]]
                      for p in entry["get"]["parameters"]]
            self.assertEqual({p["name"] for p in params if p["in"] == "path" and p["required"]},
                             set(re.findall(r"{(\w+)}", path)))
        for ref in re.findall(r'"\$ref": "(#[^"]+)"', json.dumps(spec)):
            part = spec
            for key in ref.split("/")[1:]:
                part = part[key]
            self.assertTrue(part)
