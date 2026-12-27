"""Publicação reversível dos dois anexos de uma GitHub Release com gh."""

import hashlib
import json
import os
import subprocess
import sys
import uuid
from contextlib import contextmanager
from urllib.parse import quote

BUNDLE = "nifrs.sqlite.zst"
MANIFEST = "manifest.json"
NAMES = (BUNDLE, MANIFEST)  # O manifesto anuncia a base já instalada.
API = "repos/{owner}/{repo}/releases"


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def gh(*args):
    return subprocess.check_output(["gh", *args])


def release(tag, allow_missing=False):
    url = f"{API}/tags/{quote(tag, safe='')}"
    result = subprocess.run(["gh", "api", url], stdout=subprocess.PIPE)
    if result.returncode:
        # Só um 404 explícito permite criar uma publicação. Erros de rede,
        # permissões e limites da API nunca são tratados como primeira execução.
        if allow_missing and json.loads(result.stdout or b"{}").get("status") in ("404", 404):
            return None
        result.check_returncode()
    return json.loads(result.stdout)


def assets(info):
    return {a["name"]: a for a in info["assets"]}


def verify(remote, expected, prefix=""):
    for name in NAMES:
        entry = remote.get(prefix + name, {})
        if entry.get("state") != "uploaded" or entry.get("digest") != "sha256:" + expected[name]:
            raise RuntimeError(f"Anexo ausente ou SHA-256 incorreto no GitHub: {prefix}{name}")


def previous_manifest(tag, info, dest):
    if info is None:
        return None
    content = gh("release", "download", tag, "-p", MANIFEST, "-O", "-")
    previous = json.loads(content)
    if previous["bundle_file"] != BUNDLE:
        raise RuntimeError("Nome de pacote inesperado no manifesto anterior")
    verify(assets(info), {MANIFEST: hashlib.sha256(content).hexdigest(),
                          BUNDLE: previous["zst_sha256"]})
    dest.write_bytes(content)
    return previous


def rename(asset, name):
    changed = json.loads(gh("api", f"{API}/assets/{asset['id']}", "-X", "PATCH", "-f", f"name={name}"))
    if changed["name"] != name or changed["digest"] != asset["digest"]:
        raise RuntimeError(f"Falha ao confirmar o anexo {name}")


def cleanup(entries):
    for entry in entries:
        try:
            gh("api", f"{API}/assets/{entry['id']}", "-X", "DELETE")
        except subprocess.CalledProcessError:
            print(f"Aviso: não foi possível limpar o anexo {entry['id']}", file=sys.stderr)


def restore(tag, old, prefix, backup, staged):
    # Consultar IDs reais também cobre um PATCH aplicado cuja resposta se perdeu.
    current = assets(release(tag))
    for name in NAMES:
        original = assets(old)[name]
        if current.get(backup + name, {}).get("id") != original["id"]:
            continue
        if name in current:
            if current[name]["id"] != staged[prefix + name]["id"]:
                raise RuntimeError(f"O anexo {name} mudou noutra execução")
            rename(current[name], prefix + name)
        rename(original, name)
    restored = release(tag)
    for name in NAMES:
        if assets(restored)[name]["id"] != assets(old)[name]["id"]:
            raise RuntimeError(f"Falha ao restaurar {name}")
    if restored["body"] != old["body"]:
        gh("release", "edit", tag, "--notes", old["body"] or "")
    cleanup(a for n, a in assets(restored).items() if n.startswith(prefix))


@contextmanager
def publish(tag, old, folder, notes, expected):
    if old is None:
        # Na primeira publicação, validar o rascunho antes de o tornar público.
        gh("release", "create", tag, "--draft", "--title", f"Dados Abertos Portugal ({tag})",
           "--notes-file", notes, *(folder / name for name in NAMES))
        draft = json.loads(gh("release", "view", tag, "--json", "databaseId,isDraft"))
        info = json.loads(gh("api", f"{API}/{draft['databaseId']}"))
        if not info["draft"]:
            raise RuntimeError("Esperava-se uma publicação em rascunho")
        verify(assets(info), expected)
        yield
        gh("release", "edit", tag, "--draft=false", "--latest=false")
        return

    prefix = "pending-" + uuid.uuid4().hex + "-"
    backup = "previous-" + prefix
    paths = []
    for name in NAMES:
        path = folder / (prefix + name)
        os.link(folder / name, path)
        paths.append(path)
    try:
        gh("release", "upload", tag, *paths)
        staged = release(tag)
        remote = assets(staged)
        verify(remote, expected, prefix)
        if staged["id"] != old["id"] or staged["body"] != old["body"] or any(
            remote[name]["id"] != assets(old)[name]["id"] for name in NAMES
        ):
            raise RuntimeError("Outra execução alterou a publicação")
    except BaseException:
        cleanup(a for n, a in assets(release(tag)).items() if n.startswith(prefix))
        raise

    try:
        for name in NAMES:
            rename(remote[name], backup + name)
            rename(remote[prefix + name], name)
        verify(assets(release(tag)), expected)
        gh("release", "edit", tag, "--notes-file", notes)
        yield  # Conservar as duas cópias até à instalação local.
    except BaseException as error:
        try:
            restore(tag, old, prefix, backup, remote)
        except Exception as rollback:
            raise RuntimeError(
                f"Falha na publicação ({error}) e na reposição ({rollback}). "
                f"Preservados os anexos de recuperação com prefixo {backup}"
            ) from error
        raise
    cleanup(remote[name] for name in NAMES)
