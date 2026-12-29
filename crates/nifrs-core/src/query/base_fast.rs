//! Motor unificado de passagem única para dados e analítica do Portal BASE por NIF.
//!
//! Em vez de executar 8–10 varrimentos independentes sobre `base_contrato_partes` e
//! `base_contratos` (com chamadas FFI `nifrs_fold` por contrato e múltiplos *Temp B-trees*),
//! consolida modificações, contratos, sinais de procedimento, rede de parceiros, concentração
//! Top-1/Top-3 e indicadores CCP em apenas:
//! 1. Uma consulta focada em `base_modificacoes` (só toca em contratos efetivamente modificados);
//! 2. Uma leitura ligeira de `base_contratos` (apenas colunas numéricas/classificação + chave de ordenação);
//! 3. Uma varredura *covering-index* de `base_contrato_partes` (sem voltar a `base_contratos`);
//! 4. *Point-lookups* por PK apenas para os `<= limit` contratos e `<= top_n` parceiros vencedores.

mod contratos;

use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet};

use rusqlite::{OptionalExtension, params};

/// Soma compensada de Kahan–Babuška–Neumaier (equivalente ao `SUM()` compensado do SQLite),
/// evitando erros de arredondamento `f64` que poderiam disparar falsos alertas em limiares
/// exatos (ex.: `16358.37 + 2857.25 + 784.38 == 20000.0`).
#[derive(Default, Clone, Copy, Debug)]
struct KahanSum {
    sum: f64,
    comp: f64,
}

impl KahanSum {
    #[inline]
    fn add(&mut self, x: f64) {
        let t = self.sum + x;
        if self.sum.abs() >= x.abs() {
            self.comp += (self.sum - t) + x;
        } else {
            self.comp += (x - t) + self.sum;
        }
        self.sum = t;
    }

    #[inline]
    fn total(self) -> f64 {
        self.sum + self.comp
    }
}

use super::{
    BaseContractItem, BaseHistoricalTotals, BaseModificacoesSummary, BaseProcurementSignals,
    BaseRoleContracts, ConcentrationAlert, Database, DirectAwardThresholdCluster, PartnerSummary,
    PortalBaseSummary, ProcurementIndicators, SignificantModificationAlert, SingleBidderStats,
    round1,
};
use crate::error::Result;
use crate::nif::sanitize_cp1252_control_chars;

pub(super) struct BaseEntityBundle {
    pub portal_base: Option<PortalBaseSummary>,
    pub base_como_adjudicatario: Option<BaseProcurementSignals>,
    pub base_como_adjudicante: Option<BaseProcurementSignals>,
    pub top_compradores_base: Vec<PartnerSummary>,
    pub top_fornecedores_base: Vec<PartnerSummary>,
    pub indicadores_contratacao: Option<ProcurementIndicators>,
}

/// Verifica sem alocações se `haystack` (texto PT) contém `needle_ascii_lower` (ASCII minúsculo sem acentos).
#[inline]
pub(super) fn contains_folded_pt(haystack: &str, needle_ascii_lower: &[u8]) -> bool {
    if needle_ascii_lower.is_empty() {
        return true;
    }
    // Converte num pequeno buffer de stack (evita alocação no heap para strings curtas de procedimento/tipo)
    let mut stack = [0u8; 256];
    let mut heap = Vec::new();
    let mut len = 0usize;
    let use_heap = haystack.len() > stack.len();
    if use_heap {
        heap.reserve(haystack.len());
    }

    let mut push_byte = |b: u8| {
        if use_heap {
            heap.push(b);
        } else if len < stack.len() {
            stack[len] = b;
            len += 1;
        }
    };

    if haystack.is_ascii() {
        for &b in haystack.as_bytes() {
            push_byte(b.to_ascii_lowercase());
        }
    } else {
        for c in haystack.chars() {
            if c.is_ascii() {
                push_byte(c.to_ascii_lowercase() as u8);
            } else {
                let mapped = match c {
                    'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => b'a',
                    'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => b'e',
                    'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => b'i',
                    'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => b'o',
                    'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => b'u',
                    'ç' | 'Ç' => b'c',
                    'ñ' | 'Ñ' => b'n',
                    _ => 0x01, // separador neutro não-ASCII
                };
                push_byte(mapped);
            }
        }
    }

    let slice = if use_heap {
        heap.as_slice()
    } else {
        &stack[..len]
    };
    slice
        .windows(needle_ascii_lower.len())
        .any(|w| w == needle_ascii_lower)
}

