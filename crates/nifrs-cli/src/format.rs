use nifrs_core::query::{
    BaseProcurementSignals, BatchEntityRow, BpstatBenchmarkInfo, CohortTotals, CompareEntityItem,
    DatabaseStatus, EntityAnalytics, EntityAnalyticsReport, EntityProfile, GleifGroupInfo,
    GleifRelationNode, IneFinancasMunicipaisSummary, PartnerSummary, ProcurementIndicators,
    RankingResult, RegionRankEntry, RegionSummary, SearchHit, SectorRankEntry, SectorSummary,
};
use nifrs_core::vies::{ViesCheckResult, ViesStatus};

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
    if let Some(cons) = &p.consignacao_irs {
        let min_y = cons
            .anos_autorizados
            .iter()
            .min()
            .copied()
            .unwrap_or(cons.ultimo_ano);
        let span = if min_y == cons.ultimo_ano {
            format!("{}", cons.ultimo_ano)
        } else {
            format!("{min_y}–{}", cons.ultimo_ano)
        };
        let estado = if cons.ativo_ultimo_ano_disponivel {
            format!("Autorizada ({})", cons.ultimo_ano)
        } else {
            format!("Histórico (último ano: {})", cons.ultimo_ano)
        };
        println!(
            "Consignação IRS/IVA (AT): {} | {} ano(s) ({span})",
            estado,
            cons.anos_autorizados.len()
        );
    }
    if let Some(g) = &p.gleif {
        let mut parts = vec![format!("LEI {}", g.lei)];
        if let Some(st) = &g.entity_status {
            parts.push(format!("Estado: {st}"));
        }
        if let Some(elf) = &g.legal_form_elf {
            parts.push(format!("ELF: {elf}"));
        }
        if let Some(bic) = &g.bic {
            parts.push(format!("BIC: {bic}"));
        }
        println!("GLEIF: {}", parts.join(" | "));
        let addr_parts: Vec<&str> = [
            g.legal_address.as_deref(),
            g.legal_postal_code.as_deref(),
            g.legal_city.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !addr_parts.is_empty() {
            println!("Morada legal (GLEIF): {}", addr_parts.join(", "));
        }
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

    // EU FTS (Fundos Europeus de gestão direta)
    if p.eu_fts.total_registos > 0 {
        let fts = &p.eu_fts;
        let years_label = if fts.anos_abrangidos.is_empty() {
            String::new()
        } else {
            let min_y = fts.anos_abrangidos.iter().min().copied().unwrap_or(0);
            let max_y = fts.anos_abrangidos.iter().max().copied().unwrap_or(0);
            if min_y == max_y {
                format!(" ({min_y})")
            } else {
                format!(" ({min_y}–{max_y})")
            }
        };
        println!("\n[Fundos UE — EU FTS (Comissão Europeia){years_label}]");
        println!(
            "  Registos: {} ({} projetos) | contratado: {} | consumido: {}",
            fts.total_registos,
            fts.total_projetos_distintos,
            fmt_eur(fts.montante_contratado_total),
            fmt_eur(fts.montante_consumido_total),
        );
        if !fts.totais_por_programa.is_empty() {
            let progs: Vec<String> = fts
                .totais_por_programa
                .iter()
                .take(5)
                .map(|pr| {
                    format!(
                        "{}: {} ({})",
                        truncate(&pr.programa, 34),
                        fmt_eur(pr.montante_contratado),
                        pr.num_registos
                    )
                })
                .collect();
            println!("  Programas: {}", progs.join(" | "));
        }
        for g in &fts.registos {
            let mut tags = Vec::new();
            if g.coordenador == Some(true) {
                tags.push("COORD");
            }
            if g.nfpo == Some(true) {
                tags.push("NFPO");
            }
            if g.ngo == Some(true) {
                tags.push("NGO");
            }
            let tag_str = if tags.is_empty() {
                String::new()
            } else {
                format!(" [{}]", tags.join(" · "))
            };
            let title = g
                .acronimo
                .as_deref()
                .or(g.assunto.as_deref())
                .or(g.programa.as_deref())
                .unwrap_or("-");
            let val = g.montante_contratado.or(g.montante_estimado).unwrap_or(0.0);
            println!(
                "    - [{} | {}] {} | {} (consumido: {}){}",
                g.ano,
                truncate(g.programa.as_deref().unwrap_or("-"), 32),
                truncate(title, 52),
                fmt_eur(val),
                fmt_eur(g.montante_consumido.unwrap_or(0.0)),
                tag_str,
            );
        }
    }

    // Portal BASE
    let has_base = p.portal_base.resumo_historico.is_some()
        || p.portal_base.como_adjudicatario.total_no_periodo > 0
        || p.portal_base.como_adjudicante.total_no_periodo > 0
        || p.portal_base.anuncios.total_anuncios > 0;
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
        if p.portal_base.anuncios.total_anuncios > 0 {
            let an = &p.portal_base.anuncios;
            println!(
                "  Anúncios publicados (entidade adjudicante): {} | preço base acumulado: {}",
                an.total_anuncios,
                fmt_eur(an.preco_base_total),
            );
            for item in &an.registos {
                let num_lbl = item
                    .n_anuncio
                    .as_deref()
                    .unwrap_or(item.id_anuncio.as_str());
                let pb = item
                    .preco_base
                    .map(|v| format!(" {}", fmt_eur(v)))
                    .unwrap_or_default();
                let lim = item
                    .data_limite_propostas
                    .as_deref()
                    .map(|d| format!(" [lim. {d}]"))
                    .unwrap_or_default();
                println!(
                    "    - Anúncio {} ({}){} | {}{}",
                    num_lbl,
                    item.data_publicacao.as_deref().unwrap_or("-"),
                    pb,
                    truncate(
                        item.descricao
                            .as_deref()
                            .or(item.modelo_anuncio.as_deref())
                            .unwrap_or("-"),
                        58
                    ),
                    lim,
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

    if let Some(fm) = &p.financas_municipais {
        print_financas_municipais(fm);
    }

    if !p.analise.is_empty() {
        println!("\n[Análise & Rede de Parceiros]");
        print_analytics_body(&p.analise, 5);
    }

    println!(
        "\nFontes oficiais: dados.gov.pt, AT, Comissão Europeia, GLEIF, Banco de Portugal (BPstat) & INE | snapshot: {}",
        p.built_at.as_deref().unwrap_or("-")
    );
}

pub fn print_vies_result(v: &ViesCheckResult) {
    println!("\n[EU VIES — Validação IVA Intracomunitário (tempo real)]");
    let badge = match v.status {
        ViesStatus::Valid => "VÁLIDO",
        ViesStatus::Invalid => "NÃO REGISTADO",
        ViesStatus::Unavailable => "INDISPONÍVEL",
    };
    println!("  {} ({}) — {}", v.vat_number, badge, v.status.label_pt());
    if let Some(name) = &v.name {
        println!("  Nome VIES:   {name}");
    }
    if let Some(addr) = &v.address {
        println!("  Morada VIES: {addr}");
    }
    if let Some(msg) = &v.message {
        println!("  Nota:        {msg}");
    }
    if let Some(dt) = &v.request_date {
        println!("  Consultado:  {dt}");
    }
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
        if h.is_consignacao_irs {
            tags.push("Consignação IRS".to_string());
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

pub fn print_analytics_report(r: &EntityAnalyticsReport) {
    println!("================================================================================");
    println!(
        "ANÁLISE & REDE DE PARCEIROS — {}  [NIF {}]",
        r.nome_principal, r.nif
    );
    let mut meta = vec![r.kind.label_pt().to_string()];
    if let Some(sede) = &r.sede {
        meta.push(format!("Sede: {sede}"));
    }
    if let Some(cae) = &r.cae {
        meta.push(format!("CAE: {cae}"));
    }
    println!("{}", meta.join(" | "));
    println!("================================================================================");
    if r.analise.is_empty() {
        println!("Sem indicadores de contratação BASE nem relações de parceiros suficientes.");
        return;
    }
    print_analytics_body(&r.analise, usize::MAX);
}

fn print_analytics_body(a: &EntityAnalytics, max_partners: usize) {
    if let Some(sig) = &a.base_como_adjudicatario {
        print_base_signals("Portal BASE como Adjudicatário (Fornecedor)", sig);
    }
    if let Some(sig) = &a.base_como_adjudicante {
        print_base_signals("Portal BASE como Adjudicante (Comprador)", sig);
    }
    if let Some(ind) = &a.indicadores_contratacao {
        print_procurement_indicators(ind, max_partners);
    }
    print_partner_list(
        "Principais Compradores (Portal BASE — Adjudicantes)",
        &a.top_compradores_base,
        max_partners,
    );
    print_partner_list(
        "Principais Fornecedores (Portal BASE — Adjudicatários)",
        &a.top_fornecedores_base,
        max_partners,
    );
    print_partner_list(
        "Principais Parceiros em Consórcios (PRR / PT2030 / PT2020 / EU FTS)",
        &a.top_parceiros_consorcio,
        max_partners,
    );
    print_partner_list(
        "Principais Entidades Concedentes (Subvenções IGF)",
        &a.top_concedentes_igf,
        max_partners,
    );
    if let Some(grp) = &a.grupo_economico {
        print_gleif_group(grp, max_partners);
    }
    if let Some(bm) = &a.benchmark_setor {
        print_bpstat_benchmark(bm);
    }
}

fn print_bpstat_benchmark(bm: &BpstatBenchmarkInfo) {
    let s = &bm.setor;
    let nat = bm.media_nacional_snf.as_ref();
    let fmt_pct_cmp = |v: Option<f64>, n: Option<f64>| -> Option<String> {
        let val = v?;
        match n {
            Some(nv) => Some(format!("{val:.1}% (SNF: {nv:.1}%)")),
            None => Some(format!("{val:.1}%")),
        }
    };
    println!(
        "  • Benchmark do Setor (Banco de Portugal · BPstat {} · CAE {} → {}):",
        bm.ano, bm.cae_entidade, bm.setor_nome
    );
    let mut row1 = Vec::new();
    if let Some(x) = fmt_pct_cmp(s.margem_ebitda_pct, nat.and_then(|n| n.margem_ebitda_pct)) {
        row1.push(format!("Margem EBITDA: {x}"));
    }
    if let Some(x) = fmt_pct_cmp(
        s.autonomia_financeira_pct,
        nat.and_then(|n| n.autonomia_financeira_pct),
    ) {
        row1.push(format!("Autonomia fin.: {x}"));
    }
    if let Some(x) = fmt_pct_cmp(
        s.rendibilidade_cp_pct,
        nat.and_then(|n| n.rendibilidade_cp_pct),
    ) {
        row1.push(format!("ROE: {x}"));
    }
    if !row1.is_empty() {
        println!("      {}", row1.join(" | "));
    }
    let mut row2 = Vec::new();
    if let Some(x) = fmt_pct_cmp(s.endividamento_pct, nat.and_then(|n| n.endividamento_pct)) {
        row2.push(format!("Endividamento: {x}"));
    }
    if let Some(x) = fmt_pct_cmp(
        s.peso_gastos_pessoal_pct,
        nat.and_then(|n| n.peso_gastos_pessoal_pct),
    ) {
        row2.push(format!("Gastos pessoal: {x}"));
    }
    if let Some(v) = s.volume_negocios_medio_eur {
        row2.push(format!("VN médio/empresa: {}", fmt_eur(v)));
    }
    if let Some(ne) = s.num_empresas {
        row2.push(format!("Empresas no setor: {ne}"));
    }
    if !row2.is_empty() {
        println!("      {}", row2.join(" | "));
    }
}

fn print_financas_municipais(fm: &IneFinancasMunicipaisSummary) {
    let u = &fm.ultimo;
    println!(
        "\n[Finanças Municipais — INE ({} · DICO {} · {})]",
        fm.municipio_nome, fm.dico, fm.ultimo_ano
    );
    println!(
        "  Receitas totais: {} | Despesas totais: {}{}",
        u.receitas_total_eur
            .map(fmt_eur)
            .unwrap_or_else(|| "-".into()),
        u.despesas_total_eur
            .map(fmt_eur)
            .unwrap_or_else(|| "-".into()),
        u.receita_nf_por_habitante_eur
            .map(|v| format!(" | Receita/hab.: {}", fmt_eur(v)))
            .unwrap_or_default(),
    );
    let mut ratios = Vec::new();
    if let Some(v) = u.receitas_proprias_pct {
        ratios.push(format!("Receitas próprias: {v:.1}%"));
    }
    if let Some(v) = u.despesas_pessoal_pct {
        ratios.push(format!("Despesas c/ pessoal: {v:.1}%"));
    }
    if let Some(v) = u.racio_rec_desp_nf_pct {
        ratios.push(format!("Rec./Desp. não fin.: {v:.1}%"));
    }
    if let Some(v) = u.peso_impostos_pct {
        ratios.push(format!("Peso impostos: {v:.1}%"));
    }
    if !ratios.is_empty() {
        println!("  Indicadores: {}", ratios.join(" | "));
    }
    let mut fiscal = Vec::new();
    if let Some(v) = u.imi_eur {
        fiscal.push(format!("IMI: {}", fmt_eur(v)));
    }
    if let Some(v) = u.imt_eur {
        fiscal.push(format!("IMT: {}", fmt_eur(v)));
    }
    if let Some(v) = u.iuc_eur {
        fiscal.push(format!("IUC: {}", fmt_eur(v)));
    }
    if let Some(v) = u.derrama_eur {
        fiscal.push(format!("Derrama: {}", fmt_eur(v)));
    }
    if !fiscal.is_empty() {
        println!("  Impostos municipais: {}", fiscal.join(" | "));
    }
}

fn print_procurement_indicators(ind: &ProcurementIndicators, max_items: usize) {
    if ind.is_empty() {
        return;
    }
    println!(
        "  • Indicadores Objetivos de Contratação Pública (Portal BASE · sinais factuais, sem juízo de ilegalidade):"
    );
    if let Some(sb) = &ind.concursos_concorrente_unico_adjudicatario {
        println!(
            "      Concursos c/ 1 concorrente (adjudicatário): {} de {} ({:.1}%) · {}",
            sb.concursos_1_concorrente,
            sb.total_concursos_com_dados,
            sb.pct_1_concorrente,
            fmt_eur(sb.valor_1_concorrente),
        );
    }
    if let Some(sb) = &ind.concursos_concorrente_unico_adjudicante {
        println!(
            "      Concursos c/ 1 concorrente (adjudicante):   {} de {} ({:.1}%) · {}",
            sb.concursos_1_concorrente,
            sb.total_concursos_com_dados,
            sb.pct_1_concorrente,
            fmt_eur(sb.valor_1_concorrente),
        );
    }
    for c in &ind.concentracoes_elevadas {
        println!(
            "      Concentração elevada ({}): {:.1}% ({} de {} contratos · {}) com {} ({})",
            c.papel_entidade,
            c.quota_valor_pct,
            c.num_contratos_parceiro,
            c.total_contratos_papel,
            fmt_eur(c.valor_parceiro),
            c.contraparte_nif,
            truncate(&c.contraparte_nome, 44),
        );
    }
    if !ind.ajustes_diretos_acima_limiar.is_empty() {
        println!(
            "      Ajustes diretos sucessivos abaixo do limiar CCP cuja soma anual o ultrapassa ({}):",
            ind.ajustes_diretos_acima_limiar.len()
        );
        for cl in ind.ajustes_diretos_acima_limiar.iter().take(max_items) {
            let cat = if cl.categoria == "empreitada" {
                "empreitada >30k€"
            } else {
                "bens/serv. >20k€"
            };
            println!(
                "        - [{} | {} | {}] {}x {} ({}) com {} {}",
                cl.ano,
                cl.papel_entidade,
                cat,
                cl.num_contratos,
                fmt_eur(cl.valor_total),
                fmt_eur(cl.valor_medio),
                cl.contraparte_nif,
                truncate(&cl.contraparte_nome, 36),
            );
        }
    }
    if !ind.derrapagens_relevantes.is_empty() {
        println!(
            "      Modificações c/ derrapagem relevante (Δ preço ≥ +25% ou Δ prazo ≥ +180d) ({}):",
            ind.derrapagens_relevantes.len()
        );
        for d in ind.derrapagens_relevantes.iter().take(max_items) {
            let mut tags = Vec::new();
            if let (Some(dp), Some(pct)) = (d.delta_preco, d.delta_preco_pct) {
                tags.push(format!("{} ({pct:+.1}%)", fmt_eur(dp)));
            }
            if let Some(dd) = d.delta_prazo_dias {
                tags.push(format!("prazo {dd:+}d"));
            }
            println!(
                "        - #{} ({}, {}) [{}] — {}",
                d.id_contrato,
                d.ano.map(|a| a.to_string()).unwrap_or_else(|| "-".into()),
                d.papel_entidade,
                tags.join(" · "),
                truncate(d.objeto.as_deref().unwrap_or("-"), 50),
            );
        }
    }
}

pub fn print_sector_list(list: &[SectorRankEntry]) {
    println!("Setores económicos (divisões CAE) mais representados");
    println!("================================================================================");
    if list.is_empty() {
        println!("Nenhum setor encontrado.");
        return;
    }
    for (idx, s) in list.iter().enumerate() {
        println!(
            "{:>3}. CAE {}  {:<48} | {:>6} ent. ({:>5} PME) | BASE: {:>16}",
            idx + 1,
            s.cae_divisao,
            truncate(&s.designacao, 48),
            s.total_entidades,
            s.entidades_pme,
            fmt_eur(s.base_adjudicatario_eur),
        );
    }
}

pub fn print_region_list(list: &[RegionRankEntry]) {
    println!("Concelhos / Sedes mais representados");
    println!("================================================================================");
    if list.is_empty() {
        println!("Nenhum concelho encontrado.");
        return;
    }
    for (idx, r) in list.iter().enumerate() {
        println!(
            "{:>3}. {:<34} | {:>6} ent. ({:>5} PME) | BASE adjudicat.: {:>16}",
            idx + 1,
            truncate(&r.sede, 34),
            r.total_entidades,
            r.entidades_pme,
            fmt_eur(r.base_adjudicatario_eur),
        );
    }
}

fn print_cohort_totals(t: &CohortTotals) {
    println!(
        "  Entidades: {} (PME: {} | Não-PME: {} | Startups: {} | Consignação IRS: {} | LEI GLEIF: {})",
        t.total_entidades,
        t.entidades_pme,
        t.entidades_nao_pme,
        t.entidades_startup,
        t.entidades_consignacao_irs,
        t.entidades_gleif,
    );
    println!(
        "  Portal BASE: Adjudicatário {} ({} contr.) | Adjudicante {} ({} contr.)",
        fmt_eur(t.base_adjudicatario_eur),
        t.base_adjudicatario_contratos,
        fmt_eur(t.base_adjudicante_eur),
        t.base_adjudicante_contratos,
    );
    println!(
        "  Fundos:      PRR {} ({} ent.) | PT2030 {} ({} ent.) | PT2020 {} ({} ent.) | EU FTS {} ({} ent.)",
        fmt_eur(t.prr_contratado_eur),
        t.prr_entidades,
        fmt_eur(t.pt2030_fundo_aprovado_eur),
        t.pt2030_entidades,
        fmt_eur(t.pt2020_quota_estimada_eur),
        t.pt2020_entidades,
        fmt_eur(t.eu_fts_contratado_eur),
        t.eu_fts_entidades,
    );
    println!(
        "  Fiscal/IGF:  Benefícios Fiscais AT {} ({} ent.) | Subvenções IGF {} ({} ent.)",
        fmt_eur(t.bf_total_eur),
        t.bf_entidades,
        fmt_eur(t.igf_recebido_eur),
        t.igf_entidades,
    );
}

pub fn print_sector_summary(s: &SectorSummary) {
    println!("================================================================================");
    println!("SETOR CAE {} — {}", s.cae_prefixo, s.designacao_divisao);
    println!("================================================================================");
    print_cohort_totals(&s.totais);
    if let Some(bm) = &s.benchmark_setor {
        println!();
        print_bpstat_benchmark(bm);
    }
    if !s.top_sedes.is_empty() {
        let parts: Vec<String> = s
            .top_sedes
            .iter()
            .take(8)
            .map(|b| format!("{} ({})", b.designacao, b.contagem))
            .collect();
        println!("\n[Principais Sedes/Concelhos]\n  {}", parts.join(" | "));
    }
    if !s.top_entidades.is_empty() {
        println!("\n[Principais Entidades no Setor]");
        for (idx, e) in s.top_entidades.iter().enumerate() {
            println!(
                "  {:>2}. {}  {:<42} | BASE: {:>14} | PRR: {:>14} | BF: {:>13}",
                idx + 1,
                e.nif,
                truncate(&e.nome_principal, 42),
                fmt_eur(e.base_hist_adjudicatario_eur),
                fmt_eur(e.prr_beneficiario_final_eur),
                fmt_eur(e.bf_total_eur),
            );
        }
    }
}

pub fn print_region_summary(r: &RegionSummary) {
    println!("================================================================================");
    println!(
        "CONCELHO / SEDE: {} (correspondência {})",
        r.sede_canonica, r.correspondencia
    );
    println!("================================================================================");
    print_cohort_totals(&r.totais);
    if let Some(fm) = &r.financas_municipais {
        print_financas_municipais(fm);
    }
    if !r.top_caes.is_empty() {
        println!("\n[Principais Divisões CAE no Concelho]");
        for b in r.top_caes.iter().take(8) {
            println!(
                "  - CAE {} ({:>5} ent.) — {}",
                b.chave,
                b.contagem,
                truncate(&b.designacao, 54)
            );
        }
    }
    if !r.top_entidades.is_empty() {
        println!("\n[Principais Entidades no Concelho]");
        for (idx, e) in r.top_entidades.iter().enumerate() {
            println!(
                "  {:>2}. {}  {:<42} | BASE: {:>14} | PRR: {:>14} | BF: {:>13}",
                idx + 1,
                e.nif,
                truncate(&e.nome_principal, 42),
                fmt_eur(e.base_hist_adjudicatario_eur),
                fmt_eur(e.prr_beneficiario_final_eur),
                fmt_eur(e.bf_total_eur),
            );
        }
    }
}

fn print_gleif_group(grp: &GleifGroupInfo, max_items: usize) {
    println!("  • Grupo Económico (GLEIF Level 2 · LEI {}):", grp.lei);
    let print_nodes = |heading: &str, nodes: &[GleifRelationNode]| {
        if nodes.is_empty() {
            return;
        }
        println!("      {heading}:");
        for n in nodes.iter().take(max_items) {
            let id = n
                .nif
                .as_deref()
                .map(|x| format!("NIF {x}"))
                .unwrap_or_else(|| format!("LEI {}", n.lei));
            let pct = n
                .ownership_pct
                .map(|p| format!(" ({p:.1}%)"))
                .unwrap_or_default();
            let country = if n.pais.is_empty() {
                String::new()
            } else {
                format!(" [{}]", n.pais)
            };
            println!(
                "        - {id}{country}  {}{pct} — {}",
                truncate(&n.nome, 48),
                n.rel_label_pt
            );
        }
    };
    print_nodes("Empresa-mãe direta", &grp.empresa_mae_direta);
    print_nodes("Empresa-mãe última", &grp.empresa_mae_ultima);
    if !grp.subsidiarias.is_empty() {
        let shown = grp.subsidiarias.len().min(max_items);
        let heading = if grp.total_subsidiarias > shown as u64 {
            format!("Subsidiárias ({shown} de {})", grp.total_subsidiarias)
        } else {
            format!("Subsidiárias ({})", grp.total_subsidiarias)
        };
        print_nodes(&heading, &grp.subsidiarias);
    }
    print_nodes("Outras relações (fundos / sucursais)", &grp.outras_relacoes);
}

fn print_base_signals(label: &str, s: &BaseProcurementSignals) {
    println!(
        "  • {label}: {} contratos ({})",
        s.total_contratos,
        fmt_eur(s.valor_total)
    );
    println!(
        "      Procedimentos: Ajuste direto {:.1}% ({} · {:.1}% €) | Consulta prévia {:.1}% ({} · {:.1}% €) | Concurso {:.1}% ({} · {:.1}% €)",
        s.ajustes_diretos_pct,
        s.ajustes_diretos_count,
        s.ajustes_diretos_valor_pct,
        s.consultas_previas_pct,
        s.consultas_previas_count,
        s.consultas_previas_valor_pct,
        s.concursos_pct,
        s.concursos_count,
        s.concursos_valor_pct,
    );
    let mut extras = Vec::new();
    if let Some(var) = s.variacao_media_vs_base_pct {
        extras.push(format!("Var. média vs base: {var:+.1}%"));
    }
    if let Some(c) = s.media_concorrentes {
        extras.push(format!("Média concorrentes: {c:.1}"));
    }
    if let Some(inv) = s.media_convidados {
        extras.push(format!("Média convidados: {inv:.1}"));
    }
    if s.contratos_modificados_count > 0 {
        extras.push(format!(
            "Modificados: {} ({:.1}%)",
            s.contratos_modificados_count, s.contratos_modificados_pct
        ));
    }
    if s.contratos_ecologicos_count > 0 {
        extras.push(format!(
            "Ecológicos: {} ({:.1}%)",
            s.contratos_ecologicos_count, s.contratos_ecologicos_pct
        ));
    }
    if s.contratos_regime_especial_count > 0 {
        extras.push(format!(
            "Regime especial/PRR: {}",
            s.contratos_regime_especial_count
        ));
    }
    if let Some(t1) = s.concentracao_top1_pct {
        let t3 = s
            .concentracao_top3_pct
            .map(|v| format!(" / Top-3: {v:.1}%"))
            .unwrap_or_default();
        extras.push(format!("Concentração Top-1: {t1:.1}%{t3}"));
    }
    if !extras.is_empty() {
        println!("      {}", extras.join(" | "));
    }
}

fn print_partner_list(title: &str, list: &[PartnerSummary], max_items: usize) {
    if list.is_empty() {
        return;
    }
    println!("  • {title}:");
    for p in list.iter().take(max_items) {
        let quota = p
            .quota_valor_pct
            .map(|q| format!(" ({q:.1}%)"))
            .unwrap_or_default();
        let fontes =
            if p.fontes.len() > 1 || p.fontes.first().map(String::as_str) != Some("Portal BASE") {
                format!(" [{}]", p.fontes.join(", "))
            } else {
                String::new()
            };
        println!(
            "      - {}  {:>16}{}  ({:>3}x)  {}{}",
            p.nif,
            fmt_eur(p.valor_total),
            quota,
            p.contagem,
            truncate(&p.nome, 48),
            fontes,
        );
    }
}

pub fn print_comparison(items: &[CompareEntityItem]) {
    println!("Comparação de entidades ({} NIFs)", items.len());
    println!("================================================================================");
    for item in items {
        match &item.summary {
            Some(s) => {
                let mut tags = Vec::new();
                if let Some(sede) = &s.sede {
                    tags.push(sede.clone());
                }
                if let Some(cae) = &s.cae {
                    tags.push(format!("CAE {cae}"));
                }
                if s.pme == Some(true) {
                    tags.push("PME".to_string());
                }
                if s.is_startup {
                    tags.push("Startup".to_string());
                }
                if s.is_consignacao_irs {
                    tags.push("Consignação IRS".to_string());
                }
                if let Some(lei) = &s.lei {
                    tags.push(format!("LEI {lei}"));
                }
                let meta = if tags.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", tags.join(" · "))
                };
                println!("{}  {}{}", s.nif, s.nome_principal, meta);
                println!(
                    "  PRR Benef. Final: {:>16} ({:>3}) | PT2030: {:>16} ({:>3}) | PT2020: {:>16} ({:>3})",
                    fmt_eur(s.prr_beneficiario_final_eur),
                    s.prr_projetos_count,
                    fmt_eur(s.pt2030_fundo_aprovado_eur),
                    s.pt2030_operacoes_count,
                    fmt_eur(s.pt2020_quota_estimada_eur),
                    s.pt2020_operacoes_count,
                );
                if s.eu_fts_registos_count > 0 {
                    println!(
                        "  Fundos UE (FTS):  {:>16} ({:>3}) | Consumido UE: {:>16}",
                        fmt_eur(s.eu_fts_contratado_eur),
                        s.eu_fts_registos_count,
                        fmt_eur(s.eu_fts_consumido_eur),
                    );
                }
                println!(
                    "  BASE Adjudicat.:  {:>16} ({:>4}) | BASE Adjudic.: {:>16} ({:>4}) | Mod Δ: {:>14} ({:>3})",
                    fmt_eur(s.base_hist_adjudicatario_eur),
                    s.base_hist_adjudicatario_count,
                    fmt_eur(s.base_hist_adjudicante_eur),
                    s.base_hist_adjudicante_count,
                    fmt_eur(s.base_mod_delta_preco_eur),
                    s.base_mod_count,
                );
                println!(
                    "  BASE Anúncios:    {:>16} ({:>4}) | IGF Recebido:  {:>16} ({:>4}) | Benef. Fisc.: {:>14} ({:>3})",
                    fmt_eur(s.base_anuncios_preco_base_eur),
                    s.base_anuncios_count,
                    fmt_eur(s.igf_recebido_eur),
                    s.igf_recebido_count,
                    fmt_eur(s.bf_total_eur),
                    s.bf_registos_count,
                );
            }
            None => {
                println!("{}  [Sem registo na base de dados local]", item.nif);
            }
        }
        println!(
            "--------------------------------------------------------------------------------"
        );
    }
}

pub fn print_batch_table(rows: &[BatchEntityRow]) {
    println!(
        "{:<10} {:<13} {:<34} {:>15} {:>15} {:>15} {:>15}",
        "NIF", "ESTADO", "ENTIDADE", "PRR", "PT2030", "BASE ADJ.", "BENEF. FISC."
    );
    println!("{}", "=".repeat(123));
    for r in rows {
        match &r.summary {
            Some(s) => {
                println!(
                    "{:<10} {:<13} {:<34} {:>15} {:>15} {:>15} {:>15}",
                    r.nif,
                    r.status.as_str(),
                    truncate(&s.nome_principal, 34),
                    fmt_eur(s.prr_beneficiario_final_eur),
                    fmt_eur(s.pt2030_fundo_aprovado_eur),
                    fmt_eur(s.base_hist_adjudicatario_eur),
                    fmt_eur(s.bf_total_eur),
                );
            }
            None => {
                println!("{:<10} {:<13} -", r.nif, r.status.as_str());
            }
        }
    }
}

pub fn format_batch_csv(rows: &[BatchEntityRow]) -> String {
    let mut out = String::from(
        "nif,status,nome_principal,sede,cae,pme,startup,consignacao_irs,lei,prr_beneficiario_final_eur,pt2030_fundo_aprovado_eur,pt2020_quota_estimada_eur,eu_fts_contratado_eur,base_hist_adjudicatario_eur,base_hist_adjudicante_eur,base_mod_delta_preco_eur,base_anuncios_count,base_anuncios_preco_base_eur,igf_recebido_eur,bf_total_eur\n",
    );
    const NUM_COLS: [usize; 11] = [9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19];

    for r in rows {
        let cols: Vec<String> = match &r.summary {
            Some(s) => vec![
                r.nif.clone(),
                r.status.as_str().to_string(),
                s.nome_principal.clone(),
                s.sede.clone().unwrap_or_default(),
                s.cae.clone().unwrap_or_default(),
                s.pme
                    .map(|v| if v { "true" } else { "false" }.to_string())
                    .unwrap_or_default(),
                if s.is_startup { "true" } else { "false" }.to_string(),
                if s.is_consignacao_irs {
                    "true"
                } else {
                    "false"
                }
                .to_string(),
                s.lei.clone().unwrap_or_default(),
                format!("{:.2}", s.prr_beneficiario_final_eur),
                format!("{:.2}", s.pt2030_fundo_aprovado_eur),
                format!("{:.2}", s.pt2020_quota_estimada_eur),
                format!("{:.2}", s.eu_fts_contratado_eur),
                format!("{:.2}", s.base_hist_adjudicatario_eur),
                format!("{:.2}", s.base_hist_adjudicante_eur),
                format!("{:.2}", s.base_mod_delta_preco_eur),
                s.base_anuncios_count.to_string(),
                format!("{:.2}", s.base_anuncios_preco_base_eur),
                format!("{:.2}", s.igf_recebido_eur),
                format!("{:.2}", s.bf_total_eur),
            ],
            None => vec![
                r.nif.clone(),
                r.status.as_str().to_string(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ],
        };
        for (i, col) in cols.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let safe: std::borrow::Cow<'_, str> =
                if !NUM_COLS.contains(&i) && col.starts_with(['=', '+', '-', '@', '\t', '\r']) {
                    std::borrow::Cow::Owned(format!("'{col}"))
                } else {
                    std::borrow::Cow::Borrowed(col)
                };
            if safe.contains([',', '"', '\n', '\r']) {
                out.push('"');
                for ch in safe.chars() {
                    if ch == '"' {
                        out.push('"');
                    }
                    out.push(ch);
                }
                out.push('"');
            } else {
                out.push_str(&safe);
            }
        }
        out.push('\n');
    }
    out
}
