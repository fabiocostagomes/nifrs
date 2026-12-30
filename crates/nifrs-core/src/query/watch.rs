use chrono::{Datelike, SecondsFormat, Utc};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::Database;
use crate::error::{NifrsError, Result};
use crate::nif::{NifParseOutcome, parse_collective_nif, redact_personal_nifs_in_text};

fn normalize(raw: &str) -> Result<String> {
    match parse_collective_nif(raw) {
        NifParseOutcome::Accepted { nif, .. } => Ok(nif),
        _ => Err(NifrsError::InvalidOrFilteredNif(
            "indica um NIF coletivo válido".into(),
        )),
    }
}

/// O histórico é privado e sobrevive à substituição atómica do snapshot.
pub fn watch_path(db: &Path) -> PathBuf {
    let mut name = db.as_os_str().to_owned();
    name.push(".watch.sqlite");
    name.into()
}

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Watched {
    pub nif: String,
    pub name: String,
    pub since: String,
    pub snapshot: Option<String>,
}
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Change {
    #[cfg_attr(test, schemars(extend("enum" = ["award", "purchase", "contract", "contract_changed", "amendment", "indicator_added", "indicator_changed", "added", "changed"])))]
    pub kind: String,
    pub nif: String,
    pub source: String,
    pub key: String,
    pub detected_at: String,
    pub snapshot: Option<String>,
    pub previous: Option<Value>,
    pub current: Value,
}

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct ChangeGroup {
    pub nif: String,
    pub name: String,
    pub source: String,
    pub kind: String,
    pub count: usize,
}

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct WatchSummary {
    pub days: u32,
    pub total: usize,
    pub groups: Vec<ChangeGroup>,
}

// Os registos anteriores à v0.14 não distinguem os dois papéis no BASE.
const KIND: &str = "CASE
    WHEN source='base' AND json_extract(current,'$[0].adjudicatario')=1
        AND (previous IS NULL OR json_extract(previous,'$[0].adjudicatario')=0) THEN 'award'
    WHEN source='base' AND previous IS NOT NULL THEN 'contract_changed'
    WHEN source='base' AND json_extract(current,'$[0].adjudicante')=1 THEN 'purchase'
    WHEN source='base' THEN 'contract'
    WHEN source='base_modificacoes' THEN 'amendment'
    WHEN source IN ('acss','cordis','ted') AND previous IS NULL THEN 'indicator_added'
    WHEN source IN ('acss','cordis','ted') THEN 'indicator_changed'
    WHEN previous IS NULL THEN 'added' ELSE 'changed' END";

/// Filtros do painel local. Zero inclui também registos sem valor monetário.
#[derive(Debug, Default, serde::Deserialize)]
pub struct WatchFilter {
    pub nif: Option<String>,
    pub source: Option<String>,
    pub kind: Option<String>,
    pub min_cents: Option<u64>,
    pub days: Option<u32>,
    pub offset: Option<usize>,
}

pub const MAX_WATCH_CENTS: u64 = 9_007_199_254_740_991;

/// Resumo de todo o intervalo filtrado e uma página de alterações,
/// sem a lista de outras entidades nem as preferências de notificações.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct WatchPage {
    pub summary: WatchSummary,
    pub series: BTreeMap<String, [usize; 3]>,
    pub changes: Vec<Change>,
    /// Montante de referência em cêntimos, pela mesma ordem de changes.
    pub amounts: Vec<Option<i64>>,
    pub offset: usize,
}

// O montante de referência é o maior valor atual entre as linhas da mesma
// chave. Nunca somar parcelas pagas a um total aprovado ou contratado.
const AMOUNT_CENTS: &str = "(SELECT max(CAST(round(100 * CASE source
    WHEN 'base' THEN coalesce(j.value->>'preco_final',j.value->>'preco')
    WHEN 'base_modificacoes' THEN j.value->>'preco'
    WHEN 'prr' THEN coalesce(j.value->>'contratado',j.value->>'pago')
    WHEN 'pt2030' THEN coalesce(j.value->>'aprovado',j.value->>'executado',j.value->>'pago')
    WHEN 'pt2020' THEN coalesce(j.value->>'aprovado_operacao',j.value->>'executado_operacao')
    WHEN 'eu_fts' THEN coalesce(j.value->>'contratado',j.value->>'consumido')
    WHEN 'igf' THEN j.value->>'valor'
    WHEN 'beneficios_fiscais' THEN j.value->>'valor'
    END) AS INTEGER)) FROM json_each(current) j)";

