use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::thread;
use std::time::Duration;

use reqwest::blocking::Client;
use reqwest::tls::Version;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

use crate::error::{NifrsError, Result};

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
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp_path = dest.with_extension("download.tmp");
        let mut last_err = None;

        for attempt in 0..self.max_retries {
            match self.try_download_once(url, &tmp_path) {
                Ok(hash) => {
                    fs::rename(&tmp_path, dest)?;
                    return Ok(hash);
                }
                Err(e) => {
                    let _ = fs::remove_file(&tmp_path);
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

    fn try_download_once(&self, url: &str, tmp_path: &Path) -> Result<String> {
        let mut resp = self.client.get(url).send()?.error_for_status()?;
        let mut out = File::create(tmp_path)?;
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 64 * 1024];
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
    let mut buf = [0u8; 64 * 1024];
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

/// Descarrega de um cliente genérico (ex. GitHub Releases) para ficheiro temporário e devolve SHA-256.
pub fn download_with_client(client: &Client, url: &str, dest: &Path) -> Result<String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut resp = client.get(url).send()?.error_for_status()?;
    let tmp = dest.with_extension("download.tmp");
    let mut file = File::create(&tmp)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = resp.read(&mut buf)?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        hasher.update(&buf[..n]);
    }
    file.flush()?;
    fs::rename(&tmp, dest)?;
    Ok(hex::encode(hasher.finalize()))
}
