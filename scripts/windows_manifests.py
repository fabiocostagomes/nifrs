"""Gera os manifestos locais a partir do SHA-256 do ZIP oficial para Windows."""
import json
from pathlib import Path
import re
import sys


def generate(tag, sha, folder):
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", tag) or not re.fullmatch("[0-9a-f]{64}", sha):
        raise ValueError("É necessário indicar uma versão estável e o SHA-256 do ZIP para Windows.")
    version = tag[1:]
    stage = f"nifrs-{tag}-x86_64-pc-windows-msvc"
    home = "https://github.com/fabiocostagomes/nifrs"
    url = f"{home}/releases/download/{tag}/{stage}.zip"
    description = "Consulta offline de dados abertos oficiais de Portugal por NIF."
    scoop = {
        "version": version,
        "description": description,
        "homepage": home,
        "license": "MIT OR Apache-2.0",
        "architecture": {
            "64bit": {"url": url, "hash": sha, "extract_dir": stage},
        },
        "bin": "nifrs.exe",
    }
    winget = f"""# yaml-language-server: $schema=https://aka.ms/winget-manifest.singleton.1.10.0.schema.json
PackageIdentifier: FabioCostaGomes.nifrs
PackageVersion: '{version}'
PackageLocale: pt-PT
Publisher: Fábio Gomes
PackageName: nifrs
PackageUrl: {home}
License: MIT OR Apache-2.0
ShortDescription: {description}
InstallerType: zip
NestedInstallerType: portable
NestedInstallerFiles:
  - RelativeFilePath: '{stage}\\nifrs.exe'
    PortableCommandAlias: nifrs
Installers:
  - Architecture: x64
    InstallerUrl: {url}
    InstallerSha256: '{sha.upper()}'
ManifestType: singleton
ManifestVersion: 1.10.0
"""
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "nifrs.json").write_text(json.dumps(scoop, ensure_ascii=False, indent=4) + "\n",
                                       encoding="utf-8")
    (folder / "FabioCostaGomes.nifrs.yaml").write_text(winget, encoding="utf-8")


if __name__ == "__main__":
    generate(sys.argv[1], sys.argv[2], Path(sys.argv[3]))
