//! Ligações de leitura, invalidação da cache e partilha de consultas em curso.
use super::{ApiError, AppState};
use std::collections::HashMap;
use std::fs;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use axum::body::Bytes;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use nifrs_core::error::NifrsError;
use nifrs_core::query::Database;
use serde::Serialize;
use tokio::sync::watch;

/// Impressão digital leve do ficheiro SQLite para invalidar automaticamente ligações e cache
/// quando `nifrs update` ou `nifrs build` substitui a base de dados em disco.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DbFingerprint {
    len: u64,
    modified: Option<SystemTime>,
    #[cfg(unix)]
    ino: u64,
}

impl DbFingerprint {
    fn from_path(path: &Path) -> Option<Self> {
        let meta = fs::metadata(path).ok()?;
        #[cfg(unix)]
        let ino = {
            use std::os::unix::fs::MetadataExt;
            meta.ino()
        };
        Some(Self {
            len: meta.len(),
            modified: meta.modified().ok(),
            #[cfg(unix)]
            ino,
        })
    }
}

struct PoolInner {
    fingerprint: Option<DbFingerprint>,
    idle: Vec<Database>,
}

/// Pool minimalista de ligações SQLite read-only persistentes (mantém page cache + mmap quentes
/// entre pedidos HTTP, sem novas crates externas e com invalidação automática se o ficheiro mudar).
pub(super) struct DbPool {
    db_path: PathBuf,
    max_idle: usize,
    inner: Mutex<PoolInner>,
}

impl DbPool {
    pub(super) fn new(db_path: PathBuf, max_idle: usize) -> Self {
        let fingerprint = DbFingerprint::from_path(&db_path);
        Self {
            db_path,
            max_idle,
            inner: Mutex::new(PoolInner {
                fingerprint,
                idle: Vec::with_capacity(max_idle),
            }),
        }
    }

    fn current_fingerprint(&self) -> Option<DbFingerprint> {
        DbFingerprint::from_path(&self.db_path)
    }

    pub(super) fn checkout(self: &Arc<Self>) -> Result<PooledDb, NifrsError> {
        let fp = self.current_fingerprint();
        {
            let mut guard = self
                .inner
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if guard.fingerprint != fp {
                guard.idle.clear();
                guard.fingerprint = fp;
            }
            if let Some(db) = guard.idle.pop() {
                return Ok(PooledDb {
                    pool: Arc::clone(self),
                    db: Some(db),
                    fingerprint: fp,
                });
            }
        }
        let db = Database::open_readonly(&self.db_path)?;
        Ok(PooledDb {
            pool: Arc::clone(self),
            db: Some(db),
            fingerprint: fp,
        })
    }
}

pub(super) struct PooledDb {
    pool: Arc<DbPool>,
    db: Option<Database>,
    fingerprint: Option<DbFingerprint>,
}

impl Deref for PooledDb {
    type Target = Database;

    fn deref(&self) -> &Self::Target {
        self.db
            .as_ref()
            .expect("PooledDb só liberta a ligação no Drop")
    }
}

