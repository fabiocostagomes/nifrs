use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{NifrsError, Result};
use crate::http::{
    TempFileGuard, create_unique_temp_file, download_to_unique_temp, get_with_retries,
    github_client, next_unique_temp_path, parent_dir_or_dot, sha256_file,
};
use crate::query::{Database, IndicatorCoverage, SourceSyncInfo};
use crate::schema::SCHEMA_VERSION;

const STREAM_BUF_CAP: usize = 512 * 1024;

fn process_publish_mutex(key: PathBuf) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();
    let map = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    Arc::clone(guard.entry(key).or_insert_with(|| Arc::new(Mutex::new(()))))
}

/// Serializa a publicação no mesmo destino tanto entre threads no mesmo processo como entre
/// processos concorrentes (via mutex por caminho canónico + `File::lock` do sistema operativo).
fn with_publish_lock<T>(lock_path: &Path, f: impl FnOnce() -> Result<T>) -> Result<T> {
    let canonical_key = lock_path
        .parent()
        .and_then(|p| fs::canonicalize(p).ok())
        .map(|p| match lock_path.file_name() {
            Some(name) => p.join(name),
            None => p,
        })
        .unwrap_or_else(|| lock_path.to_path_buf());

    let proc_mutex = process_publish_mutex(canonical_key);
    let _proc_guard = proc_mutex.lock().unwrap_or_else(|e| e.into_inner());

    let lock_file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(lock_path)?;
    lock_file.lock()?;

    let res = f();
    let _ = lock_file.unlock();
    res
}

/// Cria uma cópia de segurança temporária de `src` em `dir` (via hard link O(1) com fallback para cópia),
/// devolvendo `Ok(None)` se `src` não existir.
fn backup_existing_file(src: &Path, dir: &Path, prefix: &str) -> io::Result<Option<TempFileGuard>> {
    for _ in 0..64 {
        let candidate = next_unique_temp_path(dir, prefix);
        match fs::hard_link(src, &candidate) {
            Ok(()) => return Ok(Some(TempFileGuard::new(candidate))),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => break,
        }
    }
    let mut src_file = match File::open(src) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let (mut dst_file, guard) = create_unique_temp_file(dir, prefix)?;
    io::copy(&mut src_file, &mut dst_file)?;
    dst_file.flush()?;
    drop(dst_file);
    Ok(Some(guard))
}

/// Descomprime `zst_path` para `dst_file` em passagem única, impondo o teto `expected_size`
/// para evitar expansão ilimitada e validando simultaneamente o tamanho exato e o SHA-256.
fn unpack_and_verify_zst(
    zst_path: &Path,
    dst_file: File,
    expected_size: u64,
    expected_sha256: &str,
) -> Result<()> {
    let src = BufReader::with_capacity(STREAM_BUF_CAP, File::open(zst_path)?);
    let mut decoder = zstd::stream::read::Decoder::new(src)?;
    let mut dst = HashingWriter::new(BufWriter::with_capacity(STREAM_BUF_CAP, dst_file));

    let mut buf = vec![0u8; STREAM_BUF_CAP];
    let mut total_written: u64 = 0;
    loop {
        let remaining = expected_size.saturating_sub(total_written);
        let to_read = remaining.saturating_add(1).min(buf.len() as u64) as usize;
        let n = decoder.read(&mut buf[..to_read])?;
        if n == 0 {
            break;
        }
        let next_total = total_written.saturating_add(n as u64);
        if next_total > expected_size {
            return Err(NifrsError::Other(format!(
                "Descompressão do snapshot excedeu o tamanho anunciado no manifesto ({expected_size} bytes)"
            )));
        }
        dst.write_all(&buf[..n])?;
        total_written = next_total;
    }

    let (got_sha, got_bytes) = dst.finish()?;
    if got_bytes != expected_size {
        return Err(NifrsError::Other(format!(
            "Tamanho do snapshot descomprimido diverge do manifesto: esperado {expected_size} bytes, obtido {got_bytes} bytes"
        )));
    }
    if got_sha != expected_sha256 {
        return Err(NifrsError::ChecksumMismatch {
            expected: expected_sha256.to_string(),
            actual: got_sha,
        });
    }
    Ok(())
}

