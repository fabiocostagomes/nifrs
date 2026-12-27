use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::blocking::Client;
use reqwest::tls::Version;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

use crate::error::{NifrsError, Result};

static TEMP_FILE_SEQ: AtomicU64 = AtomicU64::new(0);

/// Devolve o diretório pai de `path` (ou `"."` se `path` for um nome relativo sem pai).
pub(crate) fn parent_dir_or_dot(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

/// Gera um nome de ficheiro temporário oculto exclusivo em `dir`.
pub(crate) fn next_unique_temp_path(dir: &Path, prefix: &str) -> PathBuf {
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = TEMP_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
    dir.join(format!(".{prefix}.{pid}.{nanos}.{seq}.tmp"))
}

/// Guarda RAII que elimina automaticamente um ficheiro temporário caso não seja persistido.
pub(crate) struct TempFileGuard {
    path: PathBuf,
    armed: bool,
}

impl TempFileGuard {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Promove o ficheiro temporário para `dest` via `fs::rename`.
    /// Se `rename` falhar, o ficheiro temporário é removido automaticamente no `Drop`.
    pub(crate) fn persist_to(mut self, dest: &Path) -> io::Result<()> {
        fs::rename(&self.path, dest)?;
        self.armed = false;
        Ok(())
    }

    /// Tenta promover o ficheiro temporário para `dest`; se falhar, desativa a remoção
    /// automática no `Drop` para preservar a cópia em disco e devolve `(erro, caminho_preservado)`.
    pub(crate) fn persist_or_keep(
        mut self,
        dest: &Path,
    ) -> std::result::Result<(), (io::Error, PathBuf)> {
        match fs::rename(&self.path, dest) {
            Ok(()) => {
                self.armed = false;
                Ok(())
            }
            Err(err) => {
                self.armed = false;
                Err((err, self.path.clone()))
            }
        }
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Cria um ficheiro temporário exclusivo em `dir` com `create_new(true)` e limpeza automática.
pub(crate) fn create_unique_temp_file(
    dir: &Path,
    prefix: &str,
) -> io::Result<(File, TempFileGuard)> {
    for _ in 0..64 {
        let path = next_unique_temp_path(dir, prefix);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((file, TempFileGuard::new(path))),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!(
            "Não foi possível criar ficheiro temporário exclusivo em {}",
            dir.display()
        ),
    ))
}

/// Validadores HTTP leves devolvidos por `HEAD` para cache incremental.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoteMetadata {
    pub content_length: Option<u64>,
    pub last_modified: Option<String>,
    pub etag: Option<String>,
}

/// Cliente HTTP configurado para a firewall do `dados.gov.pt` (TLS 1.2 explícito, keep-alive e retries).
pub struct DadosGovClient {
    client: Client,
    max_retries: usize,
}

impl DadosGovClient {
    pub fn new() -> Result<Self> {
        let client = Client::builder()
            .min_tls_version(Version::TLS_1_2)
            .max_tls_version(Version::TLS_1_2)
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(300))
            .pool_max_idle_per_host(2)
            .user_agent(format!(
                "nifrs/{} (+https://github.com/fabiocostagomes/nifrs)",
                env!("CARGO_PKG_VERSION")
            ))
            .build()?;

        Ok(Self {
            client,
            max_retries: 5,
        })
    }

    /// Cria um cliente HTTP padrão (TLS 1.2/1.3) para portais externos oficiais
    /// (Comissão Europeia, Portal das Finanças, GLEIF, BPstat).
    pub fn new_external() -> Result<Self> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(300))
            .pool_max_idle_per_host(4)
            .user_agent(format!(
                "nifrs/{} (+https://github.com/fabiocostagomes/nifrs)",
                env!("CARGO_PKG_VERSION")
            ))
            .build()?;

        Ok(Self {
            client,
            max_retries: 4,
        })
    }

    pub fn get_json<T: DeserializeOwned>(&self, url: &str) -> Result<T> {
        let mut last_err = None;
        for attempt in 0..self.max_retries {
            match self
                .client
                .get(url)
                .send()
                .and_then(|r| r.error_for_status())
            {
                Ok(resp) => return Ok(resp.json::<T>()?),
                Err(e) => {
                    last_err = Some(e);
                    let wait = Duration::from_secs(2u64.saturating_pow(attempt as u32).min(16));
                    eprintln!(
                        "  [retry {}/{}] {} ({}s)...",
                        attempt + 1,
                        self.max_retries,
                        url,
                        wait.as_secs()
                    );
                    thread::sleep(wait);
                }
            }
        }
        Err(NifrsError::Http(last_err.unwrap()))
    }

    /// Consulta metadados leves (`Content-Length`, `Last-Modified` e `ETag`) via HTTP `HEAD`.
    /// Devolve `Ok(Some(meta))` para 2xx, `Ok(None)` para 404/410 (recurso inexistente),
    /// e `Err(_)` em erros de rede/5xx (permitindo distinguir inexistência de indisponibilidade).
    pub fn head_validators(&self, url: &str) -> Result<Option<RemoteMetadata>> {
        let resp = self.client.head(url).send()?;
        let status = resp.status();
        if status == reqwest::StatusCode::NOT_FOUND || status == reqwest::StatusCode::GONE {
            return Ok(None);
        }
        let resp = resp.error_for_status()?;
        let content_length = resp
            .headers()
            .get(reqwest::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok());
        let last_modified = resp
            .headers()
            .get(reqwest::header::LAST_MODIFIED)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let etag = resp
            .headers()
            .get(reqwest::header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        Ok(Some(RemoteMetadata {
            content_length,
            last_modified,
            etag,
        }))
    }

    /// Consulta metadados leves (`Content-Length` e `Last-Modified`) via HTTP `HEAD`.
    pub fn head_metadata(&self, url: &str) -> Option<(Option<u64>, Option<String>)> {
        let meta = self.head_validators(url).ok().flatten()?;
        Some((meta.content_length, meta.last_modified))
    }

    /// Descarrega um recurso em streaming para `dest`, calculando SHA-256 em paralelo.
    pub fn download_file(&self, url: &str, dest: &Path) -> Result<String> {
        let parent = parent_dir_or_dot(dest);
        fs::create_dir_all(parent)?;
        let prefix = dest
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("nifrs-download");
        let mut last_err = None;

        for attempt in 0..self.max_retries {
            let (tmp_file, guard) = create_unique_temp_file(parent, prefix)?;
            match self.try_download_once(url, tmp_file) {
                Ok(hash) => {
                    guard.persist_to(dest)?;
                    return Ok(hash);
                }
                Err(e) => {
                    drop(guard);
                    last_err = Some(e);
                    let wait = Duration::from_secs(2u64.saturating_pow(attempt as u32).min(16));
                    eprintln!(
                        "  [retry {}/{}] download falhou para {} — nova tentativa em {}s...",
                        attempt + 1,
                        self.max_retries,
                        dest.file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("ficheiro"),
                        wait.as_secs()
                    );
                    thread::sleep(wait);
                }
            }
        }

        Err(last_err.unwrap_or_else(|| NifrsError::Other(format!("Falha ao descarregar {url}"))))
    }

    fn try_download_once(&self, url: &str, mut out: File) -> Result<String> {
        let mut resp = self.client.get(url).send()?.error_for_status()?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 256 * 1024];
        let mut total_bytes = 0u64;
        loop {
            let n = resp.read(&mut buf)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])?;
            hasher.update(&buf[..n]);
            total_bytes += n as u64;
        }
        out.flush()?;
        if total_bytes == 0 {
            return Err(NifrsError::Other(format!(
                "Download devolveu 0 bytes para {url}"
            )));
        }
        Ok(hex::encode(hasher.finalize()))
    }
}

