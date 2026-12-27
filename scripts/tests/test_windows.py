import json
import tempfile
import unittest
from pathlib import Path

from windows_manifests import generate


class WindowsTest(unittest.TestCase):
    def test_archive_root_and_sha(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            sha = "ae" * 32
            generate("v0.12.0", sha, folder)
            manifest = json.loads((folder / "nifrs.json").read_text())
            arch = manifest["architecture"]["64bit"]
            self.assertEqual(arch["hash"], sha)
            self.assertEqual(arch["extract_dir"], "nifrs-v0.12.0-x86_64-pc-windows-msvc")
            self.assertTrue(arch["url"].endswith("/v0.12.0/" + arch["extract_dir"] + ".zip"))
            yaml = (folder / "FabioCostaGomes.nifrs.yaml").read_text()
            self.assertIn(arch["url"], yaml)
            self.assertIn(sha.upper(), yaml)
            self.assertIn(arch["extract_dir"] + "\\nifrs.exe", yaml)
            for tag, digest in [("latest", sha), ("v0.12.0", "z" * 64), ("v0.12.0", sha[:-1])]:
                with self.assertRaises(ValueError):
                    generate(tag, digest, folder)
