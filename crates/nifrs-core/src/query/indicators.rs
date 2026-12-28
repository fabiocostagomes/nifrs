//! Indicadores separados da ficha para evitar trabalho nas consultas habituais.
use chrono::NaiveDate;
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use super::Database;
use crate::error::{NifrsError, Result};
use crate::nif::{NifParseOutcome, parse_collective_nif};

/// Contratos de um ano, num dos papéis.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct ContratosAno {
    pub ano: i64,
    #[cfg_attr(test, schemars(extend("enum" = ["adjudicatario", "adjudicante"])))]
    pub papel: String,
    pub contratos: u64,
    pub valor_total: f64,
}
/// Tempo entre a publicação do anúncio e a primeira assinatura.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct PrazoAssinatura {
    pub procedimento: String,
    pub anuncios: usize,
    pub mediana_dias: f64,
}
/// Observações de uma fonte pública ou importada localmente.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct IndicadorFonte {
    pub fonte: String,
    pub edicao: String,
    pub url: String,
    /// Registos próprios de cada fonte.
    #[cfg_attr(test, schemars(extend("type" = ["array", "object"])))]
    pub valores: serde_json::Value,
    #[cfg_attr(test, schemars(extend("enum" = ["publica", "local"])))]
    pub origem: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub atribuicao: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub licenca_url: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct IndicatorCoverage {
    pub source: String,
    pub period: String,
    pub eligible_entities: u64,
    pub matched_entities: u64,
    pub observations: u64,
    pub match_pct: f64,
}
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Indicadores {
    pub nif: String,
    pub anos: Vec<ContratosAno>,
    pub anuncios: usize,
    /// Anúncios sem contrato associado ou com datas inválidas.
    pub anuncios_excluidos: usize,
    pub prazos_assinatura: Vec<PrazoAssinatura>,
    pub fontes: Vec<IndicadorFonte>,
    #[serde(flatten)]
    pub(crate) antigos: antigos::Indicators,
}

/// Nomes anteriores à v0.17, repetidos na resposta até à v1.0.
mod antigos {
    use super::{Indicadores, Serialize};

    #[derive(Debug, Serialize)]
    #[cfg_attr(test, derive(schemars::JsonSchema))]
    pub struct AnnualContracts {
        year: i64,
        role: String,
        contracts: u64,
        amount: f64,
    }
    #[derive(Debug, Serialize)]
    #[cfg_attr(test, derive(schemars::JsonSchema))]
    pub struct SigningTime {
        procedure: String,
        notices: usize,
        median_days: f64,
    }
    #[derive(Debug, Serialize)]
    #[cfg_attr(test, derive(schemars::JsonSchema))]
    pub struct ExtraIndicator {
        source: String,
        edition: String,
        url: String,
        #[cfg_attr(test, schemars(extend("type" = ["array", "object"])))]
        values: serde_json::Value,
        origin: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        attribution: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        license_url: Option<&'static str>,
    }
    #[derive(Debug, Default, Serialize)]
    #[cfg_attr(test, derive(schemars::JsonSchema))]
    pub struct Indicators {
        /// Usa `anos`.
        #[cfg_attr(test, schemars(extend("deprecated" = true)))]
        annual: Vec<AnnualContracts>,
        /// Usa `anuncios`.
        #[cfg_attr(test, schemars(extend("deprecated" = true)))]
        notices: usize,
        /// Usa `anuncios_excluidos`.
        #[cfg_attr(test, schemars(extend("deprecated" = true)))]
        excluded: usize,
        /// Usa `prazos_assinatura`.
        #[cfg_attr(test, schemars(extend("deprecated" = true)))]
        signing: Vec<SigningTime>,
        /// Usa `fontes`.
        #[cfg_attr(test, schemars(extend("deprecated" = true)))]
        extra: Vec<ExtraIndicator>,
    }

    impl From<&Indicadores> for Indicators {
        fn from(r: &Indicadores) -> Self {
            let annual = r.anos.iter().map(|a| AnnualContracts {
                year: a.ano,
                role: a.papel.clone(),
                contracts: a.contratos,
                amount: a.valor_total,
            });
            let signing = r.prazos_assinatura.iter().map(|p| SigningTime {
                procedure: p.procedimento.clone(),
                notices: p.anuncios,
                median_days: p.mediana_dias,
            });
            let extra = r.fontes.iter().map(|f| ExtraIndicator {
                source: f.fonte.clone(),
                edition: f.edicao.clone(),
                url: f.url.clone(),
                values: f.valores.clone(),
                origin: if f.origem == "publica" {
                    "public"
                } else {
                    "local"
                },
                attribution: f.atribuicao.clone(),
                license_url: f.licenca_url,
            });
            Self {
                annual: annual.collect(),
                notices: r.anuncios,
                excluded: r.anuncios_excluidos,
                signing: signing.collect(),
                extra: extra.collect(),
            }
        }
    }
}

