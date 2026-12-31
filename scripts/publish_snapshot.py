"""Constrói e valida o snapshot num diretório temporário antes da publicação."""

import datetime as dt
import fcntl
import hashlib
import json
import os
import re
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import uuid
from contextlib import ExitStack, closing, contextmanager
from email.utils import parsedate_to_datetime
from pathlib import Path

from refresh_indicators import refresh
from snapshot_release import BUNDLE, MANIFEST, assets, previous_manifest, publish, release, save_record, sha256, verify

BIN = "target/release/nifrs"
MAX_BAD_NAMES = 100
YEARS = ("BASE", "IGF", "BF", "EU_FTS", "CONSIGNACAO")


def enabled(key):
    return os.getenv(key, "false").lower() == "true"


def warn(message):
    prefix = "::warning::" if os.getenv("GITHUB_ACTIONS") else "Aviso: "
    print(prefix + message, file=sys.stderr, flush=True)


def check_freshness(sources, today):
    # Não classificar todo o arquivo histórico como desatualizado.
    annual = {}
    for source in sources:
        name = source["fonte"]
        family, _, suffix = name.rpartition("_")
        if suffix.isdigit() and len(suffix) == 4:
            annual[family] = max(annual.get(family, 0), int(suffix))
            if not (family.startswith("base_") and int(suffix) == today.year):
                continue
        if name in ("acss", "cordis", "ted") or name.startswith(("base_", "prr_", "pt2030_", "gleif_lei")):
            limit = 90
        elif name.startswith(("ine_", "bpstat_", "dgal_", "startup", "gleif_elf")):
            limit = 450
        else:
            continue
        stamp = source.get("last_modified") or ""
        try:
            updated = dt.date.fromisoformat(stamp[:10])
        except ValueError:
            try:
                updated = parsedate_to_datetime(stamp).date()
            except (TypeError, ValueError):
                warn(f"{name} sem data de atualização válida")
                continue
        age = (today - updated).days
        if age > limit:
            warn(f"{name} sem atualização há {age} dias (última edição {updated})")
    for family, year in annual.items():
        # Dar tempo para o primeiro ficheiro anual aparecer no catálogo.
        grace = 90 if family.startswith("base_") else 365
        if (today - dt.date(year, 12, 31)).days > grace:
            warn(f"{family} sem edição posterior a {year}")


def check_coverage(previous, candidate):
    current = {s["fonte"]: s for s in candidate["sources"]}
    if not current or len(current) != len(candidate["sources"]) or not candidate["total_entities"]:
        raise RuntimeError("Base vazia ou recursos duplicados")
    if not previous:
        return
    problems = []
    for old in previous["sources"]:
        name = old["fonte"]
        if name not in current:
            problems.append(f"Recurso em falta: {name}")
            continue
        # A cada edição do plano muda o período de previsão. A contagem pode
        # baixar mesmo quando todas as linhas do novo Excel foram importadas.
        new = current[name]
        renewed_plan = (name == "pt2030_plano" and old.get("last_modified")
                        and (new.get("last_modified") or "") > old["last_modified"]
                        and new["rows_total"] == new["rows_kept"] > 0)
        for field in ("rows_total", "rows_kept"):
            before, after = old[field], new[field]
            if after < before:
                warn(f"{name} perdeu registos em {field} ({before} → {after})")
                if after * 10 < before * 9 and not renewed_plan:
                    problems.append(f"{name} perdeu mais de 10% em {field}")
    coverage = {item["source"]: item for item in candidate.get("indicator_coverage", [])}
    for old in previous.get("indicator_coverage", []):
        name = old["source"]
        after = coverage.get(name, {})
        for key in ("eligible_entities", "matched_entities"):
            if after.get(key, 0) * 10 < old[key] * 9:
                problems.append(f"{name} perdeu mais de 10% em {key}")
    before, after = previous["total_entities"], candidate["total_entities"]
    if after < before:
        warn(f"Menos entidades na base ({before} → {after})")
        if after * 10 < before * 9:
            problems.append("Perda superior a 10% das entidades")
    if problems:
        for problem in problems:
            warn(problem)
        if not enabled("ALLOW_COVERAGE_LOSS"):
            raise RuntimeError("Publicação suspensa por perda de cobertura")


