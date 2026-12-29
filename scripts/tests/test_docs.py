"""Verifica as ligações e os exemplos Bash da documentação, sem acesso à rede."""

import re
import subprocess
import tempfile
import unittest
from pathlib import Path
from urllib.parse import unquote, urlsplit


ROOT = Path(__file__).resolve().parents[2]
BLOB = "https://github.com/fabiocostagomes/nifrs/blob/main/"


def markdown_lines(path, errors):
    """Ignora blocos de código e verifica cada exemplo Bash isoladamente."""
    lines = enumerate(path.read_text(encoding="utf-8").splitlines(), 1)
    list_indents = [0]
    for number, line in lines:
        if line.strip():
            spaces = len(line) - len(line.lstrip(" "))
            while list_indents[-1] > spaces:
                list_indents.pop()
            item = re.match(r" *(?:[-+*]|\d+[.)]) +", line)
            if item:
                list_indents.append(item.end())
        fence = re.match(r"^( *)(`{3,}|~{3,})\s*(\S*)", line)
        base = list_indents[-1]
        if not fence or len(fence[1]) > base + 3:
            yield number, line
            continue

        indent, marker, language = fence.groups()
        # Uma cerca mais recuada pode ser texto literal dentro de um heredoc.
        closing = re.compile(rf"{' ' * base} {{0,3}}{marker}+\s*")
        body = []
        for _, code in lines:
            if closing.fullmatch(code):
                break
            body.append(code.removeprefix(indent))
        else:
            errors.append(f"{path}:{number}: bloco de código por fechar")

        if language.lower() == "bash":
            result = subprocess.run(
                ["bash", "--noprofile", "--norc", "-n"], input="\n".join(body) + "\n",
                text=True, capture_output=True, env={},
            )
            if result.returncode:
                errors.append(f"{path}:{number}: Bash: {result.stderr.strip()}")


def destinations(line):
    """Separa os destinos Markdown dos títulos opcionais e dos delimitadores."""
    yield from re.findall(r"""(?:href|src)=["']([^"']+)["']""", line)
    for start in re.finditer(r"\]\(\s*", line):
        target = line[start.end():]
        if target.startswith("<"):
            yield target[1:].partition(">")[0]
            continue
        depth = 0
        for i, char in enumerate(target):
            if char.isspace() or (char == ")" and depth == 0):
                yield target[:i]
                break
            if char == "(":
                depth += 1
            elif char == ")":
                depth -= 1


def check_docs(root):
    root = root.resolve()
    errors = []
    headings = {}
    links = []
    for path in [*root.glob("*.md"), *(root / "docs").rglob("*.md")]:
        anchors = headings[path] = set()
        for number, line in markdown_lines(path, errors):
            title = re.match(r"^ {0,3}#{1,6}\s+(.+)", line)
            if title:
                label = re.sub(r"\s+#+\s*$", "", title[1])
                slug = re.sub(r"[^\w -]", "", label.strip().lower()).replace(" ", "-")
                anchor = slug
                index = 1
                while anchor in anchors:
                    anchor = f"{slug}-{index}"
                    index += 1
                anchors.add(anchor)
            prose = re.sub(r"`[^`]*`", "", line)
            for url in destinations(prose):
                links.append((path, number, url))

    for path, number, url in links:
        link = urlsplit(url.removeprefix(BLOB))
        if link.scheme or link.netloc:
            continue
        base = root if url.startswith((BLOB, "/")) else path.parent
        target = (base / unquote(link.path).lstrip("/")).resolve() if link.path else path
        if not target.is_relative_to(root) or not target.exists():
            errors.append(f"{path}:{number}: caminho inexistente: {url}")
        elif link.fragment and target.suffix == ".md":
            if unquote(link.fragment) not in headings.get(target, ()):
                errors.append(f"{path}:{number}: secção inexistente: {url}")
    return errors


class DocumentationTests(unittest.TestCase):
    def test_repository(self):
        errors = check_docs(ROOT)
        self.assertFalse(errors, "\n".join(errors))

    def test_markdown_destinations_and_closing_hashes(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            (root / "guia (v1).md").touch()
            (root / "guia(v2).md").touch()
            (root / "README.md").write_text(
                "# Exemplo ##  \n[secção](#exemplo)\n"
                "[guia](<guia (v1).md>) e [versão](guia(v2).md)\n"
                "[erro](falta(v3).md)\n", encoding="utf-8",
            )
            errors = check_docs(root)
            self.assertEqual([e.split(": ")[-1] for e in errors], ["falta(v3).md"])

    def test_fence_indent_relative_to_list_item(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            (root / "README.md").write_text(
                "- Exemplo\n\n  ```bash\n  echo ok\n     ```\n"
                "  1. Outro\n\n     ~~~bash\n     echo ok\n        ~~~\n",
                encoding="utf-8",
            )
            self.assertEqual(check_docs(root), [])

    def test_paths_and_headings(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            folder = root / "docs/propostas"
            folder.mkdir(parents=True)
            (root / "README.md").write_text(
                "# Versões\n[local](#versões)\n[erro](docs/falta.md)\n"
                f"[secção]({BLOB}docs/propostas/guia.md#falta)\n"
                f"[ficheiro]({BLOB}ausente.md)\n", encoding="utf-8",
            )
            (folder / "guia.md").write_text(
                "[início](../../README.md#vers%C3%B5es)\n[erro](#falta)\n"
                f"[versões]({BLOB}README.md#versões)\n"
                "```text\n# Falta\n[exemplo](ignorar.md)\n```\n", encoding="utf-8",
            )
            errors = check_docs(root)
            self.assertCountEqual([e.split(": ")[-1] for e in errors], [
                "docs/falta.md", BLOB + "docs/propostas/guia.md#falta", BLOB + "ausente.md", "#falta",
            ])

    def test_bash_syntax_without_execution(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            marker = root / "executado"
            (root / "README.md").write_text(
                f'```bash\ntouch "{marker}"\n```\n'
                "- Instalação\n  - Exemplo\n\n    ```bash\n    # [ignorar](ignorar.md)\n"
                "    cargo install nifrs-cli --root <pasta-temporária>\n    ```\n"
                "```bash\ncat <<'EOF'\n    ```\n[ignorar](ignorar.md)\nEOF\n```\n",
                encoding="utf-8",
            )
            errors = check_docs(root)
            self.assertFalse(marker.exists())
            self.assertEqual(len(errors), 1)
            self.assertIn("README.md:7: Bash", errors[0])