const CCP_DECIMAL_PLACES: i32 = 18;
const CCP_DECIMAL_SCALE: i128 = 1_000_000_000_000_000_000;

/// Converte um `f64` positivo finito (`0 < v < 30_000`) na sua representação decimal mais curta
/// exata em escala `10^18`, devolvendo `(unidades_1e18, tem_residuo_positivo_abaixo_1e_18)`.
///
/// Evita simultaneamente a deriva binária `f64` em somas exatas (ex.: `2364.78 + 16652.33 + 982.89
/// == 20000.00`) e qualquer truncatura de frações de cêntimo ou sub-micro-euro (ex.: `10000.0000004`).
fn f64_to_exact_decimal_1e18(v: f64) -> (i128, bool) {
    use std::fmt::Write as _;

    struct StackBuf {
        buf: [u8; 40],
        len: usize,
    }
    impl std::fmt::Write for StackBuf {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            let bytes = s.as_bytes();
            let take = bytes.len().min(self.buf.len() - self.len);
            self.buf[self.len..self.len + take].copy_from_slice(&bytes[..take]);
            self.len += take;
            Ok(())
        }
    }

    let mut sb = StackBuf {
        buf: [0u8; 40],
        len: 0,
    };
    let _ = write!(&mut sb, "{v:e}");
    let s = std::str::from_utf8(&sb.buf[..sb.len]).unwrap_or("0e0");
    let Some((mantissa, exp_str)) = s.split_once('e') else {
        return (0, false);
    };
    let exp: i32 = exp_str.parse().unwrap_or(0);

    let mut total: i128 = 0;
    let mut has_sub_unit = false;
    let mut digit_idx: i32 = 0;
    for b in mantissa.bytes() {
        if !b.is_ascii_digit() {
            continue;
        }
        let d = (b - b'0') as i128;
        let power = exp - digit_idx + CCP_DECIMAL_PLACES;
        if d != 0 {
            if (0..=30).contains(&power) {
                total = total.saturating_add(d * 10_i128.pow(power as u32));
            } else if power < 0 {
                has_sub_unit = true;
            }
        }
        digit_idx += 1;
    }
    (total, has_sub_unit)
}

#[derive(Default)]
struct ModContractAgg {
    num_mods: u64,
    has_contract_row: bool,
    min_papel: Option<&'static str>,
    ano: Option<i64>,
    objeto: Option<String>,
    preco_contratual: Option<f64>,
    prazo_execucao: Option<i64>,
    preco_final_key: Option<(String, i64)>,
    preco_final: Option<f64>,
    prazo_final_key: Option<(String, i64)>,
    prazo_final: Option<i64>,
}

struct ModSummaryResult {
    summary: BaseModificacoesSummary,
    by_contract: BTreeMap<String, ModContractAgg>,
    derrapagens: Vec<SignificantModificationAlert>,
}

#[derive(Default)]
struct RoleAcc {
    total_contratos: u64,
    valor_total: KahanSum,
    ad_count: u64,
    ad_val: KahanSum,
    cp_count: u64,
    cp_val: KahanSum,
    conc_count: u64,
    conc_val: KahanSum,
    mod_count: u64,
    var_base_sum: KahanSum,
    var_base_n: u64,
    concorrentes_sum: f64,
    concorrentes_n: u64,
    convidados_sum: f64,
    convidados_n: u64,
    eco_count: u64,
    mec_count: u64,
    sb_total: u64,
    sb_single: u64,
    sb_val: KahanSum,
}

#[derive(Clone)]
struct ContractLight {
    idx: u32,
    preco: f64,
    ano: Option<i64>,
    ad_eligible: bool,
    is_empreitada: bool,
}

#[derive(Clone)]
struct TopContractKey {
    sort_date: String,
    preco: f64,
    id_contrato: String,
}

impl PartialEq for TopContractKey {
    fn eq(&self, other: &Self) -> bool {
        self.sort_date == other.sort_date
            && self.preco.to_bits() == other.preco.to_bits()
            && self.id_contrato == other.id_contrato
    }
}

impl Eq for TopContractKey {}

impl PartialOrd for TopContractKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl TopContractKey {
    fn cmp_fields(&self, date: &str, price: f64, id: &str) -> Ordering {
        self.sort_date
            .as_str()
            .cmp(date)
            .then_with(|| self.preco.total_cmp(&price))
            .then_with(|| id.cmp(&self.id_contrato))
    }
}