def encoded(name):
    """Reconhece entidades HTML e acentos UTF-8 lidos como Windows-1252."""
    if re.search(r"&(#\d+|#[xX][0-9a-fA-F]+|amp|quot|apos|lt|gt|nbsp);", name):
        return True
    try:
        return name.encode("cp1252").decode("utf-8") != name
    except UnicodeError:
        return False


def check_names(conn):
    rows = conn.execute("SELECT nif,nome_principal FROM entidades WHERE nome_principal LIKE '%&%;%' "
                        "OR nome_principal GLOB '*[ÃÂâ]*'")
    bad = [f"{nif} {name}" for nif, name in rows if encoded(name)]
    if not bad:
        return
    warn(f"{len(bad)} nomes principais com texto mal codificado, por exemplo {'; '.join(bad[:3])}")
    if len(bad) > MAX_BAD_NAMES and not enabled("ALLOW_BAD_NAMES"):
        raise RuntimeError("Publicação suspensa por nomes mal codificados")


def validate(db, folder, candidate):
    if candidate["bundle_file"] != BUNDLE:
        raise RuntimeError("Nome do pacote inesperado")
    for kind, path in (("sqlite", db), ("zst", folder / BUNDLE)):
        if (path.stat().st_size != candidate[kind + "_size_bytes"]
                or sha256(path) != candidate[kind + "_sha256"]):
            raise RuntimeError(f"Tamanho ou SHA-256 incorreto em {path}")
    with closing(sqlite3.connect(db.resolve().as_uri() + "?mode=ro", uri=True)) as conn:
        meta = dict(conn.execute("SELECT key,value FROM meta"))
        if (conn.execute("PRAGMA quick_check").fetchall() != [("ok",)]
                or int(meta["schema_version"]) != candidate["schema_version"]
                or meta["inputs_sha256"] != candidate["inputs_sha256"]
                or meta["base_resumo_ready"] != "1"):
            raise RuntimeError("Integridade ou metadados SQLite inválidos")
        for table in ("entidades", "entidades_fts"):
            count = conn.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0]
            if count != candidate["total_entities"]:
                raise RuntimeError(f"Contagem inválida em {table}")
        check_names(conn)
    return {MANIFEST: sha256(folder / MANIFEST), BUNDLE: candidate["zst_sha256"]}


def build_args(tag, cache, db, folder, baseline):
    args = [BIN, "build", "--from-source", "--json", "--cache-dir", cache,
            "--output", db, "--bundle-dir", folder]
    if tag == "data-full":
        args.append("--full")
    for key in YEARS:
        value = os.getenv(key + "_YEARS")
        if value:
            args.extend(["--" + key.lower().replace("_", "-") + "-years", value])
    if enabled("ONLY_EXPLICIT"):
        args.append("--only-explicit-licenses")
    if baseline.is_file() and not enabled("FORCE_UPLOAD"):
        args.extend(["--if-changed-from", baseline])
    return args


def install_dir(dest, transaction):
    key = hashlib.sha256(os.fsencode(dest.name)).hexdigest()[:16]
    return dest.parent / f".nifrs-install-{transaction}{key}"


@contextmanager
def install(source, dest, copy=False, transaction=None, already_installed=False):
    """Manter a cópia anterior à primeira tentativa, mesmo depois de uma interrupção."""
    dest.parent.mkdir(parents=True, exist_ok=True)
    tmp = install_dir(dest, transaction or uuid.uuid4().hex)
    tmp.mkdir(mode=0o700, exist_ok=True)
    if tmp.is_symlink():
        raise RuntimeError(f"Pasta de instalação inesperada em {tmp}")
    previous, pending, absent = tmp / "previous", tmp / "pending", tmp / "absent"
    if not previous.exists() and not absent.exists():
        if dest.exists():
            os.link(dest, previous)
        else:
            absent.touch()
    keep_backup = False
    try:
        if not already_installed:
            pending.unlink(missing_ok=True)
            if copy or source.stat().st_dev != tmp.stat().st_dev:
                shutil.copyfile(source, pending)
            else:
                os.link(source, pending)
            pending.replace(dest)
        yield
    except BaseException:
        if previous.exists():
            keep_backup = True
            previous.replace(dest)
            keep_backup = False
        else:
            dest.unlink(missing_ok=True)
        raise
    finally:
        if keep_backup:
            warn(f"Falha na reposição de {dest}. Cópia preservada em {previous}")
        else:
            shutil.rmtree(tmp, ignore_errors=True)


