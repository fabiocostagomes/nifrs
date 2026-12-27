use chrono::{SecondsFormat, Utc};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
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
pub struct Watched {
    pub nif: String,
    pub name: String,
    pub since: String,
    pub snapshot: Option<String>,
}
#[derive(Debug, Serialize)]
pub struct Change {
    pub nif: String,
    pub source: String,
    pub key: String,
    pub detected_at: String,
    pub snapshot: Option<String>,
    pub previous: Option<Value>,
    pub current: Value,
}

pub struct WatchList(Connection);

impl WatchList {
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
        let conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_secs(15))?;
        let application: i64 = conn.query_row("PRAGMA application_id", [], |r| r.get(0))?;
        if application != 0x4E465257
            && (application != 0
                || conn.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema)", [], |r| {
                    r.get::<_, bool>(0)
                })?)
        {
            return Err(NifrsError::Other(
                "O ficheiro de histórico já pertence a outra aplicação".into(),
            ));
        }
        conn.execute_batch(
            "
            PRAGMA application_id=0x4E465257;
            PRAGMA foreign_keys=ON;
            PRAGMA secure_delete=ON;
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
        ",
        )?;
        Ok(Self(conn))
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

    pub fn add(&mut self, db: &Database, raw: &str) -> Result<bool> {
        let id = normalize(raw)?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let _read = db.read_snapshot()?;
        let name = entity_name(db, &id)?
            .ok_or_else(|| NifrsError::Other("NIF ausente da base atual".into()))?;
        let now = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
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
        let now = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
        let mut total = 0;
        {
            let mut query = tx.prepare("SELECT nif,snapshot FROM watched ORDER BY nif")?;
            let rows = query
                .query_map([], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            drop(query);
            for (id, previous) in rows {
                if let (Some(a), Some(b)) = (&previous, &stamp)
                    && let (Ok(a), Ok(b)) = (
                        chrono::DateTime::parse_from_rfc3339(a),
                        chrono::DateTime::parse_from_rfc3339(b),
                    )
                    && a >= b
                {
                    continue;
                }
                if let Some(name) = entity_name(db, &id)? {
                    total += observe(&tx, db, &id, &name, &now, stamp.as_deref(), true)?;
                }
            }
        }
        tx.commit()?;
        Ok(total)
    }

    pub fn changes(&self, raw: Option<&str>, days: u32, limit: usize) -> Result<Vec<Change>> {
        let id = raw.map(normalize).transpose()?;
        if !(1..=36500).contains(&days) || !(1..=10000).contains(&limit) {
            return Err(NifrsError::Other(
                "Usa 1 a 36500 dias e um limite entre 1 e 10000".into(),
            ));
        }
        let cutoff = (Utc::now() - chrono::Duration::days(days.into()))
            .to_rfc3339_opts(SecondsFormat::Secs, true);
        let mut query = self.0.prepare(
            "SELECT nif,source,item,detected_at,snapshot,previous,current FROM changes
           WHERE (?1 IS NULL OR nif=?1) AND detected_at>=?2 ORDER BY id DESC LIMIT ?3",
        )?;
        let mut rows = query.query(params![id, cutoff, limit])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            out.push(Change {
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
            });
        }
        Ok(out)
    }
}

fn entity_name(db: &Database, id: &str) -> Result<Option<String>> {
    Ok(db
        .conn
        .query_row(
            "SELECT nome_principal FROM entidades WHERE nif=?1",
            [id],
            |r| r.get::<_, String>(0),
        )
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
    if db.schema_version()?.unwrap_or(0) < 11 {
        return Err(NifrsError::Other(
            "O acompanhamento requer uma base v11 ou posterior".into(),
        ));
    }
    let mut count = 0;
    let mut lookup =
        tx.prepare_cached("SELECT payload FROM observed WHERE nif=?1 AND source=?2 AND item=?3")?;
    let mut save = tx.prepare_cached("INSERT OR REPLACE INTO observed VALUES (?1,?2,?3,?4)")?;
    let mut event = tx.prepare_cached(
        "INSERT INTO changes(nif,source,item,detected_at,snapshot,previous,current)
        VALUES(?1,?2,?3,?4,?5,?6,?7)",
    )?;
    for &(source, sql) in QUERIES {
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
            if notify {
                event.execute(params![id, source, key, now, stamp, previous, current])?;
                count += 1;
            }
            save.execute(params![id, source, key, current])?;
        }
    }
    tx.execute(
        "UPDATE watched SET name=?2,snapshot=?3 WHERE nif=?1",
        params![id, name, stamp],
    )?;
    Ok(count)
}
// Cada consulta produz uma chave estável da fonte e um resumo JSON. Nenhum
// identificador local de linha é comparável entre duas importações.
const QUERIES: &[(&str, &str)] = &[
    ("entidade", "SELECT nif,json_object('nome',nome_principal,'cae',cae,'sede',sede,'pme',pme)
        FROM entidades WHERE nif=?1"),
    ("base", "SELECT c.id_contrato,json_object('ano',c.ano,'estado',c.estado,'preco',c.preco_contratual,
        'assinatura',c.data_celebracao,'fim',c.data_fecho,'preco_final',c.preco_total_efetivo)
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
}
