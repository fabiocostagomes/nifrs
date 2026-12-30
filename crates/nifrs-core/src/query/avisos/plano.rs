//! Previsões do Portugal 2030. O plano não publica uma chave que o ligue
//! às edições anteriores. A comparação nunca soma avisos diferentes.
use super::{
    AvisoBase, AvisoResumo, Database, EntidadeAviso, FonteAviso, chave_designacao, contem_termos,
    normalizar_aviso, ordem, termos_pesquisa,
};
use crate::error::{NifrsError, Result};
use crate::nif::{NifParseOutcome, parse_collective_nif};
use crate::texto::words;
use chrono::{Local, NaiveDate};
use rusqlite::OptionalExtension;
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct PlanoAvisos {
    /// Data da edição do Excel, quando identificada.
    pub edicao: Option<String>,
    /// Endereço do ficheiro oficial ou da página do plano numa importação manual.
    pub fonte: String,
    /// Data de publicação das operações aprovadas, independente da data do plano.
    pub edicao_operacoes: Option<String>,
    /// Previsões encontradas antes de aplicar o limite, incluindo as sem histórico.
    pub total: u64,
    pub avisos: Vec<AvisoPrevisto>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct AvisoPrevisto {
    /// ID no plano desta edição. Não é um código de aviso publicado.
    pub id: String,
    pub designacao: String,
    pub programa: String,
    /// Previsão do plano. Não confirma a abertura de candidaturas.
    pub inicio_previsto: Option<String>,
    pub fim_previsto: Option<String>,
    pub quadrimestre: Option<String>,
    /// Dotação prevista em euros para o aviso inteiro.
    pub dotacao_fundo: Option<f64>,
    pub fundo: Option<String>,
    pub regioes: Option<String>,
    pub tipo_beneficiario: Option<String>,
    pub natureza: Option<String>,
    pub modalidade: Option<String>,
    pub objetivo_especifico: Option<String>,
    pub historico: Vec<HistoricoAviso>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum CorrespondenciaAviso {
    /// Mesma designação normalizada e mesmos programas.
    MesmaDesignacao,
    /// Mesma designação, mas só parte dos programas tem aprovações identificadas.
    SugestaoProgramas,
    /// Designação semelhante nos mesmos programas.
    Sugestao,
}

/// Escolha explícita da lista de entidades a devolver em cada edição.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BeneficiariosPlano<'a> {
    Exemplos,
    Todos,
    /// Apenas edições com a mesma designação e os mesmos programas em que este NIF participou.
    Nif(&'a str),
}

impl<'a> From<Option<&'a str>> for BeneficiariosPlano<'a> {
    fn from(nif: Option<&'a str>) -> Self {
        nif.map_or(Self::Exemplos, Self::Nif)
    }
}

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct HistoricoAviso {
    pub correspondencia: CorrespondenciaAviso,
    /// Código para consultar o retrato completo e estatísticas desta edição.
    pub aviso: AvisoResumo,
    pub total_entidades: u64,
    /// Por omissão, até três exemplos por fundo aprovado decrescente, com desempate por NIF.
    /// Com o filtro de beneficiário, apenas a participação desse NIF. Os totais são da edição.
    pub entidades: Vec<EntidadeAviso>,
}

impl AvisoPrevisto {
    fn corresponde(&self, terms: &[String]) -> bool {
        if terms.is_empty() {
            return true;
        }
        let fields = [
            Some(self.id.as_str()),
            Some(&self.designacao),
            Some(&self.programa),
            self.programa.contains("2030").then_some("2030"),
            self.inicio_previsto.as_deref(),
            self.fundo.as_deref(),
            self.regioes.as_deref(),
            self.tipo_beneficiario.as_deref(),
            self.natureza.as_deref(),
            self.modalidade.as_deref(),
            self.objetivo_especifico.as_deref(),
        ];
        contem_termos(
            &fields.into_iter().flatten().collect::<Vec<_>>().join(" "),
            terms,
        )
    }
}

// O plano usa siglas, as operações usam designações por extenso e o código
// do aviso tem ainda outra grafia (ex. SUSTENTAVEL2030 → PACS).
fn programa(raw: &str) -> String {
    let name = words(raw);
    match name.trim_end_matches("2030").trim() {
        "programa inovacao e transicao digital" => "compete",
        "programa regional do norte" => "norte",
        "programa regional do centro" => "centro",
        "programa regional de lisboa" => "lisboa",
        "programa regional do alentejo" | "alt" => "alentejo",
        "programa regional do algarve" => "algarve",
        "pacs" => "sustentavel",
        "m" => "madeira",
        other => other,
    }
    .to_owned()
}

struct Edicao {
    call: AvisoBase,
    nome: String,
    programas: HashSet<String>,
    multiprograma: bool,
    ano_numero: (u32, u32),
}

// O sinal + pode distinguir duas medidas, como Aprendizagem e Aprendizagem+.
fn nome_plano(text: &str) -> String {
    chave_designacao(&text.replace('+', " mais "))
}

/// Sugestão conservadora. Não basta uma palavra comum nem uma designação
/// genérica com o mesmo número de edição.
fn semelhante(a: &str, b: &str) -> bool {
    fn termos(s: &str) -> HashSet<&str> {
        s.split_whitespace()
            .filter(|t| {
                !matches!(*t, "aviso" | "edicao" | "º" | "ou")
                    && !t.starts_with(|c: char| c.is_ascii_digit())
            })
            .collect()
    }
    let (a, b) = (termos(a), termos(b));
    // Aceitar extensões curtas do nome. Substituir uma palavra pode mudar
    // o público (privadas/públicas) ou a modalidade (individuais/conjunto).
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    short.len() >= 2 && short.len() * 3 >= 2 * long.len() && short.is_subset(&long)
}

impl Edicao {
    fn comparar(
        &self,
        ano: u32,
        programas: &HashSet<String>,
        nome: &str,
    ) -> Option<CorrespondenciaAviso> {
        // Só conhecemos o ano do código histórico. Não inferir a ordem
        // dentro do mesmo ano a partir das datas de execução dos projetos.
        if self.ano_numero.0 >= ano
            || self.multiprograma != (programas.len() > 1)
            || self.programas.is_empty()
            || !self.programas.is_subset(programas)
        {
            return None;
        }
        if self.nome == nome && !nome.is_empty() {
            // Num MPr podem faltar programas sem operações aprovadas.
            return Some(if self.programas == *programas {
                CorrespondenciaAviso::MesmaDesignacao
            } else {
                CorrespondenciaAviso::SugestaoProgramas
            });
        }
        (self.programas == *programas && semelhante(&self.nome, nome))
            .then_some(CorrespondenciaAviso::Sugestao)
    }
}

impl Database {
    fn edicoes_plano(&self) -> Result<Vec<Edicao>> {
        // MPr é um prefixo comum a vários conjuntos de programas. Usar as
        // operações para os identificar sem multiplicar valores por beneficiário.
        let mut multi = HashMap::<String, HashSet<String>>::new();
        let mut stmt = self.conn.prepare_cached(
            "SELECT DISTINCT aviso_codigo,coalesce(programa,'') FROM pt2030_operacoes
             WHERE aviso_codigo LIKE 'MPr%'",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            if let Some(key) = normalizar_aviso(&row.get::<_, String>(0)?) {
                multi
                    .entry(key)
                    .or_default()
                    .insert(programa(&row.get::<_, String>(1)?));
            }
        }
        Ok(self
            .resumos_avisos(FonteAviso::Pt2030)?
            .into_iter()
            .filter_map(|call| {
                let code = normalizar_aviso(&call.resumo.codigo)?;
                let (prefix, _) = code.split_once('-')?;
                let multiprograma = prefix == "MPR";
                let programas = if multiprograma {
                    multi.remove(&code)?
                } else {
                    HashSet::from([programa(prefix)])
                };
                Some(Edicao {
                    nome: nome_plano(&call.resumo.designacao),
                    ano_numero: ordem(&code),
                    programas,
                    multiprograma,
                    call,
                })
            })
            .collect())
    }

    fn historico_plano(
        &self,
        previsto: &AvisoPrevisto,
        edicoes: &[Edicao],
        beneficiarios: BeneficiariosPlano<'_>,
    ) -> Result<Vec<HistoricoAviso>> {
        let Some(year) = previsto
            .inicio_previsto
            .as_deref()
            .and_then(|d| d.get(..4)?.parse().ok())
        else {
            return Ok(vec![]);
        };
        let programas = previsto
            .programa
            .split('|')
            .map(programa)
            .filter(|s| !s.is_empty())
            .collect();
        let nome = nome_plano(&previsto.designacao);
        let mut related: Vec<_> = edicoes
            .iter()
            .filter_map(|e| Some((e.comparar(year, &programas, &nome)?, e)))
            .collect();
        related.sort_by_key(|(tipo, e)| (*tipo, Reverse(e.ano_numero), &e.call.chave));
        let mut history = Vec::new();
        for (correspondencia, e) in related {
            if matches!(beneficiarios, BeneficiariosPlano::Nif(_))
                && correspondencia != CorrespondenciaAviso::MesmaDesignacao
            {
                continue;
            }
            // Filtrar antes de reduzir a três exemplos. Um NIF pode constar
            // apenas no fim da lista, incluindo quando falta a repartição do fundo.
            let mut entities = self.entidades_aviso(&e.call)?;
            let total_entidades = entities.len() as u64;
            match beneficiarios {
                BeneficiariosPlano::Exemplos => entities.truncate(3),
                BeneficiariosPlano::Todos => {}
                BeneficiariosPlano::Nif(nif) => {
                    entities.retain(|(entity, _)| entity.nif == nif);
                    if entities.is_empty() {
                        continue;
                    }
                }
            }
            history.push(HistoricoAviso {
                correspondencia,
                aviso: e.call.resumo.clone(),
                total_entidades,
                entidades: entities.into_iter().map(|p| p.0).collect(),
            });
        }
        Ok(history)
    }

    /// Consulta local do Plano Anual de Avisos. Sem filtro de data, apresenta
    /// primeiro as próximas previsões e depois as passadas e as sem data.
    pub fn avisos_previstos(
        &self,
        text: Option<&str>,
        desde: Option<&str>,
        limit: usize,
    ) -> Result<PlanoAvisos> {
        self.avisos_previstos_com_beneficiarios(text, desde, limit, BeneficiariosPlano::Exemplos)
    }

    /// Com um NIF, filtra as previsões pelo histórico completo antes de aplicar
    /// o limite. Participar numa edição anterior não implica elegibilidade.
    pub fn avisos_previstos_com_beneficiarios(
        &self,
        text: Option<&str>,
        desde: Option<&str>,
        limit: usize,
        beneficiarios: BeneficiariosPlano<'_>,
    ) -> Result<PlanoAvisos> {
        let normalized;
        let beneficiarios = if let BeneficiariosPlano::Nif(raw) = beneficiarios {
            let NifParseOutcome::Accepted { nif, .. } = parse_collective_nif(raw) else {
                return Err(NifrsError::InvalidOrFilteredNif("beneficiário".into()));
            };
            normalized = nif;
            BeneficiariosPlano::Nif(&normalized)
        } else {
            beneficiarios
        };
        let by_nif = matches!(beneficiarios, BeneficiariosPlano::Nif(_));
        let terms = termos_pesquisa(text.filter(|s| !s.trim().is_empty()))?;
        if let Some(s) = desde
            && !s.parse::<NaiveDate>().is_ok_and(|d| d.to_string() == s)
        {
            return Err(NifrsError::Other(
                "Indica uma data válida em «desde» (AAAA-MM-DD).".into(),
            ));
        }
        let _read = self.read_snapshot()?;
        if !self.caps.has_pt2030_plano {
            return Err(NifrsError::PlanoIndisponivel);
        }
        let (edicao, fonte) = self.conn.query_row(
            "SELECT last_modified,resource_url FROM fontes_sync WHERE fonte='pt2030_plano' AND rows_kept > 0",
            [], |r| Ok((r.get(0)?, r.get(1)?)),
        ).optional()?.ok_or(NifrsError::PlanoIndisponivel)?;
        // Sem estas fontes uma lista vazia não permite concluir que faltam
        // participações. O plano sem filtro continua a poder ser consultado.
        if by_nif
            && !self.conn.query_row(
                "SELECT count(*) = 2 FROM fontes_sync
             WHERE fonte IN ('pt2030_operacoes','pt2030_entidades') AND rows_kept > 0",
                [],
                |r| r.get::<_, bool>(0),
            )?
        {
            return Err(NifrsError::Other(
                "O filtro por beneficiário exige uma base com operações e beneficiários do Portugal 2030.".into()
            ));
        }
        let mut stmt = self.conn.prepare_cached(
            "SELECT id,designacao,programa,inicio_previsto,fim_previsto,quadrimestre,
                    dotacao_fundo,fundo,regioes,tipo_beneficiario,natureza,modalidade,objetivo_especifico
             FROM pt2030_plano WHERE ?1 IS NULL OR inicio_previsto>=?1
             ORDER BY inicio_previsto IS NULL, inicio_previsto < coalesce(?1,?2), inicio_previsto, id"
        )?;
        let today = Local::now().date_naive().to_string();
        let rows = stmt.query_map([desde, Some(&today)], |r| {
            Ok(AvisoPrevisto {
                id: r.get(0)?,
                designacao: r.get(1)?,
                programa: r.get(2)?,
                inicio_previsto: r.get(3)?,
                fim_previsto: r.get(4)?,
                quadrimestre: r.get(5)?,
                dotacao_fundo: r.get(6)?,
                fundo: r.get(7)?,
                regioes: r.get(8)?,
                tipo_beneficiario: r.get(9)?,
                natureza: r.get(10)?,
                modalidade: r.get(11)?,
                objetivo_especifico: r.get(12)?,
                historico: vec![],
            })
        })?;
        let mut total = 0;
        let mut avisos = Vec::new();
        let mut edicoes = None;
        for row in rows {
            let mut item = row?;
            if !item.corresponde(&terms) {
                continue;
            }
            if by_nif || avisos.len() < limit {
                let editions = match &edicoes {
                    Some(all) => all,
                    None => edicoes.insert(self.edicoes_plano()?),
                };
                item.historico = self.historico_plano(&item, editions, beneficiarios)?;
                if by_nif && item.historico.is_empty() {
                    continue;
                }
            }
            total += 1;
            if avisos.len() < limit {
                avisos.push(item);
            }
        }
        Ok(PlanoAvisos {
            edicao,
            fonte,
            edicao_operacoes: self.edicao_avisos(FonteAviso::Pt2030)?,
            total,
            avisos,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sugestoes_aceitam_edicoes_mas_nao_trocam_destinatarios_nem_locais() {
        let compare = |a, b| semelhante(&nome_plano(a), &nome_plano(b));
        assert!(compare(
            "Cursos Profissionais - 3.º aviso",
            "Cursos profissionais"
        ));
        assert!(!compare(
            "Cursos técnicos superiores profissionais – entidades públicas",
            "Cursos técnicos superiores profissionais – entidades privadas"
        ));
        assert!(!compare(
            "Infraestrutura portuária – Porto de Leixões",
            "Infraestrutura portuária – Porto de Aveiro"
        ));
        assert!(!compare("Formação - 2º aviso", "Formação - 1º aviso"));
        assert_ne!(nome_plano("Aprendizagem+"), nome_plano("Aprendizagem"));
    }
}