def variant(sources):
    """Reconhece também as bases publicadas antes de existir o modo --full."""
    starts = []
    for prefix in ("base_contratos_", "at_beneficios_fiscais_", "eu_fts_"):
        years = [name[len(prefix):] for name in sources if name.startswith(prefix)]
        starts.append(min(years, default=None))
    return {("2024", "2019", "2019"): "data-latest",
            ("2012", "2015", "2007"): "data-full"}.get(tuple(starts))


def sync_local(stack, db, manifest, tag, transaction=None):
    if not enabled("SYNC_LOCAL_DB"):
        return
    home = Path(os.getenv("XDG_DATA_HOME") or Path.home() / ".local/share")
    dest = home / "nifrs/nifrs.sqlite"
    incoming = {item["fonte"] for item in manifest["sources"]}
    if variant(incoming) != tag:
        warn("Seleção de anos personalizada. Mantida a base de consulta.")
        return
    dest.parent.mkdir(parents=True, exist_ok=True)
    # Mesmo bloqueio que update_lock_path em bundle.rs. A decisão e a troca
    # permanecem protegidas até ao fim da instalação ou da sua reversão.
    key = hashlib.sha256(os.fsencode(dest.name)).hexdigest()[:16]
    lock = stack.enter_context((dest.parent / f".nifrs-upd-{key}.lock").open("a"))
    fcntl.flock(lock, fcntl.LOCK_EX)
    if dest.is_symlink() or (dest.exists() and not dest.is_file()):
        warn("Destino personalizado. Mantida a base de consulta.")
        return
    if dest.exists():
        try:
            with closing(sqlite3.connect(dest.resolve().as_uri() + "?mode=ro", uri=True)) as conn:
                installed = {row[0] for row in conn.execute("SELECT fonte FROM fontes_sync")}
        except sqlite3.Error as error:
            warn(f"Base local preservada. Não foi possível identificar a variante ({error})")
            return
        if variant(installed) != tag or not installed <= incoming:
            print(f"{tag}: preservada a seleção de fontes da base local.")
            return
        if sha256(dest) == manifest["sqlite_sha256"]:
            if transaction and install_dir(dest, transaction).is_dir():
                stack.enter_context(install(db, dest, transaction=transaction, already_installed=True))
            # Mesmo sem nova edição, pode haver um resumo semanal pendente.
            return dest
    elif tag != "data-latest":
        return
    if not db.is_file() or sha256(db) != manifest["sqlite_sha256"]:
        raise RuntimeError("Não foi possível verificar a base local para sincronização")
    stack.enter_context(install(db, dest, copy=True, transaction=transaction))
    # Ainda dentro do ExitStack, com a cópia anterior e o bloqueio disponíveis.
    if sha256(dest) != manifest["sqlite_sha256"]:
        raise RuntimeError(f"Cópia incompleta em {dest}")
    return dest


def check_replica(tag, db, bundle, manifest):
    """Verificar a base de cada temporizador, mesmo sem uma nova edição."""
    if not enabled("SYNC_LOCAL_DB"):
        return
    if not db.is_file():
        # Com KEEP_DB=false fica só o pacote, que contém a mesma base comprimida.
        archive = bundle / BUNDLE
        if os.getenv("KEEP_DB") == "false":
            if not archive.is_file() or sha256(archive) != manifest["zst_sha256"]:
                raise RuntimeError(f"{tag}: o pacote {archive} não corresponde à publicação")
            print(f"{tag}: pacote verificado em {archive}.")
        return
    if sha256(db) != manifest["sqlite_sha256"]:
        raise RuntimeError(f"{tag}: a base {db} não corresponde à publicação")
    check_diagnosis(tag, db, manifest)


