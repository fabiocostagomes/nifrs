//! Uma operação, identificada pelo código exato, com as participações coletivas
//! que a fonte permite individualizar. Os totais vêm da operação, mesmo quando
//! a lista de entidades está incompleta.

use std::collections::HashSet;

use rusqlite::{OptionalExtension, Row, types::FromSql};
use serde::Serialize;

use super::{Database, avisos::aviso_do_projeto, normalizar_aviso};
use crate::error::{NifrsError, Result};
use crate::nif::{
    NifParseOutcome, parse_collective_nif, redact_personal_nifs_cow, sanitize_cp1252_control_chars,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum FonteOperacao {
    Pt2030,
    Prr,
    Pt2020,
    Mar2020,
}

impl FonteOperacao {
    pub fn nome(self) -> &'static str {
        match self {
            Self::Pt2030 => "Portugal 2030",
            Self::Prr => "PRR",
            Self::Pt2020 => "Portugal 2020",
            Self::Mar2020 => "MAR 2020",
        }
    }

    fn fontes(self) -> (&'static str, &'static str) {
        match self {
            Self::Pt2030 => ("pt2030_operacoes", "pt2030_entidades"),
            Self::Prr => ("prr_projetos", "prr_entidades"),
            Self::Pt2020 => ("pt2020_operacoes", "pt2020_beneficiarios"),
            Self::Mar2020 => ("mar2020_operacoes", "pt2020_beneficiarios"),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Participacao {
    pub nif: String,
    pub nome: String,
    pub papel: Option<String>,
    /// Número de linhas do mesmo NIF neste papel e nesta operação.
    pub parcelas: u64,
    pub percentagem: Option<f64>,
    pub contratado: Option<f64>,
    /// No Portugal 2020 e no MAR 2020, estimativa pela percentagem publicada.
    pub aprovado: Option<f64>,
    pub executado: Option<f64>,
    pub pago: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Operacao {
    pub fonte: FonteOperacao,
    pub codigo: String,
    pub designacao: Option<String>,
    pub edicao: Option<String>,
    pub edicao_entidades: Option<String>,
    pub programa: Option<String>,
    pub fundo: Option<String>,
    pub investimento: Option<String>,
    pub estado: Option<String>,
    pub aviso_codigo: Option<String>,
    pub aviso_designacao: Option<String>,
    pub area_tematica: Option<String>,
    pub cae: Option<String>,
    pub concelho: Option<String>,
    pub inicio: Option<String>,
    pub inicio_previsto: Option<String>,
    pub conclusao_prevista: Option<String>,
    pub conclusao: Option<String>,
    pub nota: Option<f64>,
    pub custo_elegivel: Option<f64>,
    pub cofinanciamento_pct: Option<f64>,
    /// Valores globais da operação. Nunca se obtêm somando diferentes papéis.
    pub aprovado: Option<f64>,
    pub executado: Option<f64>,
    pub pago: Option<f64>,
    pub subvencoes: Option<f64>,
    pub emprestimos: Option<f64>,
    pub total_entidades: u64,
    /// Sem beneficiário coletivo identificado omite-se o título livre. Um
    /// intermediário ou fornecedor do PRR não identifica o beneficiário final.
    pub beneficiario_identificado: bool,
    /// As parcelas de apoio por entidade são estimativas proporcionais no PT/MAR 2020.
    pub quotas_estimadas: bool,
    pub participacoes: Vec<Participacao>,
}

/// Preserva o código da edição, incluindo barras, espaços interiores e sinais +.
/// Não converte o código de um projeto no de outro por aproximação.
pub fn codigo_operacao(raw: &str) -> Option<&str> {
    let code = raw.trim();
    (code.len() <= 160
        && code.bytes().any(|b| b.is_ascii_alphabetic())
        && code.bytes().any(|b| b.is_ascii_digit())
        && code
            .chars()
            .all(|c| c.is_alphanumeric() || "-_./+ ".contains(c))
        && code
            .split('/')
            .all(|segment| !matches!(segment, "" | "." | "..")))
    .then_some(code)
}

fn clean(s: String) -> String {
    redact_personal_nifs_cow(&sanitize_cp1252_control_chars(&s)).into_owned()
}

// As primeiras edições não tinham as colunas de notas e datas previstas.
// Uma coluna em falta não esconde erros de tipo nem problemas de leitura.
fn field<T: FromSql>(row: &Row<'_>, column: &str) -> rusqlite::Result<Option<T>> {
    match row.get(column) {
        Err(rusqlite::Error::InvalidColumnName(_)) => Ok(None),
        result => result,
    }
}

fn operation(row: &Row<'_>, codigo: &str, source: FonteOperacao) -> rusqlite::Result<Operacao> {
    let text = |key: &str| {
        Ok::<_, rusqlite::Error>(
            field::<String>(row, key)?
                .filter(|s| !s.trim().is_empty())
                .map(clean),
        )
    };
    let fonte = match source {
        FonteOperacao::Pt2020 if text("programa_fonte")?.as_deref() == Some("MAR2020") => {
            FonteOperacao::Mar2020
        }
        other => other,
    };
    let prr = fonte == FonteOperacao::Prr;
    let previous = matches!(fonte, FonteOperacao::Pt2020 | FonteOperacao::Mar2020);
    Ok(Operacao {
        fonte,
        codigo: codigo.to_owned(),
        designacao: text(if prr {
            "ds_projeto"
        } else if previous {
            "designacao"
        } else {
            "nome"
        })?,
        edicao: None,
        edicao_entidades: None,
        programa: text(if previous {
            "programa_operacional"
        } else {
            "programa"
        })?,
        fundo: text("fundo_sigla")?,
        investimento: text("cd_investimento")?,
        estado: text("estado")?,
        aviso_codigo: if prr {
            aviso_do_projeto(codigo).map(str::to_owned)
        } else {
            // Um código como ACORES2030-2023-5 pode coincidir com o dígito
            // de controlo de um NIF. Validar o campo estruturado como aviso.
            field::<String>(row, "aviso_codigo")?.filter(|s| normalizar_aviso(s).is_some())
        },
        aviso_designacao: text("aviso_designacao")?,
        area_tematica: text("area_tematica")?,
        cae: text("cae_codigo")?,
        concelho: text("concelho")?,
        inicio: text(if prr { "dt_inicio" } else { "data_inicio" })?,
        inicio_previsto: text("data_inicio_prevista")?,
        conclusao_prevista: text(if prr {
            "dt_prevista_conclusao"
        } else {
            "data_conclusao_prevista"
        })?,
        conclusao: text(if prr {
            "dt_efetiva_conclusao"
        } else {
            "data_conclusao_efetiva"
        })?,
        nota: field(
            row,
            if prr {
                "nota_final_candidatura"
            } else {
                "nota_candidatura"
            },
        )?,
        custo_elegivel: field(row, "custo_elegivel_aprovado")?,
        cofinanciamento_pct: field(row, "cofinanciamento_pct")?,
        aprovado: field(
            row,
            if prr {
                "valor_aprovado"
            } else if previous {
                "apoio_aprovado"
            } else {
                "fundo_aprovado"
            },
        )?,
        executado: field(
            row,
            if previous {
                "apoio_executado"
            } else {
                "fundo_executado"
            },
        )?,
        pago: field(row, if prr { "valor_pago" } else { "fundo_pago" })?,
        subvencoes: field(row, "subvencoes")?,
        emprestimos: field(row, "emprestimos")?,
        total_entidades: 0,
        beneficiario_identificado: false,
        quotas_estimadas: previous,
        participacoes: vec![],
    })
}

impl Database {
    /// Consulta exata de uma operação. Aceita bases parciais e nunca combina
    /// projetos de fontes diferentes, mesmo que coincidam os identificadores.
    pub fn operacao(&self, raw: &str) -> Result<Option<Operacao>> {
        let code = codigo_operacao(raw)
            .ok_or_else(|| NifrsError::Other("Código de operação inválido.".into()))?;
        let _snapshot = self.read_snapshot()?;
        let mut exists = self
            .conn
            .prepare_cached("SELECT 1 FROM sqlite_schema WHERE type='table' AND name=?1")?;
        let mut found = None;
        for (source, table, sql) in [
            (
                FonteOperacao::Pt2030,
                "pt2030_operacoes",
                "SELECT * FROM pt2030_operacoes WHERE codigo_operacao=?1",
            ),
            (
                FonteOperacao::Prr,
                "prr_projetos",
                "SELECT * FROM prr_projetos WHERE cd_projeto=?1",
            ),
            (
                FonteOperacao::Pt2020,
                "pt2020_operacoes",
                "SELECT * FROM pt2020_operacoes WHERE codigo_operacao=?1",
            ),
        ] {
            if !exists.exists([table])? {
                continue;
            }
            let entry = self
                .conn
                .prepare_cached(sql)?
                .query_row([code], |r| operation(r, code, source))
                .optional()?;
            if let Some(item) = entry {
                if found.is_some() {
                    return Err(NifrsError::Other(
                        "O código identifica operações de fontes diferentes.".into(),
                    ));
                }
                found = Some(item);
            }
        }
        let Some(mut item) = found else {
            return Ok(None);
        };
        let (global, people) = item.fonte.fontes();
        if exists.exists(["fontes_sync"])? {
            let mut stamp=self.conn.prepare_cached(
                "SELECT substr(last_modified,1,10) FROM fontes_sync WHERE fonte=?1 AND last_modified GLOB '????-??-??*'"
            )?;
            item.edicao = stamp.query_row([global], |r| r.get(0)).optional()?;
            // O MAR 2020 partilha a tabela de beneficiários com o Portugal
            // 2020, mas o NIF principal é lido do ficheiro de operações MAR.
            item.edicao_entidades = if item.fonte == FonteOperacao::Mar2020 {
                item.edicao.clone()
            } else {
                stamp.query_row([people], |r| r.get(0)).optional()?
            };
        }
        if exists.exists([people])? {
            item.participacoes = self.participacoes(&item)?;
            item.total_entidades = item
                .participacoes
                .iter()
                .map(|p| &p.nif)
                .collect::<HashSet<_>>()
                .len() as u64;
        }
        item.beneficiario_identificado = item.participacoes.iter().any(|p| {
            item.fonte != FonteOperacao::Prr
                || matches!(
                    p.papel.as_deref(),
                    Some("Beneficiário Final" | "Beneficiário Direto")
                )
        });
        if !item.beneficiario_identificado {
            item.designacao = None;
        }
        Ok(Some(item))
    }

    fn participacoes(&self, item: &Operacao) -> Result<Vec<Participacao>> {
        let sql=match item.fonte {
            FonteOperacao::Pt2030=>"
                SELECT nif, max(designacao), papel, count(*),sum(percentagem),sum(valor_contratualizado),
                       sum(fundo_aprovado),sum(fundo_executado),sum(fundo_pago)
                FROM pt2030_entidades WHERE codigo_operacao=?1 GROUP BY nif,papel
                ORDER BY 7 DESC,nif,papel",
            FonteOperacao::Prr=>"
                SELECT nif,max(ds_entidade),papel_entidade,count(*),NULL,sum(valor_contratado),NULL,NULL,sum(valor_pago)
                FROM prr_entidades WHERE cd_projeto=?1 GROUP BY nif,papel_entidade
                ORDER BY CASE WHEN papel_entidade='Beneficiário Final' THEN 0 ELSE 1 END,papel_entidade,6 DESC,nif",
            FonteOperacao::Pt2020|FonteOperacao::Mar2020=>"
                SELECT nif, max(designacao), CASE principal WHEN 1 THEN 'Beneficiário principal'
                    WHEN 0 THEN 'Outro beneficiário' END, count(*),
                    CASE WHEN count(percentagem)=count(*) THEN sum(percentagem) END,NULL,NULL,NULL,NULL
                FROM pt2020_beneficiarios WHERE codigo_operacao=?1 GROUP BY nif,principal
                ORDER BY 5 DESC,nif,principal",
        };
        let mut stmt = self.conn.prepare_cached(sql)?;
        let mut rows = stmt.query([&item.codigo])?;
        let mut people = Vec::new();
        while let Some(row) = rows.next()? {
            let raw: String = row.get(0)?;
            let NifParseOutcome::Accepted { nif, .. } = parse_collective_nif(&raw) else {
                continue;
            };
            let percentagem: Option<f64> = row.get(4)?;
            let share = |total: Option<f64>| Some(total? * percentagem? / 100.);
            people.push(Participacao {
                nome: row
                    .get::<_, Option<String>>(1)?
                    .map(clean)
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| nif.clone()),
                nif,
                papel: row.get::<_, Option<String>>(2)?.map(clean),
                parcelas: row.get(3)?,
                percentagem,
                contratado: row.get(5)?,
                aprovado: if item.quotas_estimadas {
                    share(item.aprovado)
                } else {
                    row.get(6)?
                },
                executado: if item.quotas_estimadas {
                    share(item.executado)
                } else {
                    row.get(7)?
                },
                pago: row.get(8)?,
            })
        }
        Ok(people)
    }
}

#[cfg(test)]
mod tests;