impl Ord for TopContractKey {
    fn cmp(&self, other: &Self) -> Ordering {
        self.cmp_fields(&other.sort_date, other.preco, &other.id_contrato)
    }
}

impl Database {
    /// Versão rápida (1 consulta) dos totais de modificações BASE para `load_compact_summary`.
    pub(super) fn load_base_modificacoes_totals(&self, nif: &str) -> Result<(u64, f64)> {
        let res = self.load_base_modificacoes_unified(nif, 0, 0)?;
        Ok((
            res.summary.total_modificacoes,
            res.summary.delta_preco_total,
        ))
    }

    /// Executa a passagem unificada sobre Portal BASE (resumo + contratos + modificações + anúncios +
    /// sinais analíticos + rede de parceiros + indicadores CCP).
    pub(super) fn load_base_and_analytics_unified(
        &self,
        nif: &str,
        contracts_limit: usize,
        mod_limit: usize,
        top_n: usize,
        indicators_limit: usize,
        include_portal_base: bool,
    ) -> Result<BaseEntityBundle> {
        let fetch_n = top_n.max(3);

        // 1. Modificações (só toca nos contratos efetivamente modificados)
        let mod_res = self.load_base_modificacoes_unified(
            nif,
            if include_portal_base { mod_limit } else { 0 },
            indicators_limit,
        )?;

        // 2. Passagem única ligeira sobre contratos BASE da entidade (ambos os papéis)
        let has_v4 = self.caps.has_base_v4_preco_base;
        let has_conc = self.caps.has_base_v4_num_concorrentes;
        let has_crit = self.caps.has_base_v4_criterios_materiais;
        let has_tc = self.caps.has_base_v4_tipo_contrato;

        let col_preco_base = if has_v4 { "c.preco_base" } else { "NULL" };
        let col_num_conc = if has_v4 || has_conc {
            "c.num_concorrentes"
        } else {
            "NULL"
        };
        let col_num_conv = if has_v4 { "c.num_convidados" } else { "NULL" };
        let col_eco = if has_v4 { "c.ecologico" } else { "0" };
        let col_mec = if has_v4 { "c.tipo_mec" } else { "NULL" };
        let col_crit = if has_crit {
            "c.criterios_materiais"
        } else {
            "0"
        };
        let col_tc = if has_tc { "c.tipo_contrato" } else { "NULL" };

        let contracts_sql = format!(
            r#"
            SELECT p.papel, c.id_contrato, c.ano, c.preco_contratual,
                   c.data_celebracao, c.data_publicacao, c.tipo_procedimento,
                   {col_preco_base}, {col_num_conc}, {col_num_conv},
                   {col_eco}, {col_mec}, {col_crit}, {col_tc}
            FROM (
                SELECT DISTINCT papel, id_contrato
                FROM base_contrato_partes
                WHERE nif = ?1 AND papel IN ('adjudicatario', 'adjudicante')
            ) p
            JOIN base_contratos c ON c.id_contrato = p.id_contrato
            "#
        );

        // A maioria dos contratos repete um pequeno conjunto de procedimentos.
        let mut procedures = HashMap::<String, (bool, bool, bool)>::new();
        let mut role_acc = [RoleAcc::default(), RoleAcc::default()];
        let mut top_heaps: [BinaryHeap<Reverse<TopContractKey>>; 2] =
            [BinaryHeap::new(), BinaryHeap::new()];
        let mut contracts_by_id: HashMap<String, ContractLight> = HashMap::new();
        let mut contract_prices: Vec<f64> = Vec::new();

        {
            let mut stmt = self.conn.prepare_cached(&contracts_sql)?;
            let mut rows = stmt.query([nif])?;
            while let Some(r) = rows.next()? {
                let papel_str = r.get_ref(0)?.as_str().map_err(rusqlite::Error::from)?;
                let role_idx = if papel_str == "adjudicatario" { 0 } else { 1 };
                let id_contrato: String = r.get(1)?;
                let ano: Option<i64> = r.get(2)?;
                let preco_opt: Option<f64> = r.get(3)?;
                let preco_val = preco_opt.unwrap_or(0.0);
                let tipo_proc = r
                    .get_ref(6)?
                    .as_str_or_null()
                    .map_err(rusqlite::Error::from)?;
                let preco_base: Option<f64> = r.get(7)?;
                let num_conc: Option<i64> = r.get(8)?;
                let num_conv: Option<i64> = r.get(9)?;
                let eco: Option<i64> = r.get(10)?;
                let tipo_mec = r
                    .get_ref(11)?
                    .as_str_or_null()
                    .map_err(rusqlite::Error::from)?;
                let crit_mat: Option<i64> = r.get(12)?;
                let tipo_contrato = r
                    .get_ref(13)?
                    .as_str_or_null()
                    .map_err(rusqlite::Error::from)?;

                let procedure = tipo_proc.unwrap_or_default();
                let (is_ad, is_cp, is_conc) = if let Some(&flags) = procedures.get(procedure) {
                    flags
                } else {
                    let flags = (
                        contains_folded_pt(procedure, b"ajuste direto"),
                        contains_folded_pt(procedure, b"consulta previa"),
                        contains_folded_pt(procedure, b"concurso"),
                    );
                    if procedures.len() < 64 {
                        procedures.insert(procedure.to_owned(), flags);
                    }
                    flags
                };

                let acc = &mut role_acc[role_idx];
                acc.total_contratos += 1;
                acc.valor_total.add(preco_val);
                if is_ad {
                    acc.ad_count += 1;
                    acc.ad_val.add(preco_val);
                }
                if is_cp {
                    acc.cp_count += 1;
                    acc.cp_val.add(preco_val);
                }
                if is_conc {
                    acc.conc_count += 1;
                    acc.conc_val.add(preco_val);
                }
                if mod_res.by_contract.contains_key(&id_contrato) {
                    acc.mod_count += 1;
                }
                if has_v4 {
                    if let (Some(pb), Some(pc)) = (preco_base, preco_opt)
                        && pb > 0.0
                    {
                        acc.var_base_sum.add((pc - pb) * 100.0 / pb);
                        acc.var_base_n += 1;
                    }
                    if let Some(nc) = num_conc {
                        acc.concorrentes_sum += nc as f64;
                        acc.concorrentes_n += 1;
                    }
                    if let Some(nv) = num_conv {
                        acc.convidados_sum += nv as f64;
                        acc.convidados_n += 1;
                    }
                    if eco == Some(1) {
                        acc.eco_count += 1;
                    }
                    if tipo_mec.is_some_and(|s| !s.is_empty()) {
                        acc.mec_count += 1;
                    }
                }
                if has_conc
                    && is_conc
                    && let Some(nc) = num_conc
                {
                    acc.sb_total += 1;
                    if nc == 1 {
                        acc.sb_single += 1;
                        acc.sb_val.add(preco_val);
                    }
                }

                if include_portal_base && contracts_limit > 0 {
                    let sort_date = r
                        .get_ref(4)?
                        .as_str_or_null()
                        .map_err(rusqlite::Error::from)?
                        .or(r
                            .get_ref(5)?
                            .as_str_or_null()
                            .map_err(rusqlite::Error::from)?)
                        .unwrap_or_default();
                    let heap = &mut top_heaps[role_idx];
                    // Só copiar a data e o ID se o contrato entrar na lista.
                    let key = || {
                        Reverse(TopContractKey {
                            sort_date: sort_date.to_owned(),
                            preco: preco_val,
                            id_contrato: id_contrato.clone(),
                        })
                    };
                    if heap.len() < contracts_limit {
                        heap.push(key());
                    } else if let Some(mut min_top) = heap.peek_mut()
                        && min_top
                            .0
                            .cmp_fields(sort_date, preco_val, &id_contrato)
                            .is_lt()
                    {
                        *min_top = key();
                    }
                }

                contracts_by_id.entry(id_contrato).or_insert_with(|| {
                    let idx = contract_prices.len() as u32;
                    contract_prices.push(preco_val);
                    let ad_eligible =
                        ano.is_some() && preco_val > 0.0 && is_ad && crit_mat.unwrap_or(0) == 0;
                    let is_empreitada = ad_eligible
                        && tipo_contrato.is_some_and(|s| contains_folded_pt(s, b"empreitada"));
                    ContractLight {
                        idx,
                        preco: preco_val,
                        ano,
                        ad_eligible,
                        is_empreitada,
                    }
                });
            }
        }

        // 3. Passagem covering-index de parceiros (sem voltar a `base_contratos`!)
        let mut role_top_partners: [Vec<(String, u64, f64)>; 2] = [Vec::new(), Vec::new()];
        let mut role_top3_pct: [Option<f64>; 2] = [None, None];
        #[derive(Default)]
        struct SplitClusterAcc {
            count: u64,
            sum_eur: KahanSum,
            sum_exact_1e18: i128,
            has_sub_unit: bool,
        }
        // Acumulação por (papel, contraparte, ano, empreitada) em representação decimal exata 10^18:
        // preserva integralmente toda a precisão decimal de `f64` (ex.: `10000.0000004`) sem
        // deriva binária em somas exatas de cêntimos (ex.: `2364.78 + 16652.33 + 982.89 = 20000.00`).
        let mut split_clusters: HashMap<(u8, String, i64, bool), SplitClusterAcc> = HashMap::new();

        for (role_idx, (my_papel, partner_papel)) in [
            ("adjudicatario", "adjudicante"),
            ("adjudicante", "adjudicatario"),
        ]
        .into_iter()
        .enumerate()
        {
            if role_acc[role_idx].total_contratos == 0 {
                continue;
            }
            let mut partner_to_pid: HashMap<String, (u32, u32)> = HashMap::new();
            let mut partner_stats: Vec<(String, u64, KahanSum)> = Vec::new();
            let mut edges: Vec<(u32, u32)> = Vec::new();

            let mut stmt = self.conn.prepare_cached(
                r#"
                SELECT p1.id_contrato, p2.nif
                FROM base_contrato_partes p1
                JOIN base_contrato_partes p2
                  ON p2.id_contrato = p1.id_contrato
                 AND p2.papel = ?3
                 AND p2.nif != ?1
                WHERE p1.nif = ?1 AND p1.papel = ?2
                ORDER BY p1.id_contrato
                "#,
            )?;
            let mut rows = stmt.query(params![nif, my_papel, partner_papel])?;

            // Só o contrato precisa de estar ordenado. Guardar o último contrato
            // por parceiro evita a ordenação temporária por NIF no SQLite e também
            // elimina duplicados não adjacentes em compras conjuntas.
            while let Some(r) = rows.next()? {
                let cid = r.get_ref(0)?.as_str().map_err(rusqlite::Error::from)?;
                let pnif = r.get_ref(1)?.as_str().map_err(rusqlite::Error::from)?;

                let Some(info) = contracts_by_id.get(cid) else {
                    continue;
                };

                let pid = if let Some((existing, last)) = partner_to_pid.get_mut(pnif) {
                    if *last == info.idx {
                        continue;
                    }
                    *last = info.idx;
                    *existing
                } else {
                    let id = partner_stats.len() as u32;
                    partner_to_pid.insert(pnif.to_owned(), (id, info.idx));
                    partner_stats.push((pnif.to_owned(), 0, KahanSum::default()));
                    id
                };

                partner_stats[pid as usize].1 += 1;
                partner_stats[pid as usize].2.add(info.preco);
                edges.push((info.idx, pid));

                if info.ad_eligible
                    && let Some(ano) = info.ano
                {
                    let limiar_eur = if info.is_empreitada {
                        30_000.0
                    } else {
                        20_000.0
                    };
                    if info.preco < limiar_eur {
                        let entry = split_clusters
                            .entry((role_idx as u8, pnif.to_owned(), ano, info.is_empreitada))
                            .or_default();
                        entry.count += 1;
                        entry.sum_eur.add(info.preco);
                        let (units, sub) = f64_to_exact_decimal_1e18(info.preco);
                        entry.sum_exact_1e18 = entry.sum_exact_1e18.saturating_add(units);
                        entry.has_sub_unit |= sub;
                    }
                }
            }

            // Ordena parceiros por valor DESC, contagem DESC
            let mut order: Vec<u32> = (0..partner_stats.len() as u32).collect();
            order.sort_by(|&a, &b| {
                let pa = &partner_stats[a as usize];
                let pb = &partner_stats[b as usize];
                pb.2.total()
                    .total_cmp(&pa.2.total())
                    .then_with(|| pb.1.cmp(&pa.1))
                    .then_with(|| pa.0.cmp(&pb.0))
            });

            // União exata Top-3 sobre contratos (sem dupla contagem em compras conjuntas)
            let role_val = role_acc[role_idx].valor_total.total();
            if role_val > 0.005 && !order.is_empty() {
                if order.len() == 1 {
                    let top1_val = partner_stats[order[0] as usize].2.total();
                    role_top3_pct[role_idx] =
                        Some(round1(((top1_val / role_val) * 100.0).min(100.0)));
                } else {
                    let top3_pids: Vec<u32> = order.iter().take(3).copied().collect();
                    let mut seen_c = vec![false; contract_prices.len()];
                    let mut top3_val = KahanSum::default();
                    for &(c_idx, pid) in &edges {
                        if top3_pids.contains(&pid) && !seen_c[c_idx as usize] {
                            seen_c[c_idx as usize] = true;
                            top3_val.add(contract_prices[c_idx as usize]);
                        }
                    }
                    role_top3_pct[role_idx] =
                        Some(round1(((top3_val.total() / role_val) * 100.0).min(100.0)));
                }
            }

            order.truncate(fetch_n);
            role_top_partners[role_idx] = order
                .into_iter()
                .map(|pid| {
                    let (pnif, cnt, sum) = &partner_stats[pid as usize];
                    (pnif.clone(), *cnt, sum.total())
                })
                .collect();
        }

        // Prepara clusters de ajustes diretos acima do limiar CCP (comparação decimal exata 10^18)
        let mut raw_clusters: Vec<(f64, u64, u8, String, i64, bool)> = split_clusters
            .into_iter()
            .filter_map(|((role_u8, pnif, ano, is_emp), acc)| {
                let limiar_units: i128 = if is_emp { 30_000 } else { 20_000 } * CCP_DECIMAL_SCALE;
                let exceeds = acc.sum_exact_1e18 > limiar_units
                    || (acc.sum_exact_1e18 == limiar_units && acc.has_sub_unit);
                if acc.count >= 2 && exceeds {
                    Some((acc.sum_eur.total(), acc.count, role_u8, pnif, ano, is_emp))
                } else {
                    None
                }
            })
            .collect();
        raw_clusters.sort_by(|a, b| {
            b.0.total_cmp(&a.0)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| a.3.cmp(&b.3))
                .then_with(|| a.4.cmp(&b.4))
                .then_with(|| a.2.cmp(&b.2))
                .then_with(|| a.5.cmp(&b.5))
        });
        raw_clusters.truncate(indicators_limit);