fn external(path: &str, nif: &str) -> Result<Vec<IndicadorFonte>> {
    let file = format!("{path}.indicators.sqlite");
    if !Path::new(&file).is_file() {
        return Ok(vec![]);
    }
    let conn = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut stmt=conn.prepare("SELECT source,edition,url,payload FROM indicators JOIN editions USING(source) WHERE nif=?1 ORDER BY source")?;
    let mut rows = stmt.query([nif])?;
    let mut items = Vec::new();
    while let Some(row) = rows.next()? {
        items.push(IndicadorFonte {
            origem: "local",
            atribuicao: None,
            licenca_url: None,
            fonte: row.get(0)?,
            edicao: row.get(1)?,
            url: row.get(2)?,
            valores: serde_json::from_str(&row.get::<_, String>(3)?)?,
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

    fn published(&self, nif: &str) -> Result<Vec<IndicadorFonte>> {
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
            items.push(IndicadorFonte {
                fonte: source,
                edicao: format!("{date} · {period}"),
                url: row.get(3)?,
                valores: serde_json::from_str(&row.get::<_, String>(6)?)?,
                origem: "publica",
                atribuicao: Some(format!(
                    "{org} · {license} · Seleção de entidades coletivas pelo nifrs. {method}"
                )),
                licenca_url: Some(terms),
            });
        }
        Ok(items)
    }

    pub fn indicators(&self, raw: &str) -> Result<Indicadores> {
        let mut result = self.contract_indicators(raw)?;
        result.fontes = self.published(&result.nif)?;
        // Uma edição importada explicitamente mantém a prioridade para este
        // NIF e fonte, sem misturar nem somar valores das duas edições.
        for item in external(&self.path, &result.nif)? {
            result.fontes.retain(|p| p.fonte != item.fonte);
            result.fontes.push(item);
        }
        result.fontes.sort_by(|a, b| a.fonte.cmp(&b.fonte));
        result.antigos = (&result).into();
        Ok(result)
    }

    /// Apenas Portal BASE, sem consultar ou exportar ficheiros locais opcionais.
    pub fn contract_indicators(&self, raw: &str) -> Result<Indicadores> {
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
            return Err(NifrsError::EntityNotFound);
        }
        let sql = if self.is_base_resumo_ready()? {
            "SELECT ano,papel,num_contratos,valor_total FROM base_nif_papel_ano_resumo
             WHERE nif=?1 AND ano>0 ORDER BY ano,papel"
        } else {
            "SELECT c.ano,p.papel,count(*),coalesce(sum(c.preco_contratual),0)
             FROM (SELECT DISTINCT papel,id_contrato FROM base_contrato_partes WHERE nif=?1) p
             JOIN base_contratos c USING(id_contrato) WHERE c.ano>0 GROUP BY c.ano,p.papel ORDER BY c.ano,p.papel"
        };
        let anos = self
            .conn
            .prepare_cached(sql)?
            .query_map([&nif], |r| {
                Ok(ContratosAno {
                    ano: r.get(0)?,
                    papel: r.get(1)?,
                    contratos: r.get(2)?,
                    valor_total: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut result = Indicadores {
            anos,
            fontes: vec![],
            nif,
            anuncios: 0,
            anuncios_excluidos: 0,
            prazos_assinatura: vec![],
            antigos: Default::default(),
        };
        if !self.caps.has_base_anuncios {
            return Ok(result);
        }
        result.anuncios = self.conn.query_row(
            "SELECT COUNT(*) FROM base_anuncios WHERE nif_entidade=?1",
            [&result.nif],
            |r| r.get(0),
        )?;
        result.anuncios_excluidos = result.anuncios;
        if result.anuncios == 0 {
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
        result.anuncios_excluidos -= first.len();
        let mut grouped = BTreeMap::<String, Vec<i64>>::new();
        for (days, procedure) in first.into_values() {
            grouped.entry(procedure).or_default().push(days);
        }
        for (procedure, mut times) in grouped {
            times.sort_unstable();
            let n = times.len();
            result.prazos_assinatura.push(PrazoAssinatura {
                procedimento: procedure,
                anuncios: n,
                mediana_dias: (times[(n - 1) / 2] + times[n / 2]) as f64 / 2.0,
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
        assert_eq!(result.anuncios, 4);
        assert_eq!(result.anuncios_excluidos, 2);
        assert_eq!(result.prazos_assinatura[0].mediana_dias, 5.5);
        assert!(db.indicators("123456789").is_err());
    }
}
