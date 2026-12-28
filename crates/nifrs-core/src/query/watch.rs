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

    /// O resumo, a série e a página de detalhe partilham a mesma leitura.
    /// Só se descodificam os valores anteriores e atuais da página pedida.
    pub fn dashboard(&self, filter: &WatchFilter, limit: usize) -> Result<Value> {
        let days = filter.days.unwrap_or(7);
        let cutoff = since(days)?;
        let id = filter.nif.as_deref().map(normalize).transpose()?;
        let minimum = filter.min_cents.unwrap_or_default();
        let offset = filter.offset.unwrap_or_default();
        if minimum > MAX_WATCH_CENTS || !(1..=10000).contains(&limit) {
            return Err(NifrsError::Other("Montante ou limite inválido".into()));
        }
        let tx = self.0.unchecked_transaction()?;
        let watched = self.list()?;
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
            let mut query = tx.prepare(&format!(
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
        let mode = if self.has_table("notification_settings")? {
            self.notification_mode()?
        } else {
            "off".into()
        };
        let result = serde_json::json!({
            "watched":watched, "summary":WatchSummary{days,total,groups},
            "series":series, "changes":changes, "amounts":amounts, "offset":offset,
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
mod tests {
    use super::*;
    const ID: &str = "506811913";
    fn fixture() -> Database {
        let conn = Connection::open_in_memory().unwrap();
        crate::schema::init_schema(&conn).unwrap();
        conn.execute_batch("
            INSERT INTO entidades(nif,kind,nome_principal) VALUES('506811913','pessoa_coletiva','A');
            INSERT INTO base_contratos(id_contrato,ano,preco_contratual) VALUES ('C1',2024,10.0);
            INSERT INTO base_contrato_partes(id_contrato,nif,papel) VALUES ('C1','506811913','adjudicante');
            INSERT INTO meta VALUES('built_at','2026-01-01T10:00:00Z');
        ").unwrap();
        Database::from_connection(conn, ":memory:".into()).unwrap()
    }
    #[test]
    fn repaired_names_are_not_news() {
        let row = |nome: &str, cae: &str| {
            serde_json::json!([{"nome": nome, "cae": cae, "sede": null, "pme": null}]).to_string()
        };
        let check =
            |old: String, new: String| only_name_repair("entidade", Some(&old), &new).unwrap();
        assert!(check(row("A &amp; B", "1"), row("A & B", "1")));
        assert!(check(
            row("ortugal, Lda.", "1"),
            row("Medtronic Portugal, Lda.", "1")
        ));
        assert!(!check(row("A &amp; B", "1"), row("A & B", "2")));
        assert!(!check(row("A", "1"), row("B", "1")));
        assert!(!only_name_repair("base", Some("[]"), "[]").unwrap());
    }
    #[test]
    fn history_only_starts_after_opt_in_and_is_idempotent() {
        let db = fixture();
        let mut list = WatchList::open(Path::new(":memory:")).unwrap();
        assert!(list.add(&db, "123456789").is_err());
        assert!(list.add(&db, ID).unwrap());
        assert!(!list.add(&db, ID).unwrap());
        assert!(list.changes(None, 30, 10).unwrap().is_empty());
        db.conn
            .execute_batch(
                "
            UPDATE meta SET value='2026-01-02T10:00:00Z' WHERE key='built_at';
            UPDATE base_contratos SET preco_contratual=99.0;
            INSERT INTO base_modificacoes(id_contrato,ano,tipo_ato) VALUES('C1',2026,'Modificação');
        ",
            )
            .unwrap();
        assert_eq!(list.sync(&db).unwrap(), 2);
        assert_eq!(list.sync(&db).unwrap(), 0);
        let items = list.changes(Some(ID), 1, 10).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].previous.as_ref().unwrap()[0]["preco"], 10.0);
        assert_eq!(items[1].current[0]["preco"], 99.0);
        assert_eq!(items[0].source, "base_modificacoes");
        assert_eq!(items[0].kind, "amendment");
        assert_eq!(items[1].kind, "contract_changed");
        assert!(items[0].previous.is_none());
        db.conn
            .execute_batch(
                "
            UPDATE meta SET value='2026-01-03T10:00:00Z' WHERE key='built_at';
            DELETE FROM base_contrato_partes;
        ",
            )
            .unwrap();
        assert_eq!(list.sync(&db).unwrap(), 0);
        assert!(list.remove(ID).unwrap());
        assert!(list.changes(None, 1, 100).unwrap().is_empty());
    }
    #[test]
    fn failed_refresh_is_atomic_and_older_database_does_not_reverse_history() {
        let db = fixture();
        let mut list = WatchList::open(Path::new(":memory:")).unwrap();
        list.add(&db, ID).unwrap();
        db.conn
            .execute_batch(
                "
            UPDATE meta SET value='2025-01-02T10:00:00Z' WHERE key='built_at';
            UPDATE entidades SET nome_principal='B';
        ",
            )
            .unwrap();
        assert_eq!(list.sync(&db).unwrap(), 0);
        db.conn
            .execute_batch(
                "
            UPDATE meta SET value='2026-01-02T10:00:00Z' WHERE key='built_at';
            DROP TABLE gleif_relacoes;
        ",
            )
            .unwrap();
        assert!(list.sync(&db).is_err());
        assert_eq!(list.list().unwrap()[0].name, "A");
        assert!(list.changes(None, 30, 100).unwrap().is_empty());
    }
    #[test]
    fn upgrading_preserves_contracts_and_baselines_indicators_even_on_same_edition() {
        let mut db = fixture();
        let mut list = WatchList::open(Path::new(":memory:")).unwrap();
        list.add(&db, ID).unwrap();
        list.0
            .execute_batch(
                "UPDATE observed SET payload=json_remove(payload,
            '$[0].adjudicatario','$[0].adjudicante') WHERE source='base'",
            )
            .unwrap();
        db.conn.execute_batch(r#"
            CREATE TABLE public_indicators(nif,source,payload);
            INSERT INTO public_indicators VALUES
            ('506811913','acss','[{"ano":"2025","area":"Teste","atos":5,"requisicoes":3}]'),
            ('506811913','cordis','[{"projeto":"101004829","papel":"participant"},{"projeto":"101004829","papel":"coordinator"}]'),
            ('506811913','ted','[{"anuncio":"00129163-2025","data":"2025-02-26","pais_comprador":"ITA","contrato":"CON-0001"}]');
        "#).unwrap();
        db.caps.has_public_indicators = true;
        assert_eq!(list.sync(&db).unwrap(), 0);
        db.conn.execute_batch(r#"
            UPDATE meta SET value='2026-01-03T10:00:00Z' WHERE key='built_at';
            UPDATE public_indicators SET payload=json_set(payload,'$[0].atos',7) WHERE source='acss';
            UPDATE public_indicators SET payload=json_array(payload->1,payload->0) WHERE source='cordis';
            UPDATE public_indicators SET payload=json_set(payload,'$[0].contrato','CON-0002') WHERE source='ted';
            INSERT INTO base_contrato_partes(id_contrato,nif,papel) VALUES ('C1','506811913','adjudicatario');
        "#).unwrap();
        assert_eq!(list.sync(&db).unwrap(), 3);
        let history = list.history(Some(ID), 7, 1).unwrap();
        assert_eq!(history["summary"]["total"], 3);
        assert_eq!(history["changes"].as_array().unwrap().len(), 1);
        assert_eq!(list.summary(Some("516010085"), 7).unwrap().total, 0);
        let changes = list.changes(None, 7, 10).unwrap();
        assert_eq!(changes[0].kind, "indicator_added");
        assert_eq!(changes[1].kind, "indicator_changed");
        assert_eq!(changes[1].previous.as_ref().unwrap()[0]["atos"], 5);
        assert_eq!(changes[2].kind, "award");
        db.conn
            .execute_batch(
                "UPDATE meta SET value='2026-01-04T10:00:00Z' WHERE key='built_at';
            DELETE FROM public_indicators;",
            )
            .unwrap();
        assert_eq!(list.sync(&db).unwrap(), 0);
        assert!(list.summary(None, 0).is_err());
    }

    #[test]
    fn pending_notifications_retry_group_and_respect_opt_out_and_removal() {
        let db = fixture();
        let mut list = WatchList::open(Path::new(":memory:")).unwrap();
        list.add(&db, ID).unwrap();
        assert_eq!(list.notification_mode().unwrap(), "off");
        let change = |list: &mut WatchList, day| {
            db.conn
                .execute_batch(&format!(
                    "UPDATE meta SET value='2026-01-0{day}T10:00:00Z' WHERE key='built_at';
                 UPDATE base_contratos SET preco_contratual={day};"
                ))
                .unwrap();
            assert_eq!(list.sync(&db).unwrap(), 1);
        };
        change(&mut list, 2);
        list.set_notifications("weekly").unwrap();
        change(&mut list, 3);
        change(&mut list, 4);
        assert!(!list.deliver_pending(|_, _| panic!()).unwrap());
        list.0
            .execute_batch("UPDATE changes SET detected_at='2000-01-01T00:00:00Z'")
            .unwrap();
        change(&mut list, 5);
        assert!(
            list.deliver_pending(|_, _| Err(NifrsError::Other("sem serviço".into())))
                .is_err()
        );
        assert!(
            list.deliver_pending(|n, e| {
                assert_eq!((n, e), (2, 1));
                Ok(())
            })
            .unwrap()
        );
        assert!(!list.deliver_pending(|_, _| panic!()).unwrap());
        assert_eq!(list.summary(None, 7).unwrap().total, 1);
        list.set_notifications("off").unwrap();
        list.set_notifications("on").unwrap();
        assert!(!list.deliver_pending(|_, _| panic!()).unwrap());
        change(&mut list, 6);
        list.remove(ID).unwrap();
        assert!(!list.deliver_pending(|_, _| panic!()).unwrap());
    }

    #[test]
    fn weekly_delivery_respects_monday_and_year_boundary() {
        let mut list = WatchList::open(Path::new(":memory:")).unwrap();
        list.add(&fixture(), ID).unwrap();
        list.set_notifications("weekly").unwrap();
        list.0
            .execute_batch(
                "
            INSERT INTO changes(nif,source,item,detected_at,current) VALUES
            ('506811913','base','A','2027-01-03T23:59:59Z','[]'),
            ('506811913','base','B','2027-01-04T00:00:00Z','[]');
        ",
            )
            .unwrap();
        let day = |d| chrono::NaiveDate::from_ymd_opt(2027, 1, d).unwrap();
        let one = |n, e| {
            assert_eq!((n, e), (1, 1));
            Ok(())
        };
        assert!(!list.deliver_at(day(3), |_, _| panic!()).unwrap());
        assert!(list.deliver_at(day(4), one).unwrap());
        assert!(!list.deliver_at(day(5), |_, _| panic!()).unwrap());
        assert!(list.deliver_at(day(11), one).unwrap());
    }

    #[test]
    fn equivalent_dates_are_skipped_and_missing_dates_compared() {
        let db = fixture();
        let mut list = WatchList::open(Path::new(":memory:")).unwrap();
        list.add(&db, ID).unwrap();
        db.conn
            .execute_batch(
                "UPDATE meta SET value='2026-01-01T11:00:00+01:00' WHERE key='built_at';
            UPDATE entidades SET nome_principal='B'",
            )
            .unwrap();
        assert_eq!(list.sync(&db).unwrap(), 0);
        db.conn
            .execute("DELETE FROM meta WHERE key='built_at'", [])
            .unwrap();
        assert_eq!(list.sync(&db).unwrap(), 1);
        db.conn
            .execute("UPDATE entidades SET nome_principal='C'", [])
            .unwrap();
        assert_eq!(list.sync(&db).unwrap(), 1);
    }

    #[test]
    fn interrupted_sync_and_delivery_can_be_retried() {
        use std::process::{Command, exit};
        const CHILD: &str = "NIFRS_WATCH_INTERRUPTION_FIXTURE";
        let db = fixture();
        let advance = || {
            db.conn.execute_batch("
            UPDATE meta SET value='2026-01-02T10:00:00Z' WHERE key='built_at';
            UPDATE base_contratos SET preco_contratual=99;
            WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<500)
            INSERT INTO base_contratos(id_contrato,ano) SELECT 'X'||i,2026 FROM n;
            INSERT INTO base_contrato_partes(id_contrato,nif,papel)
            SELECT id_contrato,'506811913','adjudicatario' FROM base_contratos WHERE id_contrato LIKE 'X%';
        ").unwrap()
        };
        if let Some(path) = std::env::var_os(CHILD) {
            let mut list = WatchList::open(Path::new(&path)).unwrap();
            if std::env::var_os("NIFRS_TEST_DELIVERY").is_some() {
                list.deliver_pending(|_, _| exit(87)).unwrap();
            } else {
                advance();
                // Forçar a escrita de páginas e sair antes do COMMIT, sem Drop.
                list.0
                    .create_scalar_function(
                        "stop_sync",
                        0,
                        rusqlite::functions::FunctionFlags::SQLITE_UTF8,
                        |_| -> rusqlite::Result<i64> { exit(86) },
                    )
                    .unwrap();
                list.0.execute_batch("PRAGMA cache_size=2;
                    CREATE TEMP TRIGGER stop_sync AFTER UPDATE ON watched BEGIN SELECT stop_sync(); END;").unwrap();
                list.sync(&db).unwrap();
            }
            panic!("Não foi atingido o ponto de interrupção");
        }
        let dir = std::env::temp_dir().join(format!(
            "nifrs-watch-{}-{}",
            std::process::id(),
            Utc::now().timestamp_micros()
        ));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("watch.sqlite");
        let interrupt = |delivery| {
            let mut cmd = Command::new(std::env::current_exe().unwrap());
            cmd.args([
                "--exact",
                "query::watch::tests::interrupted_sync_and_delivery_can_be_retried",
            ])
            .env(CHILD, &path);
            if delivery {
                cmd.env("NIFRS_TEST_DELIVERY", "1");
            }
            assert_eq!(
                cmd.status().unwrap().code(),
                Some(if delivery { 87 } else { 86 })
            );
        };
        let mut list = WatchList::open(&path).unwrap();
        list.add(&db, ID).unwrap();
        list.set_notifications("on").unwrap();
        drop(list);
        interrupt(false);
        let mut list = WatchList::open(&path).unwrap();
        assert_eq!(list.summary(None, 7).unwrap().total, 0);
        assert!(!list.deliver_pending(|_, _| panic!()).unwrap());
        advance();
        assert_eq!(list.sync(&db).unwrap(), 501);
        assert_eq!(list.sync(&db).unwrap(), 0);
        drop(list);
        interrupt(true);
        let mut list = WatchList::open(&path).unwrap();
        assert!(
            list.deliver_pending(|n, e| {
                assert_eq!((n, e), (501, 1));
                Ok(())
            })
            .unwrap()
        );
        assert!(!list.deliver_pending(|_, _| panic!()).unwrap());
        assert_eq!(list.summary(None, 7).unwrap().total, 501);
        drop(list);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn thresholds_do_not_remove_history_or_rewrite_an_existing_queue() {
        let db = fixture();
        let mut list = WatchList::open(Path::new(":memory:")).unwrap();
        list.add(&db, ID).unwrap();
        list.set_notifications("on").unwrap();
        assert!(!list.set_threshold("516010085", 500).unwrap());
        assert!(list.set_threshold(ID, 1234).unwrap());
        let next = |day, amount: f64| {
            db.conn
                .execute_batch(&format!(
                    "UPDATE meta SET value='2026-01-0{day}T10:00:00Z' WHERE key='built_at';
                UPDATE base_contratos SET preco_contratual={amount};
                UPDATE entidades SET nome_principal='A{day}';"
                ))
                .unwrap();
        };
        next(2, 12.33);
        assert_eq!(list.sync(&db).unwrap(), 2);
        assert!(!list.deliver_pending(|_, _| panic!()).unwrap());
        next(3, 12.34);
        assert_eq!(list.sync(&db).unwrap(), 2);
        list.set_threshold(ID, 9999).unwrap();
        assert!(
            list.deliver_pending(|n, e| {
                assert_eq!((n, e), (1, 1));
                Ok(())
            })
            .unwrap()
        );
        let filter = WatchFilter {
            source: Some("base".into()),
            kind: Some("contract_changed".into()),
            min_cents: Some(1234),
            ..Default::default()
        };
        let result = list.dashboard(&filter, 1).unwrap();
        assert_eq!(result["summary"]["total"], 1);
        assert_eq!(result["amounts"][0], 1234);
        assert_eq!(result["thresholds"][ID], 9999);
        assert_eq!(list.summary(None, 7).unwrap().total, 4);
        list.set_threshold(ID, 0).unwrap();
        next(4, 1.0);
        list.sync(&db).unwrap();
        assert!(
            list.deliver_pending(|n, _| {
                assert_eq!(n, 2);
                Ok(())
            })
            .unwrap()
        );
        list.set_threshold(ID, 2000).unwrap();
        list.remove(ID).unwrap();
        assert!(list.thresholds().unwrap().is_empty());
    }

    #[test]
    fn dashboard_filters_the_whole_period_before_pagination() {
        let mut list = WatchList::open(Path::new(":memory:")).unwrap();
        list.add(&fixture(), ID).unwrap();
        list.0
            .execute_batch(
                r#"
            WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<205)
            INSERT INTO changes(nif,source,item,detected_at,current)
            SELECT '506811913','prr',i,strftime('%Y-%m-%dT%H:%M:%SZ','now'),
                 '[{"contratado":140,"pago":20},{"contratado":300,"pago":200}]' FROM n;
            INSERT INTO changes(nif,source,item,detected_at,current)
            VALUES('506811913','acss','X',strftime('%Y-%m-%dT%H:%M:%SZ','now'),'[{"atos":90000}]');
        "#,
            )
            .unwrap();
        let mut filter = WatchFilter {
            min_cents: Some(30000),
            offset: Some(200),
            ..Default::default()
        };
        let page = list.dashboard(&filter, 200).unwrap();
        assert_eq!(page["summary"]["total"], 205);
        assert_eq!(page["changes"].as_array().unwrap().len(), 5);
        assert_eq!(page["changes"][0]["key"], "5");
        assert_eq!(
            page["series"]
                .as_object()
                .unwrap()
                .values()
                .map(|row| row[1].as_u64().unwrap())
                .sum::<u64>(),
            205
        );
        filter.min_cents = Some(30001);
        assert_eq!(list.dashboard(&filter, 200).unwrap()["summary"]["total"], 0);
        filter.min_cents = None;
        filter.source = Some("acss".to_owned());
        assert_eq!(list.dashboard(&filter, 200).unwrap()["summary"]["total"], 1);
    }
}