        // 4. Resolve nomes das entidades parceiras vencedoras (tipicamente <= 25 NIFs)
        let mut needed_nifs: HashSet<String> = HashSet::new();
        for list in &role_top_partners {
            for (pnif, _, _) in list {
                needed_nifs.insert(pnif.clone());
            }
        }
        for (_, _, _, pnif, _, _) in &raw_clusters {
            needed_nifs.insert(pnif.clone());
        }
        let mut names_map: HashMap<String, String> = HashMap::with_capacity(needed_nifs.len());
        if !needed_nifs.is_empty() {
            let mut stmt_name = self
                .conn
                .prepare_cached("SELECT nome_principal FROM entidades WHERE nif = ?1")?;
            for pnif in needed_nifs {
                if let Some(nome) = stmt_name
                    .query_row([&pnif], |r| r.get::<_, String>(0))
                    .optional()?
                {
                    names_map.insert(pnif, sanitize_cp1252_control_chars(&nome));
                }
            }
        }

        // Constrói PartnerSummary e BaseProcurementSignals para ambos os papéis
        let build_partners =
            |list: Vec<(String, u64, f64)>, role_val: f64| -> Vec<PartnerSummary> {
                list.into_iter()
                    .map(|(pnif, contagem, valor_total)| {
                        let quota_valor_pct = if role_val > 0.005 {
                            Some(round1(((valor_total / role_val) * 100.0).min(100.0)))
                        } else {
                            None
                        };
                        let nome = names_map
                            .get(&pnif)
                            .cloned()
                            .unwrap_or_else(|| pnif.clone());
                        PartnerSummary {
                            nif: pnif,
                            nome,
                            contagem,
                            valor_total,
                            quota_valor_pct,
                            fontes: vec!["Portal BASE".to_string()],
                        }
                    })
                    .collect()
            };