impl Drop for PooledDb {
    fn drop(&mut self) {
        if let Some(db) = self.db.take() {
            let mut guard = self
                .pool
                .inner
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if guard.fingerprint == self.fingerprint && guard.idle.len() < self.pool.max_idle {
                guard.idle.push(db);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum CacheKey {
    Indicators(String),
    Market {
        nif: String,
        cpv: Option<String>,
    },
    Status,
    Entity {
        nif: String,
        limit: usize,
    },
    EntityAnalytics {
        nif: String,
        top: usize,
    },
    SectorsList {
        limit: usize,
    },
    SectorSummary {
        cae: String,
        top: usize,
    },
    RegionsList {
        limit: usize,
    },
    RegionSummary {
        sede: String,
        top: usize,
    },
    FundingCalls {
        text: Option<String>,
        limit: usize,
    },
    PlannedFundingCalls {
        text: Option<String>,
        desde: Option<String>,
        beneficiario: Option<String>,
        limit: usize,
    },
    FundingOperation(String),
    FundingCall {
        code: String,
        limit: usize,
    },
    Rankings {
        source: &'static str,
        ano: Option<i64>,
        imposto: String,
        papel: String,
        sede: String,
        cae: String,
        pme: Option<bool>,
        startup: bool,
        limit: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum InflightOutcome {
    Ok(Bytes),
    NotFound,
    Err(StatusCode, String),
}

struct ResponseCacheInner {
    fingerprint: Option<DbFingerprint>,
    entries: HashMap<CacheKey, (Instant, Bytes)>,
    next_inflight_id: u64,
    inflight: HashMap<CacheKey, (u64, watch::Receiver<Option<InflightOutcome>>)>,
}

enum CacheProbe {
    Hit(Bytes),
    Wait(watch::Receiver<Option<InflightOutcome>>),
    Leader {
        id: u64,
        tx: watch::Sender<Option<InflightOutcome>>,
        rx: watch::Receiver<Option<InflightOutcome>>,
    },
}

struct InflightCleanup {
    cache: Arc<ResponseCache>,
    key: CacheKey,
    id: u64,
}

impl Drop for InflightCleanup {
    fn drop(&mut self) {
        self.cache.clear_inflight(&self.key, self.id);
    }
}

/// Cache em memória para respostas JSON agregadas e perfis (`status`, `entities`, `analytics`,
/// `sectors`, `regions`, `funding-calls`, `rankings`), com *singleflight* sem perda de notificações (`watch`),
/// partilha de resultado/erro para pedidos concorrentes idênticos e invalidação automática quando
/// o ficheiro SQLite muda ou expira o TTL.
pub(super) struct ResponseCache {
    ttl: Duration,
    max_entries: usize,
    inner: Mutex<ResponseCacheInner>,
}

impl ResponseCache {
    pub(super) fn new(ttl: Duration, max_entries: usize) -> Self {
        Self {
            ttl,
            max_entries,
            inner: Mutex::new(ResponseCacheInner {
                fingerprint: None,
                entries: HashMap::new(),
                next_inflight_id: 0,
                inflight: HashMap::new(),
            }),
        }
    }

    #[cfg(test)]
    fn get(&self, key: &CacheKey, fp: Option<DbFingerprint>) -> Option<Bytes> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.fingerprint != fp {
            guard.entries.clear();
            guard.inflight.clear();
            guard.fingerprint = fp;
            return None;
        }
        if let Some((ts, body)) = guard.entries.get(key) {
            if ts.elapsed() < self.ttl {
                return Some(body.clone());
            }
            guard.entries.remove(key);
        }
        None
    }

    fn probe_or_claim(&self, key: &CacheKey, fp: Option<DbFingerprint>) -> CacheProbe {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.fingerprint != fp {
            guard.entries.clear();
            guard.inflight.clear();
            guard.fingerprint = fp;
        }
        if let Some((ts, body)) = guard.entries.get(key) {
            if ts.elapsed() < self.ttl {
                return CacheProbe::Hit(body.clone());
            }
            guard.entries.remove(key);
        }
        if let Some((_, rx)) = guard.inflight.get(key) {
            return CacheProbe::Wait(rx.clone());
        }
        guard.next_inflight_id = guard.next_inflight_id.wrapping_add(1);
        let id = guard.next_inflight_id;
        let (tx, rx) = watch::channel(None);
        guard.inflight.insert(key.clone(), (id, rx.clone()));
        CacheProbe::Leader { id, tx, rx }
    }

    /// Retira um cálculo por que já ninguém espera. A cache fica bloqueada durante
    /// a verificação, para que um pedido novo inicie o seu próprio cálculo.
    fn drop_if_abandoned(
        &self,
        key: &CacheKey,
        id: u64,
        tx: &watch::Sender<Option<InflightOutcome>>,
    ) -> bool {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let registered = guard.inflight.get(key).is_some_and(|(i, _)| *i == id);
        // O próprio registo guarda uma cópia do recetor.
        let abandoned = tx.receiver_count() == usize::from(registered);
        if abandoned && registered {
            guard.inflight.remove(key);
        }
        abandoned
    }

    fn clear_inflight(&self, key: &CacheKey, id: u64) {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard
            .inflight
            .get(key)
            .is_some_and(|(cur_id, _)| *cur_id == id)
        {
            guard.inflight.remove(key);
        }
    }

    fn insert(
        &self,
        key: CacheKey,
        computed_fp: Option<DbFingerprint>,
        current_fp: Option<DbFingerprint>,
        body: Bytes,
    ) {
        // Nunca publicar numa geração mais recente uma resposta calculada sobre um snapshot anterior
        if computed_fp != current_fp {
            return;
        }
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.fingerprint != computed_fp {
            guard.entries.clear();
            guard.inflight.clear();
            guard.fingerprint = computed_fp;
        }
        if guard.entries.len() >= self.max_entries {
            let ttl = self.ttl;
            guard.entries.retain(|_, (ts, _)| ts.elapsed() < ttl);
            if guard.entries.len() >= self.max_entries {
                guard.entries.clear();
            }
        }
        guard.entries.insert(key, (Instant::now(), body));
    }
}

fn json_raw_response(body: Bytes) -> Response {
    (
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        body,
    )
        .into_response()
}

async fn singleflight_optional_json<F>(
    state: &AppState,
    cache_key: CacheKey,
    compute_bytes: F,
) -> Result<Option<Response>, ApiError>
where
    F: FnOnce(&Database) -> Result<Option<Bytes>, ApiError> + Send + 'static,
{
    let mut compute_opt = Some(compute_bytes);
    for _attempt in 0..2 {
        let fp = state.db_pool.current_fingerprint();
        let mut rx = match state.resp_cache.probe_or_claim(&cache_key, fp) {
            CacheProbe::Hit(hit) => return Ok(Some(json_raw_response(hit))),
            CacheProbe::Wait(rx) => rx,
            CacheProbe::Leader { id, tx, rx } => {
                let Some(compute_fn) = compute_opt.take() else {
                    state.resp_cache.clear_inflight(&cache_key, id);
                    return Err(ApiError::new(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "Falha interna ao calcular resposta em cache.".to_string(),
                    ));
                };
                let pool = Arc::clone(&state.db_pool);
                let cache = Arc::clone(&state.resp_cache);
                let key_owned = cache_key.clone();
                let calls_sem = matches!(
                    cache_key,
                    CacheKey::FundingCalls { .. }
                        | CacheKey::FundingCall { .. }
                        | CacheKey::PlannedFundingCalls { .. }
                )
                .then(|| Arc::clone(&state.calls_sem));
                // Tarefa destacada: mesmo que o cliente líder cancele o pedido HTTP a meio,
                // o `spawn_blocking` em curso conclui, atualiza a cache e responde aos restantes waiters.
                tokio::spawn(async move {
                    let _cleanup = InflightCleanup {
                        cache: Arc::clone(&cache),
                        key: key_owned.clone(),
                        id,
                    };
                    let _permit = match calls_sem {
                        Some(sem) => {
                            let permit = sem.acquire_owned().await.ok();
                            // Quem fecha a página ou muda a pesquisa liberta o lugar na fila.
                            if cache.drop_if_abandoned(&key_owned, id, &tx) {
                                return;
                            }
                            permit
                        }
                        None => None,
                    };
                    let pool_for_block = Arc::clone(&pool);
                    let join_res = tokio::task::spawn_blocking(move || {
                        let db = pool_for_block.checkout().map_err(ApiError::from)?;
                        let conn_fp = db.fingerprint;
                        let body = compute_fn(&db)?;
                        Ok::<(Option<DbFingerprint>, Option<Bytes>), ApiError>((conn_fp, body))
                    })
                    .await;

                    let outcome = match join_res {
                        Ok(Ok((conn_fp, Some(body)))) => {
                            let fp_now = pool.current_fingerprint();
                            cache.insert(key_owned.clone(), conn_fp, fp_now, body.clone());
                            InflightOutcome::Ok(body)
                        }
                        Ok(Ok((_, None))) => InflightOutcome::NotFound,
                        Ok(Err(api_err)) => InflightOutcome::Err(api_err.status, api_err.message),
                        Err(join_err) => InflightOutcome::Err(
                            StatusCode::INTERNAL_SERVER_ERROR,
                            join_err.to_string(),
                        ),
                    };
                    cache.clear_inflight(&key_owned, id);
                    let _ = tx.send(Some(outcome));
                });
                rx
            }
        };

        if let Ok(val) = rx.wait_for(|v| v.is_some()).await {
            return match val.as_ref().expect("watch aguardou Some") {
                InflightOutcome::Ok(body) => Ok(Some(json_raw_response(body.clone()))),
                InflightOutcome::NotFound => Ok(None),
                InflightOutcome::Err(status, msg) => Err(ApiError::new(*status, msg.clone())),
            };
        }
        // Só ocorre se o worker líder sofrer panic inesperado e largar `tx` sem enviar resultado:
        // tenta mais uma vez com segurança.
    }
    Err(ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        "A consulta concorrente foi interrompida antes de concluir.".to_string(),
    ))
}

pub(super) async fn cached_optional_json_query<T, F>(
    state: &AppState,
    cache_key: CacheKey,
    not_found_msg: String,
    compute: F,
) -> Result<Response, ApiError>
where
    T: Serialize + Send + 'static,
    F: FnOnce(&Database) -> nifrs_core::error::Result<Option<T>> + Send + 'static,
{
    match singleflight_optional_json(state, cache_key, move |db| {
        let val_opt = compute(db).map_err(ApiError::from)?;
        match val_opt {
            Some(val) => {
                let bytes = Bytes::from(serde_json::to_vec(&val).map_err(NifrsError::from)?);
                Ok(Some(bytes))
            }
            None => Ok(None),
        }
    })
    .await?
    {
        Some(resp) => Ok(resp),
        None => Err(ApiError::new(StatusCode::NOT_FOUND, not_found_msg)),
    }
}

pub(super) async fn cached_json_query<T, F>(
    state: &AppState,
    cache_key: CacheKey,
    bad_request_on_other: bool,
    compute: F,
) -> Result<Response, ApiError>
where
    T: Serialize + Send + 'static,
    F: FnOnce(&Database) -> nifrs_core::error::Result<T> + Send + 'static,
{
    match singleflight_optional_json(state, cache_key, move |db| {
        let val = compute(db).map_err(|e| match e {
            NifrsError::Other(msg) if bad_request_on_other => {
                ApiError::new(StatusCode::BAD_REQUEST, msg)
            }
            other => ApiError::from(other),
        })?;
        let bytes = Bytes::from(serde_json::to_vec(&val).map_err(NifrsError::from)?);
        Ok(Some(bytes))
    })
    .await?
    {
        Some(resp) => Ok(resp),
        None => Err(ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Resposta ausente inesperada para consulta obrigatória.".to_string(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::Semaphore;

    #[test]
    fn db_pool_reuses_connections_and_invalidates_cache_on_fingerprint_change() {
        let dir =
            std::env::temp_dir().join(format!("nifrs-serve-pool-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let db_path = dir.join("test.sqlite");
        let _ = fs::remove_file(&db_path);

        // Cria base SQLite mínima
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            nifrs_core::schema::init_schema(&conn).unwrap();
            conn.execute(
                "INSERT INTO entidades (nif, kind, nome_principal) VALUES ('500391670', 'pessoa_coletiva', 'TESTE SA')",
                [],
            )
            .unwrap();
        }

        let pool = Arc::new(DbPool::new(db_path.clone(), 4));
        {
            let db = pool.checkout().unwrap();
            assert_eq!(db.sources_status().unwrap().total_entities, 1);
        }
        // Ligação foi devolvida ao pool
        assert_eq!(pool.inner.lock().unwrap().idle.len(), 1);
        {
            let db = pool.checkout().unwrap();
            assert_eq!(pool.inner.lock().unwrap().idle.len(), 0);
            assert!(db.lookup_nif("500391670", 5).unwrap().is_some());
        }
        assert_eq!(pool.inner.lock().unwrap().idle.len(), 1);

        let cache = ResponseCache::new(Duration::from_secs(60), 16);
        let fp1 = pool.current_fingerprint();
        cache.insert(
            CacheKey::Status,
            fp1,
            fp1,
            Bytes::from_static(b"{\"ok\":1}"),
        );
        assert_eq!(
            cache.get(&CacheKey::Status, fp1).as_deref(),
            Some(b"{\"ok\":1}".as_slice())
        );

        // Chaves estruturadas não colidem com ':' nem confundem grafias distintas de sede ou papel PRR
        let k_papel_colon = CacheKey::Rankings {
            source: "bf",
            ano: None,
            imposto: String::new(),
            papel: ":".into(),
            sede: String::new(),
            cae: String::new(),
            pme: None,
            startup: false,
            limit: 20,
        };
        let k_sede_colon = CacheKey::Rankings {
            source: "bf",
            ano: None,
            imposto: String::new(),
            papel: String::new(),
            sede: ":".into(),
            cae: String::new(),
            pme: None,
            startup: false,
            limit: 20,
        };
        assert_ne!(k_papel_colon, k_sede_colon);
        assert_ne!(
            CacheKey::RegionSummary {
                sede: "Lisboa".into(),
                top: 15
            },
            CacheKey::RegionSummary {
                sede: "LISBOA".into(),
                top: 15
            }
        );

        // Substitui ficheiro SQLite atomicamente (simula `nifrs update`) -> novo fingerprint
        let db_path_new = dir.join("test.sqlite.new");
        {
            let conn = rusqlite::Connection::open(&db_path_new).unwrap();
            nifrs_core::schema::init_schema(&conn).unwrap();
            conn.execute(
                "INSERT INTO entidades (nif, kind, nome_principal) VALUES ('500391670', 'pessoa_coletiva', 'TESTE SA'), ('504615947', 'pessoa_coletiva', 'TESTE 2 SA')",
                [],
            )
            .unwrap();
        }
        fs::rename(&db_path_new, &db_path).unwrap();

        let fp2 = pool.current_fingerprint();
        assert_ne!(fp1, fp2);
        assert_eq!(cache.get(&CacheKey::Status, fp2), None);
        // Resposta calculada sobre fp1 não pode ser publicada quando a geração atual já é fp2
        cache.insert(
            CacheKey::Status,
            fp1,
            fp2,
            Bytes::from_static(b"{\"stale\":true}"),
        );
        assert_eq!(cache.get(&CacheKey::Status, fp2), None);
        {
            let db = pool.checkout().unwrap();
            assert_eq!(db.sources_status().unwrap().total_entities, 2);
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn singleflight_never_loses_wakeup_and_shares_errors_across_concurrent_waiters() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();

        rt.block_on(async {
            // 1. Teste determinístico de lost-wakeup: o líder conclui e larga `tx` ANTES do waiter fazer `.await`
            let cache = ResponseCache::new(Duration::from_secs(60), 16);
            let fp = Some(DbFingerprint {
                len: 100,
                modified: None,
                #[cfg(unix)]
                ino: 1,
            });
            let (id, tx) = match cache.probe_or_claim(&CacheKey::Status, fp) {
                CacheProbe::Leader { id, tx, .. } => (id, tx),
                _ => panic!("esperava Leader"),
            };
            let mut waiter_rx = match cache.probe_or_claim(&CacheKey::Status, fp) {
                CacheProbe::Wait(rx) => rx,
                _ => panic!("esperava Wait"),
            };
            // Líder publica e conclui ANTES de qualquer `.await` no waiter
            cache.insert(CacheKey::Status, fp, fp, Bytes::from_static(b"{\"ok\":1}"));
            cache.clear_inflight(&CacheKey::Status, id);
            let _ = tx.send(Some(InflightOutcome::Ok(Bytes::from_static(b"{\"ok\":1}"))));
            drop(tx);

            let got = tokio::time::timeout(
                Duration::from_millis(200),
                waiter_rx.wait_for(|v| v.is_some()),
            )
            .await
            .expect("waiter não pode bloquear após conclusão do líder")
            .expect("watch deve entregar resultado já publicado");
            assert_eq!(
                *got,
                Some(InflightOutcome::Ok(Bytes::from_static(b"{\"ok\":1}")))
            );

            // 2. Pedidos concorrentes que dão 404 executam a consulta uma única vez, não poluem a cache
            //    e preservam a mensagem 404 com o parâmetro original de cada pedido (ex.: `500391670` vs `PT500391670`)
            let dir = std::env::temp_dir().join(format!(
                "nifrs-serve-sf-test-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir_all(&dir).unwrap();
            let db_path = dir.join("sf.sqlite");
            {
                let conn = rusqlite::Connection::open(&db_path).unwrap();
                nifrs_core::schema::init_schema(&conn).unwrap();
            }
            let state = AppState {
                db_pool: Arc::new(DbPool::new(db_path.clone(), 4)),
                resp_cache: Arc::new(ResponseCache::new(Duration::from_secs(60), 16)),
                vies_cache: Arc::new(Mutex::new(HashMap::new())),
                external_sem: Arc::new(Semaphore::new(2)),
                calls_sem: Arc::new(Semaphore::new(2)),
            };
            let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let raw_inputs = [
                "500391670",
                "PT500391670",
                "500 391 670",
                "PT 500391670",
                "500391670",
                "PT500391670",
            ];
            let mut handles = Vec::new();
            for raw in raw_inputs {
                let st = state.clone();
                let c = Arc::clone(&calls);
                let expected_msg = format!("Nenhum registo encontrado para o NIF {raw}");
                let msg_clone = expected_msg.clone();
                handles.push(tokio::spawn(async move {
                    let res = cached_optional_json_query::<serde_json::Value, _>(
                        &st,
                        CacheKey::Entity {
                            nif: "500391670".into(),
                            limit: 15,
                        },
                        msg_clone,
                        move |_db| {
                            c.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                            std::thread::sleep(Duration::from_millis(40));
                            Ok(None)
                        },
                    )
                    .await;
                    (expected_msg, res)
                }));
            }
            for h in handles {
                let (expected_msg, res) = h.await.unwrap();
                let err = res.unwrap_err();
                assert_eq!(err.status, StatusCode::NOT_FOUND);
                assert_eq!(err.message, expected_msg);
            }
            assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
            assert_eq!(
                state.resp_cache.get(
                    &CacheKey::Entity {
                        nif: "500391670".into(),
                        limit: 15,
                    },
                    state.db_pool.current_fingerprint()
                ),
                None
            );

            // 3. As consultas de avisos nunca ocupam mais do que o seu limite.
            let active = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let peak = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let mut handles = Vec::new();
            for limit in 1..=6 {
                let (st, active, peak) = (state.clone(), Arc::clone(&active), Arc::clone(&peak));
                handles.push(tokio::spawn(async move {
                    let key = CacheKey::FundingCalls { text: None, limit };
                    cached_json_query(&st, key, false, move |_db| {
                        use std::sync::atomic::Ordering::SeqCst;
                        peak.fetch_max(active.fetch_add(1, SeqCst) + 1, SeqCst);
                        std::thread::sleep(Duration::from_millis(20));
                        active.fetch_sub(1, SeqCst);
                        Ok(limit)
                    })
                    .await
                }));
            }
            for h in handles {
                assert!(h.await.unwrap().is_ok());
            }
            assert_eq!(peak.load(std::sync::atomic::Ordering::SeqCst), 2);

            // 4. Um pedido abandonado na fila não chega a ser calculado. Os restantes sim.
            let runs = Arc::new(Mutex::new(Vec::new()));
            let request = |limit: usize| {
                let (st, runs) = (state.clone(), Arc::clone(&runs));
                tokio::spawn(async move {
                    let key = CacheKey::FundingCalls { text: None, limit };
                    cached_json_query(&st, key, false, move |_db| {
                        runs.lock().unwrap().push(limit);
                        Ok(limit)
                    })
                    .await
                })
            };
            let full = state.calls_sem.acquire_many(2).await.unwrap();
            let (gone, shared, kept) = (request(101), request(102), request(102));
            while state.resp_cache.inner.lock().unwrap().inflight.len() < 2 {
                tokio::task::yield_now().await;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
            for abandoned in [gone, shared] {
                abandoned.abort();
                assert!(abandoned.await.is_err_and(|e| e.is_cancelled()));
            }
            drop(full);
            assert!(kept.await.unwrap().is_ok());
            while !state.resp_cache.inner.lock().unwrap().inflight.is_empty() {
                tokio::task::yield_now().await;
            }
            assert_eq!(*runs.lock().unwrap(), [102]);
            assert!(request(101).await.unwrap().is_ok());
            assert_eq!(*runs.lock().unwrap(), [102, 101]);
            let _ = fs::remove_dir_all(&dir);
        });
    }
}
