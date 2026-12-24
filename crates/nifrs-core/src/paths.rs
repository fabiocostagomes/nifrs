use std::path::PathBuf;

/// Caminho predefinido da base de dados local (`~/.local/share/nifrs/nifrs.sqlite`).
pub fn default_db_path() -> PathBuf {
    if let Ok(p) = std::env::var("NIFRS_DB")
        && !p.trim().is_empty()
    {
        return PathBuf::from(p);
    }
    let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("nifrs").join("nifrs.sqlite")
}

/// Pasta predefinida para cache de ficheiros descarregados do `dados.gov.pt`.
pub fn default_cache_dir() -> PathBuf {
    let base = dirs::cache_dir().unwrap_or_else(|| PathBuf::from(".cache"));
    base.join("nifrs")
}