        let mut top_compradores_base = build_partners(
            std::mem::take(&mut role_top_partners[0]),
            role_acc[0].valor_total.total(),
        );
        let mut top_fornecedores_base = build_partners(
            std::mem::take(&mut role_top_partners[1]),
            role_acc[1].valor_total.total(),
        );

        let build_signals =
            |acc: &RoleAcc,
             partners: &[PartnerSummary],
             top3_pct: Option<f64>|
             -> (Option<BaseProcurementSignals>, Option<SingleBidderStats>) {
                if acc.total_contratos == 0 {
                    return (None, None);
                }
                let total_val = acc.valor_total.total();
                let total_f = acc.total_contratos as f64;
                let pct_count = |n: u64| round1((n as f64 / total_f) * 100.0);
                let pct_val = |v: f64| {
                    if total_val > 0.005 {
                        round1(((v / total_val) * 100.0).min(100.0))
                    } else {
                        0.0
                    }
                };
                let avg_var_base = (acc.var_base_n > 0)
                    .then(|| round1(acc.var_base_sum.total() / acc.var_base_n as f64));
                let avg_concorrentes = (acc.concorrentes_n > 0)
                    .then(|| round1(acc.concorrentes_sum / acc.concorrentes_n as f64));
                let avg_convidados = (acc.convidados_n > 0)
                    .then(|| round1(acc.convidados_sum / acc.convidados_n as f64));
                let concentracao_top1_pct = partners.first().and_then(|p| p.quota_valor_pct);

                let sig = BaseProcurementSignals {
                    total_contratos: acc.total_contratos,
                    valor_total: total_val,
                    ajustes_diretos_count: acc.ad_count,
                    ajustes_diretos_pct: pct_count(acc.ad_count),
                    ajustes_diretos_valor_pct: pct_val(acc.ad_val.total()),
                    consultas_previas_count: acc.cp_count,
                    consultas_previas_pct: pct_count(acc.cp_count),
                    consultas_previas_valor_pct: pct_val(acc.cp_val.total()),
                    concursos_count: acc.conc_count,
                    concursos_pct: pct_count(acc.conc_count),
                    concursos_valor_pct: pct_val(acc.conc_val.total()),
                    variacao_media_vs_base_pct: avg_var_base,
                    media_concorrentes: avg_concorrentes,
                    media_convidados: avg_convidados,
                    contratos_modificados_count: acc.mod_count,
                    contratos_modificados_pct: pct_count(acc.mod_count),
                    contratos_ecologicos_count: acc.eco_count,
                    contratos_ecologicos_pct: pct_count(acc.eco_count),
                    contratos_regime_especial_count: acc.mec_count,
                    concentracao_top1_pct,
                    concentracao_top3_pct: top3_pct,
                };
                let sb = if has_conc && acc.sb_single > 0 && acc.sb_total > 0 {
                    Some(SingleBidderStats {
                        total_concursos_com_dados: acc.sb_total,
                        concursos_1_concorrente: acc.sb_single,
                        pct_1_concorrente: round1(
                            (acc.sb_single as f64 / acc.sb_total as f64) * 100.0,
                        ),
                        valor_1_concorrente: (acc.sb_val.total() * 100.0).round() / 100.0,
                    })
                } else {
                    None
                };
                (Some(sig), sb)
            };

