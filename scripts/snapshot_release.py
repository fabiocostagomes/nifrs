"""Publicação reversível dos dois anexos de uma GitHub Release com gh."""

import hashlib
import json
import os
import re
import time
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
    try:
        return subprocess.check_output(["gh", *args], stderr=subprocess.PIPE)
    except subprocess.CalledProcessError as error:
        print(error.stderr.decode(errors="replace").strip(), file=sys.stderr)
        raise


def transient(error):
    # Repetir apenas leituras e o envio para nomes temporários exclusivos.
    text = (error.stderr or b"").decode(errors="replace").lower()
    return bool(re.search(r"\bhttp (408|429|500|502|503|504)\b", text) or any(
        reason in text for reason in ("timeout", "timed out", "connection reset", "connection refused",
                                      "temporary failure", "unexpected eof", "broken pipe",
                                      "error connecting to", "network is unreachable")))


def read_remote(*args):
    for attempt in range(3):
        try:
            return gh(*args)
        except subprocess.CalledProcessError as error:
            if attempt == 2 or not transient(error):
                raise
            time.sleep(2**attempt)


def release(tag, allow_missing=False):
    url = f"{API}/tags/{quote(tag, safe='')}"
    try:
        return json.loads(read_remote("api", url))
    except subprocess.CalledProcessError as error:
        if allow_missing and json.loads(error.output or b"{}").get("status") in ("404", 404):
            return None
        raise


def save_record(path, data):
    tmp = path.with_suffix(".tmp")
    with tmp.open("w") as stream:
        json.dump(data, stream)
        stream.flush()
        os.fsync(stream.fileno())
    tmp.replace(path)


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
    content = read_remote("release", "download", tag, "-p", MANIFEST, "-O", "-")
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


def restore(tag, old, prefix, backup, staged, journal=None):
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
    if journal:
        journal.unlink()
    else:
        cleanup(a for n, a in assets(restored).items() if n in {prefix + k for k in NAMES})


def check_original(old, current):
    before, after = assets(old), assets(current)
    if (current["id"] != old["id"] or current["body"] != old["body"] or any(
            after.get(name, {}).get(key) != before[name][key]
            for name in NAMES for key in ("id", "digest", "state"))):
        raise RuntimeError("Outra execução alterou a publicação")


def upload(tag, old, folder, prefix, expected):
    for attempt in range(3):
        info = release(tag)
        check_original(old, info)
        remote = assets(info)
        missing = []
        for name in NAMES:
            key = prefix + name
            if key in remote:
                if remote[key]["state"] == "starter":
                    # O servidor criou o registo mas a ligação terminou sem conteúdo.
                    gh("api", f"{API}/assets/{remote[key]['id']}", "-X", "DELETE")
                else:
                    if remote[key]["state"] != "uploaded" or remote[key]["digest"] != "sha256:" + expected[name]:
                        raise RuntimeError(f"Anexo temporário inesperado ou SHA-256 incorreto em {key}")
                    continue
            path = folder / key
            if not path.exists():
                os.link(folder / name, path)
            elif not path.samefile(folder / name):
                raise RuntimeError(f"Ficheiro temporário inesperado em {path}")
            missing.append(path)
        if not missing:
            break
        try:
            gh("release", "upload", tag, *missing)
            break
        except subprocess.CalledProcessError as error:
            if attempt == 2 or not transient(error):
                raise
            time.sleep(2**attempt)
    info = release(tag)
    check_original(old, info)
    remote = assets(info)
    verify(remote, expected, prefix)
    return {prefix + name: remote[prefix + name] for name in NAMES}


def check_swap(old, current, staged, prefix, expected, notes):
    """Só tocar nos IDs guardados antes do primeiro PATCH, mesmo após perder uma resposta."""
    if current["id"] != old["id"] or current["body"] not in (old["body"], notes):
        raise RuntimeError("Publicação ou notas alteradas por outra execução")
    remote = assets(current)
    verify(staged, expected, prefix)
    for name in NAMES:
        original, candidate = assets(old)[name], staged[prefix + name]
        main = remote.get(name)
        backup = remote.get("previous-" + prefix + name)
        pending = remote.get(prefix + name)
        if not backup:
            original_file, candidate_file = main, pending
        else:
            if main and pending:
                raise RuntimeError("Anexo público em conflito com a publicação interrompida")
            original_file, candidate_file = backup, main or pending
        for item, saved in ((original_file, original), (candidate_file, candidate)):
            if (not item or item["id"] != saved["id"] or item["digest"] != saved["digest"]
                    or item["state"] != "uploaded"):
                raise RuntimeError(f"Anexo alheio ou incompleto durante a recuperação de {name}")
    return remote


@contextmanager
def publish(tag, old, folder, notes, expected, *, prefix=None, journal=None):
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

    prefix = prefix or "pending-" + uuid.uuid4().hex + "-"
    if not re.fullmatch(r"pending-[a-f0-9]{32}-", prefix):
        raise RuntimeError("Prefixo de recuperação inválido")
    backup = "previous-" + prefix
    record = json.loads(journal.read_text()) if journal and journal.is_file() else {}
    if record.get("installed"):
        # A instalação terminou, mas uma interrupção pode ter deixado cópias de segurança.
        current = release(tag)
        remote = assets(current)
        verify(remote, expected)
        if (current["id"] != old["id"] or current["body"] != notes.read_text() or any(
                remote[n]["id"] != record["staged"][prefix + n]["id"] for n in NAMES)):
            raise RuntimeError("A publicação mudou após a instalação")
        yield
        cleanup(remote[backup + n] for n in NAMES
                if remote.get(backup + n, {}).get("id") == assets(old)[n]["id"])
        return

    if record:
        staged = record["staged"]
    else:
        try:
            staged = upload(tag, old, folder, prefix, expected)
        except BaseException:
            if not journal:
                cleanup(a for n, a in assets(release(tag)).items() if n in {prefix + k for k in NAMES})
            raise
        if journal:
            save_record(journal, {"staged": staged})
    remote = check_swap(old, release(tag), staged, prefix, expected, notes.read_text())
    try:
        for name in NAMES:
            if backup + name not in remote:
                rename(remote[name], backup + name)
            if prefix + name in remote:
                rename(staged[prefix + name], name)
        current = release(tag)
        verify(assets(current), expected)
        check_swap(old, current, staged, prefix, expected, notes.read_text())
        if current["body"] != notes.read_text():
            gh("release", "edit", tag, "--notes-file", notes)
            current = release(tag)
        if (current["id"] != old["id"] or current["body"] != notes.read_text() or any(
                assets(current).get(n, {}).get("id") != staged[prefix + n]["id"] for n in NAMES)):
            raise RuntimeError("Não foi possível confirmar os anexos e as notas publicados")
        verify(assets(current), expected)
        yield  # Conservar as duas cópias até à instalação local.
        if journal:
            save_record(journal, {"staged": staged, "installed": True})
    except BaseException as error:
        try:
            check_swap(old, release(tag), staged, prefix, expected, notes.read_text())
            restore(tag, old, prefix, backup, staged, journal)
        except Exception as rollback:
            raise RuntimeError(
                f"Falha na publicação ({error}) e na reposição ({rollback}). "
                f"Preservados os anexos de recuperação com prefixo {backup}"
            ) from error
        raise
    cleanup(assets(old)[name] for name in NAMES)
