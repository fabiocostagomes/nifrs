import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


class TestPackagedSite(unittest.TestCase):
    def test_crate_links_every_local_file_of_the_web_page(self):
        # No repositório, build.rs lê site/ diretamente. No pacote do crates.io só
        # existem os ficheiros ligados em crates/nifrs-cli/site.
        site, crate = ROOT / "site", ROOT / "crates/nifrs-cli/site"
        html = (site / "index.html").read_text()
        files = re.findall(r'<(?:script src|link rel="stylesheet" href)="([^":]+)"', html)
        self.assertIn("js/operations.js", files)
        for name in ["index.html", *files]:
            with self.subTest(name):
                self.assertTrue((crate / name).is_file(), "Falta a ligação em crates/nifrs-cli/site")
                self.assertEqual((crate / name).read_bytes(), (site / name).read_bytes())


if __name__ == "__main__":
    unittest.main()
