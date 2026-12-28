//! Retrato dos avisos do Portugal 2030, a partir das operações aprovadas.
//!
//! A fonte não inclui candidaturas recusadas nem avisos sem aprovações. Alguns
//! beneficiários são publicados sem NIF. As suas operações contam para os
//! totais, mas não são associadas a uma entidade.
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use super::market::{cents, quantile};
use super::{Database, cae_division_label_pt, round1};
use crate::error::{NifrsError, Result};
use crate::nif::sanitize_cp1252_control_chars;
use crate::texto::words;

/// Palavras que mudam entre edições do mesmo apoio sem lhe mudar o sentido.
const LIGACOES: &[&str] = &[
    "a", "as", "com", "da", "das", "de", "do", "dos", "e", "em", "na", "nas", "no", "nos", "o",
    "os", "para", "por",
];

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct AvisoResumo {
    pub codigo: String,
    pub designacao: String,
    pub total_operacoes: u64,
    pub custo_elegivel_aprovado: f64,
    pub fundo_aprovado: f64,
    /// Mediana do fundo aprovado por operação.
    pub fundo_mediano: Option<f64>,
    pub fundo_executado: f64,
    /// Parte do fundo aprovado já executada.
    pub execucao_pct: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct PesquisaAvisos {
    /// Data em que a edição dos dados foi publicada.
    pub edicao: Option<String>,
    /// Avisos encontrados, incluindo os que o limite deixou de fora.
    pub total: u64,
    pub avisos: Vec<AvisoResumo>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct DistribuicaoAviso {
    /// Operações com este valor na fonte.
    pub operacoes: u64,
    pub minimo: f64,
    pub q1: f64,
    pub mediana: f64,
    pub q3: f64,
    pub maximo: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct AtividadeAviso {
    pub cae_divisao: String,
    pub designacao: String,
    pub operacoes: u64,
    pub operacoes_pct: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct EstadoAviso {
    pub estado: String,
    pub operacoes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct EntidadeAviso {
    pub nif: String,
    pub nome: String,
    pub operacoes: u64,
    /// Parte da entidade, também nos projetos com vários beneficiários.
    pub fundo_aprovado: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct OutraEdicao {
    pub aviso: AvisoResumo,
    /// Entidades aprovadas nos dois avisos.
    pub entidades_comuns: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Aviso {
    pub codigo: String,
    pub designacao: String,
    /// Data em que a edição dos dados foi publicada.
    pub edicao: Option<String>,
    pub programas: Vec<String>,
    pub total_operacoes: u64,
    /// Operações em que a fonte não indica o NIF de nenhum beneficiário.
    pub operacoes_sem_entidade: u64,
    pub total_entidades: u64,
    /// Entidades que também constam do Portugal 2020 ou do MAR 2020.
    pub entidades_pt2020: u64,
    pub custo_elegivel_aprovado: f64,
    pub fundo_aprovado: f64,
    pub fundo_executado: f64,
    pub fundo_pago: f64,
    /// Fundo aprovado em relação ao custo elegível.
    pub cofinanciamento_pct: Option<f64>,
    /// Parte do fundo aprovado já executada.
    pub execucao_pct: Option<f64>,
    pub fundo_por_operacao: Option<DistribuicaoAviso>,
    /// Notas das candidaturas aprovadas. Nem todos os programas as publicam.
    pub nota: Option<DistribuicaoAviso>,
    /// CAE das operações, que pode diferir da atividade das entidades.
    pub atividades: Vec<AtividadeAviso>,
    pub estados: Vec<EstadoAviso>,
    pub entidades: Vec<EntidadeAviso>,
    /// Avisos do mesmo programa com a mesma designação.
    pub outras_edicoes: Vec<OutraEdicao>,
}

/// Separa `2a` em `2` e `a`. A letra distingue avisos com o mesmo número.
fn numero_e_letra(number: &str) -> (&str, &str) {
    let digits = number.bytes().take_while(u8::is_ascii_digit).count();
    number.split_at(digits)
}

/// Reconhece um código como `MPr-2024-2` ou `MPr-2026-2a`.
///
/// Ignora as maiúsculas e os zeros à esquerda do número, que variam entre os
/// documentos oficiais e a base.
pub fn normalizar_aviso(raw: &str) -> Option<String> {
    let raw = raw.trim().replace(['‐', '‑', '–', '—'], "-");
    let mut parts = raw.split('-').map(str::trim);
    let (program, year, number) = (parts.next()?, parts.next()?, parts.next()?);
    let (digits, letter) = numero_e_letra(number);
    if parts.next().is_some()
        || program.is_empty()
        || !program.bytes().all(|b| b.is_ascii_alphanumeric())
        || year.len() != 4
        || !year.bytes().all(|b| b.is_ascii_digit())
        || digits.is_empty()
        || letter.len() > 1
        || !letter.bytes().all(|b| b.is_ascii_alphabetic())
    {
        return None;
    }
    let digits = digits.trim_start_matches('0');
    Some(format!("{program}-{year}-{digits}{letter}").to_ascii_uppercase())
}

fn pct(part: f64, total: f64) -> Option<f64> {
    (total > 0.005).then(|| round1(part / total * 100.0))
}

fn distribuicao(mut values: Vec<f64>) -> Option<DistribuicaoAviso> {
    values.sort_by(f64::total_cmp);
    let at = |q| quantile(&values, q).map(cents);
    Some(DistribuicaoAviso {
        operacoes: values.len() as u64,
        minimo: at(0.0)?,
        q1: at(0.25)?,
        mediana: at(0.5)?,
        q3: at(0.75)?,
        maximo: at(1.0)?,
    })
}

/// Ordena por número de operações e, em caso de empate, pelo nome.
fn contagens(counts: HashMap<String, u64>) -> Vec<(String, u64)> {
    let mut out: Vec<_> = counts.into_iter().collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}

/// Programa e designação sem pontuação nem palavras de ligação.
fn chave_edicao(aviso: &AvisoResumo) -> (String, String) {
    let program = aviso.codigo.split('-').next().unwrap_or_default();
    let text = words(&aviso.designacao);
    let kept: Vec<_> = text.split(' ').filter(|w| !LIGACOES.contains(w)).collect();
    (program.to_ascii_uppercase(), kept.join(" "))
}

/// Ano e número do aviso, para ordenar os mais recentes primeiro.
fn ordem(codigo: &str) -> (u32, u32) {
    let mut parts = codigo
        .split('-')
        .skip(1)
        .map(|p| numero_e_letra(p).0.parse().unwrap_or_default());
    (
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
    )
}

/// Cada termo tem de surgir no início de uma palavra. Os que terminam numa
/// palavra curta, como «I&D», exigem-na completa.
fn contem_termos(text: &str, terms: &[String]) -> bool {
    let text = format!(" {} ", words(text));
    terms.iter().all(|term| {
        let short = term.rsplit(' ').next().is_some_and(|w| w.len() < 3);
        text.contains(&format!(" {term}{}", if short { " " } else { "" }))
    })
}

impl Database {
    /// Data de publicação dos dados do Portugal 2030 usados na base.
    pub fn edicao_pt2030(&self) -> Result<Option<String>> {
        let date: Option<Option<String>> = self
            .conn
            .prepare_cached("SELECT last_modified FROM fontes_sync WHERE fonte='pt2030_operacoes'")?
            .query_row([], |r| r.get(0))
            .optional()?;
        Ok(date
            .flatten()
            .and_then(|d| d.get(..10).map(str::to_owned))
            .filter(|d| d.as_bytes()[4] == b'-'))
    }

    /// Totais de todos os avisos com operações, numa só leitura da tabela.
    fn resumos_avisos(&self) -> Result<Vec<AvisoResumo>> {
        // As bases anteriores ao esquema v4 não têm a designação nem a nota.
        if !self.caps.has_pt2030_cofin {
            return Err(NifrsError::Other(
                "A base instalada é antiga e não descreve os avisos. Corre `nifrs update`.".into(),
            ));
        }
        #[derive(Default)]
        struct Soma {
            designacao: String,
            operacoes: u64,
            custo: f64,
            executado: f64,
            fundos: Vec<f64>,
        }
        let mut stmt = self.conn.prepare_cached(
            "SELECT aviso_codigo,coalesce(aviso_designacao,''),coalesce(custo_elegivel_aprovado,0),
                    fundo_aprovado,coalesce(fundo_executado,0)
             FROM pt2030_operacoes WHERE aviso_codigo<>''",
        )?;
        let mut rows = stmt.query([])?;
        let mut sums = HashMap::<String, Soma>::new();
        while let Some(r) = rows.next()? {
            let code = r.get_ref(0)?.as_str().map_err(rusqlite::Error::from)?;
            if !sums.contains_key(code) {
                sums.insert(code.to_owned(), Soma::default());
            }
            let sum = sums.get_mut(code).expect("inserido acima");
            if sum.designacao.is_empty() {
                sum.designacao = sanitize_cp1252_control_chars(&r.get::<_, String>(1)?);
            }
            sum.operacoes += 1;
            sum.custo += r.get::<_, f64>(2)?;
            sum.fundos.extend(r.get::<_, Option<f64>>(3)?);
            sum.executado += r.get::<_, f64>(4)?;
        }
        if sums.is_empty() {
            return Err(NifrsError::Other(
                "A base instalada não inclui os dados do Portugal 2030.".into(),
            ));
        }
        Ok(sums
            .into_iter()
            .map(|(codigo, mut sum)| {
                sum.fundos.sort_by(f64::total_cmp);
                let approved: f64 = sum.fundos.iter().sum();
                AvisoResumo {
                    codigo,
                    designacao: sum.designacao,
                    total_operacoes: sum.operacoes,
                    custo_elegivel_aprovado: cents(sum.custo),
                    fundo_aprovado: cents(approved),
                    fundo_mediano: quantile(&sum.fundos, 0.5).map(cents),
                    fundo_executado: cents(sum.executado),
                    execucao_pct: pct(sum.executado, approved),
                }
            })
            .collect())
    }

    /// NIF, nome, operações, fundo e presença no Portugal 2020, por fundo aprovado.
    fn entidades_aviso(&self, codigo: &str) -> Result<Vec<(EntidadeAviso, bool)>> {
        // CROSS JOIN fixa a ordem dos ciclos, para usar o índice por operação.
        let mut stmt = self.conn.prepare_cached(
            "SELECT e.nif,coalesce(n.nome_principal,max(e.designacao),''),
                    count(DISTINCT e.codigo_operacao),sum(coalesce(e.fundo_aprovado,0)),
                    EXISTS(SELECT 1 FROM pt2020_beneficiarios b WHERE b.nif=e.nif)
             FROM pt2030_operacoes o
             CROSS JOIN pt2030_entidades e ON e.codigo_operacao=o.codigo_operacao
             LEFT JOIN entidades n ON n.nif=e.nif
             WHERE o.aviso_codigo=?1 GROUP BY e.nif ORDER BY 4 DESC,e.nif",
        )?;
        let rows = stmt.query_map([codigo], |r| {
            Ok((
                EntidadeAviso {
                    nif: r.get(0)?,
                    nome: sanitize_cp1252_control_chars(&r.get::<_, String>(1)?),
                    operacoes: r.get::<_, i64>(2)? as u64,
                    fundo_aprovado: cents(r.get(3)?),
                },
                r.get(4)?,
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Retrato de um aviso. `None` se não tiver operações aprovadas na base.
    ///
    /// `limit` aplica-se à lista de entidades.
    pub fn aviso(&self, raw: &str, limit: usize) -> Result<Option<Aviso>> {
        let Some(code) = normalizar_aviso(raw) else {
            return Err(NifrsError::Other(
                "Indica o código do aviso, por exemplo MPr-2024-2".into(),
            ));
        };
        let _read = self.read_snapshot()?;
        let mut all = self.resumos_avisos()?;
        let Some(index) = all
            .iter()
            .position(|a| normalizar_aviso(&a.codigo).as_deref() == Some(&code))
        else {
            return Ok(None);
        };
        let summary = all.swap_remove(index);

        let (mut funds, mut scores, mut paid, mut unidentified) = (vec![], vec![], 0.0, 0);
        let (mut programs, mut activities, mut states) =
            (HashMap::new(), HashMap::new(), HashMap::new());
        let mut stmt = self.conn.prepare_cached(
            "SELECT fundo_aprovado,nota_candidatura,coalesce(fundo_pago,0),coalesce(programa,''),
                    coalesce(cae_codigo,''),coalesce(estado,''),
                    EXISTS(SELECT 1 FROM pt2030_entidades e WHERE e.codigo_operacao=o.codigo_operacao)
             FROM pt2030_operacoes o WHERE aviso_codigo=?1",
        )?;
        let mut rows = stmt.query(params![summary.codigo])?;
        while let Some(r) = rows.next()? {
            funds.extend(r.get::<_, Option<f64>>(0)?);
            scores.extend(r.get::<_, Option<f64>>(1)?);
            paid += r.get::<_, f64>(2)?;
            let division: String = r.get::<_, String>(4)?.chars().take(2).collect();
            for (counts, value) in [
                (&mut programs, r.get::<_, String>(3)?),
                (&mut activities, division),
                (&mut states, r.get::<_, String>(5)?),
            ] {
                if !value.is_empty() {
                    *counts.entry(value).or_insert(0u64) += 1;
                }
            }
            unidentified += u64::from(!r.get::<_, bool>(6)?);
        }
        drop(rows);

        let entities = self.entidades_aviso(&summary.codigo)?;
        let nifs: HashSet<_> = entities.iter().map(|(e, _)| e.nif.as_str()).collect();
        let key = chave_edicao(&summary);
        all.retain(|a| !key.1.is_empty() && chave_edicao(a) == key);
        all.sort_by_key(|a| Reverse(ordem(&a.codigo)));
        let editions = all
            .into_iter()
            .map(|aviso| {
                let others = self.entidades_aviso(&aviso.codigo)?;
                Ok(OutraEdicao {
                    entidades_comuns: others
                        .iter()
                        .filter(|(e, _)| nifs.contains(e.nif.as_str()))
                        .count() as u64,
                    aviso,
                })
            })
            .collect::<Result<_>>()?;

        Ok(Some(Aviso {
            edicao: self.edicao_pt2030()?,
            programas: contagens(programs).into_iter().map(|p| p.0).collect(),
            total_operacoes: summary.total_operacoes,
            operacoes_sem_entidade: unidentified,
            total_entidades: entities.len() as u64,
            entidades_pt2020: entities.iter().filter(|(_, before)| *before).count() as u64,
            custo_elegivel_aprovado: summary.custo_elegivel_aprovado,
            fundo_aprovado: summary.fundo_aprovado,
            fundo_executado: summary.fundo_executado,
            fundo_pago: cents(paid),
            cofinanciamento_pct: pct(summary.fundo_aprovado, summary.custo_elegivel_aprovado),
            execucao_pct: summary.execucao_pct,
            fundo_por_operacao: distribuicao(funds),
            nota: distribuicao(scores),
            atividades: contagens(activities)
                .into_iter()
                .map(|(division, count)| AtividadeAviso {
                    designacao: cae_division_label_pt(&division).into(),
                    cae_divisao: division,
                    operacoes: count,
                    operacoes_pct: round1(count as f64 / summary.total_operacoes as f64 * 100.0),
                })
                .collect(),
            estados: contagens(states)
                .into_iter()
                .map(|(estado, operacoes)| EstadoAviso { estado, operacoes })
                .collect(),
            entidades: entities.into_iter().take(limit).map(|e| e.0).collect(),
            outras_edicoes: editions,
            codigo: summary.codigo,
            designacao: summary.designacao,
        }))
    }

    /// Avisos cujo código ou designação contém todos os termos, do mais recente
    /// para o mais antigo.
    pub fn pesquisar_avisos(&self, text: &str, limit: usize) -> Result<PesquisaAvisos> {
        let terms: Vec<_> = text
            .split_whitespace()
            .map(words)
            .filter(|t| !t.is_empty())
            .collect();
        if terms.is_empty() {
            return Err(NifrsError::Other(
                "Indica o código de um aviso ou parte da designação".into(),
            ));
        }
        let _read = self.read_snapshot()?;
        let mut found = self.resumos_avisos()?;
        found.retain(|a| contem_termos(&format!("{} {}", a.codigo, a.designacao), &terms));
        found.sort_by(|a, b| {
            let year = |x: &AvisoResumo| ordem(&x.codigo).0;
            year(b)
                .cmp(&year(a))
                .then_with(|| b.fundo_aprovado.total_cmp(&a.fundo_aprovado))
                .then_with(|| a.codigo.cmp(&b.codigo))
        });
        let total = found.len() as u64;
        found.truncate(limit);
        Ok(PesquisaAvisos {
            edicao: self.edicao_pt2030()?,
            total,
            avisos: found,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    // NIF coletivos válidos, atribuídos a nomes fictícios.
    const A: &str = "500100144";
    const B: &str = "500391670";
    const C: &str = "504615947";

    fn base() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        crate::schema::init_schema(&c).unwrap();
        for nif in [A, B, C] {
            c.execute(
                "INSERT INTO entidades(nif,kind,nome_principal) VALUES(?1,'pessoa_coletiva','E'||?1)",
                [nif],
            )
            .unwrap();
        }
        c
    }

    /// Fundo, nota, CAE e beneficiários, cada um com a sua parte do fundo.
    fn operacao(
        c: &Connection,
        id: &str,
        (aviso, designacao): (&str, &str),
        fundo: f64,
        nota: Option<f64>,
        cae: &str,
        entidades: &[(&str, f64)],
    ) {
        c.execute(
            "INSERT INTO pt2030_operacoes(codigo_operacao,nome,programa,estado,aviso_codigo,
                aviso_designacao,custo_elegivel_aprovado,fundo_aprovado,fundo_executado,fundo_pago,
                nota_candidatura,cae_codigo)
             VALUES(?1,'Projeto de Fulano','P','Aprovada',?2,?3,?4,?5,?6,?6,?7,?8)",
            params![
                id,
                aviso,
                designacao,
                fundo * 2.0,
                fundo,
                fundo / 4.0,
                nota,
                cae
            ],
        )
        .unwrap();
        for (nif, share) in entidades {
            c.execute(
                "INSERT INTO pt2030_entidades(codigo_operacao,nif,fundo_aprovado) VALUES(?1,?2,?3)",
                params![id, nif, share],
            )
            .unwrap();
        }
    }

    fn open(c: Connection) -> Database {
        Database::from_connection(c, ":memory:".into()).unwrap()
    }

    #[test]
    fn portrait_counts_consortia_once_and_flags_missing_beneficiaries() {
        let c = base();
        let call = ("MPr-2024-2", "SICE – Inovação Produtiva – Baixa Densidade");
        operacao(
            &c,
            "1",
            call,
            100.0,
            Some(3.0),
            "25120",
            &[(A, 60.0), (B, 40.0)],
        );
        operacao(&c, "2", call, 300.0, Some(4.0), "25620", &[(A, 300.0)]);
        operacao(&c, "3", call, 800.0, None, "31010", &[]);
        let before = (
            "MPr-2023-2",
            "SICE - Inovação Produtiva -- Baixa  densidade",
        );
        operacao(
            &c,
            "4",
            before,
            50.0,
            None,
            "25120",
            &[(B, 25.0), (C, 25.0)],
        );
        // A mesma designação noutro programa não é outra edição.
        operacao(
            &c,
            "5",
            ("NORTE2030-2024-2", call.1),
            50.0,
            None,
            "25120",
            &[(A, 50.0)],
        );
        c.execute(
            "INSERT INTO pt2020_beneficiarios(codigo_operacao,nif) VALUES('x',?1)",
            [A],
        )
        .unwrap();
        c.execute(
            "INSERT INTO fontes_sync(fonte,entidade_oficial,dataset_slug,resource_title,resource_url,
                license,last_modified,sha256,rows_total,rows_kept,rows_filtered_rgpd,orphans,synced_at)
             VALUES('pt2030_operacoes','','','','','','2026-12-15T14:43:06+00:00','',0,0,0,0,'')",
            [],
        )
        .unwrap();
        let db = open(c);

        let report = db.aviso(" mpr-2024-02 ", 1).unwrap().unwrap();
        assert_eq!(
            (report.codigo.as_str(), report.edicao.as_deref()),
            ("MPr-2024-2", Some("2026-12-15"))
        );
        assert_eq!(
            (report.total_operacoes, report.operacoes_sem_entidade),
            (3, 1)
        );
        assert_eq!((report.total_entidades, report.entidades_pt2020), (2, 1));
        assert_eq!(
            (report.fundo_aprovado, report.custo_elegivel_aprovado),
            (1200.0, 2400.0)
        );
        assert_eq!(
            (report.cofinanciamento_pct, report.execucao_pct),
            (Some(50.0), Some(25.0))
        );
        let funds = report.fundo_por_operacao.unwrap();
        assert_eq!(
            (funds.operacoes, funds.minimo, funds.mediana, funds.maximo),
            (3, 100.0, 300.0, 800.0)
        );
        let scores = report.nota.unwrap();
        assert_eq!((scores.operacoes, scores.mediana), (2, 3.5));
        let activity = &report.atividades[0];
        assert_eq!(
            (
                activity.cae_divisao.as_str(),
                activity.operacoes,
                activity.operacoes_pct
            ),
            ("25", 2, 66.7)
        );
        // O limite não altera os totais. A entidade soma as suas partes.
        assert_eq!(report.entidades.len(), 1);
        let first = &report.entidades[0];
        assert_eq!(
            (first.nif.as_str(), first.operacoes, first.fundo_aprovado),
            (A, 2, 360.0)
        );
        assert_eq!(report.outras_edicoes.len(), 1);
        let edition = &report.outras_edicoes[0];
        assert_eq!(
            (edition.aviso.codigo.as_str(), edition.entidades_comuns),
            ("MPr-2023-2", 1)
        );
    }

    #[test]
    fn operation_names_never_reach_the_output() {
        // Nas operações sem NIF, o nome do projeto pode identificar uma pessoa.
        let c = base();
        operacao(
            &c,
            "OP-1",
            ("MAR2030-2026-7", "Pesca"),
            10.0,
            None,
            "03111",
            &[],
        );
        let db = open(c);
        let report = db.aviso("MAR2030-2026-7", 10).unwrap().unwrap();
        assert_eq!(report.operacoes_sem_entidade, 1);
        let text = serde_json::to_string(&report).unwrap();
        assert!(!text.contains("Fulano") && !text.contains("OP-1"), "{text}");
    }

    #[test]
    fn search_matches_word_starts_and_lists_recent_calls_first() {
        let c = base();
        for (i, call) in [
            (
                "MPr-2023-7",
                "SIID - I&D Empresarial - Operações em Copromoção",
            ),
            ("MPr-2025-9", "SICE – Inovação Produtiva"),
            ("MPr-2024-2", "SICE – Inovação Produtiva"),
            ("ALT2030-2025-3", "Inovação social e idosos"),
        ]
        .into_iter()
        .enumerate()
        {
            operacao(
                &c,
                &i.to_string(),
                call,
                10.0 + i as f64,
                None,
                "62010",
                &[],
            );
        }
        let db = open(c);
        let codes = |text: &str, limit| {
            let found = db.pesquisar_avisos(text, limit).unwrap();
            let list: Vec<_> = found.avisos.into_iter().map(|a| a.codigo).collect();
            (found.total, list.join(" "))
        };
        assert_eq!(
            codes("INOVACAO prod", 9),
            (2, "MPr-2025-9 MPr-2024-2".into())
        );
        assert_eq!(
            codes("inovação", 2),
            (3, "ALT2030-2025-3 MPr-2025-9".into())
        );
        // «i d» não pode encontrar «idosos» nem palavras soltas.
        assert_eq!(codes("I&D", 9), (1, "MPr-2023-7".into()));
        assert_eq!(codes("mpr-2024", 9), (1, "MPr-2024-2".into()));
        assert_eq!(codes("produtiva social", 9), (0, String::new()));
        assert!(db.pesquisar_avisos(" – ", 9).is_err());
    }

    #[test]
    fn codes_are_recognised_despite_case_dashes_and_zeros() {
        for (raw, expected) in [
            ("MPr-2024-2", Some("MPR-2024-2")),
            (" pacs–2025–04", Some("PACS-2025-4")),
            ("COMPETE2030-2023-10", Some("COMPETE2030-2023-10")),
            ("mpr-2026-02A", Some("MPR-2026-2A")),
            ("MPr-2026-2ab", None),
            ("MPr-2026-2é", None),
            ("MPr-2024", None),
            ("MPr-24-2", None),
            ("MPr-2024-2-1", None),
            ("MPr-2024-x", None),
            ("-2024-2", None),
            ("Inovação-2024-2", None),
            ("inovação produtiva", None),
        ] {
            assert_eq!(normalizar_aviso(raw).as_deref(), expected, "{raw}");
        }
        // Um código com zeros na base continua a ser encontrado.
        let c = base();
        operacao(&c, "1", ("PACS-2025-04", "X"), 1.0, None, "", &[]);
        let db = open(c);
        let report = db.aviso("PACS-2025-4", 5).unwrap().unwrap();
        assert_eq!(report.codigo, "PACS-2025-04");
        assert!(report.atividades.is_empty() && report.nota.is_none());
        assert!(db.aviso("PACS-2025-5", 5).unwrap().is_none());
        assert!(db.aviso("PACS", 5).is_err());
        assert!(ordem("MPr-2026-10") > ordem("MPr-2026-2a"));
        assert!(ordem("MPr-2026-2a") > ordem("MPr-2025-30"));
    }

    #[test]
    fn missing_data_is_an_error_and_not_an_absent_call() {
        let db = open(base());
        for text in [
            db.aviso("MPr-2024-2", 5).unwrap_err().to_string(),
            db.pesquisar_avisos("x", 5).unwrap_err().to_string(),
        ] {
            assert!(text.contains("não inclui"), "{text}");
        }
        let c = base();
        c.execute_batch("ALTER TABLE pt2030_operacoes DROP COLUMN cofinanciamento_pct")
            .unwrap();
        let text = open(c).aviso("MPr-2024-2", 5).unwrap_err().to_string();
        assert!(text.contains("nifrs update"), "{text}");
    }
}
