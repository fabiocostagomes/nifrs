"""Constrói e valida o snapshot num diretório temporário antes da publicação."""

import datetime as dt
import fcntl
import hashlib
import json
import os
import shutil
import sqlite3
import subprocess
import sys
import tempfile
from contextlib import ExitStack, closing, contextmanager
from email.utils import parsedate_to_datetime
from pathlib import Path

from refresh_indicators import refresh
from snapshot_release import BUNDLE, MANIFEST, previous_manifest, publish, release, sha256

BIN = "target/release/nifrs"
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
        for field in ("rows_total", "rows_kept"):
            before, after = old[field], current[name][field]
            if after < before:
                warn(f"{name} perdeu registos em {field} ({before} → {after})")
                if after * 10 < before * 9:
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


@contextmanager
def install(source, dest, copy=False):
    """Trocar um ficheiro local, mantendo o anterior até ao fim da operação."""
    dest.parent.mkdir(parents=True, exist_ok=True)
    tmp = Path(tempfile.mkdtemp(dir=dest.parent, prefix=".nifrs-install-"))
    previous, pending = tmp / "previous", tmp / "pending"
    keep_backup = False
    try:
        if dest.exists():
            os.link(dest, previous)
        if copy or source.stat().st_dev != tmp.stat().st_dev:
            shutil.copyfile(source, pending)
        else:
            os.link(source, pending)
        pending.replace(dest)
        try:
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


def sync_local(stack, db, manifest, tag):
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
            return
    elif tag != "data-latest":
        return
    if not db.is_file() or sha256(db) != manifest["sqlite_sha256"]:
        raise RuntimeError("Não foi possível verificar a base local para sincronização")
    stack.enter_context(install(db, dest, copy=True))
    # Ainda dentro do ExitStack, com a cópia anterior e o bloqueio disponíveis.
    if sha256(dest) != manifest["sqlite_sha256"]:
        raise RuntimeError(f"Cópia incompleta em {dest}")
    return dest


def check_replica(tag, db, manifest):
    """Verificar a base de cada temporizador, mesmo sem uma nova edição."""
    if not enabled("SYNC_LOCAL_DB") or not db.is_file():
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
            check_replica(tag, out, previous)
            with ExitStack() as stack:
                dest = sync_local(stack, out, previous, tag)
            sync_watch(dest)
        return

    publish_candidate(tag, out, bundle, work, old, previous)


def publish_candidate(tag, out, bundle, work, old, previous):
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
    with notes.open("wb") as stream:
        subprocess.run(["scripts/snapshot-notes.sh", folder / MANIFEST, tag], stdout=stream, check=True)
    if enabled("DRY_RUN"):
        print(f"{tag}: validação concluída, sem publicar ou instalar.")
        return
    with ExitStack() as stack:
        with publish(tag, old, folder, notes, expected):
            stack.enter_context(install(db, out))
            stack.enter_context(install(folder / BUNDLE, bundle / BUNDLE))
            stack.enter_context(install(folder / MANIFEST, bundle / MANIFEST))
            check_replica(tag, out, candidate)
            dest = sync_local(stack, out, candidate, tag)
    sync_watch(dest)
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
        refresh(cache)
        with tempfile.TemporaryDirectory(dir=out.parent, prefix=".nifrs-") as work:
            run(tag, cache, out, bundle, Path(work))


if __name__ == "__main__":
    main()