        let (base_como_adjudicatario, sb_adj) =
            build_signals(&role_acc[0], &top_compradores_base, role_top3_pct[0]);
        let (base_como_adjudicante, sb_buy) =
            build_signals(&role_acc[1], &top_fornecedores_base, role_top3_pct[1]);

        top_compradores_base.truncate(top_n);
        top_fornecedores_base.truncate(top_n);

        // Indicadores de contratação
        let indicadores_contratacao =
            if base_como_adjudicatario.is_none() && base_como_adjudicante.is_none() {
                None
            } else {
                let ajustes_diretos_acima_limiar: Vec<DirectAwardThresholdCluster> = raw_clusters
                    .into_iter()
                    .map(|(valor_total, num_contratos, role_u8, pnif, ano, is_emp)| {
                        let limiar = if is_emp { 30_000.0 } else { 20_000.0 };
                        let categoria = if is_emp {
                            "empreitada"
                        } else {
                            "bens_servicos"
                        };
                        let papel_entidade = if role_u8 == 0 {
                            "adjudicatario"
                        } else {
                            "adjudicante"
                        };
                        let valor_medio = if num_contratos > 0 {
                            ((valor_total / num_contratos as f64) * 100.0).round() / 100.0
                        } else {
                            0.0
                        };
                        let contraparte_nome = names_map
                            .get(&pnif)
                            .cloned()
                            .unwrap_or_else(|| pnif.clone());
                        DirectAwardThresholdCluster {
                            papel_entidade: papel_entidade.to_string(),
                            contraparte_nif: pnif,
                            contraparte_nome,
                            ano,
                            categoria: categoria.to_string(),
                            limiar_ccp_eur: limiar,
                            num_contratos,
                            valor_total: (valor_total * 100.0).round() / 100.0,
                            valor_medio,
                        }
                    })
                    .collect();

                let mut concentracoes_elevadas = Vec::new();
                for (papel, sig_opt, partners) in [
                    (
                        "adjudicatario",
                        base_como_adjudicatario.as_ref(),
                        &top_compradores_base,
                    ),
                    (
                        "adjudicante",
                        base_como_adjudicante.as_ref(),
                        &top_fornecedores_base,
                    ),
                ] {
                    if let (Some(sig), Some(top1)) = (sig_opt, partners.first())
                        && sig.total_contratos >= 3
                        && sig.valor_total > 0.005
                    {
                        let raw_ratio = top1.valor_total / sig.valor_total;
                        if raw_ratio >= 0.70 {
                            let quota_display = round1((raw_ratio * 100.0).min(100.0));
                            concentracoes_elevadas.push(ConcentrationAlert {
                                papel_entidade: papel.to_string(),
                                contraparte_nif: top1.nif.clone(),
                                contraparte_nome: top1.nome.clone(),
                                num_contratos_parceiro: top1.contagem,
                                total_contratos_papel: sig.total_contratos,
                                valor_parceiro: (top1.valor_total * 100.0).round() / 100.0,
                                quota_valor_pct: quota_display,
                            });
                        }
                    }
                }

                let ind = ProcurementIndicators {
                    ajustes_diretos_acima_limiar,
                    derrapagens_relevantes: mod_res.derrapagens,
                    concursos_concorrente_unico_adjudicatario: sb_adj,
                    concursos_concorrente_unico_adjudicante: sb_buy,
                    concentracoes_elevadas,
                };
                if ind.is_empty() { None } else { Some(ind) }
            };

