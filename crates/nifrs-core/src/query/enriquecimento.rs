use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

use super::Database;
use crate::{error::Result, ingest::bpstat::normalize_cae5, nif::sanitize_cp1252_control_chars};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct ContextoEntidade {
    pub caes_prr: Vec<String>,
    pub caes_operacoes_pt2030: Vec<String>,
    pub sede_fonte: Option<String>,
    pub concelho: Option<String>,
    pub regioes_base: Vec<String>,
    pub pme_ano: Option<i64>,
    pub freguesia: Option<Freguesia>,
    pub total_freguesias: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Freguesia {
    pub codigo_ine: String,
    pub nome: String,
    pub municipio_nif: String,
    pub municipio: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct CategoriaCpv {
    pub codigo: String,
    pub descricao: String,
    pub contratos: u64,
    pub ano_inicio: Option<i64>,
    pub ano_fim: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct ConvitesBase {
    pub procedimentos: u64,
    pub compradores: Vec<Convidante>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Convidante {
    pub nif: String,
    pub nome: String,
    pub procedimentos: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct SetorIne {
    pub ano: i64,
    pub cae: String,
    pub revisao: u8,
    pub designacao: String,
    pub empresas: Option<i64>,
    pub pessoal_ao_servico: Option<i64>,
    pub volume_negocios_eur: Option<i64>,
    pub vab_eur: Option<i64>,
    pub notas: Vec<String>,
}

impl Database {
    // O indicador nacional já tem um valor para cada prefixo. Nunca somar
    // filhos, preencher uma célula confidencial ou misturar anos de referência.
    pub(super) fn ine_setor(&self, codigo: &str) -> Result<Vec<SetorIne>> {
        if !self.caps.has_ine_setor {
            return Ok(Vec::new());
        }
        let mut stmt=self.conn.prepare_cached(
            "SELECT ano,designacao,indicador,valor,nota FROM ine_setor_cae WHERE cae=?1 ORDER BY ano DESC,indicador"
        )?;
        let mut rows = stmt.query([codigo])?;
        let mut anos: Vec<SetorIne> = vec![];
        while let Some(row) = rows.next()? {
            let ano = row.get(0)?;
            if anos.last().is_none_or(|a| a.ano != ano) {
                anos.push(SetorIne {
                    ano,
                    cae: codigo.into(),
                    revisao: 3,
                    designacao: row.get(1)?,
                    ..Default::default()
                });
            }
            let reg = anos.last_mut().unwrap();
            let valor = row.get(3)?;
            match row.get::<_, String>(2)?.as_str() {
                "0013838" => reg.empresas = valor,
                "0013839" => reg.pessoal_ao_servico = valor,
                "0013856" => reg.volume_negocios_eur = valor,
                "0013857" => reg.vab_eur = valor,
                _ => continue,
            }
            if let Some(nota) = row.get::<_, Option<String>>(4)?
                && !reg.notas.contains(&nota)
            {
                reg.notas.push(nota);
            }
        }
        Ok(anos)
    }

    pub(super) fn contexto(&self, nif: &str) -> Result<Option<ContextoEntidade>> {
        if !self.caps.v10 {
            return Ok(None);
        }
        let strings = |sql: &str| -> Result<Vec<String>> {
            Ok(self
                .conn
                .prepare_cached(sql)?
                .query_map([nif], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?)
        };
        let codes = |sql: &str| -> Result<Vec<String>> {
            let mut list = strings(sql)?
                .iter()
                .filter(|s| s.trim().bytes().all(|b| b.is_ascii_digit()))
                .filter_map(|s| normalize_cae5(s))
                .filter(|s| s != "00000")
                .collect::<Vec<_>>();
            list.sort();
            list.dedup();
            Ok(list)
        };
        let caes_prr =
            codes("SELECT DISTINCT cae FROM prr_entidades WHERE nif=?1 AND cae IS NOT NULL")?;
        let caes_operacoes_pt2030 = codes(
            "SELECT DISTINCT o.cae_codigo FROM pt2030_entidades t JOIN pt2030_operacoes o USING(codigo_operacao) WHERE t.nif=?1 AND o.cae_codigo IS NOT NULL",
        )?;
        let regioes_base = strings(
            "SELECT DISTINCT nuts_desc FROM base_contrato_partes WHERE nif=?1 AND nuts_desc IS NOT NULL ORDER BY 1",
        )?;
        let freguesia = self.conn.query_row(
            "SELECT codigo_ine,freguesia,municipio_nif,municipio FROM dgal_freguesias WHERE nif=?1",
            [nif], |r| Ok(Freguesia {
                codigo_ine: r.get(0)?,
                nome: r.get(1)?,
                municipio_nif: r.get(2)?,
                municipio: r.get(3)?,
            }),
        ).optional()?;
        let contexto = self.conn.query_row(
            "SELECT sede_fonte,concelho,pme_ano,
                    (SELECT COUNT(*) FROM dgal_freguesias WHERE municipio_nif=?1)
             FROM entidades WHERE nif=?1",
            [nif],
            |r| {
                Ok(ContextoEntidade {
                    caes_prr,
                    caes_operacoes_pt2030,
                    regioes_base,
                    freguesia,
                    sede_fonte: r.get(0)?,
                    concelho: r.get(1)?,
                    pme_ano: r.get(2)?,
                    total_freguesias: r.get(3)?,
                })
            },
        )?;
        Ok(Some(contexto))
    }

    pub(super) fn categorias_cpv(&self, nif: &str, limit: usize) -> Result<Vec<CategoriaCpv>> {
        if !self.caps.v10 {
            return Ok(vec![]);
        }
        let mut stmt = self.conn.prepare_cached(
            "SELECT cp.codigo,d.descricao,COUNT(DISTINCT p.id_contrato),MIN(c.ano),MAX(c.ano)
             FROM base_contrato_partes p JOIN base_contrato_cpv cp USING(id_contrato)
             JOIN base_cpv d USING(codigo) JOIN base_contratos c USING(id_contrato)
             WHERE p.nif=?1 AND p.papel='adjudicatario'
             GROUP BY cp.codigo ORDER BY 3 DESC,cp.codigo LIMIT ?2",
        )?;
        Ok(stmt
            .query_map((nif, limit), |r| {
                Ok(CategoriaCpv {
                    codigo: r.get(0)?,
                    descricao: r.get(1)?,
                    contratos: r.get(2)?,
                    ano_inicio: r.get(3)?,
                    ano_fim: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub(super) fn convites(&self, nif: &str, limit: usize) -> Result<Option<ConvitesBase>> {
        if !self.caps.v10 {
            return Ok(None);
        }
        let procedimentos = self.conn.query_row(
            "SELECT COUNT(*) FROM base_convites WHERE nif=?1",
            [nif],
            |r| r.get(0),
        )?;
        if procedimentos == 0 {
            return Ok(None);
        }
        // Um comprador conta no máximo uma vez por procedimento, mesmo em compras conjuntas.
        let mut stmt = self.conn.prepare_cached(
            "SELECT b.nif,e.nome_principal,COUNT(*) FROM base_convites a
             JOIN base_compradores_procedimento b USING(id_procedimento)
             JOIN entidades e ON e.nif=b.nif WHERE a.nif=?1
             GROUP BY b.nif ORDER BY 3 DESC,b.nif LIMIT ?2",
        )?;
        let compradores = stmt
            .query_map((nif, limit), |r| {
                Ok(Convidante {
                    nif: r.get(0)?,
                    nome: sanitize_cp1252_control_chars(&r.get::<_, String>(1)?),
                    procedimentos: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Some(ConvitesBase {
            procedimentos,
            compradores,
        }))
    }
}

impl super::EntityProfile {
    /// Anotações partilhadas pelas fichas de texto e pelos relatórios.
    pub fn detalhes_identidade(&self) -> Vec<(&'static str, String)> {
        let mut rows = Vec::new();
        if let Some(c) = &self.contexto {
            match c.caes_prr.len() {
                0 => (),
                1 => rows.push((
                    "Fonte do CAE",
                    "PRR · pode diferir da atividade principal registada no INE".into(),
                )),
                _ => rows.push(("CAE divergentes no PRR", c.caes_prr.join(", "))),
            }
            if !c.caes_operacoes_pt2030.is_empty() {
                rows.push((
                    "CAE das operações PT2030",
                    c.caes_operacoes_pt2030.join(", "),
                ));
            }
            if let Some(src) = &c.sede_fonte {
                rows.push(("Origem da sede", src.clone()));
            }
            if !c.regioes_base.is_empty() {
                rows.push(("Regiões NUTS do BASE", c.regioes_base.join(", ")));
            }
            if let Some(year) = c.pme_ano {
                let note = if self.pme.is_none() {
                    " · indicações contraditórias"
                } else {
                    ""
                };
                rows.push(("PME no BASE", format!("{year}{note}")));
            }
            if let Some(f) = &c.freguesia {
                rows.push((
                    "Freguesia (DGAL)",
                    format!("{} · código INE {}", f.nome, f.codigo_ine),
                ));
                rows.push((
                    "Município",
                    format!("{} · NIF {}", f.municipio, f.municipio_nif),
                ));
            } else if c.total_freguesias > 0 {
                rows.push(("Freguesias (DGAL)", c.total_freguesias.to_string()));
            }
        }
        if let Some(local) = self
            .consignacao_irs
            .as_ref()
            .and_then(|c| c.localidade.as_ref())
        {
            rows.push(("Localidade na lista da AT", local.clone()));
        }
        if let Some(g) = &self.gleif {
            if let Some(forma) = &g.forma_juridica {
                rows.push(("Forma jurídica (GLEIF)", forma.clone()));
            }
            if let Some(date) = &g.creation_date {
                rows.push(("Criação da entidade (GLEIF)", date.clone()));
            }
        }
        rows
    }
}

impl super::EntityAnalytics {
    pub fn detalhes_base(&self, limite: usize) -> Vec<(&'static str, String)> {
        let mut rows = Vec::new();
        for cpv in self.categorias_cpv.iter().take(limite) {
            let periodo = match (cpv.ano_inicio, cpv.ano_fim) {
                (Some(a), Some(b)) if a != b => format!(" · {a}–{b}"),
                (Some(a), _) => format!(" · {a}"),
                _ => String::new(),
            };
            let unidade = if cpv.contratos == 1 {
                "contrato"
            } else {
                "contratos"
            };
            rows.push((
                "Fornecimentos (CPV)",
                format!(
                    "{} · {} · {} {unidade}{periodo}",
                    cpv.codigo, cpv.descricao, cpv.contratos
                ),
            ));
        }
        if let Some(invites) = &self.convites_base {
            let unidade = if invites.procedimentos == 1 {
                "procedimento"
            } else {
                "procedimentos"
            };
            rows.push((
                "Convites BASE",
                format!(
                    "{} {unidade} · convite sem confirmação de proposta ou adjudicação",
                    invites.procedimentos
                ),
            ));
            for b in invites.compradores.iter().take(limite) {
                rows.push((
                    "Convidante",
                    format!("{} · NIF {} · {}", b.nome, b.nif, b.procedimentos),
                ));
            }
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::{SearchFilter, SearchSourceFilter};
    use crate::schema::{finalize_canonical_and_fts, init_schema};
    use rusqlite::Connection;
    use std::io::Write;

    #[test]
    fn distinguishes_each_source_and_keeps_unknown_values() {
        let c = Connection::open_in_memory().unwrap();
        init_schema(&c).unwrap();
        c.execute_batch("
            INSERT INTO entidades(nif,kind,nome_principal) VALUES
            ('506811913','pessoa_coletiva','Município de Ponte de Lima'),
            ('519048326','pessoa_coletiva','Freguesia de Barcelos'),
            ('505584760','pessoa_coletiva','Município de Barcelos'),
            ('500391670','pessoa_coletiva','A'),('504615947','pessoa_coletiva','B');
            INSERT INTO dgal_freguesias VALUES('519048326','0302FI','Barcelos','505584760','Barcelos');
            INSERT INTO prr_entidades(nif,cd_projeto,cae,localizacao_sede) VALUES
            ('506811913','A','2400','Nacional'),('506811913','B','84113','Ponte de Lima'),
            ('500391670','A','1111','Évora'),('500391670','B','01111','Evora');
            INSERT INTO pt2030_operacoes(codigo_operacao,cae_codigo) VALUES ('C','62010');
            INSERT INTO pt2030_entidades(codigo_operacao,nif) VALUES ('C','504615947');
            INSERT INTO base_contratos(id_contrato,ano) VALUES('A',2024),('B',2025),('C',2025),('D',2026);
            INSERT INTO base_contrato_partes(id_contrato,nif,papel,pme,nuts_desc) VALUES
            ('A','500391670','adjudicatario',0,NULL), ('B','500391670','adjudicatario',1,NULL),
            ('D','500391670','adjudicatario',NULL,NULL),
            ('B','504615947','adjudicatario',NULL,'Grande Lisboa'),
            ('B','506811913','adjudicatario',0,NULL),('C','506811913','adjudicatario',1,NULL);
            INSERT INTO gleif_formas VALUES ('USOG','Sociedade por Quotas');
            INSERT INTO gleif_entidades(lei,nif,legal_name,country,is_pt,legal_form_elf,creation_date)
            VALUES ('LEI','500391670','A','PT',1,'USOG','1992-10-25');
        ").unwrap();
        finalize_canonical_and_fts(&c).unwrap();
        let db = Database::from_connection(c, ":memory:".into()).unwrap();
        let lookup = |nif: &str| db.lookup_nif(nif, 5).unwrap().unwrap();
        let m = lookup("506811913");
        assert_eq!((m.cae, m.pme), (None, None));
        let ctx = m.contexto.unwrap();
        assert_eq!(ctx.caes_prr, ["02400", "84113"]);
        assert_eq!(ctx.pme_ano, Some(2025));
        let a = lookup("500391670");
        assert_eq!(a.pme, Some(true));
        assert_eq!(a.cae.as_deref(), Some("01111"));
        assert_eq!(
            a.contexto.as_ref().unwrap().concelho.as_deref(),
            Some("Évora")
        );
        assert!(
            a.detalhes_identidade()
                .iter()
                .any(|(_, v)| v == "Sociedade por Quotas")
        );
        assert!(
            a.detalhes_identidade()
                .iter()
                .any(|(_, v)| v == "1992-10-25")
        );
        let b = lookup("504615947");
        assert_eq!((b.cae, b.sede, b.pme), (None, None, None));
        let ctx = b.contexto.unwrap();
        assert_eq!(ctx.caes_operacoes_pt2030, ["62010"]);
        assert_eq!(ctx.regioes_base, ["Grande Lisboa"]);
        let f = lookup("519048326");
        assert_eq!(f.sede, None);
        let ctx = f.contexto.unwrap();
        assert_eq!(ctx.concelho.as_deref(), Some("Barcelos"));
        assert_eq!(ctx.freguesia.unwrap().codigo_ine, "0302FI");
        assert_eq!(lookup("505584760").contexto.unwrap().total_freguesias, 1);
        for term in ["Barcelos", "505584760", "Bar"] {
            let hits = db
                .search_entities_filtered(&SearchFilter {
                    sede: Some(term.into()),
                    fonte: Some(SearchSourceFilter::Freguesias),
                    limit: 10,
                    ..Default::default()
                })
                .unwrap();
            assert_eq!(hits.len(), usize::from(term != "Bar"));
        }
        let hits = db
            .search_entities_filtered(&SearchFilter {
                pme: Some(false),
                limit: 10,
                ..Default::default()
            })
            .unwrap();
        assert!(hits.is_empty());
    }

    #[test]
    fn indexes_all_categories_and_counts_an_invitation_only_once_per_procedure() {
        let mut c = Connection::open_in_memory().unwrap();
        init_schema(&c).unwrap();
        let mut item = serde_json::json!({
            "idcontrato":"A","idprocedimento":42,
            "adjudicante":[{"nifEntContrato":"506811913","descEntContrato":"Município de Ponte de Lima"}],
            "adjudicatarios":[{"nifEntContrato":"500391670","descEntContrato":"Fornecedor"}],
            "CPV":[{"cpvID":"30230000-0","cpvdescricao":"Equipamento informático"},
                "79800000-2 - Serviços de impressão","72210000-0 - Programação",
                "33140000-3 - Material médico de consumo","33140000-3 - Material médico de consumo"],
            "entidadesConvidadas":[
                {"AliasPais":"PRT","NIPCEntidade":"504615947","Entidade":"Entidade convidada"},
                {"AliasPais":"PRT","NIPCEntidade":504615947,"Entidade":"Entidade convidada"},
                {"AliasPais":"PRT","NIPCEntidade":"215123140","Entidade":"Singular"},
                {"AliasPais":"ESP","NIPCEntidade":"501373357","Entidade":"Estrangeira"}
            ]
        });
        let mut items = vec![item.clone()];
        item["idcontrato"] = "B".into();
        items.push(item.clone());
        item["idcontrato"] = "C".into();
        item["idprocedimento"] = 43.into();
        item["adjudicatarios"][0]["nifEntContrato"] = "215123140".into();
        items.push(item);
        let path = std::env::temp_dir().join(format!("nifrs-cpv-{}.zip", std::process::id()));
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        zip.start_file("contratos.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&serde_json::to_vec(&items).unwrap()).unwrap();
        zip.finish().unwrap();
        let stats = crate::ingest::base::ingest_base_contratos_zip(&mut c, &path, 2025).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(stats.rows_kept, 2);
        assert_eq!(finalize_canonical_and_fts(&c).unwrap(), 3);
        let db = Database::from_connection(c, ":memory:".into()).unwrap();
        let a = db.lookup_nif("500391670", 5).unwrap().unwrap().analise;
        assert_eq!(a.categorias_cpv.len(), 4);
        assert!(
            a.categorias_cpv
                .iter()
                .all(|c| c.contratos == 2 && c.ano_inicio == Some(2025))
        );
        assert!(a.convites_base.is_none());
        for cpv in ["331", "material medico", "33140000-3", "INFORMATICO"] {
            let hits = db
                .search_entities_filtered(&SearchFilter {
                    cpv: Some(cpv.into()),
                    limit: 10,
                    ..Default::default()
                })
                .unwrap();
            assert_eq!(hits.len(), 1);
            assert_eq!(hits[0].nif, "500391670");
        }
        let inv = db.lookup_nif("504615947", 5).unwrap().unwrap().analise;
        assert!(!inv.is_empty());
        assert!(inv.base_como_adjudicatario.is_none());
        let inv = inv.convites_base.unwrap();
        assert_eq!(inv.procedimentos, 1);
        assert_eq!(inv.compradores.len(), 1);
        assert_eq!(inv.compradores[0].nif, "506811913");
        assert_eq!(inv.compradores[0].procedimentos, 1);
        let hits = db
            .search_entities_filtered(&SearchFilter {
                fonte: Some(SearchSourceFilter::BaseConvites),
                limit: 10,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].nif, "504615947");
    }
}
