use std::collections::HashSet;
use std::fs;
use std::path::Path;

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::error::{NifrsError, Result};
use crate::nif::{EntityKind, NifParseOutcome, parse_collective_nif};

pub struct Database {
    conn: Connection,
    path: String,
}

impl Database {
    pub fn open_readonly(path: &Path) -> Result<Self> {
        if !path.is_file() {
            return Err(NifrsError::DatabaseNotFound(path.display().to_string()));
        }
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        Ok(Self {
            conn,
            path: path.display().to_string(),
        })
    }

    pub fn lookup_nif(&self, raw_nif: &str, limit: usize) -> Result<Option<EntityProfile>> {
        let nif = match parse_collective_nif(raw_nif) {
            NifParseOutcome::Accepted { nif, .. } => nif,
            NifParseOutcome::FilteredPersonal | NifParseOutcome::InvalidOrNonPt => {
                return Err(NifrsError::InvalidOrFilteredNif(raw_nif.to_string()));
            }
        };

        struct EntityHeaderRow {
            kind_str: String,
            nome_principal: String,
            cae: Option<String>,
            sede: Option<String>,
            pme_i: Option<i64>,
            pais: Option<String>,
        }

        let header = self
            .conn
            .query_row(
                "SELECT kind, nome_principal, cae, sede, pme, pais FROM entidades WHERE nif = ?1",
                [&nif],
                |r| {
                    Ok(EntityHeaderRow {
                        kind_str: r.get(0)?,
                        nome_principal: r.get(1)?,
                        cae: r.get(2)?,
                        sede: r.get(3)?,
                        pme_i: r.get(4)?,
                        pais: r.get(5)?,
                    })
                },
            )
            .optional()?;

        let Some(EntityHeaderRow {
            kind_str,
            nome_principal,
            cae,
            sede,
            pme_i,
            pais,
        }) = header
        else {
            return Ok(None);
        };

        let nomes_alternativos = self.load_alt_names(&nif, &nome_principal)?;
        let startup = self.load_startup(&nif)?;
        let pt2030 = self.load_pt2030(&nif, limit)?;
        let pt2020 = self.load_pt2020(&nif, limit)?;
        let prr = self.load_prr(&nif, limit)?;
        let portal_base = self.load_base(&nif, limit)?;
        let subvencoes = self.load_subvencoes(&nif, limit)?;
        let beneficios_fiscais = self.load_beneficios_fiscais(&nif, limit)?;
        let built_at: Option<String> = self
            .conn
            .query_row("SELECT value FROM meta WHERE key = 'built_at'", [], |r| {
                r.get(0)
            })
            .optional()?;

        Ok(Some(EntityProfile {
            nif,
            kind: EntityKind::from_db_str(&kind_str),
            nome_principal,
            nomes_alternativos,
            cae,
            sede,
            pme: pme_i.map(|v| v != 0),
            pais,
            startup,
            pt2030,
            pt2020,
            prr,
            portal_base,
            subvencoes,
            beneficios_fiscais,
            built_at,
        }))
    }

    pub fn search_entities(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }

        // Se o utilizador passou um NIF válido, devolve correspondência direta primeiro
        if let NifParseOutcome::Accepted { nif, .. } = parse_collective_nif(trimmed)
            && let Some(hit) = self
                .conn
                .query_row(
                    r#"
                    SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae,
                           EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif)
                    FROM entidades e WHERE e.nif = ?1
                    "#,
                    [&nif],
                    |r| {
                        Ok(SearchHit {
                            nif: r.get(0)?,
                            kind: EntityKind::from_db_str(&r.get::<_, String>(1)?),
                            nome_principal: r.get(2)?,
                            sede: r.get(3)?,
                            cae: r.get(4)?,
                            is_startup: r.get::<_, i64>(5)? != 0,
                        })
                    },
                )
                .optional()?
        {
            return Ok(vec![hit]);
        }

        let fts_expr = build_fts_query(trimmed);
        if fts_expr.is_empty() {
            return Ok(Vec::new());
        }

        let mut stmt = self.conn.prepare(
            r#"
            SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae,
                   EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif)
            FROM entidades_fts f
            JOIN entidades e ON e.nif = f.nif
            WHERE entidades_fts MATCH ?1
            ORDER BY bm25(entidades_fts, 1.0, 5.0, 2.0)
            LIMIT ?2
            "#,
        )?;

        let rows = stmt
            .query_map(params![fts_expr, limit as i64], |r| {
                Ok(SearchHit {
                    nif: r.get(0)?,
                    kind: EntityKind::from_db_str(&r.get::<_, String>(1)?),
                    nome_principal: r.get(2)?,
                    sede: r.get(3)?,
                    cae: r.get(4)?,
                    is_startup: r.get::<_, i64>(5)? != 0,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(rows)
    }

    pub fn sources_status(&self) -> Result<DatabaseStatus> {
        let db_size_bytes = fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0);
        let built_at: Option<String> = self
            .conn
            .query_row("SELECT value FROM meta WHERE key = 'built_at'", [], |r| {
                r.get(0)
            })
            .optional()?;
        let total_entities: i64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM entidades", [], |r| r.get(0))?;

        let mut stmt = self.conn.prepare(
            r#"
            SELECT fonte, entidade_oficial, dataset_slug, resource_title, resource_url,
                   license, last_modified, sha256, rows_total, rows_kept,
                   rows_filtered_rgpd, orphans, synced_at
            FROM fontes_sync
            ORDER BY fonte ASC
            "#,
        )?;
        let sources = stmt
            .query_map([], |r| {
                Ok(SourceSyncInfo {
                    fonte: r.get(0)?,
                    entidade_oficial: r.get(1)?,
                    dataset_slug: r.get(2)?,
                    resource_title: r.get(3)?,
                    resource_url: r.get(4)?,
                    license: r.get(5)?,
                    last_modified: r.get(6)?,
                    sha256: r.get(7)?,
                    rows_total: r.get::<_, i64>(8)? as u64,
                    rows_kept: r.get::<_, i64>(9)? as u64,
                    rows_filtered_rgpd: r.get::<_, i64>(10)? as u64,
                    orphans: r.get::<_, i64>(11)? as u64,
                    synced_at: r.get(12)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(DatabaseStatus {
            db_path: self.path.clone(),
            db_size_bytes,
            built_at,
            total_entities: total_entities as u64,
            sources,
        })
    }

    fn load_alt_names(&self, nif: &str, main: &str) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT nome FROM entidade_nomes WHERE nif = ?1 ORDER BY prioridade ASC, length(nome) DESC LIMIT 60",
        )?;
        let rows = stmt
            .query_map(params![nif], |r| r.get(0))?
            .collect::<std::result::Result<Vec<String>, _>>()?;

        Ok(dedup_alt_names(main, rows, 8))
    }

    fn load_startup(&self, nif: &str) -> Result<Option<StartupInfo>> {
        Ok(self
            .conn
            .query_row(
                "SELECT firma, estatuto, file_date FROM startups WHERE nif = ?1",
                [nif],
                |r| {
                    Ok(StartupInfo {
                        firma: r.get(0)?,
                        estatuto: r.get(1)?,
                        file_date: r.get(2)?,
                    })
                },
            )
            .optional()?)
    }

    fn load_pt2030(&self, nif: &str, limit: usize) -> Result<Pt2030Summary> {
        let (count, val_contr, fundo_apr, fundo_exe, fundo_pag): (i64, f64, f64, f64, f64) =
            self.conn.query_row(
                r#"
                SELECT COUNT(*),
                       COALESCE(SUM(valor_contratualizado), 0.0),
                       COALESCE(SUM(fundo_aprovado), 0.0),
                       COALESCE(SUM(fundo_executado), 0.0),
                       COALESCE(SUM(fundo_pago), 0.0)
                FROM pt2030_entidades
                WHERE nif = ?1
                "#,
                [nif],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )?;

        let mut stmt = self.conn.prepare(
            r#"
            SELECT e.codigo_operacao, o.nome, o.programa, o.fundo_sigla, o.estado,
                   e.papel, e.percentagem, e.valor_contratualizado, e.fundo_aprovado,
                   e.fundo_executado, e.fundo_pago, o.fundo_aprovado, o.data_inicio, o.data_conclusao_prevista
            FROM pt2030_entidades e
            LEFT JOIN pt2030_operacoes o ON o.codigo_operacao = e.codigo_operacao
            WHERE e.nif = ?1
            ORDER BY COALESCE(e.fundo_aprovado, 0.0) DESC
            LIMIT ?2
            "#,
        )?;
        let items = stmt
            .query_map(params![nif, limit as i64], |r| {
                Ok(Pt2030Operation {
                    codigo_operacao: r.get(0)?,
                    nome: r.get(1)?,
                    programa: r.get(2)?,
                    fundo_sigla: r.get(3)?,
                    estado: r.get(4)?,
                    papel: r.get(5)?,
                    percentagem: r.get(6)?,
                    entidade_valor_contratualizado: r.get(7)?,
                    entidade_fundo_aprovado: r.get(8)?,
                    entidade_fundo_executado: r.get(9)?,
                    entidade_fundo_pago: r.get(10)?,
                    operacao_fundo_aprovado_total: r.get(11)?,
                    data_inicio: r.get(12)?,
                    data_conclusao_prevista: r.get(13)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(Pt2030Summary {
            total_operacoes: count as u64,
            entidade_valor_contratualizado_total: val_contr,
            entidade_fundo_aprovado_total: fundo_apr,
            entidade_fundo_executado_total: fundo_exe,
            entidade_fundo_pago_total: fundo_pag,
            operacoes: items,
        })
    }

    fn load_pt2020(&self, nif: &str, limit: usize) -> Result<Pt2020Summary> {
        // Calcula quota proporcional da entidade (apoio * percentagem / 100) sem inflacionar consórcios
        let (count, est_apr, est_exe): (i64, f64, f64) = self.conn.query_row(
            r#"
            SELECT COUNT(*),
                   COALESCE(SUM(COALESCE(o.apoio_aprovado, 0.0) * COALESCE(b.percentagem, 100.0) / 100.0), 0.0),
                   COALESCE(SUM(COALESCE(o.apoio_executado, 0.0) * COALESCE(b.percentagem, 100.0) / 100.0), 0.0)
            FROM pt2020_beneficiarios b
            LEFT JOIN pt2020_operacoes o ON o.codigo_operacao = b.codigo_operacao
            WHERE b.nif = ?1
            "#,
            [nif],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;

        let mut stmt = self.conn.prepare(
            r#"
            SELECT b.codigo_operacao, COALESCE(o.programa_fonte, 'PT2020'), o.designacao,
                   o.programa_operacional, o.fundo_sigla, o.estado, b.percentagem, b.principal,
                   o.apoio_aprovado, o.apoio_executado, o.data_conclusao_efetiva
            FROM pt2020_beneficiarios b
            LEFT JOIN pt2020_operacoes o ON o.codigo_operacao = b.codigo_operacao
            WHERE b.nif = ?1
            ORDER BY COALESCE(o.apoio_aprovado, 0.0) DESC
            LIMIT ?2
            "#,
        )?;
        let items = stmt
            .query_map(params![nif, limit as i64], |r| {
                Ok(Pt2020Operation {
                    codigo_operacao: r.get(0)?,
                    programa_fonte: r.get(1)?,
                    designacao: r.get(2)?,
                    programa_operacional: r.get(3)?,
                    fundo_sigla: r.get(4)?,
                    estado: r.get(5)?,
                    percentagem: r.get(6)?,
                    principal: r.get::<_, Option<i64>>(7)?.map(|v| v != 0),
                    operacao_apoio_aprovado: r.get(8)?,
                    operacao_apoio_executado: r.get(9)?,
                    data_conclusao_efetiva: r.get(10)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(Pt2020Summary {
            total_operacoes: count as u64,
            apoio_aprovado_proporcional_estimado: est_apr,
            apoio_executado_proporcional_estimado: est_exe,
            operacoes: items,
        })
    }

    fn load_prr(&self, nif: &str, limit: usize) -> Result<PrrSummary> {
        let mut stmt_roles = self.conn.prepare(
            r#"
            SELECT COALESCE(papel_entidade, 'Outro'), COUNT(*),
                   COALESCE(SUM(valor_contratado), 0.0),
                   COALESCE(SUM(valor_pago), 0.0)
            FROM prr_entidades
            WHERE nif = ?1
            GROUP BY papel_entidade
            ORDER BY COUNT(*) DESC
            "#,
        )?;
        let totais_por_papel = stmt_roles
            .query_map([nif], |r| {
                Ok(PrrRoleTotal {
                    papel: r.get(0)?,
                    num_projetos: r.get::<_, i64>(1)? as u64,
                    valor_contratado: r.get(2)?,
                    valor_pago: r.get(3)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let mut stmt_proj = self.conn.prepare(
            r#"
            SELECT e.cd_projeto, p.ds_projeto, p.cd_investimento, e.papel_entidade,
                   e.valor_contratado, e.valor_pago, p.valor_aprovado, p.valor_pago,
                   p.dt_inicio, p.dt_efetiva_conclusao
            FROM prr_entidades e
            LEFT JOIN prr_projetos p ON p.cd_projeto = e.cd_projeto
            WHERE e.nif = ?1
            ORDER BY CASE WHEN e.papel_entidade = 'Beneficiário Final' THEN 0 ELSE 1 END,
                     COALESCE(e.valor_contratado, 0.0) DESC
            LIMIT ?2
            "#,
        )?;
        let projetos = stmt_proj
            .query_map(params![nif, limit as i64], |r| {
                Ok(PrrProjectItem {
                    cd_projeto: r.get(0)?,
                    ds_projeto: r.get(1)?,
                    cd_investimento: r.get(2)?,
                    papel_entidade: r.get(3)?,
                    entidade_valor_contratado: r.get(4)?,
                    entidade_valor_pago: r.get(5)?,
                    projeto_valor_aprovado_total: r.get(6)?,
                    projeto_valor_pago_total: r.get(7)?,
                    dt_inicio: r.get(8)?,
                    dt_efetiva_conclusao: r.get(9)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let mut stmt_c = self.conn.prepare(
            r#"
            SELECT cd_contrato, ds_contrato, cd_investimento, dt_assinatura,
                   montante_contratualizado, valor_transferido, valor_pago, estado
            FROM prr_contratualizacao
            WHERE nif = ?1
            ORDER BY COALESCE(montante_contratualizado, 0.0) DESC
            LIMIT ?2
            "#,
        )?;
        let contratualizacao = stmt_c
            .query_map(params![nif, limit as i64], |r| {
                Ok(PrrContratualizacaoItem {
                    cd_contrato: r.get(0)?,
                    ds_contrato: r.get(1)?,
                    cd_investimento: r.get(2)?,
                    dt_assinatura: r.get(3)?,
                    montante_contratualizado: r.get(4)?,
                    valor_transferido: r.get(5)?,
                    valor_pago: r.get(6)?,
                    estado: r.get(7)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(PrrSummary {
            totais_por_papel,
            projetos,
            contratualizacao,
        })
    }

    fn load_base(&self, nif: &str, limit: usize) -> Result<PortalBaseSummary> {
        let resumo_historico = self
            .conn
            .query_row(
                r#"
                SELECT num_contratos, tot_adjudicatario, tot_valor_adjudicatario,
                       tot_adjudicante, tot_valor_adjudicante
                FROM base_entidades_resumo
                WHERE nif = ?1
                "#,
                [nif],
                |r| {
                    Ok(BaseHistoricalTotals {
                        num_contratos: r.get::<_, i64>(0)? as u64,
                        tot_adjudicatario: r.get::<_, i64>(1)? as u64,
                        tot_valor_adjudicatario: r.get(2)?,
                        tot_adjudicante: r.get::<_, i64>(3)? as u64,
                        tot_valor_adjudicante: r.get(4)?,
                    })
                },
            )
            .optional()?;

        let como_adjudicatario = self.load_base_contracts_by_role(nif, "adjudicatario", limit)?;
        let como_adjudicante = self.load_base_contracts_by_role(nif, "adjudicante", limit)?;

        Ok(PortalBaseSummary {
            resumo_historico,
            como_adjudicatario,
            como_adjudicante,
        })
    }

    fn load_base_contracts_by_role(
        &self,
        nif: &str,
        papel: &str,
        limit: usize,
    ) -> Result<BaseRoleContracts> {
        let (total_count, total_val): (i64, f64) = self.conn.query_row(
            r#"
            SELECT COUNT(DISTINCT p.id_contrato),
                   COALESCE(SUM(c.preco_contratual), 0.0)
            FROM base_contrato_partes p
            JOIN base_contratos c ON c.id_contrato = p.id_contrato
            WHERE p.nif = ?1 AND p.papel = ?2
            "#,
            params![nif, papel],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;

        let mut stmt = self.conn.prepare(
            r#"
            SELECT c.id_contrato, c.ano, c.tipo_procedimento, c.objeto,
                   c.data_celebracao, c.preco_contratual, c.preco_total_efetivo,
                   c.estado, c.cpv, c.prr_linked,
                   (SELECT COUNT(*) FROM base_contrato_partes p2
                    WHERE p2.id_contrato = c.id_contrato AND p2.papel = 'adjudicatario')
            FROM base_contrato_partes p
            JOIN base_contratos c ON c.id_contrato = p.id_contrato
            WHERE p.nif = ?1 AND p.papel = ?2
            ORDER BY COALESCE(c.data_celebracao, c.data_publicacao, '') DESC,
                     COALESCE(c.preco_contratual, 0.0) DESC
            LIMIT ?3
            "#,
        )?;
        let contratos = stmt
            .query_map(params![nif, papel, limit as i64], |r| {
                Ok(BaseContractItem {
                    id_contrato: r.get(0)?,
                    ano: r.get(1)?,
                    tipo_procedimento: r.get(2)?,
                    objeto: r.get(3)?,
                    data_celebracao: r.get(4)?,
                    preco_contratual: r.get(5)?,
                    preco_total_efetivo: r.get(6)?,
                    estado: r.get(7)?,
                    cpv: r.get(8)?,
                    prr_linked: r.get::<_, i64>(9)? != 0,
                    num_adjudicatarios: r.get::<_, i64>(10)? as u64,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(BaseRoleContracts {
            total_no_periodo: total_count as u64,
            valor_total_contratos_no_periodo: total_val,
            contratos,
        })
    }

    fn load_subvencoes(&self, nif: &str, limit: usize) -> Result<SubvencoesSummary> {
        let (rec_count, rec_total): (i64, f64) = self.conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(valor), 0.0) FROM subvencoes WHERE nif_beneficiario = ?1",
            [nif],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let (con_count, con_total): (i64, f64) = self.conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(valor), 0.0) FROM subvencoes WHERE nif_concedente = ?1",
            [nif],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;

        let mut stmt = self.conn.prepare(
            r#"
            SELECT ano, tipo, nif_concedente, nome_concedente, valor, data_decisao, finalidade
            FROM subvencoes
            WHERE nif_beneficiario = ?1
            ORDER BY ano DESC, COALESCE(valor, 0.0) DESC
            LIMIT ?2
            "#,
        )?;
        let recebidas = stmt
            .query_map(params![nif, limit as i64], |r| {
                Ok(SubvencaoItem {
                    ano: r.get(0)?,
                    tipo: r.get(1)?,
                    contraparte_nif: r.get(2)?,
                    contraparte_nome: r.get(3)?,
                    valor: r.get(4)?,
                    data_decisao: r.get(5)?,
                    finalidade: r.get(6)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(SubvencoesSummary {
            total_recebidas: rec_count as u64,
            valor_total_recebido: rec_total,
            total_concedidas: con_count as u64,
            valor_total_concedido: con_total,
            recebidas,
        })
    }

    fn load_beneficios_fiscais(&self, nif: &str, limit: usize) -> Result<BeneficiosFiscaisSummary> {
        // Compatibilidade graciosa com bases de dados schema v1 (sem tabela beneficios_fiscais)
        let has_table: bool = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'beneficios_fiscais')",
                [],
                |r| r.get::<_, i64>(0),
            )?
            != 0;
        if !has_table {
            return Ok(BeneficiosFiscaisSummary::default());
        }

        let (total_registos, valor_total): (i64, f64) = self.conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(valor), 0.0) FROM beneficios_fiscais WHERE nif = ?1",
            [nif],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;

        if total_registos == 0 {
            return Ok(BeneficiosFiscaisSummary::default());
        }

        let mut stmt_ano = self.conn.prepare(
            r#"
            SELECT ano, COUNT(*), COALESCE(SUM(valor), 0.0), MAX(retgs)
            FROM beneficios_fiscais
            WHERE nif = ?1
            GROUP BY ano
            ORDER BY ano DESC
            "#,
        )?;
        let totais_por_ano = stmt_ano
            .query_map([nif], |r| {
                Ok(BeneficioFiscalAnoTotal {
                    ano: r.get(0)?,
                    num_registos: r.get::<_, i64>(1)? as u64,
                    valor_total: r.get(2)?,
                    retgs: r.get::<_, Option<i64>>(3)?.map(|v| v != 0),
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let anos_abrangidos = totais_por_ano.iter().map(|a| a.ano).collect();

        let mut stmt_imp = self.conn.prepare(
            r#"
            SELECT t.imposto, COUNT(*), COALESCE(SUM(b.valor), 0.0)
            FROM beneficios_fiscais b
            JOIN beneficios_fiscais_tipos t ON t.id = b.tipo_id
            WHERE b.nif = ?1
            GROUP BY t.imposto
            ORDER BY COALESCE(SUM(b.valor), 0.0) DESC, t.imposto ASC
            "#,
        )?;
        let totais_por_imposto = stmt_imp
            .query_map([nif], |r| {
                Ok(BeneficioFiscalImpostoTotal {
                    imposto: r.get(0)?,
                    num_registos: r.get::<_, i64>(1)? as u64,
                    valor_total: r.get(2)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let mut stmt_items = self.conn.prepare(
            r#"
            SELECT b.ano, t.imposto, t.sub_imposto, t.categoria, t.beneficio, b.valor, b.retgs
            FROM beneficios_fiscais b
            JOIN beneficios_fiscais_tipos t ON t.id = b.tipo_id
            WHERE b.nif = ?1
            ORDER BY b.ano DESC, ABS(b.valor) DESC, t.imposto ASC
            LIMIT ?2
            "#,
        )?;
        let registos = stmt_items
            .query_map(params![nif, limit as i64], |r| {
                Ok(BeneficioFiscalItem {
                    ano: r.get(0)?,
                    imposto: r.get(1)?,
                    sub_imposto: r.get(2)?,
                    categoria: r.get(3)?,
                    beneficio: r.get(4)?,
                    valor: r.get(5)?,
                    retgs: r.get::<_, Option<i64>>(6)?.map(|v| v != 0),
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(BeneficiosFiscaisSummary {
            total_registos: total_registos as u64,
            valor_total,
            anos_abrangidos,
            totais_por_ano,
            totais_por_imposto,
            registos,
        })
    }
}

/// Sanitiza termos de pesquisa do utilizador para uma query FTS5 segura com prefix matching.
fn build_fts_query(raw: &str) -> String {
    raw.split(|c: char| !c.is_alphanumeric())
        .filter(|tok| !tok.is_empty())
        .map(|tok| format!("\"{}\"*", tok.replace('"', "")))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Chave canónica para deduplicar nomes alternativos ignorando maiúsculas, pontuação e espaços.
fn name_dedup_key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn dedup_alt_names(main: &str, candidates: Vec<String>, max_items: usize) -> Vec<String> {
    let mut seen = HashSet::new();
    seen.insert(name_dedup_key(main));
    let mut out = Vec::new();
    for name in candidates {
        let key = name_dedup_key(&name);
        if !key.is_empty() && seen.insert(key) {
            out.push(name);
            if out.len() >= max_items {
                break;
            }
        }
    }
    out
}

// =====================================================
// DTOs PÚBLICOS (CLI + JSON + MCP)
// =====================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub nif: String,
    pub kind: EntityKind,
    pub nome_principal: String,
    pub sede: Option<String>,
    pub cae: Option<String>,
    pub is_startup: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityProfile {
    pub nif: String,
    pub kind: EntityKind,
    pub nome_principal: String,
    pub nomes_alternativos: Vec<String>,
    pub cae: Option<String>,
    pub sede: Option<String>,
    pub pme: Option<bool>,
    pub pais: Option<String>,
    pub startup: Option<StartupInfo>,
    pub pt2030: Pt2030Summary,
    pub pt2020: Pt2020Summary,
    pub prr: PrrSummary,
    pub portal_base: PortalBaseSummary,
    pub subvencoes: SubvencoesSummary,
    #[serde(default)]
    pub beneficios_fiscais: BeneficiosFiscaisSummary,
    pub built_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartupInfo {
    pub firma: String,
    pub estatuto: String,
    pub file_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pt2030Summary {
    pub total_operacoes: u64,
    pub entidade_valor_contratualizado_total: f64,
    pub entidade_fundo_aprovado_total: f64,
    pub entidade_fundo_executado_total: f64,
    pub entidade_fundo_pago_total: f64,
    pub operacoes: Vec<Pt2030Operation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pt2030Operation {
    pub codigo_operacao: String,
    pub nome: Option<String>,
    pub programa: Option<String>,
    pub fundo_sigla: Option<String>,
    pub estado: Option<String>,
    pub papel: Option<String>,
    pub percentagem: Option<f64>,
    pub entidade_valor_contratualizado: Option<f64>,
    pub entidade_fundo_aprovado: Option<f64>,
    pub entidade_fundo_executado: Option<f64>,
    pub entidade_fundo_pago: Option<f64>,
    pub operacao_fundo_aprovado_total: Option<f64>,
    pub data_inicio: Option<String>,
    pub data_conclusao_prevista: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pt2020Summary {
    pub total_operacoes: u64,
    pub apoio_aprovado_proporcional_estimado: f64,
    pub apoio_executado_proporcional_estimado: f64,
    pub operacoes: Vec<Pt2020Operation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pt2020Operation {
    pub codigo_operacao: String,
    pub programa_fonte: String,
    pub designacao: Option<String>,
    pub programa_operacional: Option<String>,
    pub fundo_sigla: Option<String>,
    pub estado: Option<String>,
    pub percentagem: Option<f64>,
    pub principal: Option<bool>,
    pub operacao_apoio_aprovado: Option<f64>,
    pub operacao_apoio_executado: Option<f64>,
    pub data_conclusao_efetiva: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrrSummary {
    pub totais_por_papel: Vec<PrrRoleTotal>,
    pub projetos: Vec<PrrProjectItem>,
    pub contratualizacao: Vec<PrrContratualizacaoItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrrRoleTotal {
    pub papel: String,
    pub num_projetos: u64,
    pub valor_contratado: f64,
    pub valor_pago: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrrProjectItem {
    pub cd_projeto: String,
    pub ds_projeto: Option<String>,
    pub cd_investimento: Option<String>,
    pub papel_entidade: Option<String>,
    pub entidade_valor_contratado: Option<f64>,
    pub entidade_valor_pago: Option<f64>,
    pub projeto_valor_aprovado_total: Option<f64>,
    pub projeto_valor_pago_total: Option<f64>,
    pub dt_inicio: Option<String>,
    pub dt_efetiva_conclusao: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrrContratualizacaoItem {
    pub cd_contrato: Option<String>,
    pub ds_contrato: Option<String>,
    pub cd_investimento: Option<String>,
    pub dt_assinatura: Option<String>,
    pub montante_contratualizado: Option<f64>,
    pub valor_transferido: Option<f64>,
    pub valor_pago: Option<f64>,
    pub estado: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortalBaseSummary {
    pub resumo_historico: Option<BaseHistoricalTotals>,
    pub como_adjudicatario: BaseRoleContracts,
    pub como_adjudicante: BaseRoleContracts,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaseHistoricalTotals {
    pub num_contratos: u64,
    pub tot_adjudicatario: u64,
    pub tot_valor_adjudicatario: f64,
    pub tot_adjudicante: u64,
    pub tot_valor_adjudicante: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaseRoleContracts {
    pub total_no_periodo: u64,
    pub valor_total_contratos_no_periodo: f64,
    pub contratos: Vec<BaseContractItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaseContractItem {
    pub id_contrato: String,
    pub ano: Option<i64>,
    pub tipo_procedimento: Option<String>,
    pub objeto: Option<String>,
    pub data_celebracao: Option<String>,
    pub preco_contratual: Option<f64>,
    pub preco_total_efetivo: Option<f64>,
    pub estado: Option<String>,
    pub cpv: Option<String>,
    pub prr_linked: bool,
    pub num_adjudicatarios: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubvencoesSummary {
    pub total_recebidas: u64,
    pub valor_total_recebido: f64,
    pub total_concedidas: u64,
    pub valor_total_concedido: f64,
    pub recebidas: Vec<SubvencaoItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubvencaoItem {
    pub ano: i64,
    pub tipo: String,
    pub contraparte_nif: Option<String>,
    pub contraparte_nome: Option<String>,
    pub valor: Option<f64>,
    pub data_decisao: Option<String>,
    pub finalidade: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BeneficiosFiscaisSummary {
    pub total_registos: u64,
    pub valor_total: f64,
    pub anos_abrangidos: Vec<i64>,
    pub totais_por_ano: Vec<BeneficioFiscalAnoTotal>,
    pub totais_por_imposto: Vec<BeneficioFiscalImpostoTotal>,
    pub registos: Vec<BeneficioFiscalItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeneficioFiscalAnoTotal {
    pub ano: i64,
    pub num_registos: u64,
    pub valor_total: f64,
    pub retgs: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeneficioFiscalImpostoTotal {
    pub imposto: String,
    pub num_registos: u64,
    pub valor_total: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeneficioFiscalItem {
    pub ano: i64,
    pub imposto: String,
    pub sub_imposto: Option<String>,
    pub categoria: Option<String>,
    pub beneficio: String,
    pub valor: f64,
    pub retgs: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseStatus {
    pub db_path: String,
    pub db_size_bytes: u64,
    pub built_at: Option<String>,
    pub total_entities: u64,
    pub sources: Vec<SourceSyncInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceSyncInfo {
    pub fonte: String,
    pub entidade_oficial: String,
    pub dataset_slug: String,
    pub resource_title: String,
    pub resource_url: String,
    pub license: String,
    pub last_modified: Option<String>,
    pub sha256: Option<String>,
    pub rows_total: u64,
    pub rows_kept: u64,
    pub rows_filtered_rgpd: u64,
    pub orphans: u64,
    pub synced_at: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deduplicates_alt_names_case_and_punctuation_insensitively() {
        let main = "MEO - SERVIÇOS DE COMUNICAÇÕES E MULTIMÉDIA, S.A.";
        let candidates = vec![
            "Meo-Serviços de Comunicações e Multimédia, S.A".into(),
            "MEO – Serviços de Comunicações e Multimédia, S.A.".into(),
            "Meo - Comunicações e Multimédia, SA".into(),
            "MEO - COMUNICAÇÕES E MULTIMÉDIA, S.A.".into(),
            "Meo".into(),
        ];
        let deduped = dedup_alt_names(main, candidates, 8);
        assert_eq!(deduped, vec!["Meo - Comunicações e Multimédia, SA", "Meo"]);
    }
}