        // 5. Se pedido (lookup_nif), constrói `PortalBaseSummary` buscando detalhes só dos <= limit vencedores
        let portal_base = if include_portal_base {
            let resumo_historico = self
                .conn
                .prepare_cached(
                    r#"
                    SELECT num_contratos, tot_adjudicatario, tot_valor_adjudicatario,
                           tot_adjudicante, tot_valor_adjudicante
                    FROM base_entidades_resumo
                    WHERE nif = ?1
                    "#,
                )?
                .query_row([nif], |r| {
                    Ok(BaseHistoricalTotals {
                        num_contratos: r.get::<_, i64>(0)? as u64,
                        tot_adjudicatario: r.get::<_, i64>(1)? as u64,
                        tot_valor_adjudicatario: r.get(2)?,
                        tot_adjudicante: r.get::<_, i64>(3)? as u64,
                        tot_valor_adjudicante: r.get(4)?,
                    })
                })
                .optional()?;

            let load_top_details =
                |heap: BinaryHeap<Reverse<TopContractKey>>| -> Result<Vec<BaseContractItem>> {
                    let mut ordered: Vec<TopContractKey> = heap.into_iter().map(|r| r.0).collect();
                    ordered.sort_by(|a, b| b.cmp(a));
                    if ordered.is_empty() {
                        return Ok(Vec::new());
                    }
                    let ids: Vec<&str> = ordered.iter().map(|k| k.id_contrato.as_str()).collect();
                    let mut by_id = self.fetch_base_contract_items(&ids, &mod_res.by_contract)?;
                    Ok(ordered
                        .into_iter()
                        .filter_map(|k| by_id.remove(&k.id_contrato))
                        .collect())
                };

            let [heap_adj, heap_buy] = top_heaps;
            let como_adjudicatario = BaseRoleContracts {
                total_no_periodo: role_acc[0].total_contratos,
                valor_total_contratos_no_periodo: role_acc[0].valor_total.total(),
                contratos: load_top_details(heap_adj)?,
            };
            let como_adjudicante = BaseRoleContracts {
                total_no_periodo: role_acc[1].total_contratos,
                valor_total_contratos_no_periodo: role_acc[1].valor_total.total(),
                contratos: load_top_details(heap_buy)?,
            };
            let anuncios = if self.caps.has_base_anuncios {
                self.load_base_anuncios(nif, contracts_limit)?
            } else {
                Default::default()
            };

            Some(PortalBaseSummary {
                resumo_historico,
                como_adjudicatario,
                como_adjudicante,
                modificacoes: mod_res.summary,
                anuncios,
            })
        } else {
            None
        };

        Ok(BaseEntityBundle {
            portal_base,
            base_como_adjudicatario,
            base_como_adjudicante,
            top_compradores_base,
            top_fornecedores_base,
            indicadores_contratacao,
        })
    }
}
