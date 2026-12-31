//! Financiamento europeu e nacional, subvenções e benefícios fiscais.
use rusqlite::params;

use super::{
    BeneficioFiscalAnoTotal, BeneficioFiscalImpostoTotal, BeneficioFiscalItem,
    BeneficiosFiscaisSummary, Database, EuFtsGrantItem, EuFtsProgramaTotal, EuFtsSummary,
    PrrContratualizacaoItem, PrrProjectItem, PrrRoleTotal, PrrSummary, Pt2020Operation,
    Pt2020Summary, Pt2030Operation, Pt2030Summary, SubvencaoItem, SubvencoesSummary, avisos,
};
use crate::error::Result;
use crate::nif::sanitize_opt_text;

impl Database {
    pub(super) fn load_eu_fts(&self, nif: &str, limit: usize) -> Result<EuFtsSummary> {
        if !self.caps.has_eu_fts_grants {
            return Ok(EuFtsSummary::default());
        }

        let (total_registos, total_projetos, montante_contratado_total, montante_consumido_total, sem_contratado_ou_estimado, sem_consumido): (
            i64,
            i64,
            f64,
            f64,
            u64,u64,
        ) = self.conn.query_row(
            r#"
            SELECT COUNT(*),
                   COUNT(DISTINCT COALESCE(NULLIF(project_id, ''), NULLIF(ref_compromisso_legal, ''), CAST(id AS TEXT))),
                   COALESCE(SUM(COALESCE(montante_contratado, montante_estimado, 0.0)), 0.0),
                   COALESCE(SUM(COALESCE(montante_consumido, 0.0)), 0.0),
                   COUNT(*)-COUNT(COALESCE(montante_contratado,montante_estimado)),
                   COUNT(*)-COUNT(montante_consumido)
            FROM eu_fts_grants
            WHERE nif = ?1
            "#,
            [nif],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?,r.get(4)?,r.get(5)?)),
        )?;

        if total_registos == 0 {
            return Ok(EuFtsSummary::default());
        }

        let mut stmt_anos = self.conn.prepare_cached(
            "SELECT DISTINCT ano FROM eu_fts_grants WHERE nif = ?1 ORDER BY ano DESC",
        )?;
        let anos_abrangidos = stmt_anos
            .query_map([nif], |r| r.get(0))?
            .collect::<std::result::Result<Vec<i64>, _>>()?;

        let mut stmt_prog = self.conn.prepare_cached(
            r#"
            SELECT COALESCE(programa, 'Outro'),
                   COUNT(*),
                   COALESCE(SUM(COALESCE(montante_contratado, montante_estimado, 0.0)), 0.0),
                   COALESCE(SUM(COALESCE(montante_consumido, 0.0)), 0.0),
                   COUNT(*)-COUNT(COALESCE(montante_contratado,montante_estimado)),
                   COUNT(*)-COUNT(montante_consumido)
            FROM eu_fts_grants
            WHERE nif = ?1
            GROUP BY COALESCE(programa, 'Outro')
            ORDER BY COALESCE(SUM(COALESCE(montante_contratado, montante_estimado, 0.0)), 0.0) DESC, COUNT(*) DESC
            LIMIT 15
            "#,
        )?;
        let totais_por_programa = stmt_prog
            .query_map([nif], |r| {
                Ok(EuFtsProgramaTotal {
                    sem_contratado_ou_estimado: r.get(4)?,
                    sem_consumido: r.get(5)?,
                    programa: r.get(0)?,
                    num_registos: r.get::<_, i64>(1)? as u64,
                    montante_contratado: r.get(2)?,
                    montante_consumido: r.get(3)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let mut stmt_items = self.conn.prepare_cached(
            r#"
            SELECT ano, ref_compromisso_legal, programa, departamento, tipo_contrato,
                   tipo_gestao, tipo_beneficiario, nfpo, ngo, coordenador,
                   call_id, project_id, acronimo, assunto, data_inicio, data_fim,
                   montante_contratado, montante_estimado, montante_consumido,
                   compromisso_total, morada, cidade, codigo_postal, nuts2
            FROM eu_fts_grants
            WHERE nif = ?1
            ORDER BY ano DESC, COALESCE(montante_contratado, montante_estimado, 0.0) DESC
            LIMIT ?2
            "#,
        )?;
        let registos = stmt_items
            .query_map(params![nif, limit as i64], |r| {
                Ok(EuFtsGrantItem {
                    ano: r.get(0)?,
                    ref_compromisso_legal: r.get(1)?,
                    programa: r.get(2)?,
                    departamento: r.get(3)?,
                    tipo_contrato: r.get(4)?,
                    tipo_gestao: r.get(5)?,
                    tipo_beneficiario: r.get(6)?,
                    nfpo: r.get::<_, Option<i64>>(7)?.map(|v| v != 0),
                    ngo: r.get::<_, Option<i64>>(8)?.map(|v| v != 0),
                    coordenador: r.get::<_, Option<i64>>(9)?.map(|v| v != 0),
                    call_id: r.get(10)?,
                    project_id: r.get(11)?,
                    acronimo: r.get(12)?,
                    assunto: r.get(13)?,
                    data_inicio: r.get(14)?,
                    data_fim: r.get(15)?,
                    montante_contratado: r.get(16)?,
                    montante_estimado: r.get(17)?,
                    montante_consumido: r.get(18)?,
                    compromisso_total: r.get(19)?,
                    morada: r.get(20)?,
                    cidade: r.get(21)?,
                    codigo_postal: r.get(22)?,
                    nuts2: r.get(23)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(EuFtsSummary {
            sem_contratado_ou_estimado,
            sem_consumido,
            total_registos: total_registos as u64,
            total_projetos_distintos: total_projetos as u64,
            montante_contratado_total,
            montante_consumido_total,
            anos_abrangidos,
            totais_por_programa,
            registos,
        })
    }

    pub(super) fn load_pt2030(&self, nif: &str, limit: usize) -> Result<Pt2030Summary> {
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

        if count == 0 || limit == 0 {
            return Ok(Pt2030Summary {
                total_operacoes: count as u64,
                entidade_valor_contratualizado_total: val_contr,
                entidade_fundo_aprovado_total: fundo_apr,
                entidade_fundo_executado_total: fundo_exe,
                entidade_fundo_pago_total: fundo_pag,
                operacoes: Vec::new(),
            });
        }

        let has_v4 = self.caps.has_pt2030_cofin;
        let sql = if has_v4 {
            r#"
            SELECT e.codigo_operacao, o.nome, o.programa, o.fundo_sigla, o.estado,
                   e.papel, e.percentagem, e.valor_contratualizado, e.fundo_aprovado,
                   e.fundo_executado, e.fundo_pago, o.fundo_aprovado, o.data_inicio,
                   o.data_inicio_prevista, o.data_conclusao_prevista,
                   o.custo_elegivel_executado, o.cofinanciamento_pct,
                   o.objetivo_estrategico, o.objetivo_especifico,
                   o.aviso_designacao, o.nota_candidatura, nullif(o.aviso_codigo, '')
            FROM pt2030_entidades e
            LEFT JOIN pt2030_operacoes o ON o.codigo_operacao = e.codigo_operacao
            WHERE e.nif = ?1
            ORDER BY COALESCE(e.fundo_aprovado, 0.0) DESC
            LIMIT ?2
            "#
        } else {
            r#"
            SELECT e.codigo_operacao, o.nome, o.programa, o.fundo_sigla, o.estado,
                   e.papel, e.percentagem, e.valor_contratualizado, e.fundo_aprovado,
                   e.fundo_executado, e.fundo_pago, o.fundo_aprovado, o.data_inicio,
                   NULL, o.data_conclusao_prevista,
                   NULL, NULL, NULL, NULL, NULL, NULL, NULL
            FROM pt2030_entidades e
            LEFT JOIN pt2030_operacoes o ON o.codigo_operacao = e.codigo_operacao
            WHERE e.nif = ?1
            ORDER BY COALESCE(e.fundo_aprovado, 0.0) DESC
            LIMIT ?2
            "#
        };
        let mut stmt = self.conn.prepare_cached(sql)?;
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
                    data_inicio_prevista: r.get(13)?,
                    data_conclusao_prevista: r.get(14)?,
                    custo_elegivel_executado: r.get(15)?,
                    cofinanciamento_pct: r.get(16)?,
                    objetivo_estrategico: r.get(17)?,
                    objetivo_especifico: r.get(18)?,
                    aviso_designacao: r.get(19)?,
                    nota_candidatura: r.get(20)?,
                    aviso_codigo: r.get(21)?,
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

    pub(super) fn load_pt2020(&self, nif: &str, limit: usize) -> Result<Pt2020Summary> {
        // A percentagem de um beneficiário pode faltar mesmo com apoio global.
        // Agregar por operação antes do limite e não atribuir o saldo por diferença.
        let mut summary = self.conn.prepare_cached(
            r#"
            SELECT COUNT(*), COUNT(*) - COUNT(b.percentagem),
                   COUNT(*) - COUNT(o.apoio_aprovado * b.percentagem),
                   COUNT(*) - COUNT(o.apoio_executado * b.percentagem),
                   COALESCE(SUM(o.apoio_aprovado * b.percentagem / 100.0), 0.0),
                   COALESCE(SUM(o.apoio_executado * b.percentagem / 100.0), 0.0)
            FROM (
                SELECT codigo_operacao,
                       CASE WHEN count(percentagem)=count(*) THEN sum(percentagem) END AS percentagem
                FROM pt2020_beneficiarios WHERE nif=?1 GROUP BY codigo_operacao
            ) b
            LEFT JOIN pt2020_operacoes o USING(codigo_operacao)
            "#,
        )?.query_row([nif], |r| Ok(Pt2020Summary {
            total_operacoes: r.get(0)?,
            operacoes_sem_percentagem: r.get(1)?,
            operacoes_sem_aprovado_estimado: r.get(2)?,
            operacoes_sem_executado_estimado: r.get(3)?,
            apoio_aprovado_proporcional_estimado: r.get(4)?,
            apoio_executado_proporcional_estimado: r.get(5)?,
            operacoes: Vec::new(),
        }))?;

        if summary.total_operacoes == 0 || limit == 0 {
            return Ok(summary);
        }

        let extra = if self.caps.has_pt2020_natureza {
            "o.natureza_investimento, o.nuts2, o.distrito, o.concelho"
        } else {
            "NULL, NULL, NULL, NULL"
        };
        let sql = format!(
            r#"
            SELECT b.codigo_operacao, COALESCE(o.programa_fonte, 'PT2020'), o.designacao,
                   o.programa_operacional, o.fundo_sigla, o.estado,
                   CASE WHEN count(b.percentagem)=count(*) THEN sum(b.percentagem) END,
                   max(b.principal), o.apoio_aprovado, o.apoio_executado,
                   o.data_conclusao_efetiva, {extra}
            FROM pt2020_beneficiarios b
            LEFT JOIN pt2020_operacoes o USING(codigo_operacao)
            WHERE b.nif=?1
            GROUP BY b.codigo_operacao
            ORDER BY COALESCE(o.apoio_aprovado, 0.0) DESC, b.codigo_operacao
            LIMIT ?2
        "#
        );
        let mut stmt = self.conn.prepare_cached(&sql)?;
        summary.operacoes = stmt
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
                    natureza_investimento: r.get(11)?,
                    nuts2: r.get(12)?,
                    distrito: r.get(13)?,
                    concelho: r.get(14)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(summary)
    }

    pub(super) fn load_prr(&self, nif: &str, limit: usize) -> Result<PrrSummary> {
        let mut stmt_roles = self.conn.prepare_cached(
            r#"
            SELECT COALESCE(papel_entidade, 'Outro'), COUNT(DISTINCT cd_projeto),
                   COALESCE(SUM(valor_contratado), 0.0),
                   COALESCE(SUM(valor_pago), 0.0)
            FROM prr_entidades
            WHERE nif = ?1
            GROUP BY papel_entidade
            ORDER BY 2 DESC, 1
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

        let projetos = if totais_por_papel.is_empty() || limit == 0 {
            Vec::new()
        } else {
            // O mesmo NIF pode ter várias parcelas no mesmo projeto e papel.
            // Agregar antes do limite e preservar NULL se não há montante publicado.
            let nota = if self.caps.has_prr_nota {
                "p.nota_final_candidatura"
            } else {
                "NULL"
            };
            let sql_proj = format!(
                r#"
                WITH participacoes AS (
                    SELECT cd_projeto, papel_entidade,
                           SUM(valor_contratado) AS contratado, SUM(valor_pago) AS pago
                    FROM prr_entidades
                    WHERE nif = ?1
                    GROUP BY cd_projeto, papel_entidade
                )
                SELECT e.cd_projeto, p.ds_projeto, p.cd_investimento, e.papel_entidade,
                       e.contratado, e.pago, p.valor_aprovado, p.valor_pago,
                       p.dt_inicio, p.dt_efetiva_conclusao, {nota}, p.cd_projeto
                FROM participacoes e
                LEFT JOIN prr_projetos p ON p.cd_projeto = e.cd_projeto
                ORDER BY CASE WHEN e.papel_entidade = 'Beneficiário Final' THEN 0 ELSE 1 END,
                         COALESCE(e.contratado, 0.0) DESC, e.cd_projeto, e.papel_entidade
                LIMIT ?2
                "#
            );
            let mut stmt_proj = self.conn.prepare_cached(&sql_proj)?;
            stmt_proj
                .query_map(params![nif, limit as i64], |r| {
                    // A importação aceita entidades cujo projeto não consta da base.
                    let project: Option<String> = r.get(11)?;
                    Ok(PrrProjectItem {
                        aviso_codigo: project
                            .as_deref()
                            .and_then(avisos::aviso_do_projeto)
                            .map(str::to_owned),
                        cd_projeto: r.get(0)?,
                        ds_projeto: sanitize_opt_text(r.get(1)?),
                        cd_investimento: r.get(2)?,
                        papel_entidade: r.get(3)?,
                        entidade_valor_contratado: r.get(4)?,
                        entidade_valor_pago: r.get(5)?,
                        projeto_valor_aprovado_total: r.get(6)?,
                        projeto_valor_pago_total: r.get(7)?,
                        dt_inicio: r.get(8)?,
                        dt_efetiva_conclusao: r.get(9)?,
                        nota_final_candidatura: r.get(10)?,
                    })
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?
        };

        let mut stmt_c = self.conn.prepare_cached(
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

    pub(super) fn load_subvencoes(&self, nif: &str, limit: usize) -> Result<SubvencoesSummary> {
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

        let recebidas = if rec_count == 0 || limit == 0 {
            Vec::new()
        } else {
            let mut stmt = self.conn.prepare_cached(
                r#"
                SELECT ano, tipo, nif_concedente, nome_concedente, valor, data_decisao, finalidade
                FROM subvencoes
                WHERE nif_beneficiario = ?1
                ORDER BY ano DESC, COALESCE(valor, 0.0) DESC
                LIMIT ?2
                "#,
            )?;
            stmt.query_map(params![nif, limit as i64], |r| {
                Ok(SubvencaoItem {
                    ano: r.get(0)?,
                    tipo: r.get(1)?,
                    contraparte_nif: r.get(2)?,
                    contraparte_nome: sanitize_opt_text(r.get(3)?),
                    valor: r.get(4)?,
                    data_decisao: r.get(5)?,
                    finalidade: sanitize_opt_text(r.get(6)?),
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?
        };

        Ok(SubvencoesSummary {
            total_recebidas: rec_count as u64,
            valor_total_recebido: rec_total,
            total_concedidas: con_count as u64,
            valor_total_concedido: con_total,
            recebidas,
        })
    }

    pub(super) fn load_beneficios_fiscais(
        &self,
        nif: &str,
        limit: usize,
    ) -> Result<BeneficiosFiscaisSummary> {
        // Compatibilidade graciosa com bases de dados schema v1 (sem tabela beneficios_fiscais)
        if !self.caps.has_beneficios_fiscais {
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

        let mut stmt_ano = self.conn.prepare_cached(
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

        let mut stmt_imp = self.conn.prepare_cached(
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

        let mut stmt_items = self.conn.prepare_cached(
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