def check_diagnosis(tag, db, manifest):
    report = json.loads(subprocess.check_output([BIN, "--db", db, "--json", "doctor"]))
    if (not report["ok"] or report["total_entities"] != manifest["total_entities"]
            or report["schema_version"] != manifest["schema_version"]
            or report["sources"] != len(manifest["sources"])
            or report.get("indicator_coverage", []) != manifest.get("indicator_coverage", [])
            or report["variant"] != (variant([s["fonte"] for s in manifest["sources"]]) or "custom")):
        raise RuntimeError(f"{tag}: diagnóstico local divergente do manifesto")
    print(f"{tag}: base verificada em {db} ({report['total_entities']} entidades, "
          f"{report['sources']} fontes, esquema v{report['schema_version']}).")


def sync_watch(dest):
    # Só após a instalação definitiva. Uma falha no histórico privado não
    # deve desfazer a publicação dos dados para os restantes utilizadores.
    if dest is not None and Path(str(dest) + ".watch.sqlite").is_file():
        try:
            subprocess.run([BIN, "--db", dest, "watch", "sync"], check=True)
        except (OSError, subprocess.CalledProcessError) as error:
            warn(f"Histórico local por atualizar ({error}). Repete com nifrs watch sync.")


def run(tag, cache, out, bundle, work):
    old = release(tag, allow_missing=True)
    baseline = work / "previous.json"
    previous = previous_manifest(tag, old, baseline)
    db, folder = work / "nifrs.sqlite", work / "bundle"
    report = json.loads(subprocess.check_output(build_args(tag, cache, db, folder, baseline)))
    today = dt.datetime.now(dt.timezone.utc).date()
    if report.get("unchanged"):
        check_freshness(previous["sources"], today)
        print(f"{tag}: sem alterações nas fontes. Mantida a publicação.")
        if not enabled("DRY_RUN"):
            check_replica(tag, out, bundle, previous)
            with ExitStack() as stack:
                dest = sync_local(stack, out, previous, tag)
            sync_watch(dest)
        return

    publish_candidate(tag, out, bundle, work, old, previous)


def pending_dir(tag, out):
    key = hashlib.sha256(tag.encode()).hexdigest()[:16]
    return out.parent / f".nifrs-publish-{key}"


def destinations(tag, out, bundle):
    return {"tag": tag, "out": str(out.absolute()), "bundle": str(bundle.absolute()),
            "years": [os.getenv(key + "_YEARS") for key in YEARS], "explicit": enabled("ONLY_EXPLICIT")}


def resume(tag, out, bundle, work):
    """Só recuperar a edição já validada para esta variante e estes destinos."""
    if work.is_symlink() or not (work / "publication.json").is_file():
        raise RuntimeError(f"Estado de publicação inválido em {work}")
    record = json.loads((work / "publication.json").read_text())
    if record["destinations"] != destinations(tag, out, bundle):
        raise RuntimeError(f"A seleção de fontes ou destinos mudou. Conferir {work}")
    old = record["old"]
    baseline = work / "previous.json"
    previous = json.loads(baseline.read_bytes())
    verify(assets(old), {MANIFEST: sha256(baseline), BUNDLE: previous["zst_sha256"]})
    print(f"{tag}: a retomar a publicação interrompida em {work}.")
    publish_candidate(tag, out, bundle, work, old, previous, record)