struct HashingReader<R> {
    inner: R,
    hasher: Sha256,
    bytes: u64,
}

impl<R: Read> HashingReader<R> {
    fn new(inner: R) -> Self {
        Self {
            inner,
            hasher: Sha256::new(),
            bytes: 0,
        }
    }

    fn finish(self) -> (String, u64) {
        (hex::encode(self.hasher.finalize()), self.bytes)
    }
}

impl<R: Read> Read for HashingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            self.hasher.update(&buf[..n]);
            self.bytes += n as u64;
        }
        Ok(n)
    }
}

struct HashingWriter<W> {
    inner: W,
    hasher: Sha256,
    bytes: u64,
}

impl<W: Write> HashingWriter<W> {
    fn new(inner: W) -> Self {
        Self {
            inner,
            hasher: Sha256::new(),
            bytes: 0,
        }
    }

    fn finish(mut self) -> io::Result<(String, u64)> {
        self.inner.flush()?;
        Ok((hex::encode(self.hasher.finalize()), self.bytes))
    }
}

impl<W: Write> Write for HashingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        if n > 0 {
            self.hasher.update(&buf[..n]);
            self.bytes += n as u64;
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

pub const DEFAULT_RELEASE_BASE_URL: &str =
    "https://github.com/fabiocostagomes/nifrs/releases/download/data-latest";
pub const FULL_RELEASE_BASE_URL: &str =
    "https://github.com/fabiocostagomes/nifrs/releases/download/data-full";
pub const BUNDLE_FILENAME: &str = "nifrs.sqlite.zst";
pub const MANIFEST_FILENAME: &str = "manifest.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotManifest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inputs_sha256: Option<String>,
    pub schema_version: u32,
    pub nifrs_version: String,
    pub built_at: String,
    pub bundle_file: String,
    pub sqlite_size_bytes: u64,
    pub zst_size_bytes: u64,
    pub sqlite_sha256: String,
    pub zst_sha256: String,
    pub total_entities: u64,
    pub sources: Vec<SourceSyncInfo>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub indicator_coverage: Vec<IndicatorCoverage>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileGeneration {
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
    len: u64,
    modified: Option<SystemTime>,
}

fn file_generation(meta: &fs::Metadata) -> FileGeneration {
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    FileGeneration {
        #[cfg(unix)]
        dev: meta.dev(),
        #[cfg(unix)]
        ino: meta.ino(),
        len: meta.len(),
        modified: meta.modified().ok(),
    }
}

/// Gera um nome de ficheiro de lock curto (32 bytes) e determinístico por ficheiro de destino,
/// evitando `ENAMETOOLONG` mesmo com nomes longos perto de `NAME_MAX` (255 bytes).
fn update_lock_path(parent_dir: &Path, dest_db: &Path) -> PathBuf {
    let mut hasher = Sha256::new();
    match dest_db.file_name() {
        Some(name) => hasher.update(name.as_encoded_bytes()),
        None => hasher.update(b"nifrs.sqlite"),
    }
    let digest = hex::encode(hasher.finalize());
    parent_dir.join(format!(".nifrs-upd-{}.lock", &digest[..16]))
}

fn ensure_same_generation(
    expected: &FileGeneration,
    actual: &FileGeneration,
    db_path: &Path,
) -> Result<()> {
    if expected != actual {
        return Err(NifrsError::Other(format!(
            "A base de dados de origem {} foi alterada ou substituída durante o empacotamento; repete a operação sobre um snapshot estável",
            db_path.display()
        )));
    }
    Ok(())
}

/// Reverte a publicação de `zst_path` quando a substituição de `manifest.json` falha.
/// Se a reposição da cópia de segurança também falhar, preserva o backup em disco e
/// devolve um erro composto com ambos os motivos e o caminho de recuperação.
fn rollback_published_zst(
    zst_path: &Path,
    backup_zst: Option<TempFileGuard>,
    manifest_err: io::Error,
) -> NifrsError {
    if let Some(backup) = backup_zst {
        if let Err((rollback_err, kept_backup)) = backup.persist_or_keep(zst_path) {
            return NifrsError::Other(format!(
                "Falha ao publicar manifesto ({manifest_err}) e ao restaurar o bundle anterior ({rollback_err}); cópia de segurança preservada em {}",
                kept_backup.display()
            ));
        }
    } else if let Err(cleanup_err) = fs::remove_file(zst_path) {
        return NifrsError::Other(format!(
            "Falha ao publicar manifesto ({manifest_err}) e ao remover o bundle recém-publicado {} ({cleanup_err})",
            zst_path.display()
        ));
    }
    manifest_err.into()
}

/// Comprime `db_path` em `nifrs.sqlite.zst` e gera `manifest.json` em `out_dir`.
///
/// Calcula ambos os hashes SHA-256 (origem SQLite e destino `.zst`) em passagem única
/// durante a compressão Zstd multi-thread, evitando duas leituras completas adicionais em disco.
pub fn create_bundle(
    db_path: &Path,
    out_dir: &Path,
) -> Result<(PathBuf, PathBuf, SnapshotManifest)> {
    fs::create_dir_all(out_dir)?;

    // Abre primeiro o descritor de ficheiro e mantém uma transação de leitura SQLite ativa
    // durante a recolha de metadados e a compressão, validando que ambos pertencem exatamente
    // à mesma geração imutável do ficheiro `db_path`.
    let raw_src_file = File::open(db_path)?;
    let expected_gen = file_generation(&raw_src_file.metadata()?);
    let db = Database::open_readonly(db_path)?;
    let _read_snap = db.read_snapshot()?;
    ensure_same_generation(
        &expected_gen,
        &file_generation(&fs::metadata(db_path)?),
        db_path,
    )?;

    let status = db.sources_status()?;
    let indicator_coverage = db.indicator_coverage()?;
    let inputs_sha256 = db.inputs_sha256()?;
    let schema_version = db.schema_version()?.unwrap_or(SCHEMA_VERSION);
    // Agora o SHARED lock da transação de leitura está garantidamente ativo; confirma que a
    // geração do ficheiro continua idêntica à do descritor `raw_src_file` antes de comprimir.
    ensure_same_generation(
        &expected_gen,
        &file_generation(&fs::metadata(db_path)?),
        db_path,
    )?;

    let zst_path = out_dir.join(BUNDLE_FILENAME);
    let manifest_path = out_dir.join(MANIFEST_FILENAME);
    let (tmp_zst_file, tmp_zst_guard) = create_unique_temp_file(out_dir, BUNDLE_FILENAME)?;

    let (sqlite_sha256, sqlite_size_bytes, zst_sha256, zst_size_bytes) = {
        let mut src = HashingReader::new(BufReader::with_capacity(STREAM_BUF_CAP, raw_src_file));
        let dst = HashingWriter::new(BufWriter::with_capacity(STREAM_BUF_CAP, tmp_zst_file));

        // Nível 9 + Zstd multi-thread: ótima compressão aproveitando todos os núcleos disponíveis
        let mut encoder = zstd::stream::write::Encoder::new(dst, 9)?;
        let workers = std::thread::available_parallelism()
            .map(|n| n.get().clamp(1, 8) as u32)
            .unwrap_or(1);
        if workers > 1
            && let Err(err) = encoder.multithread(workers)
        {
            eprintln!(
                "Aviso: compressão Zstd multi-thread ({workers} workers) indisponível ({err}); a prosseguir em single-thread."
            );
        }

        let mut buf = vec![0u8; STREAM_BUF_CAP];
        loop {
            let n = src.read(&mut buf)?;
            if n == 0 {
                break;
            }
            encoder.write_all(&buf[..n])?;
        }
        let dst = encoder.finish()?;
        let src_meta_after = src.inner.get_ref().metadata()?;
        ensure_same_generation(&expected_gen, &file_generation(&src_meta_after), db_path)?;
        ensure_same_generation(
            &expected_gen,
            &file_generation(&fs::metadata(db_path)?),
            db_path,
        )?;

        let (sqlite_sha256, sqlite_size_bytes) = src.finish();
        if sqlite_size_bytes != expected_gen.len {
            return Err(NifrsError::Other(format!(
                "Tamanho lido de {} ({sqlite_size_bytes} bytes) diverge da geração inicial ({} bytes)",
                db_path.display(),
                expected_gen.len
            )));
        }
        let (zst_sha256, zst_size_bytes) = dst.finish()?;
        (sqlite_sha256, sqlite_size_bytes, zst_sha256, zst_size_bytes)
    };
    drop(_read_snap);
    drop(db);

    let manifest = SnapshotManifest {
        inputs_sha256,
        schema_version,
        nifrs_version: env!("CARGO_PKG_VERSION").to_string(),
        built_at: status.built_at.unwrap_or_else(|| Utc::now().to_rfc3339()),
        bundle_file: BUNDLE_FILENAME.to_string(),
        sqlite_size_bytes,
        zst_size_bytes,
        sqlite_sha256,
        zst_sha256,
        total_entities: status.total_entities,
        sources: status.sources,
        indicator_coverage,
    };

    // Prepara o ficheiro temporário do manifesto antes de tocar nos destinos finais.
    let json = serde_json::to_string_pretty(&manifest)?;
    let (mut tmp_manifest_file, tmp_manifest_guard) =
        create_unique_temp_file(out_dir, MANIFEST_FILENAME)?;
    tmp_manifest_file.write_all(json.as_bytes())?;
    tmp_manifest_file.flush()?;
    drop(tmp_manifest_file);

    // Publicação serializada e reversível do par (nifrs.sqlite.zst, manifest.json).
    let lock_path = out_dir.join(".nifrs-bundle.lock");
    with_publish_lock(&lock_path, || {
        let backup_zst = backup_existing_file(&zst_path, out_dir, "nifrs-zst-backup")?;
        tmp_zst_guard.persist_to(&zst_path)?;
        if let Err(manifest_err) = tmp_manifest_guard.persist_to(&manifest_path) {
            return Err(rollback_published_zst(&zst_path, backup_zst, manifest_err));
        }
        Ok(())
    })?;

    Ok((zst_path, manifest_path, manifest))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct UpdateResult {
    pub updated: bool,
    pub db_path: String,
    pub built_at: String,
    pub total_entities: u64,
    pub sqlite_size_bytes: u64,
}

/// Serializa apenas a promoção final entre `build` e `update`.
pub(crate) fn publish_database(candidate: TempFileGuard, dest: &Path) -> Result<()> {
    let lock = update_lock_path(parent_dir_or_dot(dest), dest);
    with_publish_lock(&lock, || {
        candidate.persist_to(dest)?;
        Ok(())
    })
}

fn install_snapshot(
    candidate: TempFileGuard,
    dest: &Path,
    manifest: &SnapshotManifest,
) -> Result<()> {
    // O SHA-256 confirma os bytes recebidos, mas a base pode estar incompleta
    // ou exigir uma versão mais recente do nifrs. Preservar a cópia anterior.
    let report = Database::open_readonly(candidate.path())?.diagnose(false)?;
    if report.schema_version != Some(manifest.schema_version)
        || report.total_entities != manifest.total_entities
        || report.indicator_coverage != manifest.indicator_coverage
        || report
            .built_at
            .as_deref()
            .is_some_and(|date| date != manifest.built_at)
    {
        return Err(NifrsError::Other(
            "Metadados da base SQLite divergentes do manifesto".into(),
        ));
    }
    publish_database(candidate, dest)
}

/// Descarrega o snapshot pré-compilado de uma GitHub Release, verifica SHA-256 e descomprime atomicamente.
pub fn update_from_release(release_base_url: &str, dest_db: &Path) -> Result<UpdateResult> {
    let base = release_base_url.trim_end_matches('/');
    let client = github_client()?;

    let manifest_url = format!("{base}/{MANIFEST_FILENAME}");
    let manifest: SnapshotManifest = get_with_retries(&client, &manifest_url, |body| {
        let mut bytes = Vec::new();
        body.read_to_end(&mut bytes)?;
        Ok(serde_json::from_slice(&bytes)?)
    })?;

    if dest_db.is_file() {
        let current_sha = sha256_file(dest_db)?;
        if current_sha == manifest.sqlite_sha256 {
            return Ok(UpdateResult {
                updated: false,
                db_path: dest_db.display().to_string(),
                built_at: manifest.built_at,
                total_entities: manifest.total_entities,
                sqlite_size_bytes: manifest.sqlite_size_bytes,
            });
        }
    }

    let parent_dir = parent_dir_or_dot(dest_db);
    fs::create_dir_all(parent_dir)?;

    let zst_url = format!("{base}/{}", manifest.bundle_file);
    let (tmp_zst_guard, got_zst_sha, got_zst_bytes) = download_to_unique_temp(
        &client,
        &zst_url,
        parent_dir,
        "nifrs-zst",
        Some(manifest.zst_size_bytes),
    )?;
    if got_zst_bytes != manifest.zst_size_bytes {
        return Err(NifrsError::Other(format!(
            "Tamanho do bundle .zst diverge do manifesto: esperado {} bytes, obtido {got_zst_bytes} bytes",
            manifest.zst_size_bytes
        )));
    }
    if got_zst_sha != manifest.zst_sha256 {
        return Err(NifrsError::ChecksumMismatch {
            expected: manifest.zst_sha256,
            actual: got_zst_sha,
        });
    }

    let (tmp_db_file, tmp_db_guard) = create_unique_temp_file(parent_dir, "nifrs-unpack")?;
    let unpack_res = unpack_and_verify_zst(
        tmp_zst_guard.path(),
        tmp_db_file,
        manifest.sqlite_size_bytes,
        &manifest.sqlite_sha256,
    );
    drop(tmp_zst_guard);
    unpack_res?;

    install_snapshot(tmp_db_guard, dest_db, &manifest)?;
    Ok(UpdateResult {
        updated: true,
        db_path: dest_db.display().to_string(),
        built_at: manifest.built_at,
        total_entities: manifest.total_entities,
        sqlite_size_bytes: manifest.sqlite_size_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streaming_bundle_matches_independent_sha256_and_roundtrips() {
        let dir = std::env::temp_dir().join(format!(
            "nifrs-bundle-stream-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("sample.sqlite");
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            crate::schema::init_schema(&conn).unwrap();
            conn.execute(
                "INSERT INTO entidades (nif, kind, nome_principal) VALUES ('500391670', 'pessoa_coletiva', 'TESTE STREAM SA')",
                [],
            )
            .unwrap();
            crate::schema::compact_database(&conn).unwrap();
        }

        let out_dir = dir.join("out");
        let (zst_path, manifest_path, manifest) = create_bundle(&db_path, &out_dir).unwrap();
        assert!(manifest_path.is_file());
        assert_eq!(manifest.sqlite_sha256, sha256_file(&db_path).unwrap());
        assert_eq!(manifest.zst_sha256, sha256_file(&zst_path).unwrap());
        assert_eq!(
            manifest.sqlite_size_bytes,
            fs::metadata(&db_path).unwrap().len()
        );
        assert_eq!(
            manifest.zst_size_bytes,
            fs::metadata(&zst_path).unwrap().len()
        );

        // Valida descompressão streaming com limite de tamanho e verificação SHA-256
        let unpacked = dir.join("unpacked.sqlite");
        unpack_and_verify_zst(
            &zst_path,
            File::create(&unpacked).unwrap(),
            manifest.sqlite_size_bytes,
            &manifest.sqlite_sha256,
        )
        .unwrap();
        assert_eq!(
            fs::metadata(&unpacked).unwrap().len(),
            manifest.sqlite_size_bytes
        );
        assert_eq!(sha256_file(&unpacked).unwrap(), manifest.sqlite_sha256);

        let _ = fs::remove_dir_all(&dir);
    }

    fn make_test_db(path: &Path, nif: &str, name: &str) {
        let conn = rusqlite::Connection::open(path).unwrap();
        crate::schema::init_schema(&conn).unwrap();
        conn.execute(
            "INSERT INTO entidades (nif, kind, nome_principal) VALUES (?1, 'pessoa_coletiva', ?2)",
            rusqlite::params![nif, name],
        )
        .unwrap();
        crate::schema::compact_database(&conn).unwrap();
    }

    #[test]
    fn invalid_snapshot_does_not_replace_working_database() {
        let dir =
            std::env::temp_dir().join(format!("nifrs-update-recovery-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("db.sqlite");
        let source = dir.join("source.sqlite");
        make_test_db(&source, "500391670", "Teste");
        let conn = rusqlite::Connection::open(&source).unwrap();
        conn.execute_batch(
            "
            INSERT INTO fontes_sync VALUES ('startup','','','','','','2026-01-01',NULL,1,1,0,0,'');
            INSERT INTO meta VALUES ('base_resumo_ready','1');
            INSERT INTO entidades_fts(nif,nome_principal) VALUES ('500391670','Teste');
        ",
        )
        .unwrap();
        drop(conn);
        let (_, _, manifest) = create_bundle(&source, &dir).unwrap();
        fs::copy(&source, &dest).unwrap();
        let candidate = || {
            let (file, guard) = create_unique_temp_file(&dir, "candidate").unwrap();
            drop(file);
            fs::copy(&source, guard.path()).unwrap();
            guard
        };
        for sql in [
            "UPDATE meta SET value='999' WHERE key='schema_version'",
            "DELETE FROM entidades_fts",
            "DELETE FROM meta WHERE key='base_resumo_ready'",
        ] {
            let tmp = candidate();
            let path = tmp.path().to_owned();
            rusqlite::Connection::open(&path)
                .unwrap()
                .execute_batch(sql)
                .unwrap();
            assert!(install_snapshot(tmp, &dest, &manifest).is_err());
            assert!(!path.exists());
            assert_eq!(sha256_file(&dest).unwrap(), manifest.sqlite_sha256);
        }
        let mut wrong = manifest.clone();
        wrong.total_entities += 1;
        assert!(install_snapshot(candidate(), &dest, &wrong).is_err());
        install_snapshot(candidate(), &dest, &manifest).unwrap();
        assert_eq!(sha256_file(&dest).unwrap(), manifest.sqlite_sha256);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn create_bundle_does_not_delete_source_named_zst_tmp_in_out_dir() {
        let dir = std::env::temp_dir().join(format!(
            "nifrs-bundle-src-tmp-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join(format!("{BUNDLE_FILENAME}.tmp"));
        make_test_db(&db_path, "500391670", "FONTE COM NOME TMP SA");

        let (zst_path, manifest_path, manifest) = create_bundle(&db_path, &dir).unwrap();
        assert!(db_path.is_file(), "base de origem não pode ser apagada");
        assert!(zst_path.is_file());
        assert!(manifest_path.is_file());
        assert_eq!(manifest.sqlite_sha256, sha256_file(&db_path).unwrap());
        assert_eq!(manifest.zst_sha256, sha256_file(&zst_path).unwrap());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_bundle_rolls_back_zst_when_manifest_publish_fails() {
        let dir = std::env::temp_dir().join(format!(
            "nifrs-bundle-rollback-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let db_v1 = dir.join("v1.sqlite");
        let db_v2 = dir.join("v2.sqlite");
        make_test_db(&db_v1, "500391670", "VERSAO UM SA");
        make_test_db(&db_v2, "501373357", "VERSAO DOIS SA");

        let out_dir = dir.join("out");
        let (zst_path, manifest_path, m1) = create_bundle(&db_v1, &out_dir).unwrap();
        let orig_zst_sha = sha256_file(&zst_path).unwrap();
        assert_eq!(orig_zst_sha, m1.zst_sha256);

        // Força falha determinística na substituição do manifesto substituindo-o por um diretório.
        fs::remove_file(&manifest_path).unwrap();
        fs::create_dir(&manifest_path).unwrap();

        let err = create_bundle(&db_v2, &out_dir).unwrap_err();
        assert!(
            matches!(err, NifrsError::Io(_)),
            "esperado erro I/O ao substituir manifesto: {err}"
        );
        // O .zst anterior tem de estar restaurado intacto e não podem sobrar .tmp residuais.
        assert_eq!(sha256_file(&zst_path).unwrap(), orig_zst_sha);
        let leftovers: Vec<_> = fs::read_dir(&out_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "temporários residuais: {leftovers:?}");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn concurrent_create_bundle_keeps_zst_and_manifest_consistent() {
        let dir = std::env::temp_dir().join(format!(
            "nifrs-bundle-concurrent-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let db_a = dir.join("a.sqlite");
        let db_b = dir.join("b.sqlite");
        make_test_db(&db_a, "500391670", "CONCORRENTE A SA");
        make_test_db(&db_b, "501373357", "CONCORRENTE B SA");
        let out_dir = dir.join("out");
        fs::create_dir_all(&out_dir).unwrap();

        let h1 = {
            let db_a = db_a.clone();
            let out_dir = out_dir.clone();
            std::thread::spawn(move || {
                for _ in 0..4 {
                    create_bundle(&db_a, &out_dir).unwrap();
                }
            })
        };
        let h2 = {
            let db_b = db_b.clone();
            let out_dir = out_dir.clone();
            std::thread::spawn(move || {
                for _ in 0..4 {
                    create_bundle(&db_b, &out_dir).unwrap();
                }
            })
        };
        h1.join().unwrap();
        h2.join().unwrap();

        let zst_path = out_dir.join(BUNDLE_FILENAME);
        let manifest_path = out_dir.join(MANIFEST_FILENAME);
        let manifest: SnapshotManifest =
            serde_json::from_str(&fs::read_to_string(&manifest_path).unwrap()).unwrap();
        assert_eq!(sha256_file(&zst_path).unwrap(), manifest.zst_sha256);
        assert_eq!(
            fs::metadata(&zst_path).unwrap().len(),
            manifest.zst_size_bytes
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unpack_and_verify_zst_rejects_oversized_undersized_and_bad_checksum() {
        let dir = std::env::temp_dir().join(format!(
            "nifrs-unpack-limits-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let raw_path = dir.join("payload.bin");
        let payload = vec![b'A'; 4096];
        fs::write(&raw_path, &payload).unwrap();
        let expected_sha = sha256_file(&raw_path).unwrap();

        let zst_path = dir.join("payload.zst");
        {
            let mut enc =
                zstd::stream::write::Encoder::new(File::create(&zst_path).unwrap(), 3).unwrap();
            enc.write_all(&payload).unwrap();
            enc.finish().unwrap();
        }

        // 1. Excesso de tamanho anunciado deve abortar imediatamente
        let out_over = dir.join("over.bin");
        let err_over = unpack_and_verify_zst(
            &zst_path,
            File::create(&out_over).unwrap(),
            1024,
            &expected_sha,
        )
        .unwrap_err();
        assert!(err_over.to_string().contains("excedeu o tamanho anunciado"));
        assert!(fs::metadata(&out_over).unwrap().len() <= 1024);

        // 2. Tamanho inferior ao anunciado
        let out_under = dir.join("under.bin");
        let err_under = unpack_and_verify_zst(
            &zst_path,
            File::create(&out_under).unwrap(),
            8192,
            &expected_sha,
        )
        .unwrap_err();
        assert!(err_under.to_string().contains("diverge do manifesto"));

        // 3. Tamanho certo mas SHA-256 incorreto
        let out_sha = dir.join("sha.bin");
        let err_sha = unpack_and_verify_zst(
            &zst_path,
            File::create(&out_sha).unwrap(),
            payload.len() as u64,
            "0000000000000000000000000000000000000000000000000000000000000000",
        )
        .unwrap_err();
        assert!(matches!(err_sha, NifrsError::ChecksumMismatch { .. }));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rollback_failure_preserves_backup_and_reports_both_errors_and_recovery_path() {
        let dir = std::env::temp_dir().join(format!(
            "nifrs-bundle-rollback-keep-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let (mut backup_file, backup_guard) =
            create_unique_temp_file(&dir, "nifrs-zst-backup").unwrap();
        let backup_path = backup_guard.path().to_path_buf();
        backup_file.write_all(b"conteudo-bundle-anterior").unwrap();
        backup_file.flush().unwrap();
        drop(backup_file);
        let expected_sha = sha256_file(&backup_path).unwrap();

        // Destino em diretório inexistente força falha determinística na reposição do backup.
        let unreachable_zst = dir.join("dir_inexistente").join(BUNDLE_FILENAME);
        let manifest_err = io::Error::new(io::ErrorKind::PermissionDenied, "manifesto bloqueado");
        let combined_err =
            rollback_published_zst(&unreachable_zst, Some(backup_guard), manifest_err);
        let msg = combined_err.to_string();

        assert!(
            msg.contains("manifesto bloqueado"),
            "mensagem devia conter erro do manifesto: {msg}"
        );
        assert!(
            msg.contains("ao restaurar o bundle anterior"),
            "mensagem devia reportar falha do rollback: {msg}"
        );
        assert!(
            msg.contains(&backup_path.display().to_string()),
            "mensagem devia incluir caminho de recuperação: {msg}"
        );
        // O backup tem de permanecer preservado e intacto em disco após o Drop do guard.
        assert!(backup_path.is_file(), "backup foi apagado indevidamente");
        assert_eq!(sha256_file(&backup_path).unwrap(), expected_sha);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn update_lock_path_is_short_deterministic_and_distinct_for_long_db_names() {
        let dir = Path::new("/tmp/nifrs-lock-test");
        let long_a = dir.join(format!("{}.sqlite", "a".repeat(235)));
        let long_b = dir.join(format!("{}.sqlite", "b".repeat(235)));

        let lock_a1 = update_lock_path(dir, &long_a);
        let lock_a2 = update_lock_path(dir, &long_a);
        let lock_b = update_lock_path(dir, &long_b);

        assert_eq!(lock_a1, lock_a2);
        assert_ne!(lock_a1, lock_b);
        let name_len = lock_a1.file_name().unwrap().len();
        assert_eq!(
            name_len, 32,
            "nome do lock deve ser curto e fixo (32 bytes)"
        );
    }

    #[test]
    fn ensure_same_generation_detects_replaced_source_file() {
        let dir = std::env::temp_dir().join(format!(
            "nifrs-bundle-gen-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("live.sqlite");
        let replacement = dir.join("replacement.sqlite");
        make_test_db(&db_path, "500391670", "GERACAO 1 SA");
        make_test_db(&replacement, "501373357", "GERACAO 2 SA MAIS LONGA");

        let f1 = File::open(&db_path).unwrap();
        let gen1 = file_generation(&f1.metadata().unwrap());
        fs::rename(&replacement, &db_path).unwrap();
        let gen2 = file_generation(&fs::metadata(&db_path).unwrap());

        let err = ensure_same_generation(&gen1, &gen2, &db_path).unwrap_err();
        assert!(err.to_string().contains("alterada ou substituída"));
        drop(f1);

        let _ = fs::remove_dir_all(&dir);
    }
}
