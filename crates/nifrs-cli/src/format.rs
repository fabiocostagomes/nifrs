use nifrs_core::query::{DatabaseStatus, EntityProfile, RankingResult, SearchHit};

/// Formata valores em euros ao estilo legível português (ex.: `1 234 567,89 €`).
pub fn fmt_eur(v: f64) -> String {
    let neg = v < 0.0;
    let abs = v.abs();
    let cents = (abs * 100.0).round() as u64;
    let whole = cents / 100;
    let frac = cents % 100;

    let digits = whole.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        let rem = digits.len() - i;
        if i > 0 && rem.is_multiple_of(3) {
            grouped.push(' ');
        }
        grouped.push(ch);
    }

    if neg {
        format!("-{grouped},{frac:02} €")
    } else {
        format!("{grouped},{frac:02} €")
    }
}

pub fn fmt_mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
}

fn truncate(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

pub fn print_profile(p: &EntityProfile) {
    println!("================================================================================");
    println!("{}  [NIF {}]", p.nome_principal, p.nif);
    println!("Tipo: {}", p.kind.label_pt());
    let mut meta_parts = Vec::new();
    if let Some(cae) = &p.cae {
        meta_parts.push(format!("CAE: {cae}"));
    }
    if let Some(sede) = &p.sede {
        meta_parts.push(format!("Sede: {sede}"));
    }
    if let Some(pme) = p.pme {
        meta_parts.push(format!("PME: {}", if pme { "Sim" } else { "Não" }));
    }
    if let Some(pais) = &p.pais {
        meta_parts.push(format!("País: {pais}"));
    }
    if !meta_parts.is_empty() {
        println!("{}", meta_parts.join(" | "));
    }
    if !p.nomes_alternativos.is_empty() {
        println!("Outros nomes: {}", p.nomes_alternativos.join(" ; "));
    }
    if let Some(st) = &p.startup {
        println!(
            "Estatuto Startup Portugal: {} (certificado: {})",
            st.estatuto,
            st.file_date.as_deref().unwrap_or("-")
        );
    }
    println!("================================================================================");

    // PRR
    if !p.prr.totais_por_papel.is_empty() || !p.prr.contratualizacao.is_empty() {
        println!("\n[PRR — Recuperar Portugal]");
        for r in &p.prr.totais_por_papel {
            println!(
                "  • {}: {} projetos | contratado entidade: {} | pago entidade: {}",
                r.papel,
                r.num_projetos,
                fmt_eur(r.valor_contratado),
                fmt_eur(r.valor_pago)
            );
        }
        for c in &p.prr.contratualizacao {
            println!(
                "  • Contratualização {} ({}): contratualizado {} | pago {} [{}]",
                c.cd_contrato.as_deref().unwrap_or("-"),
                truncate(c.ds_contrato.as_deref().unwrap_or("-"), 55),
                fmt_eur(c.montante_contratualizado.unwrap_or(0.0)),
                fmt_eur(c.valor_pago.unwrap_or(0.0)),
                c.estado.as_deref().unwrap_or("-")
            );
        }
        for proj in &p.prr.projetos {
            let papel = proj.papel_entidade.as_deref().unwrap_or("-");
            let nome = truncate(proj.ds_projeto.as_deref().unwrap_or("-"), 65);
            let ent_v = fmt_eur(proj.entidade_valor_contratado.unwrap_or(0.0));
            let tot_v = fmt_eur(proj.projeto_valor_aprovado_total.unwrap_or(0.0));
            let nota_tag = proj
                .nota_final_candidatura
                .map(|n| format!(" [nota {n:.2}]"))
                .unwrap_or_default();
            println!(
                "    - [{}] {} | {} (entidade: {} / projeto total: {}){}",
                proj.cd_projeto, papel, nome, ent_v, tot_v, nota_tag
            );
        }
    }

    // PT2030
    if p.pt2030.total_operacoes > 0 {
        println!("\n[PT2030 — AD&C]");
        println!(
            "  Operações: {} | contratualizado entidade: {} | fundo aprovado: {} | pago: {}",
            p.pt2030.total_operacoes,
            fmt_eur(p.pt2030.entidade_valor_contratualizado_total),
            fmt_eur(p.pt2030.entidade_fundo_aprovado_total),
            fmt_eur(p.pt2030.entidade_fundo_pago_total),
        );
        for op in &p.pt2030.operacoes {
            let nome = truncate(op.nome.as_deref().unwrap_or("-"), 60);
            let cofin = op
                .cofinanciamento_pct
                .map(|v| format!(" · cofin {v:.0}%"))
                .unwrap_or_default();
            println!(
                "    - [{}] {} ({}, {:.0}%{}) | fundo entidade: {} (operação total: {}) [{}]",
                op.codigo_operacao,
                nome,
                op.papel.as_deref().unwrap_or("-"),
                op.percentagem.unwrap_or(100.0),
                cofin,
                fmt_eur(op.entidade_fundo_aprovado.unwrap_or(0.0)),
                fmt_eur(op.operacao_fundo_aprovado_total.unwrap_or(0.0)),
                op.estado.as_deref().unwrap_or("-"),
            );
        }
    }

    // PT2020 + MAR2020
    if p.pt2020.total_operacoes > 0 {
        println!("\n[PT2020 / MAR2020 — AD&C]");
        println!(
            "  Operações: {} | apoio aprovado (quota estimada): {} | executado: {}",
            p.pt2020.total_operacoes,
            fmt_eur(p.pt2020.apoio_aprovado_proporcional_estimado),
            fmt_eur(p.pt2020.apoio_executado_proporcional_estimado),
        );
        for op in &p.pt2020.operacoes {
            let nome = truncate(op.designacao.as_deref().unwrap_or("-"), 60);
            let geo = op
                .concelho
                .as_deref()
                .or(op.distrito.as_deref())
                .map(|g| format!(" · {g}"))
                .unwrap_or_default();
            println!(
                "    - [{} | {}] {} ({:.0}%{}) | apoio operação: {} [{}]",
                op.programa_fonte,
                op.codigo_operacao,
                nome,
                op.percentagem.unwrap_or(100.0),
                geo,
                fmt_eur(op.operacao_apoio_aprovado.unwrap_or(0.0)),
                op.estado.as_deref().unwrap_or("-"),
            );
        }
    }

    // Portal BASE
    let has_base = p.portal_base.resumo_historico.is_some()
        || p.portal_base.como_adjudicatario.total_no_periodo > 0
        || p.portal_base.como_adjudicante.total_no_periodo > 0;
    if has_base {
        println!("\n[Portal BASE — IMPIC]");
        if let Some(h) = &p.portal_base.resumo_historico {
            println!(
                "  Histórico acumulado: {} contratos | adjudicatário: {} ({}) | adjudicante: {} ({})",
                h.num_contratos,
                h.tot_adjudicatario,
                fmt_eur(h.tot_valor_adjudicatario),
                h.tot_adjudicante,
                fmt_eur(h.tot_valor_adjudicante),
            );
        }
        if p.portal_base.como_adjudicatario.total_no_periodo > 0 {
            println!(
                "  Contratos detalhados como adjudicatário: {} (soma contratual: {})",
                p.portal_base.como_adjudicatario.total_no_periodo,
                fmt_eur(
                    p.portal_base
                        .como_adjudicatario
                        .valor_total_contratos_no_periodo
                ),
            );
            for c in &p.portal_base.como_adjudicatario.contratos {
                let prr_tag = if c.prr_linked { " [PRR]" } else { "" };
                let cons_tag = if c.num_adjudicatarios > 1 {
                    format!(" [{} adj.]", c.num_adjudicatarios)
                } else {
                    String::new()
                };
                let extra_tag = format_contract_extra_tags(c);
                let mod_tag = format_contract_mod_tag(c.delta_preco_pct, c.delta_prazo_dias);
                println!(
                    "    - #{} ({}) {} | {}{}{}{}{}",
                    c.id_contrato,
                    c.data_celebracao.as_deref().unwrap_or("-"),
                    fmt_eur(c.preco_contratual.unwrap_or(0.0)),
                    truncate(c.objeto.as_deref().unwrap_or("-"), 56),
                    prr_tag,
                    cons_tag,
                    extra_tag,
                    mod_tag,
                );
            }
        }
        if p.portal_base.como_adjudicante.total_no_periodo > 0 {
            println!(
                "  Contratos detalhados como adjudicante: {} (soma contratual: {})",
                p.portal_base.como_adjudicante.total_no_periodo,
                fmt_eur(
                    p.portal_base
                        .como_adjudicante
                        .valor_total_contratos_no_periodo
                ),
            );
            for c in &p.portal_base.como_adjudicante.contratos {
                let extra_tag = format_contract_extra_tags(c);
                let mod_tag = format_contract_mod_tag(c.delta_preco_pct, c.delta_prazo_dias);
                println!(
                    "    - #{} ({}) {} | {}{}{}",
                    c.id_contrato,
                    c.data_celebracao.as_deref().unwrap_or("-"),
                    fmt_eur(c.preco_contratual.unwrap_or(0.0)),
                    truncate(c.objeto.as_deref().unwrap_or("-"), 60),
                    extra_tag,
                    mod_tag,
                );
            }
        }
        if p.portal_base.modificacoes.total_modificacoes > 0 {
            let m = &p.portal_base.modificacoes;
            println!(
                "  Modificações contratuais: {} ({} contratos) | desvio preço líquido: {} | desvio prazo: {:+} dias",
                m.total_modificacoes,
                m.total_contratos_modificados,
                fmt_eur(m.delta_preco_total),
                m.delta_prazo_dias_total,
            );
            for item in &m.registos {
                let delta_p = item
                    .delta_preco
                    .map(|d| {
                        let pct = item
                            .delta_preco_pct
                            .map(|p| format!(" ({p:+.1}%)"))
                            .unwrap_or_default();
                        format!(" preço {}{}", fmt_eur(d), pct)
                    })
                    .unwrap_or_default();
                let delta_d = item
                    .delta_prazo_dias
                    .map(|d| format!(" prazo {d:+}d"))
                    .unwrap_or_default();
                println!(
                    "    - #{} ({}, {}){}{} | {}",
                    item.id_contrato,
                    item.data_modificacao.as_deref().unwrap_or("-"),
                    item.papel,
                    delta_p,
                    delta_d,
                    truncate(
                        item.fundamento
                            .as_deref()
                            .or(item.objeto.as_deref())
                            .unwrap_or("-"),
                        55
                    ),
                );
            }
        }
    }

    // Subvenções & Doações IGF
    if p.subvencoes.total_recebidas > 0 || p.subvencoes.total_concedidas > 0 {
        println!("\n[Subvenções & Doações — IGF]");
        if p.subvencoes.total_recebidas > 0 {
            println!(
                "  Recebidas: {} registos | total: {}",
                p.subvencoes.total_recebidas,
                fmt_eur(p.subvencoes.valor_total_recebido)
            );
            for s in &p.subvencoes.recebidas {
                println!(
                    "    - [{} | {}] {} de {} — {}",
                    s.ano,
                    s.tipo,
                    fmt_eur(s.valor.unwrap_or(0.0)),
                    truncate(s.contraparte_nome.as_deref().unwrap_or("-"), 35),
                    truncate(s.finalidade.as_deref().unwrap_or("-"), 45),
                );
            }
        }
        if p.subvencoes.total_concedidas > 0 {
            println!(
                "  Concedidas (enquanto entidade pública): {} registos | total: {}",
                p.subvencoes.total_concedidas,
                fmt_eur(p.subvencoes.valor_total_concedido)
            );
        }
    }

    // Benefícios Fiscais (AT — Art.º 15.º-A do EBF)
    if p.beneficios_fiscais.total_registos > 0 {
        let bf = &p.beneficios_fiscais;
        let years_label = if bf.anos_abrangidos.is_empty() {
            String::new()
        } else {
            let min_y = bf.anos_abrangidos.iter().min().copied().unwrap_or(0);
            let max_y = bf.anos_abrangidos.iter().max().copied().unwrap_or(0);
            if min_y == max_y {
                format!(" ({min_y})")
            } else {
                format!(" ({min_y}–{max_y})")
            }
        };
        println!("\n[Benefícios Fiscais — AT (Art.º 15.º-A EBF){years_label}]");
        println!(
            "  Total líquido: {} em {} registos",
            fmt_eur(bf.valor_total),
            bf.total_registos
        );
        if !bf.totais_por_imposto.is_empty() {
            let imp_parts: Vec<String> = bf
                .totais_por_imposto
                .iter()
                .map(|i| {
                    format!(
                        "{}: {} ({})",
                        i.imposto,
                        fmt_eur(i.valor_total),
                        i.num_registos
                    )
                })
                .collect();
            println!("  Por imposto: {}", imp_parts.join(" | "));
        }
        if !bf.totais_por_ano.is_empty() {
            let ano_parts: Vec<String> = bf
                .totais_por_ano
                .iter()
                .map(|a| {
                    let retgs = if a.retgs == Some(true) {
                        " [RETGS]"
                    } else {
                        ""
                    };
                    format!("{}: {}{}", a.ano, fmt_eur(a.valor_total), retgs)
                })
                .collect();
            println!("  Por ano:     {}", ano_parts.join(" | "));
        }
        for b in &bf.registos {
            let imp = match &b.sub_imposto {
                Some(sub) => format!("{}/{}", b.imposto, sub),
                None => b.imposto.clone(),
            };
            let cat = b
                .categoria
                .as_deref()
                .map(|c| format!(" [{c}]"))
                .unwrap_or_default();
            println!(
                "    - [{} | {}] {}{} — {}",
                b.ano,
                imp,
                fmt_eur(b.valor),
                cat,
                truncate(&b.beneficio, 72),
            );
        }
    }

    println!(
        "\nFontes oficiais: dados.gov.pt & AT (AD&C, Recuperar Portugal, IMPIC, IGF, Startup Portugal, AT) | snapshot: {}",
        p.built_at.as_deref().unwrap_or("-")
    );
}

pub fn print_search_hits(hits: &[SearchHit]) {
    if hits.is_empty() {
        println!("Nenhuma entidade encontrada.");
        return;
    }
    for h in hits {
        let mut tags = Vec::new();
        if h.is_startup {
            tags.push("Startup".to_string());
        }
        if let Some(sede) = &h.sede {
            tags.push(sede.clone());
        }
        if let Some(cae) = &h.cae {
            tags.push(format!("CAE {cae}"));
        }
        let extra = if tags.is_empty() {
            String::new()
        } else {
            format!(" ({})", tags.join(", "))
        };
        println!("{}  {}{}", h.nif, h.nome_principal, extra);
    }
}

pub fn print_status(st: &DatabaseStatus) {
    println!("Base de dados: {}", st.db_path);
    println!("Tamanho:       {}", fmt_mb(st.db_size_bytes));
    println!("Gerada em:     {}", st.built_at.as_deref().unwrap_or("-"));
    println!("Entidades:     {}", st.total_entities);
    println!("\nFontes ingeridas ({}):", st.sources.len());
    for s in &st.sources {
        println!(
            "  - {:<24} | {:<12} | mantidas: {:>7} | rgpd: {:>6} | órfãos: {:>4} | {}",
            s.fonte, s.license, s.rows_kept, s.rows_filtered_rgpd, s.orphans, s.entidade_oficial
        );
    }
}

pub fn print_ranking(res: &RankingResult) {
    println!("Ranking [{}] — {}", res.fonte, res.metrica);
    if res.entries.is_empty() {
        println!("Nenhuma entidade encontrada para os filtros indicados.");
        return;
    }
    println!("================================================================================");
    for e in &res.entries {
        let mut tags = Vec::new();
        if e.is_startup {
            tags.push("Startup".to_string());
        }
        if let Some(sede) = &e.sede {
            tags.push(sede.clone());
        }
        if let Some(cae) = &e.cae {
            tags.push(format!("CAE {cae}"));
        }
        let meta = if tags.is_empty() {
            String::new()
        } else {
            format!(" ({})", tags.join(", "))
        };
        println!(
            "{:>3}. {}  {:>18}  ({:>4} reg.)  {}{}",
            e.rank,
            e.nif,
            fmt_eur(e.valor_principal),
            e.registos,
            truncate(&e.nome_principal, 48),
            meta
        );
    }
}

fn format_contract_extra_tags(c: &nifrs_core::query::BaseContractItem) -> String {
    let mut parts = Vec::new();
    if let Some(pct) = c.variacao_vs_base_pct {
        parts.push(format!("{pct:+.1}% vs base"));
    }
    if let Some(n) = c.num_concorrentes {
        parts.push(format!("{n} conc."));
    } else if let Some(n) = c.num_convidados {
        parts.push(format!("{n} conv."));
    }
    if c.ecologico == Some(true) {
        parts.push("ECO".to_string());
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(" [{}]", parts.join(" · "))
    }
}

fn format_contract_mod_tag(delta_pct: Option<f64>, delta_days: Option<i64>) -> String {
    let mut parts = Vec::new();
    if let Some(pct) = delta_pct {
        parts.push(format!("{pct:+.1}% preço"));
    }
    if let Some(days) = delta_days {
        parts.push(format!("{days:+}d prazo"));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(" [MOD: {}]", parts.join(", "))
    }
}
