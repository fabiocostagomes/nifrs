//! Retrato dos avisos do Portugal 2030 e do PRR, a partir das operações aprovadas.
//!
//! As fontes históricas não incluem candidaturas recusadas nem avisos sem aprovações. As
//! operações sem uma entidade identificada contam para os totais, mas não são
//! associadas a ninguém.
//!
//! O PRR não tem uma coluna com o aviso. O código de cada projeto começa pelo
//! do aviso, como em `01/C05-i14.01/2025.P123`, e o nome é o do investimento.
pub(super) mod plano;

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
    /// Grafias da mesma edição encontradas nos dados. A primeira é o código
    /// representativo. Permite consultar as operações sem omitir variantes.
    pub codigos_origem: Vec<String>,
    /// Designação do aviso. No PRR é a do investimento, a única publicada.
    pub designacao: String,
    /// Data em que a edição dos dados foi publicada.
    pub edicao: Option<String>,
    pub programas: Vec<String>,
    pub total_operacoes: u64,
    /// Operações sem nenhum beneficiário identificado como entidade.
    pub operacoes_sem_entidade: u64,
    /// Operações sem divisão CAE conhecida. No PRR basta uma atividade
    /// identificada entre os beneficiários finais do projeto.
    pub operacoes_sem_atividade: u64,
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
    (
        program.to_ascii_uppercase(),
        chave_designacao(&aviso.designacao),
    )
}

fn chave_designacao(designacao: &str) -> String {
    let text = words(designacao);
    let kept: Vec<_> = text.split(' ').filter(|w| !LIGACOES.contains(w)).collect();
    kept.join(" ")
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

fn termos_pesquisa(text: Option<&str>) -> Result<Vec<String>> {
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
    Ok(terms)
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
#[derive(Clone)]
struct AvisoBase {
    /// Código normalizado, que identifica o aviso.
    chave: String,
    resumo: AvisoResumo,
    /// Códigos publicados, em JSON, para as consultas de detalhe.
    codigos: String,
}

/// Só nas ligações de leitura. As listas e os retratos usam o mesmo resumo
/// de cada fonte enquanto a edição da base se mantiver. Não guarda fichas,
/// listas de beneficiários ou filtros do utilizador.
#[derive(Default)]
pub(super) struct CacheAvisos {
    versao: i64,
    pt2030: Option<Vec<AvisoBase>>,
    prr: Option<Vec<AvisoBase>>,
}

/// Valores das operações de um só aviso.
#[derive(Default)]
struct Operacoes {
    fundos: Vec<f64>,
    notas: Vec<f64>,
    custo: Option<f64>,
    executado: Option<f64>,
    sem_entidade: u64,
    sem_atividade: u64,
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

    fn resumos_avisos(&self, fonte: FonteAviso) -> Result<Vec<AvisoBase>> {
        let Some(cache) = &self.avisos else {
            return self.calcular_resumos_avisos(fonte);
        };
        // data_version é local à ligação e varia com os commits das outras
        // ligações. A leitura faz parte da mesma transação que o detalhe.
        let versao = self
            .conn
            .query_row("PRAGMA main.data_version", [], |r| r.get(0))?;
        let mut cache = cache.borrow_mut();
        if cache.versao != versao {
            *cache = CacheAvisos {
                versao,
                ..Default::default()
            };
        }
        let resumos = match fonte {
            FonteAviso::Pt2030 => &mut cache.pt2030,
            FonteAviso::Prr => &mut cache.prr,
        };
        if let Some(all) = resumos {
            return Ok(all.clone());
        }
        let all = self.calcular_resumos_avisos(fonte)?;
        *resumos = Some(all.clone());
        Ok(all)
    }

    /// Totais de todos os avisos de uma fonte, numa só leitura da tabela.
    fn calcular_resumos_avisos(&self, fonte: FonteAviso) -> Result<Vec<AvisoBase>> {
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
            let cae = r.get::<_, String>(5)?;
            let division = cae
                .trim()
                .get(..2)
                .filter(|s| *s != "00" && s.bytes().all(|b| b.is_ascii_digit()));
            if let Some(division) = division {
                *out.atividades.entry(division.to_owned()).or_insert(0) += 1;
            } else {
                out.sem_atividade += 1;
            }
            for (counts, value) in [
                (&mut out.programas, r.get::<_, String>(4)?),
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
        // A soma das divisões pode exceder o número de projetos. Registar a
        // cobertura uma única vez para cada projeto com beneficiário final.
        let mut identified = HashMap::new();
        let mut seen = HashSet::new();
        while let Some(r) = rows.next()? {
            let project: String = r.get(0)?;
            let classified = identified.entry(project.clone()).or_insert(false);
            // A fonte omite o zero inicial, como em 2100 em vez de 02100.
            if let Some(cae) =
                normalize_cae5(&r.get::<_, String>(1)?).filter(|s| !s.starts_with("00"))
            {
                *classified = true;
                let division = cae[..2].to_owned();
                if seen.insert((project, division.clone())) {
                    *out.atividades.entry(division).or_insert(0) += 1;
                }
            }
        }
        out.sem_entidade = total - identified.len() as u64;
        out.sem_atividade = total - identified.values().filter(|&&v| v).count() as u64;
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
                let entidades_comuns = if nifs.is_empty() {
                    0
                } else {
                    self.entidades_aviso(&call)?
                        .iter()
                        .filter(|(e, _)| nifs.contains(e.nif.as_str()))
                        .count() as u64
                };
                Ok(AvisoRelacionado {
                    entidades_comuns,
                    aviso: call.resumo,
                })
            })
            .collect::<Result<_>>()?;

        Ok(Some(Aviso {
            fonte,
            codigos_origem: serde_json::from_str(&call.codigos)?,
            edicao: self.edicao_avisos(fonte)?,
            programas: contagens(operations.programas)
                .into_iter()
                .map(|p| p.0)
                .collect(),
            total_operacoes: summary.total_operacoes,
            operacoes_sem_entidade: operations.sem_entidade,
            operacoes_sem_atividade: operations.sem_atividade,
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
        let terms = termos_pesquisa(text)?;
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
mod tests;