def publish_candidate(tag, out, bundle, work, old, previous, record=None):
    """Verificar a edição completa antes da primeira alteração aos destinos."""
    db, folder = work / "nifrs.sqlite", work / "bundle"
    today = dt.datetime.now(dt.timezone.utc).date()
    candidate = json.loads((folder / MANIFEST).read_text())
    check_freshness(candidate["sources"], today)
    check_coverage(previous, candidate)
    if {r["source"] for r in candidate.get("indicator_coverage", [])} != {"acss", "cordis", "ted"}:
        raise RuntimeError("Cobertura dos indicadores públicos incompleta")
    check_diagnosis(tag, db, candidate)
    expected = validate(db, folder, candidate)
    notes = work / "notes.md"
    if record:
        if record["expected"] != expected or sha256(notes) != record["notes_sha256"]:
            raise RuntimeError(f"Os ficheiros da publicação pendente mudaram em {work}")
    else:
        with notes.open("wb") as stream:
            subprocess.run(["scripts/snapshot-notes.sh", folder / MANIFEST, tag], stdout=stream, check=True)
    if enabled("DRY_RUN"):
        print(f"{tag}: validação concluída, sem publicar ou instalar.")
        return

    if old and not record:
        # A pasta só se torna recuperável depois de todas as validações, antes
        # do primeiro envio. Uma saída abrupta não destrói os ficheiros preparados.
        record = {"old": {"id": old["id"], "body": old["body"],
                          "assets": [assets(old)[name] for name in (BUNDLE, MANIFEST)]},
                  "prefix": f"pending-{uuid.uuid4().hex}-", "destinations": destinations(tag, out, bundle),
                  "expected": expected, "notes_sha256": sha256(notes)}
        save_record(work / "publication.json", record)
        pending = pending_dir(tag, out)
        if pending.exists():
            raise RuntimeError(f"Já existe uma publicação pendente em {pending}")
        work.rename(pending)
        work = pending
        db, folder, notes = work / "nifrs.sqlite", work / "bundle", work / "notes.md"

    transaction = record["prefix"] if record else None
    options = dict(prefix=transaction, journal=work / "swap.json") if record else {}
    with ExitStack() as stack:
        with publish(tag, old, folder, notes, expected, **options):
            stack.enter_context(install(db, out, transaction=transaction))
            for name in (BUNDLE, MANIFEST):
                stack.enter_context(install(folder / name, bundle / name, transaction=transaction))
            check_replica(tag, out, bundle, candidate)
            dest = sync_local(stack, out, candidate, tag, transaction)
    sync_watch(dest)
    if record:
        # Se o último DELETE ou a confirmação falhar, manter o registo da
        # instalação concluída. A próxima execução pode terminar a limpeza.
        current = release(tag)
        remote = assets(current)
        verify(remote, expected)
        if (current["id"] != old["id"] or current["body"] != notes.read_text()
                or any(name.startswith(("previous-" + transaction, transaction)) for name in remote)):
            raise RuntimeError(f"Publicação por confirmar. Mantida a recuperação em {work}")
        # Retirar a pasta da fila atomicamente antes de apagar as cópias de trabalho.
        with tempfile.TemporaryDirectory(dir=out.parent, prefix=".nifrs-done-") as done:
            work.rename(Path(done) / "finished")
    if os.getenv("KEEP_DB") == "false":
        # A edição já está publicada e o pacote local permite recuperá-la.
        out.unlink(missing_ok=True)
    print(f"{tag}: publicação verificada e cópias locais atualizadas.")


def main():
    tag = os.getenv("RELEASE_TAG") or "data-latest"
    suffix = "-full" if tag == "data-full" else ""
    cache = Path(os.getenv("CACHE_DIR") or "cache/release")
    out = Path(os.getenv("OUT_DB") or f"data/nifrs{suffix}.sqlite")
    bundle = Path(os.getenv("BUNDLE_DIR") or f"data/bundle{suffix}")
    cache.mkdir(parents=True, exist_ok=True)
    out.parent.mkdir(parents=True, exist_ok=True)
    os.environ.setdefault("SQLITE_TMPDIR", str(out.parent.resolve()))
    # As duas variantes partilham a cache, incluindo ficheiros auxiliares.
    with (cache / ".publish.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        pending = pending_dir(tag, out)
        if pending.exists() or pending.is_symlink():
            resume(tag, out, bundle, pending)
            return
        refresh(cache)
        with tempfile.TemporaryDirectory(dir=out.parent, prefix=".nifrs-") as work:
            run(tag, cache, out, bundle, Path(work))


if __name__ == "__main__":
    main()
