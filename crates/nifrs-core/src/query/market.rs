//! Concentração anual e comparação com entidades semelhantes, só a pedido.
//!
//! Os contratos e os valores seguem as convenções de `analyze`. Um contrato com
//! várias contrapartes atribui o valor integral a cada uma, mas a quota das três
//! principais soma cada contrato uma única vez.
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};

use super::base_fast::contains_folded_pt;
use super::{Database, round1};
use crate::error::{NifrsError, Result};
use crate::nif::{NifParseOutcome, parse_collective_nif, sanitize_cp1252_control_chars};

/// Contratos necessários na categoria para uma entidade entrar na comparação.
pub const MIN_CONTRATOS_PAR: u64 = 3;
/// Com menos entidades, as medianas não seriam representativas.
pub const MIN_PARES: usize = 5;
const MAX_PARES: usize = 20;
/// Uma entidade com um valor dez vezes superior ou inferior já não é semelhante.
const RAZAO_MAXIMA: f64 = 10.0;
const MAX_CATEGORIAS: usize = 8;
const PAPEIS: [(&str, &str); 2] = [
    ("adjudicatario", "adjudicante"),
    ("adjudicante", "adjudicatario"),
];

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct ParceiroPrincipal {
    pub nif: String,
    pub nome: String,
    pub quota_valor_pct: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Concentracao {
    /// `None` no resumo de todo o período.
    pub ano: Option<i64>,
    /// O ano ainda não tinha terminado quando a base foi construída.
    pub parcial: bool,
    pub contratos: u64,
    pub valor_total: f64,
    pub contrapartes: u64,
    /// Contam para o valor total, embora a contraparte não esteja identificada.
    pub contratos_sem_contraparte: u64,
    pub top1_pct: Option<f64>,
    pub top3_pct: Option<f64>,
    pub principal: Option<ParceiroPrincipal>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct ConcentracaoPapel {
    #[cfg_attr(test, schemars(extend("enum" = ["adjudicatario", "adjudicante"])))]
    pub papel: &'static str,
    pub periodo: Concentracao,
    pub anos: Vec<Concentracao>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct CategoriaMercado {
    pub cpv: String,
    pub descricao: String,
    pub contratos: u64,
    pub valor_total: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Metrica {
    #[cfg_attr(test, schemars(extend("enum" = ["contratos", "valor_medio", "contrapartes", "top1_pct", "ajustes_diretos_pct"])))]
    pub nome: &'static str,
    pub valor: Option<f64>,
    pub q1: Option<f64>,
    pub mediana: Option<f64>,
    pub q3: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct EntidadeSemelhante {
    pub nif: String,
    pub nome: String,
    pub contratos: u64,
    pub valor_total: f64,
    pub valor_medio: f64,
    pub contrapartes: u64,
    pub contratos_sem_contraparte: u64,
    pub top1_pct: Option<f64>,
    pub ajustes_diretos_pct: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Comparacao {
    #[cfg_attr(test, schemars(extend("enum" = ["adjudicatario", "adjudicante"])))]
    pub papel: &'static str,
    pub cpv: String,
    pub descricao: String,
    pub contratos: u64,
    pub valor_total: f64,
    pub quota_valor_pct: Option<f64>,
    pub posicao: u64,
    pub entidades: u64,
    /// Contratos na categoria cuja contraparte não está identificada.
    pub contratos_sem_contraparte: u64,
    /// Vazio se a amostra for insuficiente.
    pub metricas: Vec<Metrica>,
    pub semelhantes: Vec<EntidadeSemelhante>,
    /// Principais categorias da entidade, por valor, para repetir a consulta com `cpv`.
    pub categorias: Vec<CategoriaMercado>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Mercado {
    pub nif: String,
    pub nome: String,
    pub ano_inicio: Option<i64>,
    pub ano_fim: Option<i64>,
    pub concentracao: Vec<ConcentracaoPapel>,
    pub comparacao: Vec<Comparacao>,
}

struct Contrato {
    ano: i64,
    preco: f64,
    ajuste_direto: bool,
    partes: Vec<u32>,
}

#[derive(Default)]
struct Contratos {
    itens: Vec<Contrato>,
    parceiros: Vec<String>,
}

struct Resumo {
    contratos: u64,
    valor: f64,
    contrapartes: u64,
    sem_contraparte: u64,
    top1: Option<(u32, f64)>,
    top3_pct: Option<f64>,
    ajustes_diretos: u64,
}

pub(super) fn cents(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Aceita uma divisão, um grupo ou um código CPV completo.
///
/// Os zeros finais de um código completo indicam o nível da classificação, por
/// isso `33600000-6` equivale ao grupo `336`.
pub fn normalizar_cpv(raw: &str) -> Result<String> {
    let raw = raw.trim();
    let digits = match raw.split_once('-') {
        Some((d, check))
            if d.len() == 8 && check.len() == 1 && check.as_bytes()[0].is_ascii_digit() =>
        {
            d
        }
        Some(_) => "",
        None => raw,
    };
    if !(2..=8).contains(&digits.len()) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(NifrsError::Other(
            "Indica um código CPV com 2 a 8 algarismos, por exemplo 336".into(),
        ));
    }
    if digits.len() < 8 {
        return Ok(digits.into());
    }
    let level = digits.trim_end_matches('0').len().max(2);
    Ok(digits[..level].into())
}

/// Limite superior exclusivo dos códigos que começam por `prefix`.
fn after(prefix: &str) -> String {
    format!("{prefix}:")
}

pub(super) fn quantile(sorted: &[f64], q: f64) -> Option<f64> {
    let last = sorted.len().checked_sub(1)?;
    let pos = q * last as f64;
    let (low, high) = (pos.floor() as usize, pos.ceil() as usize);
    Some(sorted[low] + (sorted[high] - sorted[low]) * pos.fract())
}

impl Contratos {
    fn resumo(&self, ano: Option<i64>) -> Resumo {
        let mut parceiros = HashMap::<u32, (f64, u64)>::new();
        let mut out = Resumo {
            contratos: 0,
            valor: 0.0,
            contrapartes: 0,
            sem_contraparte: 0,
            top1: None,
            top3_pct: None,
            ajustes_diretos: 0,
        };
        let itens = || self.itens.iter().filter(|c| ano.is_none_or(|a| a == c.ano));
        for c in itens() {
            out.contratos += 1;
            out.valor += c.preco;
            out.ajustes_diretos += u64::from(c.ajuste_direto);
            out.sem_contraparte += u64::from(c.partes.is_empty());
            for p in &c.partes {
                let slot = parceiros.entry(*p).or_default();
                slot.0 += c.preco;
                slot.1 += 1;
            }
        }
        out.contrapartes = parceiros.len() as u64;
        if out.valor <= 0.005 || parceiros.is_empty() {
            return out;
        }
        let mut order: Vec<_> = parceiros.into_iter().collect();
        order.sort_by(|(a, x), (b, y)| {
            y.0.total_cmp(&x.0)
                .then_with(|| y.1.cmp(&x.1))
                .then_with(|| self.parceiros[*a as usize].cmp(&self.parceiros[*b as usize]))
        });
        let pct = |v: f64| round1((v / out.valor * 100.0).min(100.0));
        out.top1 = Some((order[0].0, pct(order[0].1.0)));
        let top: Vec<u32> = order.iter().take(3).map(|x| x.0).collect();
        let joint: f64 = itens()
            .filter(|c| c.partes.iter().any(|p| top.contains(p)))
            .map(|c| c.preco)
            .sum();
        out.top3_pct = Some(pct(joint));
        out
    }
}

impl Database {
    /// Contratos com ano, preço e procedimento, pelo índice que evita as linhas largas.
    ///
    /// As bases anteriores à v0.16.1 não o têm e continuam a funcionar.
    fn contratos_resumidos(&self) -> &'static str {
        if self.caps.has_contratos_resumo {
            "base_contratos c INDEXED BY idx_base_contratos_resumo"
        } else {
            "base_contratos c"
        }
    }

    /// Contratos distintos de uma entidade num papel, com as contrapartes.
    fn contratos_mercado(
        &self,
        nif: &str,
        (papel, oposto): (&str, &str),
        cpv: Option<&str>,
    ) -> Result<Contratos> {
        let filter = if cpv.is_some() {
            "WHERE EXISTS(SELECT 1 FROM base_contrato_cpv x
                WHERE x.id_contrato=p.id_contrato AND x.codigo>=?4 AND x.codigo<?5)"
        } else {
            "WHERE ?4 IS NULL AND ?5 IS NULL"
        };
        // CROSS JOIN fixa a ordem dos ciclos. As linhas de cada contrato ficam
        // seguidas sem uma ordenação temporária.
        let contratos = self.contratos_resumidos();
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT p.id_contrato,coalesce(c.ano,0),coalesce(c.preco_contratual,0),
                    coalesce(c.tipo_procedimento,''),q.nif
             FROM (SELECT DISTINCT id_contrato FROM base_contrato_partes WHERE nif=?1 AND papel=?2) p
             CROSS JOIN {contratos} ON c.id_contrato=p.id_contrato
             LEFT JOIN base_contrato_partes q
               ON q.id_contrato=p.id_contrato AND q.papel=?3 AND q.nif<>?1
             {filter}"
        ))?;
        let mut rows = stmt.query(params![nif, papel, oposto, cpv, cpv.map(after)])?;
        let mut out = Contratos::default();
        let mut ids = HashMap::<String, u32>::new();
        let mut current = String::new();
        while let Some(r) = rows.next()? {
            let id = r.get_ref(0)?.as_str().map_err(rusqlite::Error::from)?;
            if out.itens.is_empty() || id != current {
                current.clear();
                current.push_str(id);
                let procedure = r.get_ref(3)?.as_str().map_err(rusqlite::Error::from)?;
                out.itens.push(Contrato {
                    ano: r.get(1)?,
                    preco: r.get(2)?,
                    ajuste_direto: contains_folded_pt(procedure, b"ajuste direto"),
                    partes: vec![],
                });
            }
            let Some(partner) = r
                .get_ref(4)?
                .as_str_or_null()
                .map_err(rusqlite::Error::from)?
            else {
                continue;
            };
            let pid = if let Some(pid) = ids.get(partner) {
                *pid
            } else {
                let pid = out.parceiros.len() as u32;
                ids.insert(partner.to_owned(), pid);
                out.parceiros.push(partner.to_owned());
                pid
            };
            if let Some(c) = out.itens.last_mut()
                && !c.partes.contains(&pid)
            {
                c.partes.push(pid);
            }
        }
        Ok(out)
    }

    fn nome_mercado(&self, nif: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .prepare_cached("SELECT nome_principal FROM entidades WHERE nif=?1")?
            .query_row([nif], |r| r.get::<_, String>(0))
            .optional()?
            .map(|name| sanitize_cp1252_control_chars(&name)))
    }

    fn descricao_cpv(&self, prefix: &str) -> Result<String> {
        let code = format!("{prefix:0<8}");
        Ok(self
            .conn
            .prepare_cached(
                "SELECT descricao FROM base_cpv WHERE codigo>=?1 AND codigo<?2 LIMIT 1",
            )?
            .query_row([&code, &after(&code)], |r| r.get::<_, String>(0))
            .optional()?
            .map_or_else(
                || format!("Categoria {prefix}"),
                |name| sanitize_cp1252_control_chars(&name),
            ))
    }

    fn concentracao(
        &self,
        contratos: &Contratos,
        ano: Option<i64>,
        parcial: bool,
    ) -> Result<Concentracao> {
        let r = contratos.resumo(ano);
        let principal = match r.top1 {
            Some((pid, quota_valor_pct)) => {
                let nif = contratos.parceiros[pid as usize].clone();
                Some(ParceiroPrincipal {
                    nome: self.nome_mercado(&nif)?.unwrap_or_else(|| nif.clone()),
                    nif,
                    quota_valor_pct,
                })
            }
            None => None,
        };
        Ok(Concentracao {
            ano,
            parcial,
            contratos: r.contratos,
            valor_total: cents(r.valor),
            contrapartes: r.contrapartes,
            contratos_sem_contraparte: r.sem_contraparte,
            top1_pct: r.top1.map(|x| x.1),
            top3_pct: r.top3_pct,
            principal,
        })
    }

    /// Categorias com mais valor, ao nível do grupo CPV (três algarismos).
    ///
    /// Ficam primeiro as que têm contratos suficientes para uma comparação, para
    /// que um único contrato elevado não defina a atividade da entidade.
    fn categorias_mercado(&self, nif: &str, papel: &str) -> Result<Vec<CategoriaMercado>> {
        let contratos = self.contratos_resumidos();
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT g.grupo,COUNT(*),SUM(coalesce(c.preco_contratual,0))
             FROM (SELECT DISTINCT substr(x.codigo,1,3) AS grupo,p.id_contrato
                   FROM base_contrato_partes p JOIN base_contrato_cpv x USING(id_contrato)
                   WHERE p.nif=?1 AND p.papel=?2) g
             CROSS JOIN {contratos} ON c.id_contrato=g.id_contrato
             GROUP BY 1 ORDER BY COUNT(*)>=?4 DESC,3 DESC,2 DESC,1 LIMIT ?3"
        ))?;
        let items = stmt
            .query_map(
                params![nif, papel, MAX_CATEGORIAS, MIN_CONTRATOS_PAR],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, u64>(1)?,
                        r.get::<_, f64>(2)?,
                    ))
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        items
            .into_iter()
            .map(|(cpv, contratos, valor)| {
                Ok(CategoriaMercado {
                    descricao: self.descricao_cpv(&cpv)?,
                    cpv,
                    contratos,
                    valor_total: cents(valor),
                })
            })
            .collect()
    }

    fn comparar_mercado(
        &self,
        nif: &str,
        papeis: (&'static str, &'static str),
        pedido: Option<&str>,
    ) -> Result<Option<Comparacao>> {
        let categorias = self.categorias_mercado(nif, papeis.0)?;
        let Some(cpv) = pedido
            .map(str::to_owned)
            .or_else(|| categorias.first().map(|c| c.cpv.clone()))
        else {
            return Ok(None);
        };
        let meus = self.contratos_mercado(nif, papeis, Some(&cpv))?;
        if meus.itens.is_empty() {
            return Ok(None);
        }

        let mut todas = HashMap::<String, (f64, u64)>::new();
        let mut total = 0.0;
        {
            // O `+` evita percorrer toda a tabela CPV pela chave primária só para
            // obter os contratos por ordem. O índice por código lê apenas a categoria.
            let contratos = self.contratos_resumidos();
            let mut stmt = self.conn.prepare_cached(&format!(
                "SELECT g.id_contrato,coalesce(c.preco_contratual,0),p.nif
                 FROM (SELECT DISTINCT +id_contrato AS id_contrato FROM base_contrato_cpv
                       WHERE codigo>=?1 AND codigo<?2 ORDER BY 1) g
                 CROSS JOIN {contratos} ON c.id_contrato=g.id_contrato
                 CROSS JOIN base_contrato_partes p ON p.id_contrato=g.id_contrato AND p.papel=?3"
            ))?;
            let mut rows = stmt.query(params![cpv, after(&cpv), papeis.0])?;
            let mut current = String::new();
            let mut seen = Vec::<String>::new();
            while let Some(r) = rows.next()? {
                let id = r.get_ref(0)?.as_str().map_err(rusqlite::Error::from)?;
                let price: f64 = r.get(1)?;
                let party = r.get_ref(2)?.as_str().map_err(rusqlite::Error::from)?;
                if id != current {
                    current.clear();
                    current.push_str(id);
                    seen.clear();
                    total += price;
                } else if seen.iter().any(|x| x == party) {
                    continue;
                }
                seen.push(party.to_owned());
                if let Some(slot) = todas.get_mut(party) {
                    slot.0 += price;
                    slot.1 += 1;
                } else {
                    todas.insert(party.to_owned(), (price, 1));
                }
            }
        }
        let entidades = todas.len() as u64;
        let resumo = meus.resumo(None);
        let mut ordem: Vec<(String, (f64, u64))> = todas.into_iter().collect();
        ordem.sort_by(|(a, x), (b, y)| {
            y.0.total_cmp(&x.0)
                .then_with(|| y.1.cmp(&x.1))
                .then_with(|| a.cmp(b))
        });
        let posicao = ordem.iter().position(|x| x.0 == nif).unwrap_or(0) as u64 + 1;

        let mut proximas: Vec<(f64, String)> = vec![];
        if resumo.contratos >= MIN_CONTRATOS_PAR && resumo.valor > 0.005 {
            proximas = ordem
                .into_iter()
                .filter(|(other, (value, n))| {
                    other != nif && *n >= MIN_CONTRATOS_PAR && *value > 0.005
                })
                .map(|(other, (value, _))| ((value / resumo.valor).ln().abs(), other))
                .filter(|(distance, _)| *distance <= RAZAO_MAXIMA.ln())
                .collect();
            proximas.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            proximas.truncate(MAX_PARES);
        }
        let mut semelhantes = vec![];
        let mut metricas = vec![];
        if proximas.len() >= MIN_PARES {
            let measure = |r: &Resumo| {
                [
                    Some(r.contratos as f64),
                    Some(cents(r.valor / r.contratos as f64)),
                    // Zero significa que nenhum contrato identifica a contraparte.
                    (r.contrapartes > 0).then_some(r.contrapartes as f64),
                    r.top1.map(|x| x.1),
                    Some(round1(
                        r.ajustes_diretos as f64 / r.contratos as f64 * 100.0,
                    )),
                ]
            };
            let mut series: [Vec<f64>; 5] = Default::default();
            for (_, other) in proximas {
                let r = self
                    .contratos_mercado(&other, papeis, Some(&cpv))?
                    .resumo(None);
                let values = measure(&r);
                for (serie, value) in series.iter_mut().zip(values) {
                    serie.extend(value);
                }
                semelhantes.push(EntidadeSemelhante {
                    nome: self.nome_mercado(&other)?.unwrap_or_else(|| other.clone()),
                    nif: other,
                    contratos: r.contratos,
                    valor_total: cents(r.valor),
                    valor_medio: values[1].unwrap_or_default(),
                    contrapartes: r.contrapartes,
                    contratos_sem_contraparte: r.sem_contraparte,
                    top1_pct: values[3],
                    ajustes_diretos_pct: values[4].unwrap_or_default(),
                });
            }
            let names = [
                "contratos",
                "valor_medio",
                "contrapartes",
                "top1_pct",
                "ajustes_diretos_pct",
            ];
            for ((nome, mut serie), valor) in names.into_iter().zip(series).zip(measure(&resumo)) {
                serie.sort_by(f64::total_cmp);
                let at = |q| quantile(&serie, q).map(cents);
                metricas.push(Metrica {
                    nome,
                    valor,
                    q1: at(0.25),
                    mediana: at(0.5),
                    q3: at(0.75),
                });
            }
        }
        Ok(Some(Comparacao {
            papel: papeis.0,
            descricao: self.descricao_cpv(&cpv)?,
            cpv,
            contratos: resumo.contratos,
            valor_total: cents(resumo.valor),
            quota_valor_pct: (total > 0.005).then(|| cents(resumo.valor / total * 100.0)),
            posicao,
            entidades,
            contratos_sem_contraparte: resumo.sem_contraparte,
            metricas,
            semelhantes,
            categorias,
        }))
    }

    /// Concentração por ano e comparação dentro de uma categoria de contratos.
    ///
    /// Sem `cpv`, cada papel usa o grupo com mais valor e pelo menos três contratos.
    pub fn market(&self, raw: &str, cpv: Option<&str>) -> Result<Mercado> {
        let NifParseOutcome::Accepted { nif, .. } = parse_collective_nif(raw) else {
            return Err(NifrsError::InvalidOrFilteredNif(
                "indica um NIF coletivo válido".into(),
            ));
        };
        let cpv = cpv.map(normalizar_cpv).transpose()?;
        let _read = self.read_snapshot()?;
        let Some(nome) = self.nome_mercado(&nif)? else {
            return Err(NifrsError::EntityNotFound);
        };
        let (ano_inicio, ano_fim) = self.conn.query_row(
            "SELECT (SELECT MIN(ano) FROM base_contratos WHERE ano>0),
                    (SELECT MAX(ano) FROM base_contratos)",
            [],
            |r| Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, Option<i64>>(1)?)),
        )?;
        let construida = self
            .conn
            .query_row("SELECT value FROM meta WHERE key='built_at'", [], |r| {
                r.get::<_, String>(0)
            })
            .optional()?
            .and_then(|date| date.get(..4)?.parse::<i64>().ok());

        let mut concentracao = vec![];
        let mut comparacao = vec![];
        for papeis in PAPEIS {
            let contratos = self.contratos_mercado(&nif, papeis, None)?;
            if contratos.itens.is_empty() {
                continue;
            }
            let anos: BTreeSet<i64> = contratos
                .itens
                .iter()
                .map(|c| c.ano)
                .filter(|ano| *ano > 0)
                .collect();
            concentracao.push(ConcentracaoPapel {
                papel: papeis.0,
                periodo: self.concentracao(&contratos, None, false)?,
                anos: anos
                    .into_iter()
                    .map(|ano| {
                        let partial = construida.is_some_and(|built| ano >= built);
                        self.concentracao(&contratos, Some(ano), partial)
                    })
                    .collect::<Result<_>>()?,
            });
            if self.caps.v10 {
                comparacao.extend(self.comparar_mercado(&nif, papeis, cpv.as_deref())?);
            }
        }
        Ok(Mercado {
            nif,
            nome,
            ano_inicio,
            ano_fim,
            concentracao,
            comparacao,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    const EU: &str = "506811913";
    // NIF coletivos válidos, atribuídos a nomes fictícios.
    const OUTRAS: [&str; 7] = [
        "500100144",
        "500391670",
        "504615947",
        "508085888",
        "516010085",
        "506362299",
        "508142156",
    ];

    fn base() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        crate::schema::init_schema(&c).unwrap();
        for nif in OUTRAS.iter().chain([&EU]) {
            c.execute(
                "INSERT INTO entidades(nif,kind,nome_principal) VALUES(?1,'pessoa_coletiva','E'||?1)",
                [nif],
            )
            .unwrap();
        }
        c.execute(
            "INSERT INTO meta(key,value) VALUES('built_at','2026-12-27T00:00:00Z')",
            [],
        )
        .unwrap();
        c
    }

    fn contrato(
        c: &Connection,
        id: &str,
        ano: i64,
        preco: f64,
        tipo: &str,
        cpv: &[&str],
        partes: &[(&str, &str)],
    ) {
        c.execute(
            "INSERT INTO base_contratos(id_contrato,ano,preco_contratual,tipo_procedimento) VALUES(?1,?2,?3,?4)",
            params![id, ano, preco, tipo],
        )
        .unwrap();
        for code in cpv {
            c.execute("INSERT INTO base_contrato_cpv VALUES(?1,?2)", [id, code])
                .unwrap();
        }
        for (nif, papel) in partes {
            c.execute(
                "INSERT INTO base_contrato_partes(id_contrato,nif,papel) VALUES(?1,?2,?3)",
                [id, nif, papel],
            )
            .unwrap();
        }
    }

    #[test]
    fn annual_concentration_matches_the_analysis_and_counts_joint_contracts_once() {
        let c = base();
        let (s, b) = ("adjudicatario", "adjudicante");
        contrato(
            &c,
            "1",
            2025,
            60.0,
            "Concurso público",
            &[],
            &[(EU, s), (OUTRAS[0], b), (OUTRAS[1], b), (OUTRAS[0], b)],
        );
        contrato(
            &c,
            "2",
            2025,
            40.0,
            "Ajuste Direto",
            &[],
            &[(EU, s), (OUTRAS[2], b)],
        );
        contrato(
            &c,
            "3",
            2026,
            100.0,
            "Ajuste Direto",
            &[],
            &[(EU, s), (OUTRAS[3], b)],
        );
        contrato(&c, "4", 2026, 100.0, "Ajuste Direto", &[], &[(EU, s)]);
        let db = Database::from_connection(c, ":memory:".into()).unwrap();
        let report = db.market(EU, None).unwrap();
        assert_eq!(report.concentracao.len(), 1);
        assert!(report.comparacao.is_empty());
        let role = &report.concentracao[0];
        let year = &role.anos[0];
        assert_eq!(
            (year.ano, year.contratos, year.contrapartes),
            (Some(2025), 2, 3)
        );
        assert_eq!(year.top1_pct, Some(60.0));
        // A soma simples das três quotas daria 160%.
        assert_eq!(year.top3_pct, Some(100.0));
        assert!(!year.parcial);
        assert_eq!(year.principal.as_ref().unwrap().nif, OUTRAS[0]);
        let last = &role.anos[1];
        assert!(last.parcial);
        assert_eq!(
            (last.top1_pct, last.contratos_sem_contraparte),
            (Some(50.0), 1)
        );
        let analysis = db.entity_analytics(EU, 3).unwrap().unwrap();
        let signals = analysis.analise.base_como_adjudicatario.unwrap();
        assert_eq!(role.periodo.top1_pct, signals.concentracao_top1_pct);
        assert_eq!(role.periodo.top3_pct, signals.concentracao_top3_pct);
        assert_eq!(role.periodo.contratos, signals.total_contratos);
    }

    #[test]
    fn peers_share_the_category_and_the_order_of_magnitude() {
        let c = base();
        c.execute(
            "INSERT INTO base_cpv VALUES('33600000-6','Produtos farmacêuticos')",
            [],
        )
        .unwrap();
        let (s, b) = ("adjudicatario", "adjudicante");
        let buyer = OUTRAS[0];
        for (i, nif) in OUTRAS[1..6].iter().chain([&EU]).enumerate() {
            for n in 0..3 {
                // Dois códigos do mesmo grupo não duplicam o contrato.
                contrato(
                    &c,
                    &format!("{i}-{n}"),
                    2025,
                    100.0 + i as f64,
                    if n == 0 {
                        "Ajuste Direto"
                    } else {
                        "Concurso público"
                    },
                    &["33600000-6", "33690000-3"],
                    &[(nif, s), (buyer, b)],
                );
            }
        }
        // Valor mais de dez vezes superior.
        for n in 0..3 {
            contrato(
                &c,
                &format!("g{n}"),
                2025,
                5000.0,
                "Concurso público",
                &["33600000-6"],
                &[(OUTRAS[6], s), (buyer, b)],
            );
        }
        let db = Database::from_connection(c, ":memory:".into()).unwrap();
        let report = db.market(EU, None).unwrap();
        let cmp = &report.comparacao[0];
        assert_eq!(
            (cmp.cpv.as_str(), cmp.descricao.as_str()),
            ("336", "Produtos farmacêuticos")
        );
        assert_eq!((cmp.contratos, cmp.posicao, cmp.entidades), (3, 2, 7));
        assert_eq!(cmp.contratos_sem_contraparte, 0);
        assert_eq!(cmp.valor_total, 315.0);
        assert_eq!(cmp.quota_valor_pct, Some(cents(315.0 / 16845.0 * 100.0)));
        assert_eq!(cmp.semelhantes.len(), 5);
        assert!(
            cmp.semelhantes
                .iter()
                .all(|x| x.nif != OUTRAS[6] && x.nif != EU)
        );
        assert_eq!(cmp.semelhantes[0].valor_total, 312.0);
        let mean = &cmp.metricas[1];
        assert_eq!(
            (mean.nome, mean.valor, mean.mediana),
            ("valor_medio", Some(105.0), Some(102.0))
        );
        assert_eq!(cmp.metricas[4].valor, Some(33.3));

        // O comprador também é comparado, mas sem entidades suficientes.
        let other = db.market(buyer, Some("33600000-6")).unwrap();
        assert_eq!(other.comparacao[0].papel, b);
        assert!(
            other.comparacao[0].metricas.is_empty() && other.comparacao[0].semelhantes.is_empty()
        );
        assert!(db.market(EU, Some("45")).unwrap().comparacao.is_empty());
        assert!(db.market(EU, Some("abc")).is_err());
        assert!(db.market("123456789", None).is_err());
    }

    #[test]
    fn the_default_category_has_the_most_value_among_recurring_ones() {
        let c = base();
        let (s, b) = ("adjudicatario", "adjudicante");
        for n in 0..5 {
            contrato(
                &c,
                &format!("a{n}"),
                2025,
                10.0,
                "",
                &["75100000-7"],
                &[(EU, s), (OUTRAS[0], b)],
            );
        }
        for n in 0..3 {
            contrato(
                &c,
                &format!("b{n}"),
                2025,
                100.0,
                "",
                &["45200000-9"],
                &[(EU, s), (OUTRAS[0], b)],
            );
        }
        contrato(
            &c,
            "c",
            2025,
            9000.0,
            "",
            &["30200000-1"],
            &[(EU, s), (OUTRAS[0], b)],
        );
        let db = Database::from_connection(c, ":memory:".into()).unwrap();
        assert!(db.caps.has_contratos_resumo);
        let report = db.market(EU, None).unwrap();
        let found: Vec<_> = report.comparacao[0]
            .categorias
            .iter()
            .map(|x| (x.cpv.as_str(), x.contratos, x.valor_total))
            .collect();
        assert_eq!(
            found,
            [("452", 3, 300.0), ("751", 5, 50.0), ("302", 1, 9000.0)]
        );
        assert_eq!(report.comparacao[0].cpv, "452");

        // Uma base anterior, sem o índice, dá o mesmo resultado.
        db.conn
            .execute_batch("DROP INDEX idx_base_contratos_resumo")
            .unwrap();
        let old = Database::from_connection(db.conn, ":memory:".into()).unwrap();
        assert!(!old.caps.has_contratos_resumo);
        assert_eq!(old.market(EU, None).unwrap(), report);
    }

    #[test]
    fn cpv_codes_keep_their_level() {
        for (raw, expected) in [
            ("336", "336"),
            (" 33600000-6 ", "336"),
            ("30000000-9", "30"),
            ("300", "300"),
            ("33690000", "3369"),
            ("33651100-9", "336511"),
        ] {
            assert_eq!(normalizar_cpv(raw).unwrap(), expected);
        }
        for raw in [
            "",
            "3",
            "336-1",
            "33600000-",
            "33600000-x",
            "336000000",
            "33%",
        ] {
            assert!(normalizar_cpv(raw).is_err(), "{raw}");
        }
        assert_eq!(quantile(&[1.0, 2.0, 3.0, 10.0], 0.5), Some(2.5));
        assert_eq!(quantile(&[], 0.5), None);
    }
}
