//! Indicadores separados da ficha para evitar trabalho nas consultas habituais.
use chrono::NaiveDate;
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use super::Database;
use crate::error::{NifrsError, Result};
use crate::nif::{NifParseOutcome, parse_collective_nif};

#[derive(Debug, Serialize)]
pub struct AnnualContracts {
    pub year: i64,
    pub role: String,
    pub contracts: u64,
    pub amount: f64,
}
#[derive(Debug, Serialize)]
pub struct SigningTime {
    pub procedure: String,
    pub notices: usize,
    pub median_days: f64,
}
#[derive(Debug, Serialize)]
pub struct ExtraIndicator {
    pub source: String,
    pub edition: String,
    pub url: String,
    pub values: serde_json::Value,
    pub origin: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attribution: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license_url: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize)]
pub struct IndicatorCoverage {
    pub source: String,
    pub period: String,
    pub eligible_entities: u64,
    pub matched_entities: u64,
    pub observations: u64,
    pub match_pct: f64,
}
#[derive(Debug, Serialize)]
pub struct Indicators {
    pub nif: String,
    pub annual: Vec<AnnualContracts>,
    pub notices: usize,
    pub excluded: usize,
    pub signing: Vec<SigningTime>,
    pub extra: Vec<ExtraIndicator>,
}

fn external(path: &str, nif: &str) -> Result<Vec<ExtraIndicator>> {
    let file = format!("{path}.indicators.sqlite");
    if !Path::new(&file).is_file() {
        return Ok(vec![]);
    }
    let conn = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut stmt=conn.prepare("SELECT source,edition,url,payload FROM indicators JOIN editions USING(source) WHERE nif=?1 ORDER BY source")?;
    let mut rows = stmt.query([nif])?;
    let mut items = Vec::new();
    while let Some(row) = rows.next()? {
        items.push(ExtraIndicator {
            origin: "local",
            attribution: None,
            license_url: None,
            source: row.get(0)?,
            edition: row.get(1)?,
            url: row.get(2)?,
            values: serde_json::from_str(&row.get::<_, String>(3)?)?,
        });
    }
    Ok(items)
}