fn since(days: u32) -> Result<String> {
    if !(1..=36500).contains(&days) {
        return Err(NifrsError::Other("Usa 1 a 36500 dias".into()));
    }
    Ok((Utc::now() - chrono::Duration::days(days.into()))
        .to_rfc3339_opts(SecondsFormat::Secs, true))
}

pub struct WatchList(Connection);

const WATCH_SCHEMA: u32 = 1;

fn check_schema(db: &Database) -> Result<()> {
    if db.schema_version()?.unwrap_or(0) < 11 {
        return Err(NifrsError::Other(
            "O acompanhamento requer uma base v11 ou posterior".into(),
        ));
    }
    Ok(())
}

impl WatchList {
    /// A consulta pela Web nunca cria nem migra o histórico.
    pub fn open_readonly(path: &Path) -> Result<Self> {
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        if conn.query_row("PRAGMA application_id", [], |r| r.get::<_, i64>(0))? != 0x4E465257 {
            return Err(NifrsError::Other("Ficheiro de histórico inválido".into()));
        }
        Ok(Self(conn))
    }

    pub fn open(path: &Path) -> Result<Self> {
        if path.is_symlink() {
            return Err(NifrsError::Other(
                "O histórico não pode ser uma ligação simbólica".into(),
            ));
        }
        #[cfg(unix)]
        if path != Path::new(":memory:") && !path.exists() {
            use std::os::unix::fs::OpenOptionsExt;
            if let Err(e) = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(path)
                && e.kind() != std::io::ErrorKind::AlreadyExists
            {
                return Err(e.into());
            }
        }
        let mut conn = Connection::open_with_flags(
            path,
            OpenFlags::default() | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        conn.busy_timeout(std::time::Duration::from_secs(15))?;
        conn.execute_batch("PRAGMA foreign_keys=ON; PRAGMA secure_delete=ON;")?;
        // A migração e a identificação do ficheiro têm de sobreviver juntas a
        // uma interrupção. Só a primeira abertura altera o esquema privado.
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let application: i64 = tx.query_row("PRAGMA application_id", [], |r| r.get(0))?;
        if application != 0x4E465257
            && (application != 0
                || tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema)", [], |r| {
                    r.get::<_, bool>(0)
                })?)
        {
            return Err(NifrsError::Other(
                "O ficheiro de histórico já pertence a outra aplicação".into(),
            ));
        }
        let version: u32 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > WATCH_SCHEMA || (application == 0 && version != 0) {
            return Err(NifrsError::Other("Versão do histórico incompatível".into()));
        }
        if version == 0 {
            tx.execute_batch(
                "
                PRAGMA application_id=0x4E465257;
                CREATE TABLE IF NOT EXISTS watched(
                    nif TEXT PRIMARY KEY, name TEXT NOT NULL, since TEXT NOT NULL, snapshot TEXT
                );
                CREATE TABLE IF NOT EXISTS observed(
                    nif TEXT NOT NULL REFERENCES watched ON DELETE CASCADE,
                    source TEXT NOT NULL, item TEXT NOT NULL, payload TEXT NOT NULL,
                    PRIMARY KEY(nif,source,item)
                ) WITHOUT ROWID;
                CREATE TABLE IF NOT EXISTS changes(
                    id INTEGER PRIMARY KEY,nif TEXT NOT NULL REFERENCES watched ON DELETE CASCADE,
                    source TEXT NOT NULL,item TEXT NOT NULL,detected_at TEXT NOT NULL,
                    snapshot TEXT,previous TEXT,current TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS changes_by_nif ON changes(nif,id);
                CREATE INDEX IF NOT EXISTS changes_by_date ON changes(detected_at);
                CREATE TABLE IF NOT EXISTS indicator_baselines(
                    nif TEXT PRIMARY KEY REFERENCES watched ON DELETE CASCADE
                );
                CREATE TABLE IF NOT EXISTS notification_settings(
                    id INTEGER PRIMARY KEY CHECK(id=1), mode TEXT NOT NULL CHECK(mode IN ('on','weekly','off'))
                );
                CREATE TABLE IF NOT EXISTS notification_queue(
                    change_id INTEGER PRIMARY KEY REFERENCES changes(id) ON DELETE CASCADE
                );
                CREATE TRIGGER IF NOT EXISTS enqueue_change AFTER INSERT ON changes
                    WHEN EXISTS(SELECT 1 FROM notification_settings WHERE mode!='off')
                    BEGIN INSERT INTO notification_queue VALUES(NEW.id); END;
            ",
            )?;
            tx.pragma_update(None, "user_version", WATCH_SCHEMA)?;
        }
        tx.commit()?;
        Ok(Self(conn))
    }

    pub fn notification_mode(&self) -> Result<String> {
        Ok(self.0.query_row(
            "SELECT COALESCE((SELECT mode FROM notification_settings),'off')",
            [],
            |r| r.get(0),
        )?)
    }

    pub fn set_notifications(&mut self, mode: &str) -> Result<()> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tx.execute(
            "INSERT INTO notification_settings VALUES(1,?1)
                 ON CONFLICT(id) DO UPDATE SET mode=excluded.mode WHERE mode!=excluded.mode",
            [mode],
        )? > 0
        {
            tx.execute("DELETE FROM notification_queue", [])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// O aviso semanal abrange apenas semanas UTC completas. Uma falha do
    /// ambiente gráfico deixa o lote disponível para a próxima sincronização.
    pub fn deliver_pending(
        &mut self,
        send: impl FnOnce(usize, usize) -> Result<()>,
    ) -> Result<bool> {
        self.deliver_at(Utc::now().date_naive(), send)
    }

    fn deliver_at(
        &mut self,
        today: chrono::NaiveDate,
        send: impl FnOnce(usize, usize) -> Result<()>,
    ) -> Result<bool> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mode: Option<String> = tx
            .query_row("SELECT mode FROM notification_settings", [], |r| r.get(0))
            .optional()?;
        let cutoff = match mode.as_deref() {
            Some("on") => None,
            Some("weekly") => {
                let monday =
                    today - chrono::Duration::days(today.weekday().num_days_from_monday().into());
                Some(format!("{monday}T00:00:00Z"))
            }
            _ => return Ok(false),
        };
        let (count, entities) = tx.query_row(
            "SELECT count(*),count(DISTINCT nif)
            FROM notification_queue JOIN changes ON id=change_id
            WHERE ?1 IS NULL OR detected_at<?1",
            [&cutoff],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if count == 0 {
            return Ok(false);
        }
        send(count, entities)?;
        tx.execute(
            "DELETE FROM notification_queue WHERE ?1 IS NULL OR
                    (SELECT detected_at FROM changes WHERE id=change_id)<?1",
            [&cutoff],
        )?;
        tx.commit()?;
        Ok(true)
    }

    pub fn list(&self) -> Result<Vec<Watched>> {
        let mut query = self
            .0
            .prepare("SELECT nif,name,since,snapshot FROM watched ORDER BY nif")?;
        Ok(query
            .query_map([], |r| {
                Ok(Watched {
                    nif: r.get(0)?,
                    name: r.get(1)?,
                    since: r.get(2)?,
                    snapshot: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn remove(&self, raw: &str) -> Result<bool> {
        Ok(self
            .0
            .execute("DELETE FROM watched WHERE nif=?1", [normalize(raw)?])?
            != 0)
    }

    /// Evita apagar uma subscrição substituída desde a abertura do painel.
    pub fn remove_if_unchanged(&self, raw: &str, since: &str) -> Result<bool> {
        Ok(self.0.execute(
            "DELETE FROM watched WHERE nif=?1 AND since=?2",
            params![normalize(raw)?, since],
        )? != 0)
    }

    pub fn add(&mut self, db: &Database, raw: &str) -> Result<bool> {
        let id = normalize(raw)?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let _read = db.read_snapshot()?;
        check_schema(db)?;
        let name = entity_name(db, &id)?.ok_or(NifrsError::EntityNotFound)?;
        let now = Utc::now().to_rfc3339_opts(SecondsFormat::Nanos, true);
        let added = tx.execute(
            "INSERT OR IGNORE INTO watched(nif,name,since) VALUES(?1,?2,?3)",
            params![id, name, now],
        )? > 0;
        if added {
            observe(&tx, db, &id, &name, &now, db.built_at()?.as_deref(), false)?;
        }
        tx.commit()?;
        Ok(added)
    }

    /// Compara apenas registos presentes. Uma edição ausente não prova uma remoção.
    pub fn sync(&mut self, db: &Database) -> Result<usize> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let _read = db.read_snapshot()?;
        let stamp = db.built_at()?;
        let parsed = stamp
            .as_deref()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok());
        let now = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
        // Filtrar a edição já vista numa consulta, sem uma ida ao SQLite por NIF.
        // Uma data ausente ou ambígua obriga a comparar as observações.
        let rows = {
            let mut query = tx.prepare(
                "SELECT nif,snapshot,(?2 AND b.nif IS NULL) AS needs_baseline
                 FROM watched LEFT JOIN indicator_baselines b USING(nif)
                 WHERE ?1 IS NULL OR snapshot IS NOT ?1 OR needs_baseline
                 ORDER BY nif",
            )?;
            query
                .query_map(
                    params![parsed.and(stamp.as_deref()), db.caps.has_public_indicators],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, Option<String>>(1)?,
                            r.get::<_, bool>(2)?,
                        ))
                    },
                )?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        let mut total = 0;
        if !rows.is_empty() {
            check_schema(db)?;
        }
        for (id, previous, needs_baseline) in rows {
            if let (Some(a), Some(b)) = (previous.as_deref(), parsed)
                && let Ok(a) = chrono::DateTime::parse_from_rfc3339(a)
                && (a > b || (a == b && !needs_baseline))
            {
                continue;
            }
            if let Some(name) = entity_name(db, &id)? {
                total += observe(&tx, db, &id, &name, &now, stamp.as_deref(), true)?;
            }
        }
        tx.commit()?;
        Ok(total)
    }

    pub fn summary(&self, raw: Option<&str>, days: u32) -> Result<WatchSummary> {
        self.summary_since(raw, days, &since(days)?)
    }

    fn summary_since(&self, raw: Option<&str>, days: u32, cutoff: &str) -> Result<WatchSummary> {
        let id = raw.map(normalize).transpose()?;
        let mut query = self.0.prepare(&format!(
            "SELECT nif,name,source,{KIND} AS kind,count(*)
             FROM changes JOIN watched USING(nif)
             WHERE (?1 IS NULL OR nif=?1) AND detected_at>=?2
             GROUP BY nif,source,kind ORDER BY nif,source,kind"
        ))?;
        let groups = query
            .query_map(params![id, cutoff], |r| {
                Ok(ChangeGroup {
                    nif: r.get(0)?,
                    name: r.get(1)?,
                    source: r.get(2)?,
                    kind: r.get(3)?,
                    count: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(WatchSummary {
            days,
            total: groups.iter().map(|g| g.count).sum(),
            groups,
        })
    }

    /// Uma preferência opcional por entidade. O histórico v1 continua legível
    /// pelos executáveis anteriores e mantém os avisos que já estavam em fila.
    pub fn set_threshold(&mut self, raw: &str, cents: u64) -> Result<bool> {
        let nif = normalize(raw)?;
        if cents > MAX_WATCH_CENTS {
            return Err(NifrsError::Other("Montante demasiado elevado".into()));
        }
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if !tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM watched WHERE nif=?1)",
            [&nif],
            |r| r.get::<_, bool>(0),
        )? {
            return Ok(false);
        }
        tx.execute_batch(&format!(
            "CREATE TABLE IF NOT EXISTS watch_thresholds(
                nif TEXT PRIMARY KEY REFERENCES watched ON DELETE CASCADE,
                cents INTEGER NOT NULL CHECK(cents>0)
             );
             CREATE TRIGGER IF NOT EXISTS apply_watch_threshold AFTER INSERT ON notification_queue
             WHEN EXISTS(SELECT 1 FROM changes JOIN watch_thresholds USING(nif)
                WHERE id=NEW.change_id AND coalesce({AMOUNT_CENTS},0)<cents)
             BEGIN DELETE FROM notification_queue WHERE change_id=NEW.change_id; END;"
        ))?;
        if cents == 0 {
            tx.execute("DELETE FROM watch_thresholds WHERE nif=?1", [nif])?;
        } else {
            tx.execute(
                "INSERT INTO watch_thresholds VALUES(?1,?2)
                ON CONFLICT(nif) DO UPDATE SET cents=excluded.cents",
                params![nif, cents],
            )?;
        }
        tx.commit()?;
        Ok(true)
    }

    fn has_table(&self, name: &str) -> Result<bool> {
        Ok(self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name=?1)",
            [name],
            |r| r.get(0),
        )?)
    }

    fn thresholds(&self) -> Result<BTreeMap<String, u64>> {
        if !self.has_table("watch_thresholds")? {
            return Ok(BTreeMap::new());
        }
        let mut stmt = self.0.prepare("SELECT nif,cents FROM watch_thresholds")?;
        Ok(stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn page(&self, filter: &WatchFilter, limit: usize) -> Result<WatchPage> {
        let tx = self.0.unchecked_transaction()?;
        let page = self.read_page(filter, limit, &self.list()?)?;
        tx.commit()?;
        Ok(page)
    }

    /// O resumo, a série e a página de detalhe partilham a mesma leitura.
    /// Só se descodificam os valores anteriores e atuais da página pedida.
    fn read_page(
        &self,
        filter: &WatchFilter,
        limit: usize,
        watched: &[Watched],
    ) -> Result<WatchPage> {
        let days = filter.days.unwrap_or(7);
        let cutoff = since(days)?;
        let id = filter.nif.as_deref().map(normalize).transpose()?;
        let minimum = filter.min_cents.unwrap_or_default();
        let offset = filter.offset.unwrap_or_default();
        if minimum > MAX_WATCH_CENTS || !(1..=10000).contains(&limit) {
            return Err(NifrsError::Other("Montante ou limite inválido".into()));
        }
        let names = watched
            .iter()
            .map(|w| (w.nif.as_str(), w.name.as_str()))
            .collect::<BTreeMap<_, _>>();
        let mut totals = BTreeMap::new();
        let mut series = BTreeMap::<String, [usize; 3]>::new();
        let mut changes = Vec::new();
        let mut amounts = Vec::new();
        let mut total = 0;
        {
            let mut query = self.0.prepare(&format!(
                "SELECT nif,source,item,detected_at,snapshot,previous,current,
                {KIND} AS event_kind,{AMOUNT_CENTS} AS amount_cents
                FROM changes WHERE (?1 IS NULL OR nif=?1) AND detected_at>=?2
                AND (?3 IS NULL OR source=?3) AND (?4 IS NULL OR event_kind=?4)
                AND (?5=0 OR amount_cents>=?5) ORDER BY id DESC"
            ))?;
            let mut rows = query.query(params![id, cutoff, filter.source, filter.kind, minimum])?;
            while let Some(row) = rows.next()? {
                let source: String = row.get(1)?;
                let category = match source.as_str() {
                    "base" | "base_modificacoes" => 0,
                    "prr" | "pt2030" | "pt2020" | "eu_fts" | "igf" => 1,
                    _ => 2,
                };
                let date: String = row.get(3)?;
                series.entry(date.chars().take(10).collect()).or_default()[category] += 1;
                let key = (row.get::<_, String>(0)?, source, row.get::<_, String>(7)?);
                *totals.entry(key).or_insert(0usize) += 1;
                if total >= offset && changes.len() < limit {
                    changes.push(read_change(row)?);
                    amounts.push(row.get::<_, Option<i64>>(8)?);
                }
                total += 1;
            }
        }
        let groups = totals
            .into_iter()
            .map(|((nif, source, kind), count)| ChangeGroup {
                name: names.get(nif.as_str()).copied().unwrap_or_default().into(),
                nif,
                source,
                kind,
                count,
            })
            .collect();
        Ok(WatchPage {
            summary: WatchSummary {
                days,
                total,
                groups,
            },
            series,
            changes,
            amounts,
            offset,
        })
    }

    pub fn dashboard(&self, filter: &WatchFilter, limit: usize) -> Result<Value> {
        let tx = self.0.unchecked_transaction()?;
        let watched = self.list()?;
        let page = self.read_page(filter, limit, &watched)?;
        let mode = if self.has_table("notification_settings")? {
            self.notification_mode()?
        } else {
            "off".into()
        };
        let result = serde_json::json!({
            "watched":watched, "summary":page.summary, "series":page.series,
            "changes":page.changes, "amounts":page.amounts, "offset":page.offset,
            "thresholds":self.thresholds()?, "mode":mode
        });
        tx.commit()?;
        Ok(result)
    }

    pub fn history(&self, raw: Option<&str>, days: u32, limit: usize) -> Result<Value> {
        self.dashboard(
            &WatchFilter {
                nif: raw.map(str::to_owned),
                days: Some(days),
                ..Default::default()
            },
            limit,
        )
    }

    pub fn changes(&self, raw: Option<&str>, days: u32, limit: usize) -> Result<Vec<Change>> {
        self.changes_since(raw, &since(days)?, limit)
    }

    fn changes_since(&self, raw: Option<&str>, cutoff: &str, limit: usize) -> Result<Vec<Change>> {
        let id = raw.map(normalize).transpose()?;
        if !(1..=10000).contains(&limit) {
            return Err(NifrsError::Other("Usa um limite entre 1 e 10000".into()));
        }
        let mut query = self.0.prepare(&format!(
            "SELECT nif,source,item,detected_at,snapshot,previous,current,{KIND} FROM changes
           WHERE (?1 IS NULL OR nif=?1) AND detected_at>=?2 ORDER BY id DESC LIMIT ?3"
        ))?;
        let mut rows = query.query(params![id, cutoff, limit])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            out.push(read_change(r)?);
        }
        Ok(out)
    }
}

fn read_change(r: &rusqlite::Row<'_>) -> Result<Change> {
    Ok(Change {
        kind: r.get(7)?,
        nif: r.get(0)?,
        source: r.get(1)?,
        key: r.get(2)?,
        detected_at: r.get(3)?,
        snapshot: r.get(4)?,
        previous: r
            .get::<_, Option<String>>(5)?
            .as_deref()
            .map(serde_json::from_str)
            .transpose()?,
        current: serde_json::from_str(&r.get::<_, String>(6)?)?,
    })
}

fn entity_name(db: &Database, id: &str) -> Result<Option<String>> {
    Ok(db
        .conn
        .prepare_cached("SELECT nome_principal FROM entidades WHERE nif=?1")?
        .query_row([id], |r| r.get::<_, String>(0))
        .optional()?
        .map(|s| redact_personal_nifs_in_text(&s)))
}

fn observe(
    tx: &Connection,
    db: &Database,
    id: &str,
    name: &str,
    now: &str,
    stamp: Option<&str>,
    notify: bool,
) -> Result<usize> {
    let mut count = 0;
    let mut lookup =
        tx.prepare_cached("SELECT payload FROM observed WHERE nif=?1 AND source=?2 AND item=?3")?;
    let mut save = tx.prepare_cached("INSERT OR REPLACE INTO observed VALUES (?1,?2,?3,?4)")?;
    let mut event = tx.prepare_cached(
        "INSERT INTO changes(nif,source,item,detected_at,snapshot,previous,current)
        VALUES(?1,?2,?3,?4,?5,?6,?7)",
    )?;
    let indicators = if db.caps.has_public_indicators {
        INDICATORS
    } else {
        &[]
    };
    let first = !indicators.is_empty()
        && tx
            .prepare_cached("INSERT OR IGNORE INTO indicator_baselines VALUES(?1)")?
            .execute([id])?
            > 0;
    for &(source, sql) in QUERIES.iter().chain(indicators) {
        let baseline = first && indicators.iter().any(|&(s, _)| s == source);
        let mut stmt = db.conn.prepare_cached(sql)?;
        let mut rows = stmt.query([id])?;
        let mut grouped = BTreeMap::<String, Vec<String>>::new();
        while let Some(r) = rows.next()? {
            let key = r.get::<_, String>(0)?;
            let mut value = r.get::<_, String>(1)?;
            if source == "entidade" {
                value = redact_personal_nifs_in_text(&value);
            }
            grouped.entry(key).or_default().push(value);
        }
        for (key, mut values) in grouped {
            // Evitar falsos positivos quando muda a ordem das linhas na origem.
            values.sort_unstable();
            let current = format!("[{}]", values.join(","));
            let previous: Option<String> = lookup
                .query_row(params![id, source, key], |r| r.get(0))
                .optional()?;
            if previous.as_deref() == Some(&current) {
                continue;
            }
            if notify
                && !baseline
                && !only_new_roles(source, previous.as_deref(), &current)?
                && !only_name_repair(source, previous.as_deref(), &current)?
            {
                event.execute(params![id, source, key, now, stamp, previous, current])?;
                count += 1;
            }
            save.execute(params![id, source, key, current])?;
        }
    }
    tx.prepare_cached("UPDATE watched SET name=?2,snapshot=?3 WHERE nif=?1")?
        .execute(params![id, name, stamp])?;
    Ok(count)
}
// A inclusão dos papéis no resumo de um contrato antigo não é uma alteração.
fn only_new_roles(source: &str, previous: Option<&str>, current: &str) -> Result<bool> {
    let Some(previous) = previous else {
        return Ok(false);
    };
    if source != "base" || previous.contains("\"adjudicatario\":") {
        return Ok(false);
    }
    let mut value: Value = serde_json::from_str(current)?;
    if let Some(fields) = value[0].as_object_mut() {
        fields.remove("adjudicatario");
        fields.remove("adjudicante");
    }
    Ok(value == serde_json::from_str::<Value>(previous)?)
}

// Corrigir um nome mal lido na origem não é uma novidade sobre a entidade.
fn only_name_repair(source: &str, previous: Option<&str>, current: &str) -> Result<bool> {
    let Some(previous) = previous.filter(|_| source == "entidade") else {
        return Ok(false);
    };
    let mut old: Value = serde_json::from_str(previous)?;
    let new: Value = serde_json::from_str(current)?;
    let repaired = match (old[0]["nome"].as_str(), new[0]["nome"].as_str()) {
        (Some(a), Some(b)) => crate::texto::is_name_repair(a, b),
        _ => false,
    };
    old[0]["nome"] = new[0]["nome"].clone();
    Ok(repaired && old == new)
}

const INDICATORS: &[(&str, &str)] = &[
    (
        "acss",
        "SELECT json_array(j.value->>'ano',j.value->>'area'),
        json_object('atos',j.value->>'atos','requisicoes',j.value->>'requisicoes')
        FROM public_indicators i,json_each(i.payload) j WHERE i.nif=?1 AND i.source='acss'",
    ),
    (
        "cordis",
        "SELECT j.value->>'projeto',json_object('papel',j.value->>'papel')
        FROM public_indicators i,json_each(i.payload) j WHERE i.nif=?1 AND i.source='cordis'",
    ),
    (
        "ted",
        "SELECT json_array(j.value->>'anuncio',j.value->>'contrato'),
        json_object('data',j.value->>'data','pais_comprador',j.value->>'pais_comprador')
        FROM public_indicators i,json_each(i.payload) j WHERE i.nif=?1 AND i.source='ted'",
    ),
];

// Cada consulta produz uma chave estável da fonte e um resumo JSON. Nenhum
// identificador local de linha é comparável entre duas importações.
const QUERIES: &[(&str, &str)] = &[
    ("entidade", "SELECT nif,json_object('nome',nome_principal,'cae',cae,'sede',sede,'pme',pme)
        FROM entidades WHERE nif=?1"),
    ("base", "SELECT c.id_contrato,json_object('ano',c.ano,'estado',c.estado,'preco',c.preco_contratual,
        'assinatura',c.data_celebracao,'fim',c.data_fecho,'preco_final',c.preco_total_efetivo,
        'adjudicatario',EXISTS(SELECT 1 FROM base_contrato_partes p WHERE p.id_contrato=c.id_contrato
            AND p.nif=?1 AND p.papel='adjudicatario'),
        'adjudicante',EXISTS(SELECT 1 FROM base_contrato_partes p WHERE p.id_contrato=c.id_contrato
            AND p.nif=?1 AND p.papel='adjudicante'))
        FROM base_contratos c WHERE c.id_contrato IN
        (SELECT id_contrato FROM base_contrato_partes WHERE nif=?1)"),
    ("base_modificacoes", "SELECT json_array(id_contrato,data_modificacao,tipo_ato),
        json_object('publicacao',data_publicacao,'preco',preco_alterado,'prazo',prazo_alterado)
        FROM base_modificacoes WHERE id_contrato IN
        (SELECT id_contrato FROM base_contrato_partes WHERE nif=?1)"),
    ("prr", "SELECT json_array(cd_projeto,papel_entidade),json_object('contratado',valor_contratado,'pago',valor_pago)
        FROM prr_entidades WHERE nif=?1"),
    ("pt2030", "SELECT json_array(codigo_operacao,papel),json_object('aprovado',fundo_aprovado,
        'executado',fundo_executado,'pago',fundo_pago) FROM pt2030_entidades WHERE nif=?1"),
    ("pt2020", "SELECT b.codigo_operacao,json_object('percentagem',b.percentagem,'estado',o.estado,
        'aprovado_operacao',o.apoio_aprovado,'executado_operacao',o.apoio_executado)
        FROM pt2020_beneficiarios b JOIN pt2020_operacoes o USING(codigo_operacao) WHERE b.nif=?1"),
    ("eu_fts", "SELECT json_array(ano,ref_compromisso_legal,project_id,programa),
        json_object('contratado',montante_contratado,'consumido',montante_consumido)
        FROM eu_fts_grants WHERE nif=?1"),
    ("igf", "SELECT json_array(ano,tipo,nif_concedente,nif_beneficiario,data_decisao),
        json_object('valor',valor) FROM subvencoes WHERE nif_beneficiario=?1 OR nif_concedente=?1"),
    ("beneficios_fiscais", "SELECT json_array(b.ano,t.imposto,t.sub_imposto,t.categoria,t.beneficio),
        json_object('valor',b.valor,'retgs',b.retgs)
        FROM beneficios_fiscais b JOIN beneficios_fiscais_tipos t ON b.tipo_id=t.id WHERE b.nif=?1"),
    ("gleif", "SELECT lei,json_object('estado',entity_status,'registo',registration_status,
        'forma',legal_form_elf,'bic',bic) FROM gleif_entidades WHERE nif=?1"),
    ("gleif_relacoes", "SELECT json_array(child_lei,parent_lei,rel_type),json_object('estado',rel_status,
        'registo',reg_status,'inicio',start_date,'fim',end_date,'percentagem',ownership_pct)
        FROM gleif_relacoes WHERE child_lei IN (SELECT lei FROM gleif_entidades WHERE nif=?1)
        OR parent_lei IN (SELECT lei FROM gleif_entidades WHERE nif=?1)"),
];
#[cfg(test)]
mod tests;
