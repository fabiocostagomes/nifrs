use super::{Database, KahanSum, ModContractAgg, ModSummaryResult};
use crate::error::Result;
use crate::nif::sanitize_opt_text;
use crate::query::{
    BaseContractItem, BaseModificacaoItem, BaseModificacoesSummary, SignificantModificationAlert,
    compute_price_delta,
};
use rusqlite::params_from_iter;
use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet};

impl Database {
    /// Carrega modificações BASE (totais, registos limitados e derrapagens relevantes) numa única
    /// consulta SQL que só acede a `base_contratos` nos contratos efetivamente modificados.
    pub(super) fn load_base_modificacoes_unified(
        &self,
        nif: &str,
        mod_limit: usize,
        indicators_limit: usize,
    ) -> Result<ModSummaryResult> {
        if !self.caps.has_base_modificacoes {
            return Ok(ModSummaryResult {
                summary: BaseModificacoesSummary::default(),
                by_contract: BTreeMap::new(),
                derrapagens: Vec::new(),
            });
        }

        let need_text = mod_limit > 0 || indicators_limit > 0;
        let sql = if need_text {
            if self.caps.has_base_mod_subcontratados {
                r#"
                SELECT m.id, m.id_contrato, p.papel, m.data_modificacao, m.data_publicacao,
                       m.tipo_ato, m.fundamento, m.preco_alterado, m.prazo_alterado,
                       m.subcontratados, m.justif_nao_escrito,
                       c.id_contrato, c.ano, c.objeto, c.preco_contratual, c.prazo_execucao
                FROM (SELECT DISTINCT id_contrato, papel FROM base_contrato_partes WHERE nif = ?1) p
                JOIN base_modificacoes m ON m.id_contrato = p.id_contrato
                LEFT JOIN base_contratos c ON c.id_contrato = m.id_contrato
                "#
            } else {
                r#"
                SELECT m.id, m.id_contrato, p.papel, m.data_modificacao, m.data_publicacao,
                       m.tipo_ato, m.fundamento, m.preco_alterado, m.prazo_alterado,
                       NULL, NULL,
                       c.id_contrato, c.ano, c.objeto, c.preco_contratual, c.prazo_execucao
                FROM (SELECT DISTINCT id_contrato, papel FROM base_contrato_partes WHERE nif = ?1) p
                JOIN base_modificacoes m ON m.id_contrato = p.id_contrato
                LEFT JOIN base_contratos c ON c.id_contrato = m.id_contrato
                "#
            }
        } else {
            r#"
            SELECT m.id, m.id_contrato, p.papel, m.data_modificacao, NULL,
                   NULL, NULL, m.preco_alterado, m.prazo_alterado,
                   NULL, NULL,
                   c.id_contrato, NULL, NULL, c.preco_contratual, c.prazo_execucao
            FROM (SELECT DISTINCT id_contrato, papel FROM base_contrato_partes WHERE nif = ?1) p
            JOIN base_modificacoes m ON m.id_contrato = p.id_contrato
            LEFT JOIN base_contratos c ON c.id_contrato = m.id_contrato
            "#
        };

        let mut stmt = self.conn.prepare_cached(sql)?;
        let mut rows = stmt.query([nif])?;

        let mut seen_mod_ids: HashSet<i64> = HashSet::new();
        let mut by_contract: BTreeMap<String, ModContractAgg> = BTreeMap::new();
        let mut seen_reg_keys: HashSet<(i64, String)> = HashSet::new();

        struct ModRegistoKey {
            sort_date: String,
            abs_delta: f64,
            id_contrato: String,
            papel: String,
            mod_id: i64,
        }
        impl PartialEq for ModRegistoKey {
            fn eq(&self, other: &Self) -> bool {
                self.cmp(other) == Ordering::Equal
            }
        }
        impl Eq for ModRegistoKey {}
        impl PartialOrd for ModRegistoKey {
            fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                Some(self.cmp(other))
            }
        }
        impl Ord for ModRegistoKey {
            fn cmp(&self, other: &Self) -> Ordering {
                self.sort_date
                    .cmp(&other.sort_date)
                    .then_with(|| self.abs_delta.total_cmp(&other.abs_delta))
                    .then_with(|| other.id_contrato.cmp(&self.id_contrato))
                    .then_with(|| other.papel.cmp(&self.papel))
                    .then_with(|| other.mod_id.cmp(&self.mod_id))
            }
        }
        struct RawRegisto {
            key: ModRegistoKey,
            item: BaseModificacaoItem,
        }
        impl PartialEq for RawRegisto {
            fn eq(&self, other: &Self) -> bool {
                self.key == other.key
            }
        }
        impl Eq for RawRegisto {}
        impl PartialOrd for RawRegisto {
            fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                Some(self.cmp(other))
            }
        }
        impl Ord for RawRegisto {
            fn cmp(&self, other: &Self) -> Ordering {
                self.key.cmp(&other.key)
            }
        }

        let mut registos_heap: BinaryHeap<Reverse<RawRegisto>> =
            BinaryHeap::with_capacity(mod_limit.min(256));

        while let Some(r) = rows.next()? {
            let mod_id: i64 = r.get(0)?;
            let id_contrato: String = r.get(1)?;
            let papel: String = r.get(2)?;
            let data_mod: Option<String> = r.get(3)?;
            let data_pub: Option<String> = r.get(4)?;
            let preco_alterado: Option<f64> = r.get(7)?;
            let prazo_alterado: Option<i64> = r.get(8)?;
            let c_id_opt: Option<String> = r.get(11)?;
            let c_ano: Option<i64> = r.get(12)?;
            let c_objeto: Option<String> = r.get(13)?;
            let c_preco: Option<f64> = r.get(14)?;
            let c_prazo: Option<i64> = r.get(15)?;

            // `m.id` é PK de `base_modificacoes` (pertence a um único `id_contrato`), logo
            // `seen_mod_ids.insert(mod_id)` deduplica em O(1) quando a entidade aparece em ambos os papéis.
            let is_new_mod = seen_mod_ids.insert(mod_id);

            let agg = by_contract.entry(id_contrato.clone()).or_default();
            if c_id_opt.is_some() && !agg.has_contract_row {
                agg.has_contract_row = true;
                agg.ano = c_ano;
                if indicators_limit > 0 {
                    agg.objeto = c_objeto.clone();
                }
                agg.preco_contratual = c_preco;
                agg.prazo_execucao = c_prazo;
            }
            if papel == "adjudicante" {
                // "adjudicante" < "adjudicatario" lexicograficamente (MIN(papel))
                agg.min_papel = Some("adjudicante");
            } else if papel == "adjudicatario" && agg.min_papel.is_none() {
                agg.min_papel = Some("adjudicatario");
            }

            if is_new_mod {
                agg.num_mods += 1;

                let key_date = data_mod.as_deref().unwrap_or("");
                if let Some(pa) = preco_alterado {
                    let is_newer = match &agg.preco_final_key {
                        None => true,
                        Some((d, id)) => {
                            key_date > d.as_str() || (key_date == d.as_str() && mod_id > *id)
                        }
                    };
                    if is_newer {
                        agg.preco_final_key = Some((key_date.to_string(), mod_id));
                        agg.preco_final = Some(pa);
                    }
                }
                if let Some(da) = prazo_alterado {
                    let is_newer = match &agg.prazo_final_key {
                        None => true,
                        Some((d, id)) => {
                            key_date > d.as_str() || (key_date == d.as_str() && mod_id > *id)
                        }
                    };
                    if is_newer {
                        agg.prazo_final_key = Some((key_date.to_string(), mod_id));
                        agg.prazo_final = Some(da);
                    }
                }
            }

            if mod_limit > 0 && c_id_opt.is_some() && seen_reg_keys.insert((mod_id, papel.clone()))
            {
                let sort_date = data_mod
                    .as_deref()
                    .or(data_pub.as_deref())
                    .unwrap_or("")
                    .to_string();
                let abs_delta = (preco_alterado.unwrap_or(0.0) - c_preco.unwrap_or(0.0)).abs();
                let key = ModRegistoKey {
                    sort_date,
                    abs_delta,
                    id_contrato: id_contrato.clone(),
                    papel: papel.clone(),
                    mod_id,
                };
                let should_keep = registos_heap.len() < mod_limit
                    || registos_heap.peek().is_some_and(|min_r| key > min_r.0.key);
                if should_keep {
                    let (delta_preco, delta_preco_pct) =
                        compute_price_delta(c_preco, preco_alterado);
                    let delta_prazo_dias = match (c_prazo, prazo_alterado) {
                        (Some(ini), Some(fin)) if fin != ini => Some(fin - ini),
                        _ => None,
                    };
                    let entry = RawRegisto {
                        key,
                        item: BaseModificacaoItem {
                            id_contrato,
                            papel,
                            objeto: sanitize_opt_text(c_objeto),
                            data_modificacao: data_mod,
                            tipo_ato: sanitize_opt_text(r.get(5)?),
                            fundamento: sanitize_opt_text(r.get(6)?),
                            preco_inicial: c_preco,
                            preco_alterado,
                            delta_preco,
                            delta_preco_pct,
                            prazo_inicial: c_prazo,
                            prazo_alterado,
                            delta_prazo_dias,
                            subcontratados: sanitize_opt_text(r.get(9)?),
                            justif_nao_escrito: sanitize_opt_text(r.get(10)?),
                        },
                    };
                    if registos_heap.len() >= mod_limit {
                        registos_heap.pop();
                    }
                    registos_heap.push(Reverse(entry));
                }
            }
        }

        let total_modificacoes = seen_mod_ids.len() as u64;
        let total_contratos_modificados = by_contract.len() as u64;

        let mut delta_preco_total = KahanSum::default();
        let mut delta_prazo_dias_total = 0i64;

        struct ScoredDerrapagem {
            sort_dp: f64,
            sort_dd: i64,
            alert: SignificantModificationAlert,
        }
        impl PartialEq for ScoredDerrapagem {
            fn eq(&self, other: &Self) -> bool {
                self.cmp(other) == Ordering::Equal
            }
        }
        impl Eq for ScoredDerrapagem {}
        impl PartialOrd for ScoredDerrapagem {
            fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                Some(self.cmp(other))
            }
        }
        impl Ord for ScoredDerrapagem {
            fn cmp(&self, other: &Self) -> Ordering {
                self.sort_dp
                    .total_cmp(&other.sort_dp)
                    .then_with(|| self.sort_dd.cmp(&other.sort_dd))
                    .then_with(|| other.alert.id_contrato.cmp(&self.alert.id_contrato))
            }
        }
        let mut derrapagens_heap: BinaryHeap<Reverse<ScoredDerrapagem>> =
            BinaryHeap::with_capacity(indicators_limit.min(64));

        // `by_contract` é `BTreeMap` -> iteração por `id_contrato ASC` determinística + soma compensada.
        for (id_contrato, agg) in &by_contract {
            if !agg.has_contract_row {
                continue;
            }
            if let (Some(pf), Some(pc)) = (agg.preco_final, agg.preco_contratual) {
                delta_preco_total.add(pf - pc);
            }
            if let (Some(df), Some(di)) = (agg.prazo_final, agg.prazo_execucao) {
                delta_prazo_dias_total += df - di;
            }

            if indicators_limit > 0
                && let Some(meu_papel) = agg.min_papel
            {
                let price_alert = match (agg.preco_contratual, agg.preco_final) {
                    (Some(pc), Some(pf)) if pc > 0.0 => ((pf - pc) * 100.0 / pc) >= 25.0,
                    _ => false,
                };
                let prazo_alert = match (agg.prazo_execucao, agg.prazo_final) {
                    (Some(di), Some(df)) => (df - di) >= 180,
                    _ => false,
                };
                if price_alert || prazo_alert {
                    let sort_dp = match (agg.preco_contratual, agg.preco_final) {
                        (Some(pc), Some(pf)) if pc > 0.0 && pf > pc => pf - pc,
                        _ => 0.0,
                    };
                    let sort_dd = match (agg.prazo_execucao, agg.prazo_final) {
                        (Some(di), Some(df)) if df > di => df - di,
                        _ => 0,
                    };
                    let should_keep = derrapagens_heap.len() < indicators_limit
                        || derrapagens_heap.peek().is_some_and(|min_d| {
                            sort_dp
                                .total_cmp(&min_d.0.sort_dp)
                                .then_with(|| sort_dd.cmp(&min_d.0.sort_dd))
                                .then_with(|| min_d.0.alert.id_contrato.cmp(id_contrato))
                                == Ordering::Greater
                        });
                    if should_keep {
                        let (delta_preco, delta_preco_pct) =
                            compute_price_delta(agg.preco_contratual, agg.preco_final);
                        let delta_prazo_dias = match (agg.prazo_execucao, agg.prazo_final) {
                            (Some(ini), Some(fin)) if fin != ini => Some(fin - ini),
                            _ => None,
                        };
                        let entry = ScoredDerrapagem {
                            sort_dp,
                            sort_dd,
                            alert: SignificantModificationAlert {
                                id_contrato: id_contrato.clone(),
                                papel_entidade: meu_papel.to_string(),
                                ano: agg.ano,
                                objeto: sanitize_opt_text(agg.objeto.clone()),
                                preco_inicial: agg.preco_contratual,
                                preco_alterado: agg.preco_final,
                                delta_preco,
                                delta_preco_pct,
                                prazo_inicial: agg.prazo_execucao,
                                prazo_alterado: agg.prazo_final,
                                delta_prazo_dias,
                                num_modificacoes: agg.num_mods,
                            },
                        };
                        if derrapagens_heap.len() >= indicators_limit {
                            derrapagens_heap.pop();
                        }
                        derrapagens_heap.push(Reverse(entry));
                    }
                }
            }
        }

        let registos = if mod_limit > 0 {
            let mut ordered: Vec<RawRegisto> = registos_heap.into_iter().map(|r| r.0).collect();
            ordered.sort_by(|a, b| b.cmp(a));
            ordered.into_iter().map(|r| r.item).collect()
        } else {
            Vec::new()
        };

        let derrapagens = if indicators_limit > 0 {
            let mut ordered: Vec<ScoredDerrapagem> =
                derrapagens_heap.into_iter().map(|r| r.0).collect();
            ordered.sort_by(|a, b| b.cmp(a));
            ordered.into_iter().map(|d| d.alert).collect()
        } else {
            Vec::new()
        };

        Ok(ModSummaryResult {
            summary: BaseModificacoesSummary {
                total_modificacoes,
                total_contratos_modificados,
                delta_preco_total: delta_preco_total.total(),
                delta_prazo_dias_total,
                registos,
            },
            by_contract,
            derrapagens,
        })
    }

    /// Carrega os 36 campos detalhados apenas para o pequeno conjunto (`<= limit`) de contratos vencedores.
    pub(super) fn fetch_base_contract_items(
        &self,
        ids: &[&str],
        mods_by_contract: &BTreeMap<String, ModContractAgg>,
    ) -> Result<HashMap<String, BaseContractItem>> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let has_base_v4 = self.caps.has_base_v4_preco_base;
        let extra_select = if has_base_v4 {
            r#"
                   c.preco_base, c.preco_estimado, c.data_decisao_adjudicacao, c.data_fecho,
                   c.tipo_fim_contrato, c.fundamentacao, c.fundamento_ajuste_direto,
                   c.criterios_materiais, c.regime, c.tipo_mec, c.id_anuncio, c.n_anuncio,
                   c.acordo_quadro, c.centralizado, c.compra_conjunta, c.ecologico,
                   c.num_concorrentes, c.num_convidados, c.causas_altera_preco,
                   c.causas_altera_prazo, c.link_pecas
            "#
        } else {
            "NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL"
        };

        let mut out = HashMap::with_capacity(ids.len());
        // Chunks de <= 100 para não exceder limites de variáveis SQLite mesmo em exportações grandes (TUI limit=1_000_000)
        for chunk in ids.chunks(100) {
            let placeholders = (1..=chunk.len())
                .map(|i| format!("?{i}"))
                .collect::<Vec<_>>()
                .join(", ");
            let sql = format!(
                r#"
                SELECT c.id_contrato, c.ano, c.tipo_procedimento, c.objeto,
                       c.data_celebracao, c.preco_contratual, c.preco_total_efetivo,
                       c.estado, c.cpv, c.prr_linked,
                       (SELECT COUNT(DISTINCT p2.nif) FROM base_contrato_partes p2
                        WHERE p2.id_contrato = c.id_contrato AND p2.papel = 'adjudicatario'),
                       c.prazo_execucao,
                       {extra_select}
                FROM base_contratos c
                WHERE c.id_contrato IN ({placeholders})
                "#
            );
            let mut stmt = self.conn.prepare(&sql)?;
            let mut rows = stmt.query(params_from_iter(chunk.iter()))?;
            while let Some(r) = rows.next()? {
                let id_contrato: String = r.get(0)?;
                let preco_contratual: Option<f64> = r.get(5)?;
                let prazo_inicial: Option<i64> = r.get(11)?;
                let (num_modificacoes, preco_alterado_final, prazo_alterado_final) =
                    match mods_by_contract.get(&id_contrato) {
                        Some(m) => (m.num_mods, m.preco_final, m.prazo_final),
                        None => (0, None, None),
                    };
                let preco_base: Option<f64> = r.get(12)?;

                let (delta_preco, delta_preco_pct) =
                    compute_price_delta(preco_contratual, preco_alterado_final);
                let variacao_vs_base_pct = compute_price_delta(preco_base, preco_contratual).1;
                let delta_prazo_dias = match (prazo_inicial, prazo_alterado_final) {
                    (Some(ini), Some(fin)) if fin != ini => Some(fin - ini),
                    _ => None,
                };

                let item = BaseContractItem {
                    id_contrato: id_contrato.clone(),
                    ano: r.get(1)?,
                    tipo_procedimento: sanitize_opt_text(r.get(2)?),
                    objeto: sanitize_opt_text(r.get(3)?),
                    data_celebracao: r.get(4)?,
                    preco_contratual,
                    preco_total_efetivo: r.get(6)?,
                    estado: r.get(7)?,
                    cpv: r.get(8)?,
                    prr_linked: r.get::<_, i64>(9)? != 0,
                    num_adjudicatarios: r.get::<_, i64>(10)? as u64,
                    num_modificacoes,
                    preco_alterado_final,
                    delta_preco,
                    delta_preco_pct,
                    prazo_alterado_final,
                    delta_prazo_dias,
                    preco_base,
                    preco_estimado: r.get(13)?,
                    variacao_vs_base_pct,
                    data_decisao_adjudicacao: r.get(14)?,
                    data_fecho: r.get(15)?,
                    tipo_fim_contrato: r.get(16)?,
                    fundamentacao: sanitize_opt_text(r.get(17)?),
                    fundamento_ajuste_direto: sanitize_opt_text(r.get(18)?),
                    criterios_materiais: r.get::<_, Option<i64>>(19)?.map(|v| v != 0),
                    regime: r.get(20)?,
                    tipo_mec: r.get(21)?,
                    id_anuncio: r.get(22)?,
                    n_anuncio: r.get(23)?,
                    acordo_quadro: r.get(24)?,
                    centralizado: r.get::<_, Option<i64>>(25)?.map(|v| v != 0),
                    compra_conjunta: r.get::<_, Option<i64>>(26)?.map(|v| v != 0),
                    ecologico: r.get::<_, Option<i64>>(27)?.map(|v| v != 0),
                    num_concorrentes: r.get(28)?,
                    num_convidados: r.get(29)?,
                    causas_altera_preco: sanitize_opt_text(r.get(30)?),
                    causas_altera_prazo: sanitize_opt_text(r.get(31)?),
                    link_pecas: r.get(32)?,
                };
                out.insert(id_contrato, item);
            }
        }
        Ok(out)
    }
}