impl Database {
    pub fn indicator_coverage(&self) -> Result<Vec<IndicatorCoverage>> {
        if !self.caps.has_public_indicators {
            return Ok(Vec::new());
        }
        let mut stmt = self.conn.prepare_cached(
            "SELECT c.source,c.period,c.eligible,c.matched,s.rows_kept
            FROM indicator_coverage c JOIN fontes_sync s ON s.fonte=c.source ORDER BY c.source",
        )?;
        Ok(stmt
            .query_map([], |row| {
                let eligible_entities: u64 = row.get(2)?;
                let matched_entities: u64 = row.get(3)?;
                Ok(IndicatorCoverage {
                    source: row.get(0)?,
                    period: row.get(1)?,
                    eligible_entities,
                    matched_entities,
                    observations: row.get(4)?,
                    match_pct: (1000.0 * matched_entities as f64 / eligible_entities as f64)
                        .round()
                        / 10.0,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    fn published(&self, nif: &str) -> Result<Vec<ExtraIndicator>> {
        if !self.caps.has_public_indicators {
            return Ok(vec![]);
        }
        let mut stmt = self.conn.prepare_cached(
            "SELECT i.source, s.last_modified, c.period,
            s.resource_url, s.entidade_oficial, s.license, i.payload
            FROM public_indicators i JOIN indicator_coverage c USING(source)
            JOIN fontes_sync s ON s.fonte=i.source WHERE i.nif=?1 ORDER BY i.source",
        )?;
        let mut rows = stmt.query([nif])?;
        let mut items = Vec::new();
        while let Some(row) = rows.next()? {
            let source: String = row.get(0)?;
            let (terms, method) = match source.as_str() {
                "acss" => (
                    "https://creativecommons.org/licenses/by/4.0/",
                    "Atos e requisições aceites por ano e área. O último ano pode estar incompleto.",
                ),
                "cordis" => (
                    "https://eur-lex.europa.eu/eli/dec/2011/833/oj",
                    "Participações distintas por projeto e papel em Portugal. Não indica valores recebidos.",
                ),
                "ted" => (
                    "https://ted.europa.eu/en/legal-notice",
                    "Referências de fornecedores portugueses com comprador estrangeiro. Podem repetir-se entre anúncios. Cobertura parcial.",
                ),
                _ => return Err(NifrsError::Other("Indicador público desconhecido".into())),
            };
            let (date, period, org, license): (String, String, String, String) =
                (row.get(1)?, row.get(2)?, row.get(4)?, row.get(5)?);
            items.push(ExtraIndicator {
                source,
                edition: format!("{date} · {period}"),
                url: row.get(3)?,
                values: serde_json::from_str(&row.get::<_, String>(6)?)?,
                origin: "public",
                attribution: Some(format!(
                    "{org} · {license} · Seleção de entidades coletivas pelo nifrs. {method}"
                )),
                license_url: Some(terms),
            });
        }
        Ok(items)
    }

    pub fn indicators(&self, raw: &str) -> Result<Indicators> {
        let mut result = self.contract_indicators(raw)?;
        result.extra = self.published(&result.nif)?;
        // Uma edição importada explicitamente mantém a prioridade para este
        // NIF e fonte, sem misturar nem somar valores das duas edições.
        for item in external(&self.path, &result.nif)? {
            result.extra.retain(|p| p.source != item.source);
            result.extra.push(item);
        }
        result.extra.sort_by(|a, b| a.source.cmp(&b.source));
        Ok(result)
    }

    /// Apenas Portal BASE, sem consultar ou exportar ficheiros locais opcionais.
    pub fn contract_indicators(&self, raw: &str) -> Result<Indicators> {
        let NifParseOutcome::Accepted { nif, .. } = parse_collective_nif(raw) else {
            return Err(NifrsError::InvalidOrFilteredNif(
                "indica um NIF coletivo válido".into(),
            ));
        };
        let _read = self.read_snapshot()?;
        if !self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM entidades WHERE nif=?1)",
            [&nif],
            |r| r.get::<_, bool>(0),
        )? {
            return Err(NifrsError::Other("Entidade ausente da base atual".into()));
        }
        let sql = if self.is_base_resumo_ready()? {
            "SELECT ano,papel,num_contratos,valor_total FROM base_nif_papel_ano_resumo
             WHERE nif=?1 AND ano>0 ORDER BY ano,papel"
        } else {
            "SELECT c.ano,p.papel,count(*),coalesce(sum(c.preco_contratual),0)
             FROM (SELECT DISTINCT papel,id_contrato FROM base_contrato_partes WHERE nif=?1) p
             JOIN base_contratos c USING(id_contrato) WHERE c.ano>0 GROUP BY c.ano,p.papel ORDER BY c.ano,p.papel"
        };
        let annual = self
            .conn
            .prepare_cached(sql)?
            .query_map([&nif], |r| {
                Ok(AnnualContracts {
                    year: r.get(0)?,
                    role: r.get(1)?,
                    contracts: r.get(2)?,
                    amount: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut result = Indicators {
            annual,
            extra: vec![],
            nif,
            notices: 0,
            excluded: 0,
            signing: vec![],
        };
        if !self.caps.has_base_anuncios {
            return Ok(result);
        }
        result.notices = self.conn.query_row(
            "SELECT COUNT(*) FROM base_anuncios WHERE nif_entidade=?1",
            [&result.nif],
            |r| r.get(0),
        )?;
        result.excluded = result.notices;
        if result.notices == 0 {
            return Ok(result);
        }
        // Exigir comprador, número e identificador coincidentes. Contratos por
        // lote ou duplicados contam apenas uma vez, pela primeira assinatura.
        let mut stmt=self.conn.prepare_cached("
            SELECT a.id_anuncio,a.data_publicacao,c.data_celebracao,coalesce(c.tipo_procedimento,'Sem indicação')
            FROM (SELECT DISTINCT id_contrato FROM base_contrato_partes WHERE nif=?1 AND papel='adjudicante') p
            JOIN base_contratos c USING(id_contrato)
            JOIN base_anuncios a ON a.id_anuncio=c.id_anuncio AND a.n_anuncio=c.n_anuncio
            WHERE a.nif_entidade=?1 AND a.n_anuncio<>'' AND a.id_anuncio<>''
                AND a.data_publicacao IS NOT NULL AND c.data_celebracao IS NOT NULL")?;
        let mut rows = stmt.query([&result.nif])?;
        let mut first = HashMap::<String, (i64, String)>::new();
        while let Some(r) = rows.next()? {
            let Ok(start) = r.get::<_, String>(1)?.parse::<NaiveDate>() else {
                continue;
            };
            let Ok(end) = r.get::<_, String>(2)?.parse::<NaiveDate>() else {
                continue;
            };
            if end < start {
                continue;
            }
            let item = ((end - start).num_days(), r.get::<_, String>(3)?);
            let slot = first.entry(r.get(0)?).or_insert_with(|| item.clone());
            if item < *slot {
                *slot = item;
            }
        }
        result.excluded -= first.len();
        let mut grouped = BTreeMap::<String, Vec<i64>>::new();
        for (days, procedure) in first.into_values() {
            grouped.entry(procedure).or_default().push(days);
        }
        for (procedure, mut times) in grouped {
            times.sort_unstable();
            let n = times.len();
            result.signing.push(SigningTime {
                procedure,
                notices: n,
                median_days: (times[(n - 1) / 2] + times[n / 2]) as f64 / 2.0,
            });
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_valid_signature_per_notice_and_buyer() {
        let c = Connection::open_in_memory().unwrap();
        crate::schema::init_schema(&c).unwrap();
        c.execute_batch("
            INSERT INTO entidades(nif,kind,nome_principal) VALUES('506811913','pessoa_coletiva','A');
            INSERT INTO base_anuncios(id_anuncio,n_anuncio,nif_entidade,data_publicacao,ano) VALUES
            ('1','A','506811913','2025-01-01',2025),('2','B','506811913','2025-01-01',2025),
            ('3','C','506811913','2025-01-01',2025),('4','D','506811913','2025-01-01',2025);
            INSERT INTO base_contratos(id_contrato,ano,id_anuncio,n_anuncio,data_celebracao) VALUES
            ('c1',2025,'1','A','2025-01-11'),('c2',2025,'1','A','2025-01-06'),
            ('c3',2025,'2','B','2025-01-07'),('c4',2024,'3','C','2024-12-24'),
            ('c5',2025,'4','X','2025-01-11');
            INSERT INTO base_contrato_partes(id_contrato,nif,papel)
            SELECT id_contrato,'506811913','adjudicante' FROM base_contratos;
        ").unwrap();
        let db = Database::from_connection(c, ":memory:".into()).unwrap();
        let result = db.indicators("506811913").unwrap();
        assert_eq!(result.notices, 4);
        assert_eq!(result.excluded, 2);
        assert_eq!(result.signing[0].median_days, 5.5);
        assert!(db.indicators("123456789").is_err());
    }
}
