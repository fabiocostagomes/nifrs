use std::fs::{self, File};
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::error::{NifrsError, Result};
use crate::http::{download_with_client, github_client, sha256_file};
use crate::query::{Database, SourceSyncInfo};
use crate::schema::SCHEMA_VERSION;

pub const DEFAULT_RELEASE_BASE_URL: &str =
    "https://github.com/fabiocostagomes/nifrs/releases/download/data-latest";
pub const FULL_RELEASE_BASE_URL: &str =
    "https://github.com/fabiocostagomes/nifrs/releases/download/data-full";
pub const BUNDLE_FILENAME: &str = "nifrs.sqlite.zst";
pub const MANIFEST_FILENAME: &str = "manifest.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotManifest {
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
}

/// Comprime `db_path` em `nifrs.sqlite.zst` e gera `manifest.json` em `out_dir`.
pub fn create_bundle(
    db_path: &Path,
    out_dir: &Path,
) -> Result<(PathBuf, PathBuf, SnapshotManifest)> {
    fs::create_dir_all(out_dir)?;
    let status = Database::open_readonly(db_path)?.sources_status()?;

    let sqlite_sha256 = sha256_file(db_path)?;
    let sqlite_size_bytes = fs::metadata(db_path)?.len();

    let zst_path = out_dir.join(BUNDLE_FILENAME);
    let src = BufReader::with_capacity(256 * 1024, File::open(db_path)?);
    let dst = BufWriter::with_capacity(256 * 1024, File::create(&zst_path)?);
    // Nível 9: ótima compressão mantendo tempo rápido em CPU modesta
    zstd::stream::copy_encode(src, dst, 9)?;

    let zst_sha256 = sha256_file(&zst_path)?;
    let zst_size_bytes = fs::metadata(&zst_path)?.len();

    let manifest = SnapshotManifest {
        schema_version: SCHEMA_VERSION,
        nifrs_version: env!("CARGO_PKG_VERSION").to_string(),
        built_at: status.built_at.unwrap_or_else(|| Utc::now().to_rfc3339()),
        bundle_file: BUNDLE_FILENAME.to_string(),
        sqlite_size_bytes,
        zst_size_bytes,
        sqlite_sha256,
        zst_sha256,
        total_entities: status.total_entities,
        sources: status.sources,
    };

    let manifest_path = out_dir.join(MANIFEST_FILENAME);
    let json = serde_json::to_string_pretty(&manifest)?;
    fs::write(&manifest_path, json)?;

    Ok((zst_path, manifest_path, manifest))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateResult {
    pub updated: bool,
    pub db_path: String,
    pub built_at: String,
    pub total_entities: u64,
    pub sqlite_size_bytes: u64,
}

/// Descarrega o snapshot pré-compilado de uma GitHub Release, verifica SHA-256 e descomprime atomicamente.
pub fn update_from_release(release_base_url: &str, dest_db: &Path) -> Result<UpdateResult> {
    let base = release_base_url.trim_end_matches('/');
    let client = github_client()?;

    let manifest_url = format!("{base}/{MANIFEST_FILENAME}");
    let manifest: SnapshotManifest = client
        .get(&manifest_url)
        .send()?
        .error_for_status()?
        .json()?;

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

    if let Some(parent) = dest_db.parent() {
        fs::create_dir_all(parent)?;
    }

    let zst_url = format!("{base}/{}", manifest.bundle_file);
    let tmp_zst = dest_db.with_extension("sqlite.zst.tmp");
    let got_zst_sha = download_with_client(&client, &zst_url, &tmp_zst)?;
    if got_zst_sha != manifest.zst_sha256 {
        let _ = fs::remove_file(&tmp_zst);
        return Err(NifrsError::ChecksumMismatch {
            expected: manifest.zst_sha256,
            actual: got_zst_sha,
        });
    }

    let tmp_db = dest_db.with_extension("sqlite.unpack.tmp");
    {
        let src = BufReader::with_capacity(256 * 1024, File::open(&tmp_zst)?);
        let dst = BufWriter::with_capacity(256 * 1024, File::create(&tmp_db)?);
        zstd::stream::copy_decode(src, dst)?;
    }
    let _ = fs::remove_file(&tmp_zst);

    let got_sqlite_sha = sha256_file(&tmp_db)?;
    if got_sqlite_sha != manifest.sqlite_sha256 {
        let _ = fs::remove_file(&tmp_db);
        return Err(NifrsError::ChecksumMismatch {
            expected: manifest.sqlite_sha256,
            actual: got_sqlite_sha,
        });
    }

    fs::rename(&tmp_db, dest_db)?;
    Ok(UpdateResult {
        updated: true,
        db_path: dest_db.display().to_string(),
        built_at: manifest.built_at,
        total_entities: manifest.total_entities,
        sqlite_size_bytes: manifest.sqlite_size_bytes,
    })
}
