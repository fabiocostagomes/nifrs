//! Retrato dos avisos do Portugal 2030 e do PRR, a partir das operações aprovadas.
//!
//! As fontes não incluem candidaturas recusadas nem avisos sem aprovações. As
//! operações sem uma entidade identificada contam para os totais, mas não são
//! associadas a ninguém.
//!
//! O PRR não tem uma coluna com o aviso. O código de cada projeto começa pelo
//! do aviso, como em `01/C05-i14.01/2025.P123`, e o nome é o do investimento.
use rusqlite::OptionalExtension;
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use super::market::{cents, quantile};
use super::{Database, cae_division_label_pt, round1};
use crate::error::{NifrsError, Result};
use crate::ingest::bpstat::normalize_cae5;
use crate::nif::sanitize_cp1252_control_chars;
use crate::texto::words;

/// Palavras que mudam entre edições do mesmo apoio sem lhe mudar o sentido.
const LIGACOES: &[&str] = &[
    "a", "as", "com", "da", "das", "de", "do", "dos", "e", "em", "na", "nas", "no", "nos", "o",
    "os", "para", "por",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum FonteAviso {
    Pt2030,
    Prr,
}

impl FonteAviso {
    pub fn nome(self) -> &'static str {
        match self {
            Self::Pt2030 => "Portugal 2030",
            Self::Prr => "PRR",
        }
    }

    /// Fonte de um código já reconhecido por [`normalizar_aviso`].
    pub fn do_codigo(code: &str) -> Self {
        if code.contains('/') {
            Self::Prr
        } else {
            Self::Pt2030
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct AvisoResumo {
    pub fonte: FonteAviso,
    pub codigo: String,
    /// Designação do aviso. No PRR é a do investimento, a única publicada.
    pub designacao: String,
    pub total_operacoes: u64,
    pub fundo_aprovado: f64,
    /// Mediana do fundo aprovado por operação.
    pub fundo_mediano: Option<f64>,
    pub fundo_pago: f64,
    /// Parte do fundo aprovado já paga.
    pub pago_pct: Option<f64>,
}

/// Data em que cada edição dos dados foi publicada.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct EdicoesAvisos {
    pub pt2030: Option<String>,
    pub prr: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct PesquisaAvisos {
    pub edicoes: EdicoesAvisos,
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
pub struct AvisoRelacionado {
    pub aviso: AvisoResumo,
    /// Entidades aprovadas nos dois avisos.
    pub entidades_comuns: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Aviso {
    pub fonte: FonteAviso,
    pub codigo: String,
    /// Designação do aviso. No PRR é a do investimento, a única publicada.
    pub designacao: String,
    /// Data em que a edição dos dados foi publicada.
    pub edicao: Option<String>,
    pub programas: Vec<String>,
    pub total_operacoes: u64,
    /// Operações sem nenhum beneficiário identificado como entidade.
    pub operacoes_sem_entidade: u64,
    /// Beneficiários com NIF. No PRR contam apenas os beneficiários finais.
    pub total_entidades: u64,
    /// Entidades que também constam do Portugal 2020 ou do MAR 2020.
    pub entidades_pt2020: u64,
    /// O PRR não publica este valor.
    pub custo_elegivel_aprovado: Option<f64>,
    pub fundo_aprovado: f64,
    /// O PRR não publica este valor.
    pub fundo_executado: Option<f64>,
    pub fundo_pago: f64,
    /// Fundo aprovado em relação ao custo elegível.
    pub cofinanciamento_pct: Option<f64>,
    /// Parte do fundo aprovado já executada.
    pub execucao_pct: Option<f64>,
    /// Parte do fundo aprovado já paga.
    pub pago_pct: Option<f64>,
    pub fundo_por_operacao: Option<DistribuicaoAviso>,
    /// Notas das candidaturas aprovadas, na escala de cada aviso. Nem todos as publicam.
    pub nota: Option<DistribuicaoAviso>,
    /// CAE das operações, que pode diferir do das entidades. No PRR é o das entidades.
    pub atividades: Vec<AtividadeAviso>,
    /// Vazio no PRR, que não publica o estado dos projetos.
    pub estados: Vec<EstadoAviso>,
    pub entidades: Vec<EntidadeAviso>,
    /// Avisos do mesmo programa com a mesma designação ou do mesmo investimento do PRR.
    pub avisos_relacionados: Vec<AvisoRelacionado>,
}

/// Separa `2a` em `2` e `a`. A letra distingue avisos com o mesmo número.
fn numero_e_letra(number: &str) -> (&str, &str) {
    let digits = number.bytes().take_while(u8::is_ascii_digit).count();
    number.split_at(digits)
}

/// O próprio zero mantém-se, para que um código normalizado continue válido.
fn sem_zeros(digits: &str) -> &str {
    let rest = digits.trim_start_matches('0');
    if rest.is_empty() && !digits.is_empty() {
        "0"
    } else {
        rest
    }
}

fn e_ano(text: &str) -> bool {
    text.len() == 4 && text.bytes().all(|b| b.is_ascii_digit())
}

/// Reconhece um código como `MPr-2024-2`, `MPr-2026-2a` ou `01/C05-i14.01/2025`.
///
/// Ignora as maiúsculas e os zeros à esquerda do número, que variam entre os
/// documentos oficiais e a base.
pub fn normalizar_aviso(raw: &str) -> Option<String> {
    let raw = raw.trim().replace(['‐', '‑', '–', '—'], "-");
    if raw.contains('/') {
        return normalizar_prr(&raw);
    }
    let mut parts = raw.split('-').map(str::trim);
    let (program, year, number) = (parts.next()?, parts.next()?, parts.next()?);
    let (digits, letter) = numero_e_letra(number);
    if parts.next().is_some()
        || program.is_empty()
        || !program.bytes().all(|b| b.is_ascii_alphanumeric())
        || !e_ano(year)
        || digits.is_empty()
        || letter.len() > 1
        || !letter.bytes().all(|b| b.is_ascii_alphabetic())
    {
        return None;
    }
    let digits = sem_zeros(digits);
    Some(format!("{program}-{year}-{digits}{letter}").to_ascii_uppercase())
}

/// Aceita o «Aviso N.º» que os documentos oficiais põem antes do número e a
/// subdivisão do investimento escrita com hífen, como em `C05-i14-01`.
fn normalizar_prr(raw: &str) -> Option<String> {
    let code = &raw[raw.find(|c: char| c.is_ascii_digit())?..];
    let mut parts = code.split('/').map(str::trim);
    let (number, investment, year) = (parts.next()?, parts.next()?, parts.next()?);
    let investment = chave_investimento(investment);
    let component = investment
        .strip_prefix('C')?
        .split_once("-I")
        .is_some_and(|(c, i)| !numero_e_letra(c).0.is_empty() && !numero_e_letra(i).0.is_empty());
    if parts.next().is_some()
        || !component
        || !investment
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || !number.bytes().all(|b| b.is_ascii_digit())
        || !e_ano(year)
    {
        return None;
    }
    let number = sem_zeros(number);
    Some(format!("{number}/{investment}/{year}"))
}

/// Aviso no início do código de um projeto do PRR. Os investimentos
/// contratados diretamente, como `C05-i16`, não passaram por um aviso.
pub(super) fn aviso_do_projeto(project: &str) -> Option<&str> {
    let mut parts = project.splitn(3, '/');
    let (number, investment, rest) = (parts.next()?, parts.next()?, parts.next()?);
    let (year, _) = rest.split_once('.')?;
    e_ano(year).then(|| &project[..number.len() + investment.len() + year.len() + 2])
}

/// `C05-i14.01` e `c05-i14-01` são o mesmo investimento.
fn chave_investimento(investment: &str) -> String {
    investment.trim().to_ascii_uppercase().replace('.', "-")
}

/// Investimento de um aviso do PRR.
fn investimento(codigo: &str) -> String {
    chave_investimento(codigo.split('/').nth(1).unwrap_or_default())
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

/// Corrige os caracteres de controlo e junta as designações com várias linhas.
fn limpar(text: &str) -> String {
    let text = sanitize_cp1252_control_chars(text);
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// O que dois avisos relacionados têm em comum. No Portugal 2030, o programa e
/// a designação sem pontuação nem palavras de ligação. No PRR, o investimento.
fn chave_relacao(aviso: &AvisoResumo) -> (String, String) {
    if aviso.fonte == FonteAviso::Prr {
        return (String::new(), investimento(&aviso.codigo));
    }
    let program = aviso.codigo.split('-').next().unwrap_or_default();
    let text = words(&aviso.designacao);
    let kept: Vec<_> = text.split(' ').filter(|w| !LIGACOES.contains(w)).collect();
    (program.to_ascii_uppercase(), kept.join(" "))
}

/// Ano e número do aviso, para ordenar os mais recentes primeiro.
fn ordem(codigo: &str) -> (u32, u32) {
    let int = |p: Option<&str>| {
        p.and_then(|p| numero_e_letra(p).0.parse().ok())
            .unwrap_or_default()
    };
    if FonteAviso::do_codigo(codigo) == FonteAviso::Prr {
        let mut parts = codigo.split('/');
        let number = int(parts.next());
        return (int(parts.nth(1)), number);
    }
    let mut parts = codigo.split('-').skip(1);
    (int(parts.next()), int(parts.next()))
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

#[derive(Default)]
struct Soma {
    designacao: String,
    operacoes: u64,
    fundos: Vec<f64>,
    pago: f64,
}

impl Soma {
    fn juntar(&mut self, other: Self) {
        if self.designacao.is_empty() {
            self.designacao = other.designacao;
        }
        self.operacoes += other.operacoes;
        self.fundos.extend(other.fundos);
        self.pago += other.pago;
    }

    fn resumo(mut self, fonte: FonteAviso, codigo: String) -> AvisoResumo {
        self.fundos.sort_by(f64::total_cmp);
        let approved: f64 = self.fundos.iter().sum();
        AvisoResumo {
            fonte,
            codigo,
            designacao: self.designacao,
            total_operacoes: self.operacoes,
            fundo_aprovado: cents(approved),
            fundo_mediano: quantile(&self.fundos, 0.5).map(cents),
            fundo_pago: cents(self.pago),
            pago_pct: pct(self.pago, approved),
        }
    }
}

/// Um aviso e todas as formas em que a fonte escreve o seu código. Se
/// `PACS-2025-04` e `PACS-2025-4` existirem na base, contam como um só.
struct AvisoBase {
    /// Código normalizado, que identifica o aviso.
    chave: String,
    resumo: AvisoResumo,
    /// Códigos publicados, em JSON, para as consultas de detalhe.
    codigos: String,
}

/// Valores das operações de um só aviso.
#[derive(Default)]
struct Operacoes {
    fundos: Vec<f64>,
    notas: Vec<f64>,
    custo: Option<f64>,
    executado: Option<f64>,
    sem_entidade: u64,
    programas: HashMap<String, u64>,
    atividades: HashMap<String, u64>,
    estados: HashMap<String, u64>,
}

impl Database {
    /// Data de publicação dos dados de uma fonte.
    pub fn edicao_avisos(&self, fonte: FonteAviso) -> Result<Option<String>> {
        let key = match fonte {
            FonteAviso::Pt2030 => "pt2030_operacoes",
            FonteAviso::Prr => "prr_projetos",
        };
        let date: Option<Option<String>> = self
            .conn
            .prepare_cached("SELECT last_modified FROM fontes_sync WHERE fonte=?1")?
            .query_row([key], |r| r.get(0))
            .optional()?;
        Ok(date
            .flatten()
            .and_then(|d| d.get(..10).map(str::to_owned))
            .filter(|d| d.as_bytes()[4] == b'-'))
    }

    /// Totais de todos os avisos de uma fonte, numa só leitura da tabela.
    fn resumos_avisos(&self, fonte: FonteAviso) -> Result<Vec<AvisoBase>> {
        // As bases anteriores ao esquema v4 não têm a designação nem a nota.
        if !self.caps.has_pt2030_cofin || !self.caps.has_prr_nota {
            return Err(NifrsError::Other(
                "A base instalada é antiga e não descreve os avisos. Corre `nifrs update`.".into(),
            ));
        }
        let mut stmt = self.conn.prepare_cached(match fonte {
            FonteAviso::Pt2030 => {
                "SELECT aviso_codigo,fundo_aprovado,coalesce(fundo_pago,0),coalesce(aviso_designacao,'')
                 FROM pt2030_operacoes WHERE aviso_codigo<>''"
            }
            FonteAviso::Prr => {
                "SELECT cd_projeto,valor_aprovado,coalesce(valor_pago,0),'' FROM prr_projetos"
            }
        })?;
        let mut rows = stmt.query([])?;
        let mut sums = HashMap::<String, Soma>::new();
        while let Some(r) = rows.next()? {
            let mut code = r.get_ref(0)?.as_str().map_err(rusqlite::Error::from)?;
            if fonte == FonteAviso::Prr {
                let Some(call) = aviso_do_projeto(code) else {
                    continue;
                };
                code = call;
            }
            if !sums.contains_key(code) {
                sums.insert(code.to_owned(), Soma::default());
            }
            let sum = sums.get_mut(code).expect("inserido acima");
            if sum.designacao.is_empty() {
                let name = r.get_ref(3)?.as_str().map_err(rusqlite::Error::from)?;
                sum.designacao = limpar(name);
            }
            sum.operacoes += 1;
            sum.fundos.extend(r.get::<_, Option<f64>>(1)?);
            sum.pago += r.get::<_, f64>(2)?;
        }
        if fonte == FonteAviso::Prr {
            let mut stmt = self.conn.prepare_cached(
                "SELECT cd_contrato,ds_contrato FROM prr_contratualizacao
                 WHERE cd_contrato<>'' AND ds_contrato<>'' ORDER BY ds_contrato",
            )?;
            let names = stmt
                .query_map([], |r| {
                    Ok((chave_investimento(&r.get::<_, String>(0)?), r.get(1)?))
                })?
                .collect::<rusqlite::Result<HashMap<String, String>>>()?;
            for (code, sum) in &mut sums {
                if let Some(name) = names.get(&investimento(code)) {
                    sum.designacao = limpar(name);
                }
            }
        }

        // A forma com mais operações representa o aviso.
        let mut published: Vec<_> = sums.into_iter().collect();
        published.sort_by(|a, b| {
            b.1.operacoes
                .cmp(&a.1.operacoes)
                .then_with(|| a.0.cmp(&b.0))
        });
        let mut calls = HashMap::<String, (Vec<String>, Soma)>::new();
        for (code, sum) in published {
            let key = normalizar_aviso(&code).unwrap_or_else(|| code.clone());
            let (codes, total) = calls.entry(key).or_default();
            codes.push(code);
            total.juntar(sum);
        }
        calls
            .into_iter()
            .map(|(chave, (codes, sum))| {
                Ok(AvisoBase {
                    chave,
                    codigos: serde_json::to_string(&codes)?,
                    resumo: sum.resumo(fonte, codes.into_iter().next().unwrap_or_default()),
                })
            })
            .collect()
    }

    /// Entidades por fundo aprovado e se já constavam do Portugal 2020.
    fn entidades_aviso(&self, aviso: &AvisoBase) -> Result<Vec<(EntidadeAviso, bool)>> {
        let mut stmt = self.conn.prepare_cached(match aviso.resumo.fonte {
            // CROSS JOIN fixa a ordem dos ciclos, para usar o índice por operação.
            FonteAviso::Pt2030 => {
                "SELECT e.nif,coalesce(n.nome_principal,max(e.designacao),''),
                        count(DISTINCT e.codigo_operacao),sum(coalesce(e.fundo_aprovado,0)),
                        EXISTS(SELECT 1 FROM pt2020_beneficiarios b WHERE b.nif=e.nif)
                 FROM pt2030_operacoes o
                 CROSS JOIN pt2030_entidades e ON e.codigo_operacao=o.codigo_operacao
                 LEFT JOIN entidades n ON n.nif=e.nif
                 WHERE o.aviso_codigo IN (SELECT value FROM json_each(?1))
                 GROUP BY e.nif ORDER BY 4 DESC,e.nif"
            }
            // O intermediário gere o aviso e consta de todos os projetos. O
            // intervalo abrange os códigos que começam pelo aviso e um ponto. A
            // importação aceita entidades sem projeto, que não contam aqui. O
            // sinal + mantém a leitura no índice por projeto.
            FonteAviso::Prr => {
                "SELECT e.nif,coalesce(n.nome_principal,max(e.ds_entidade),''),
                        count(DISTINCT e.cd_projeto),sum(coalesce(e.valor_contratado,0)),
                        EXISTS(SELECT 1 FROM pt2020_beneficiarios b WHERE b.nif=e.nif)
                 FROM json_each(?1) c
                 CROSS JOIN prr_projetos p
                    ON p.cd_projeto>=c.value||'.' AND p.cd_projeto<c.value||'/'
                 CROSS JOIN prr_entidades e
                    ON e.cd_projeto=p.cd_projeto AND +e.papel_entidade='Beneficiário Final'
                 LEFT JOIN entidades n ON n.nif=e.nif
                 GROUP BY e.nif ORDER BY 4 DESC,e.nif"
            }
        })?;
        let rows = stmt.query_map([&aviso.codigos], |r| {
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

    fn operacoes_pt2030(&self, codigos: &str) -> Result<Operacoes> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT fundo_aprovado,nota_candidatura,coalesce(custo_elegivel_aprovado,0),
                    coalesce(fundo_executado,0),coalesce(programa,''),coalesce(cae_codigo,''),
                    coalesce(estado,''),
                    EXISTS(SELECT 1 FROM pt2030_entidades e WHERE e.codigo_operacao=o.codigo_operacao)
             FROM pt2030_operacoes o
             WHERE aviso_codigo IN (SELECT value FROM json_each(?1))",
        )?;
        let mut rows = stmt.query([codigos])?;
        let mut out = Operacoes::default();
        let (mut cost, mut executed) = (0.0, 0.0);
        while let Some(r) = rows.next()? {
            out.fundos.extend(r.get::<_, Option<f64>>(0)?);
            out.notas.extend(r.get::<_, Option<f64>>(1)?);
            cost += r.get::<_, f64>(2)?;
            executed += r.get::<_, f64>(3)?;
            let division: String = r.get::<_, String>(5)?.chars().take(2).collect();
            for (counts, value) in [
                (&mut out.programas, r.get::<_, String>(4)?),
                (&mut out.atividades, division),
                (&mut out.estados, r.get::<_, String>(6)?),
            ] {
                if !value.is_empty() {
                    *counts.entry(value).or_insert(0) += 1;
                }
            }
            out.sem_entidade += u64::from(!r.get::<_, bool>(7)?);
        }
        (out.custo, out.executado) = (Some(cents(cost)), Some(cents(executed)));
        Ok(out)
    }

    fn operacoes_prr(&self, codigos: &str) -> Result<Operacoes> {
        let mut out = Operacoes::default();
        let mut stmt = self.conn.prepare_cached(
            "SELECT p.valor_aprovado,p.nota_final_candidatura FROM json_each(?1) c
             CROSS JOIN prr_projetos p
                ON p.cd_projeto>=c.value||'.' AND p.cd_projeto<c.value||'/'",
        )?;
        let mut rows = stmt.query([codigos])?;
        let mut total = 0;
        while let Some(r) = rows.next()? {
            out.fundos.extend(r.get::<_, Option<f64>>(0)?);
            out.notas.extend(r.get::<_, Option<f64>>(1)?);
            total += 1;
        }
        // Um projeto com várias entidades conta uma vez em cada atividade.
        let mut stmt = self.conn.prepare_cached(
            "SELECT p.cd_projeto,coalesce(e.cae,'') FROM json_each(?1) c
             CROSS JOIN prr_projetos p
                ON p.cd_projeto>=c.value||'.' AND p.cd_projeto<c.value||'/'
             CROSS JOIN prr_entidades e
                ON e.cd_projeto=p.cd_projeto AND +e.papel_entidade='Beneficiário Final'",
        )?;
        let mut rows = stmt.query([codigos])?;
        let (mut identified, mut seen) = (HashSet::<String>::new(), HashSet::new());
        while let Some(r) = rows.next()? {
            let project: String = r.get(0)?;
            // A fonte omite o zero inicial, como em 2100 em vez de 02100.
            if let Some(cae) = normalize_cae5(&r.get::<_, String>(1)?) {
                let division = cae[..2].to_owned();
                if seen.insert((project.clone(), division.clone())) {
                    *out.atividades.entry(division).or_insert(0) += 1;
                }
            }
            identified.insert(project);
        }
        out.sem_entidade = total - identified.len() as u64;
        out.programas
            .insert("Plano de Recuperação e Resiliência".into(), total);
        Ok(out)
    }

    /// Retrato de um aviso. `None` se não tiver operações aprovadas na base.
    ///
    /// `limit` aplica-se à lista de entidades.
    pub fn aviso(&self, raw: &str, limit: usize) -> Result<Option<Aviso>> {
        let Some(code) = normalizar_aviso(raw) else {
            return Err(NifrsError::Other(
                "Indica o código do aviso, por exemplo MPr-2024-2 ou 01/C05-i14.01/2025".into(),
            ));
        };
        let fonte = FonteAviso::do_codigo(&code);
        let _read = self.read_snapshot()?;
        let mut all = self.resumos_avisos(fonte)?;
        if all.is_empty() {
            return Err(NifrsError::Other(format!(
                "A base instalada não inclui os avisos do {}.",
                fonte.nome()
            )));
        }
        let Some(index) = all.iter().position(|a| a.chave == code) else {
            return Ok(None);
        };
        let call = all.swap_remove(index);
        let operations = match fonte {
            FonteAviso::Pt2030 => self.operacoes_pt2030(&call.codigos)?,
            FonteAviso::Prr => self.operacoes_prr(&call.codigos)?,
        };

        let entities = self.entidades_aviso(&call)?;
        let summary = call.resumo;
        let nifs: HashSet<_> = entities.iter().map(|(e, _)| e.nif.as_str()).collect();
        let key = chave_relacao(&summary);
        all.retain(|a| !key.1.is_empty() && chave_relacao(&a.resumo) == key);
        all.sort_by_key(|a| Reverse(ordem(&a.resumo.codigo)));
        let related = all
            .into_iter()
            .map(|call| {
                let others = self.entidades_aviso(&call)?;
                Ok(AvisoRelacionado {
                    entidades_comuns: others
                        .iter()
                        .filter(|(e, _)| nifs.contains(e.nif.as_str()))
                        .count() as u64,
                    aviso: call.resumo,
                })
            })
            .collect::<Result<_>>()?;

        Ok(Some(Aviso {
            fonte,
            edicao: self.edicao_avisos(fonte)?,
            programas: contagens(operations.programas)
                .into_iter()
                .map(|p| p.0)
                .collect(),
            total_operacoes: summary.total_operacoes,
            operacoes_sem_entidade: operations.sem_entidade,
            total_entidades: entities.len() as u64,
            entidades_pt2020: entities.iter().filter(|(_, before)| *before).count() as u64,
            custo_elegivel_aprovado: operations.custo,
            fundo_aprovado: summary.fundo_aprovado,
            fundo_executado: operations.executado,
            fundo_pago: summary.fundo_pago,
            cofinanciamento_pct: operations
                .custo
                .and_then(|cost| pct(summary.fundo_aprovado, cost)),
            execucao_pct: operations
                .executado
                .and_then(|executed| pct(executed, summary.fundo_aprovado)),
            pago_pct: summary.pago_pct,
            fundo_por_operacao: distribuicao(operations.fundos),
            nota: distribuicao(operations.notas),
            atividades: contagens(operations.atividades)
                .into_iter()
                .map(|(division, count)| AtividadeAviso {
                    designacao: cae_division_label_pt(&division).into(),
                    cae_divisao: division,
                    operacoes: count,
                    operacoes_pct: round1(count as f64 / summary.total_operacoes as f64 * 100.0),
                })
                .collect(),
            estados: contagens(operations.estados)
                .into_iter()
                .map(|(estado, operacoes)| EstadoAviso { estado, operacoes })
                .collect(),
            entidades: entities.into_iter().take(limit).map(|e| e.0).collect(),
            avisos_relacionados: related,
            codigo: summary.codigo,
            designacao: summary.designacao,
        }))
    }

    /// Avisos em que a fonte, o código e a designação contêm todos os termos,
    /// do mais recente para o mais antigo. Um código completo encontra apenas o
    /// seu aviso. Sem texto, devolve todos.
    pub fn pesquisar_avisos(&self, text: Option<&str>, limit: usize) -> Result<PesquisaAvisos> {
        let code = text.and_then(normalizar_aviso);
        let terms: Vec<_> = text
            .unwrap_or_default()
            .split_whitespace()
            .map(words)
            .filter(|t| !t.is_empty())
            .collect();
        if text.is_some() && terms.is_empty() {
            return Err(NifrsError::Other(
                "Indica o código de um aviso ou parte da designação".into(),
            ));
        }
        let _read = self.read_snapshot()?;
        let mut found = self.resumos_avisos(FonteAviso::Pt2030)?;
        found.extend(self.resumos_avisos(FonteAviso::Prr)?);
        if found.is_empty() {
            return Err(NifrsError::Other(
                "A base instalada não inclui os avisos do Portugal 2030 nem do PRR.".into(),
            ));
        }
        found.retain(|a| match &code {
            Some(code) => a.chave == *code,
            None => {
                let call = &a.resumo;
                let text = format!("{} {} {}", call.fonte.nome(), call.codigo, call.designacao);
                contem_termos(&text, &terms)
            }
        });
        let mut found: Vec<_> = found.into_iter().map(|a| a.resumo).collect();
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
            edicoes: EdicoesAvisos {
                pt2030: self.edicao_avisos(FonteAviso::Pt2030)?,
                prr: self.edicao_avisos(FonteAviso::Prr)?,
            },
            total,
            avisos: found,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::{Connection, params};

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
            (1200.0, Some(2400.0))
        );
        assert_eq!(
            (report.cofinanciamento_pct, report.execucao_pct),
            (Some(50.0), Some(25.0))
        );
        assert_eq!((report.fundo_pago, report.pago_pct), (300.0, Some(25.0)));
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
        assert_eq!(report.avisos_relacionados.len(), 1);
        let edition = &report.avisos_relacionados[0];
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
    fn equivalent_codes_are_a_single_call() {
        let c = base();
        operacao(&c, "1", ("PACS-2025-04", "X"), 1.0, None, "25", &[(A, 1.0)]);
        operacao(&c, "2", ("PACS-2025-4", "X"), 2.0, None, "25", &[(A, 2.0)]);
        operacao(&c, "3", ("pacs-2025-4", "X"), 4.0, None, "25", &[(B, 4.0)]);
        operacao(&c, "4", ("PACS-2025-4", "X"), 8.0, None, "25", &[]);
        projeto(&c, "01/C05-i14.01/2025.P1", 10.0, None, &[(A, 10.0, "0")]);
        projeto(&c, "1/c05-I14-01/2025.P2", 20.0, None, &[(A, 20.0, "0")]);
        projeto(&c, "1/c05-I14-01/2025.P3", 30.0, None, &[(B, 30.0, "0")]);
        c.execute(
            "INSERT INTO prr_contratualizacao(cd_contrato,ds_contrato,nif)
             VALUES('C05-i14.01','Inovação',?1)",
            [C],
        )
        .unwrap();
        let db = open(c);
        for raw in ["PACS-2025-4", "pacs-2025-04"] {
            let report = db.aviso(raw, 9).unwrap().unwrap();
            // A forma mais comum representa o aviso.
            assert_eq!(report.codigo, "PACS-2025-4");
            assert_eq!(
                (report.total_operacoes, report.operacoes_sem_entidade),
                (4, 1)
            );
            assert_eq!(
                (report.fundo_aprovado, report.custo_elegivel_aprovado),
                (15.0, Some(30.0))
            );
            let entities: Vec<_> = report
                .entidades
                .iter()
                .map(|e| (e.nif.as_str(), e.operacoes, e.fundo_aprovado))
                .collect();
            assert_eq!(entities, [(B, 1, 4.0), (A, 2, 3.0)]);
            // Uma variante não é um aviso relacionado.
            assert!(report.avisos_relacionados.is_empty());
        }
        let report = db.aviso("01/C05-i14.01/2025", 9).unwrap().unwrap();
        assert_eq!(
            (report.codigo.as_str(), report.designacao.as_str()),
            ("1/c05-I14-01/2025", "Inovação")
        );
        assert_eq!((report.total_operacoes, report.fundo_aprovado), (3, 60.0));
        assert_eq!((report.total_entidades, report.entidades.len()), (2, 2));
        assert!(report.avisos_relacionados.is_empty());
        assert_eq!(db.pesquisar_avisos(Some("2025"), 9).unwrap().total, 2);
    }

    #[test]
    fn prr_entities_without_a_project_are_ignored() {
        // A importação conserva estas entidades e só regista quantas são.
        let c = base();
        projeto(&c, "01/C05-i14/2025.P1", 10.0, None, &[(A, 10.0, "25620")]);
        for project in ["01/C05-i14/2025.P2", "01/C05-i14/2025.P3"] {
            c.execute(
                "INSERT INTO prr_entidades(cd_projeto,nif,papel_entidade,valor_contratado,cae)
                 VALUES(?1,?2,'Beneficiário Final',99.0,'10110')",
                [project, B],
            )
            .unwrap();
        }
        let report = open(c).aviso("01/C05-i14/2025", 9).unwrap().unwrap();
        assert_eq!(
            (report.total_operacoes, report.operacoes_sem_entidade),
            (1, 0)
        );
        assert_eq!(report.total_entidades, 1);
        assert_eq!(report.entidades[0].nif, A);
        assert_eq!(report.atividades.len(), 1);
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
            let found = db.pesquisar_avisos(Some(text), limit).unwrap();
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
        assert!(db.pesquisar_avisos(Some(" – "), 9).is_err());
        // Um código completo encontra só o seu aviso.
        assert_eq!(codes("mpr-2024-02", 9), (1, "MPr-2024-2".into()));
        assert_eq!(codes("MPr-2024-9", 9), (0, String::new()));
        // Sem texto, a lista começa no ano mais recente.
        let recent = db.pesquisar_avisos(None, 2).unwrap();
        assert_eq!((recent.total, recent.avisos.len()), (4, 2));
        assert_eq!(recent.avisos[0].codigo, "ALT2030-2025-3");
    }

    #[test]
    fn codes_are_recognised_despite_case_dashes_and_zeros() {
        for (raw, expected) in [
            ("MPr-2024-2", Some("MPR-2024-2")),
            (" pacs–2025–04", Some("PACS-2025-4")),
            ("COMPETE2030-2023-10", Some("COMPETE2030-2023-10")),
            ("mpr-2026-02A", Some("MPR-2026-2A")),
            ("MPr-2024-00", Some("MPR-2024-0")),
            ("0/C05-i14/2025", Some("0/C05-I14/2025")),
            ("MPr-2026-2ab", None),
            ("MPr-2026-2é", None),
            ("MPr-2024", None),
            ("MPr-24-2", None),
            ("MPr-2024-2-1", None),
            ("MPr-2024-x", None),
            ("-2024-2", None),
            ("Inovação-2024-2", None),
            ("inovação produtiva", None),
            ("01/C05-i14.01/2025", Some("1/C05-I14-01/2025")),
            ("Aviso N.º 1 / c05-i14-01 / 2025", Some("1/C05-I14-01/2025")),
            ("02/C21-i11.01–RAM/2024", Some("2/C21-I11-01-RAM/2024")),
            ("01/C05-i14.01/2025.P123", None),
            ("01/C05-i14.01/25", None),
            ("01/C05/2025", None),
            ("01/X05-i14/2025", None),
            ("1a/C05-i14/2025", None),
            ("01/C05-i14/2025/1", None),
            ("I&D/2025", None),
            ("serviços/obras", None),
        ] {
            assert_eq!(normalizar_aviso(raw).as_deref(), expected, "{raw}");
            if let Some(code) = expected {
                assert_eq!(normalizar_aviso(code).as_deref(), expected, "{code}");
            }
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
        assert!(ordem("10/C05-i14/2025") > ordem("02/C05-i14/2025"));
        assert!(ordem("01/C05-i14/2026") > ordem("MPr-2025-30"));
    }

    #[test]
    fn missing_data_is_an_error_and_not_an_absent_call() {
        let db = open(base());
        for text in [
            db.aviso("MPr-2024-2", 5).unwrap_err().to_string(),
            db.aviso("01/C05-i14.01/2025", 5).unwrap_err().to_string(),
            db.pesquisar_avisos(Some("x"), 5).unwrap_err().to_string(),
        ] {
            assert!(text.contains("não inclui"), "{text}");
        }
        let c = base();
        c.execute_batch("ALTER TABLE pt2030_operacoes DROP COLUMN cofinanciamento_pct")
            .unwrap();
        let text = open(c).aviso("MPr-2024-2", 5).unwrap_err().to_string();
        assert!(text.contains("nifrs update"), "{text}");
        // Basta uma das fontes para pesquisar.
        let c = base();
        projeto(&c, "01/C02-i01/2021.P1", 10.0, None, &[]);
        assert_eq!(open(c).pesquisar_avisos(Some("2021"), 5).unwrap().total, 1);
    }

    /// Projeto do PRR com um intermediário e os beneficiários finais indicados.
    fn projeto(
        c: &Connection,
        id: &str,
        valor: f64,
        nota: Option<f64>,
        finais: &[(&str, f64, &str)],
    ) {
        c.execute(
            "INSERT INTO prr_projetos(cd_projeto,ds_projeto,valor_aprovado,valor_pago,
                nota_final_candidatura) VALUES(?1,'Projeto de Fulano',?2,?3,?4)",
            params![id, valor, valor / 2.0, nota],
        )
        .unwrap();
        let add = |nif: &str, papel: &str, valor: f64, cae: &str| {
            c.execute(
                "INSERT INTO prr_entidades(cd_projeto,nif,papel_entidade,valor_contratado,cae)
                 VALUES(?1,?2,?3,?4,?5)",
                params![id, nif, papel, valor, cae],
            )
            .unwrap();
        };
        add(C, "Beneficiário Intermediário", valor, "84113");
        for (nif, share, cae) in finais {
            add(nif, "Beneficiário Final", *share, cae);
        }
    }

    #[test]
    fn prr_projects_are_grouped_by_the_call_in_their_code() {
        let c = base();
        let call = "01/C05-i14.01/2025";
        // A mesma atividade nas duas entidades conta uma vez por projeto.
        projeto(
            &c,
            &format!("{call}.P1"),
            100.0,
            Some(70.0),
            &[(A, 60.0, "2100"), (B, 40.0, "02200")],
        );
        projeto(
            &c,
            &format!("{call}.PRR-I/2.B"),
            300.0,
            Some(90.0),
            &[(A, 300.0, "25620")],
        );
        projeto(&c, &format!("{call}.P3"), 5.0, None, &[]);
        // Outro aviso do mesmo investimento, um código com o mesmo início, outro
        // investimento e um contrato direto.
        projeto(&c, "05/C05-i14.01/2026.P4", 50.0, None, &[(B, 50.0, "0")]);
        projeto(&c, "101/C05-i14.01/2025.P5", 7.0, None, &[(C, 7.0, "0")]);
        projeto(&c, "01/C05-i14.02/2025.P6", 9.0, None, &[(A, 9.0, "0")]);
        projeto(&c, "C05-i14.01", 999.0, None, &[(A, 999.0, "0")]);
        c.execute(
            "INSERT INTO prr_contratualizacao(cd_contrato,ds_contrato,nif)
             VALUES('C05-I14.01','Inovação e
 Competitividade',?1)",
            [C],
        )
        .unwrap();
        let db = open(c);

        let report = db.aviso("n.º 1/c05-i14.01/2025", 9).unwrap().unwrap();
        assert_eq!(
            (
                report.fonte,
                report.codigo.as_str(),
                report.designacao.as_str()
            ),
            (FonteAviso::Prr, call, "Inovação e Competitividade")
        );
        assert_eq!(
            (report.total_operacoes, report.operacoes_sem_entidade),
            (3, 1)
        );
        assert_eq!(
            (report.fundo_aprovado, report.fundo_pago, report.pago_pct),
            (405.0, 202.5, Some(50.0))
        );
        // O PRR não publica o custo elegível nem a execução.
        assert_eq!(
            (report.custo_elegivel_aprovado, report.cofinanciamento_pct),
            (None, None)
        );
        assert_eq!((report.fundo_executado, report.execucao_pct), (None, None));
        assert_eq!(report.nota.unwrap().mediana, 80.0);
        // O intermediário não é uma entidade apoiada.
        let entities: Vec<_> = report
            .entidades
            .iter()
            .map(|e| (e.nif.as_str(), e.operacoes, e.fundo_aprovado))
            .collect();
        assert_eq!(entities, [(A, 2, 360.0), (B, 1, 40.0)]);
        let activities: Vec<_> = report
            .atividades
            .iter()
            .map(|a| (a.cae_divisao.as_str(), a.operacoes))
            .collect();
        assert_eq!(activities, [("02", 1), ("25", 1)]);
        let related: Vec<_> = report
            .avisos_relacionados
            .iter()
            .map(|r| (r.aviso.codigo.as_str(), r.entidades_comuns))
            .collect();
        assert_eq!(
            related,
            [("05/C05-i14.01/2026", 1), ("101/C05-i14.01/2025", 0)]
        );

        // A pesquisa junta as fontes e usa o nome do investimento.
        let found = db.pesquisar_avisos(Some("prr competitividade"), 9).unwrap();
        assert_eq!(found.total, 3);
        assert_eq!(found.avisos[0].codigo, "05/C05-i14.01/2026");
        assert_eq!(db.pesquisar_avisos(Some("C05-i14"), 9).unwrap().total, 4);
        let one = db.pesquisar_avisos(Some("Aviso N.º 01/C05-i14-01/2025"), 9);
        assert_eq!(one.unwrap().avisos[0].codigo, call);
        assert!(db.aviso("02/C05-i14.01/2025", 9).unwrap().is_none());
        assert!(db.aviso("MPr-2024-2", 9).is_err());
        let text = serde_json::to_string(&db.aviso(call, 9).unwrap()).unwrap();
        assert!(!text.contains("Fulano") && !text.contains(".P1"), "{text}");
    }

    #[test]
    fn entity_projects_name_their_call() {
        let c = base();
        let call = ("MPr-2024-2", "SICE");
        operacao(&c, "1", call, 20.0, None, "62010", &[(A, 20.0)]);
        operacao(&c, "2", ("", ""), 10.0, None, "62010", &[(A, 10.0)]);
        projeto(&c, "01/C05-i14/2025.P1", 9.0, None, &[(A, 9.0, "0")]);
        projeto(&c, "C05-i16.P2", 5.0, None, &[(A, 5.0, "0")]);
        // Sem o projeto na base, o aviso não teria nada para mostrar.
        c.execute(
            "INSERT INTO prr_entidades(cd_projeto,nif,papel_entidade,valor_contratado)
             VALUES('02/C05-i14/2025.P3',?1,'Beneficiário Final',1)",
            [A],
        )
        .unwrap();
        let profile = open(c).lookup_nif(A, 9).unwrap().unwrap();
        let operations = profile.pt2030.operacoes.iter();
        let codes: Vec<_> = operations.map(|o| o.aviso_codigo.as_deref()).collect();
        assert_eq!(codes, [Some("MPr-2024-2"), None]);
        let projects = profile.prr.projetos.iter();
        let codes: Vec<_> = projects.map(|p| p.aviso_codigo.as_deref()).collect();
        assert_eq!(codes, [Some("01/C05-i14/2025"), None, None]);
    }
}