/// Calcula o hash SHA-256 de um ficheiro local em streaming.
pub fn sha256_file(path: &Path) -> Result<String> {
    let mut f = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Cria um cliente HTTP padrão (sem limitar TLS 1.2) para GitHub Releases.
pub fn github_client() -> Result<Client> {
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(300))
        .user_agent(format!(
            "nifrs/{} (+https://github.com/fabiocostagomes/nifrs)",
            env!("CARGO_PKG_VERSION")
        ))
        .build()?;
    Ok(client)
}

/// Descarrega de um cliente genérico para um ficheiro temporário exclusivo em `dir`,
/// impondo opcionalmente um teto `max_bytes` e devolvendo o guarda RAII, o SHA-256 e o total de bytes lidos.
pub(crate) fn download_to_unique_temp(
    client: &Client,
    url: &str,
    dir: &Path,
    prefix: &str,
    max_bytes: Option<u64>,
) -> Result<(TempFileGuard, String, u64)> {
    fs::create_dir_all(dir)?;
    let mut resp = client.get(url).send()?.error_for_status()?;
    let (mut file, guard) = create_unique_temp_file(dir, prefix)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut total_bytes = 0u64;
    loop {
        let to_read = match max_bytes {
            Some(limit) => limit
                .saturating_sub(total_bytes)
                .saturating_add(1)
                .min(buf.len() as u64) as usize,
            None => buf.len(),
        };
        let n = resp.read(&mut buf[..to_read])?;
        if n == 0 {
            break;
        }
        let next_total = total_bytes.saturating_add(n as u64);
        if let Some(limit) = max_bytes
            && next_total > limit
        {
            return Err(NifrsError::Other(format!(
                "Download excedeu o tamanho anunciado ({limit} bytes) para {url}"
            )));
        }
        file.write_all(&buf[..n])?;
        hasher.update(&buf[..n]);
        total_bytes = next_total;
    }
    file.flush()?;
    drop(file);
    Ok((guard, hex::encode(hasher.finalize()), total_bytes))
}

/// Descarrega de um cliente genérico (ex. GitHub Releases) para ficheiro temporário exclusivo e devolve SHA-256.
pub fn download_with_client(client: &Client, url: &str, dest: &Path) -> Result<String> {
    let parent = parent_dir_or_dot(dest);
    let prefix = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("nifrs-download");
    let (guard, sha, _) = download_to_unique_temp(client, url, parent, prefix, None)?;
    guard.persist_to(dest)?;
    Ok(sha)
}
