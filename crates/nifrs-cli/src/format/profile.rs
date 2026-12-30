use nifrs_core::query::{EntityProfile, SearchHit};
use nifrs_core::vies::{ViesCheckResult, ViesStatus};

use super::analytics::{print_analytics_body, print_financas_municipais};
use super::{
    Palette, clean, fmt_amount, fmt_bar, fmt_eur, fmt_eur_signed, fmt_int, fmt_opt_eur, fmt_pct,
    fmt_pct_signed, fmt_snapshot_ts, truncate,
};

// =============================================================================
// Perfil completo de entidade
// =============================================================================

pub fn print_profile(p: &EntityProfile) {
    let pal = Palette::stdout();
    println!("{}", pal.heavy_rule(84));
    println!(
        "{}  {}",
        pal.bold(&clean(&p.nome_principal)),
        pal.yellow_bold(&format!("[NIF {}]", p.nif))
    );
    let mut meta_parts = vec![pal.cyan_bold(p.kind.label_pt())];
    if let Some(cae) = &p.cae {
        meta_parts.push(format!("CAE {}", clean(cae)));
    }
    if let Some(sede) = &p.sede {
        meta_parts.push(format!("Sede: {}", clean(sede)));
    }
    if let Some(pme) = p.pme {
        meta_parts.push(format!("PME: {}", if pme { "Sim" } else { "Não" }));
    }
    if let Some(pais) = &p.pais {
        meta_parts.push(format!("País: {}", clean(pais)));
    }
    println!("{}", meta_parts.join(" · "));
    for (label, value) in p.detalhes_identidade() {
        println!("{}  {}", pal.dim(label), clean(&value));
    }

    if !p.nomes_alternativos.is_empty() {
        let alts: Vec<String> = p.nomes_alternativos.iter().map(|s| clean(s)).collect();
        println!("{} {}", pal.dim("Outros nomes:"), alts.join(" ; "));
    }
    if let Some(st) = &p.startup {
        println!(
            "{} {} {}",
            pal.green_bold("★ Startup Portugal:"),
            clean(&st.estatuto),
            pal.dim(&format!(
                "(certificado: {})",
                st.file_date.as_deref().unwrap_or("-")
            ))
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
            "{} {} · {} ano(s) ({span})",
            pal.magenta_bold("♥ Consignação IRS/IVA (AT):"),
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
        println!("{} {}", pal.dim("GLEIF:"), parts.join(" · "));
        let addr_parts: Vec<&str> = [
            g.legal_address.as_deref(),
            g.legal_postal_code.as_deref(),
            g.legal_city.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !addr_parts.is_empty() {
            println!(
                "{} {}",
                pal.dim("Morada legal (GLEIF):"),
                clean(&addr_parts.join(", "))
            );
        }
    }
    println!("{}", pal.heavy_rule(84));

    // PRR
    if !p.prr.totais_por_papel.is_empty() || !p.prr.contratualizacao.is_empty() {
        println!("{}", pal.section("PRR — Recuperar Portugal"));
        for r in &p.prr.totais_por_papel {
            let exec_str = if r.valor_contratado > 0.005 {
                let pct = (r.valor_pago / r.valor_contratado) * 100.0;
                format!(" [{} {}]", fmt_bar(pct, 10), fmt_pct(pct))
            } else {
                String::new()
            };
            println!(
                "  • {}: {} projetos | contratado: {} | pago: {}{}",
                pal.bold(&clean(&r.papel)),
                fmt_int(r.num_projetos),
                pal.green_bold(&fmt_eur(r.valor_contratado)),
                fmt_eur(r.valor_pago),
                pal.dim(&exec_str),
            );
        }
        for c in &p.prr.contratualizacao {
            println!(
                "  • Contratualização {} ({}): contratualizado {} | pago {} [{}]",
                c.cd_contrato.as_deref().unwrap_or("-"),
                truncate(c.ds_contrato.as_deref().unwrap_or("-"), 55),
                pal.green(&fmt_eur(c.montante_contratualizado.unwrap_or(0.0))),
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
                .map(|n| format!(" [nota {}]", format!("{n:.2}").replace('.', ",")))
                .unwrap_or_default();
            println!(
                "    - [{}] {} | {} (entidade: {} / projeto total: {}){}",
                proj.cd_projeto, papel, nome, ent_v, tot_v, nota_tag
            );
        }
    }

    // PT2030
    if p.pt2030.total_operacoes > 0 {
        println!("{}", pal.section("PT2030 — AD&C"));
        let exec_str = if p.pt2030.entidade_fundo_aprovado_total > 0.005 {
            let pct = (p.pt2030.entidade_fundo_pago_total / p.pt2030.entidade_fundo_aprovado_total)
                * 100.0;
            format!(" [{} {}]", fmt_bar(pct, 10), fmt_pct(pct))
        } else {
            String::new()
        };
        println!(
            "  Operações: {} | contratualizado: {} | fundo aprovado: {} | pago: {}{}",
            fmt_int(p.pt2030.total_operacoes),
            fmt_eur(p.pt2030.entidade_valor_contratualizado_total),
            pal.green_bold(&fmt_eur(p.pt2030.entidade_fundo_aprovado_total)),
            fmt_eur(p.pt2030.entidade_fundo_pago_total),
            pal.dim(&exec_str),
        );
        for op in &p.pt2030.operacoes {
            let nome = truncate(op.nome.as_deref().unwrap_or("-"), 60);
            let cofin = op
                .cofinanciamento_pct
                .map(|v| format!(" · cofin {}", fmt_pct(v)))
                .unwrap_or_default();
            println!(
                "    - [{}] {} ({}, {}{}) | fundo entidade: {} (operação total: {}) [{}]",
                op.codigo_operacao,
                nome,
                op.papel.as_deref().unwrap_or("-"),
                op.percentagem
                    .map(fmt_pct)
                    .unwrap_or_else(|| "quota desconhecida".to_owned()),
                cofin,
                fmt_eur(op.entidade_fundo_aprovado.unwrap_or(0.0)),
                fmt_eur(op.operacao_fundo_aprovado_total.unwrap_or(0.0)),
                op.estado.as_deref().unwrap_or("-"),
            );
        }
    }

    // PT2020 + MAR2020
    if p.pt2020.total_operacoes > 0 {
        println!("{}", pal.section("PT2020 / MAR2020 — AD&C"));
        println!(
            "  Operações: {} | apoio aprovado (quota estimada): {} | executado: {}",
            fmt_int(p.pt2020.total_operacoes),
            pal.green_bold(&fmt_amount(p.pt2020.aprovado_estimado())),
            fmt_amount(p.pt2020.executado_estimado()),
        );
        if let Some(nota) = p.pt2020.nota_cobertura() {
            println!("  {nota}");
        }
        for op in &p.pt2020.operacoes {
            let nome = truncate(op.designacao.as_deref().unwrap_or("-"), 60);
            let geo = op
                .concelho
                .as_deref()
                .or(op.distrito.as_deref())
                .map(|g| format!(" · {}", clean(g)))
                .unwrap_or_default();
            println!(
                "    - [{} | {}] {} ({}{}) | apoio operação: {} | parte estimada: {} [{}]",
                op.programa_fonte,
                op.codigo_operacao,
                nome,
                op.percentagem
                    .map(fmt_pct)
                    .unwrap_or_else(|| "quota desconhecida".to_owned()),
                geo,
                fmt_amount(op.operacao_apoio_aprovado),
                fmt_amount(op.aprovado_estimado()),
                op.estado.as_deref().unwrap_or("-"),
            );
        }
    }

    // EU FTS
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
        println!(
            "{}",
            pal.section(&format!(
                "Fundos UE — EU FTS (Comissão Europeia){years_label}"
            ))
        );
        println!(
            "  Registos: {} ({} projetos) | contratado ou estimado: {} | consumido: {}",
            fmt_int(fts.total_registos),
            fmt_int(fts.total_projetos_distintos),
            pal.green_bold(&fts.format_contracted(fmt_eur)),
            fts.format_consumed(fmt_eur),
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
                        nifrs_core::query::covered_amount(
                            pr.montante_contratado,
                            pr.num_registos,
                            pr.sem_contratado_ou_estimado,
                            fmt_eur
                        ),
                        fmt_int(pr.num_registos)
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
            let val = g.format_contracted(fmt_eur);
            println!(
                "    - [{} | {}] {} | {} (consumido: {}){}",
                g.ano,
                truncate(g.programa.as_deref().unwrap_or("-"), 32),
                truncate(title, 52),
                val,
                g.format_consumed(fmt_eur),
                tag_str,
            );
        }
    }

    // Portal BASE
    let has_base = p.portal_base.resumo_historico.is_some()
        || p.portal_base.como_adjudicatario.total_no_periodo > 0
        || p.portal_base.como_adjudicante.total_no_periodo > 0
        || p.portal_base.modificacoes.total_modificacoes > 0
        || p.portal_base.anuncios.total_anuncios > 0;
    if has_base {
        println!("{}", pal.section("Portal BASE — IMPIC"));
        if let Some(h) = &p.portal_base.resumo_historico {
            println!(
                "  Histórico acumulado: {} contratos | adjudicatário: {} ({}) | adjudicante: {} ({})",
                pal.bold(&fmt_int(h.num_contratos)),
                fmt_int(h.tot_adjudicatario),
                pal.green(&fmt_eur(h.tot_valor_adjudicatario)),
                fmt_int(h.tot_adjudicante),
                pal.yellow(&fmt_eur(h.tot_valor_adjudicante)),
            );
        }
        if p.portal_base.como_adjudicatario.total_no_periodo > 0 {
            println!(
                "  Contratos detalhados como adjudicatário: {} (soma contratual: {})",
                fmt_int(p.portal_base.como_adjudicatario.total_no_periodo),
                pal.green_bold(&fmt_eur(
                    p.portal_base
                        .como_adjudicatario
                        .valor_total_contratos_no_periodo
                )),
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
                    fmt_opt_eur(c.preco_contratual),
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
                fmt_int(p.portal_base.como_adjudicante.total_no_periodo),
                pal.yellow_bold(&fmt_eur(
                    p.portal_base
                        .como_adjudicante
                        .valor_total_contratos_no_periodo
                )),
            );
            for c in &p.portal_base.como_adjudicante.contratos {
                let extra_tag = format_contract_extra_tags(c);
                let mod_tag = format_contract_mod_tag(c.delta_preco_pct, c.delta_prazo_dias);
                println!(
                    "    - #{} ({}) {} | {}{}{}",
                    c.id_contrato,
                    c.data_celebracao.as_deref().unwrap_or("-"),
                    fmt_opt_eur(c.preco_contratual),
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
                fmt_int(m.total_modificacoes),
                fmt_int(m.total_contratos_modificados),
                fmt_eur_signed(m.delta_preco_total),
                m.delta_prazo_dias_total,
            );
            for item in &m.registos {
                let delta_p = item
                    .delta_preco
                    .map(|d| {
                        let pct = item
                            .delta_preco_pct
                            .map(|p| format!(" ({})", fmt_pct_signed(p)))
                            .unwrap_or_default();
                        format!(" preço {}{}", fmt_eur_signed(d), pct)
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
                fmt_int(an.total_anuncios),
                an.format_prices(fmt_eur),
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
        println!("{}", pal.section("Subvenções & Doações — IGF"));
        if p.subvencoes.total_recebidas > 0 {
            println!(
                "  Recebidas: {} registos | total: {}",
                fmt_int(p.subvencoes.total_recebidas),
                pal.green_bold(&fmt_eur(p.subvencoes.valor_total_recebido))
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
                "  Concedidas (entidade pública): {} registos | total: {}",
                fmt_int(p.subvencoes.total_concedidas),
                fmt_eur(p.subvencoes.valor_total_concedido)
            );
        }
    }

    // Benefícios Fiscais AT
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
        println!(
            "{}",
            pal.section(&format!(
                "Benefícios Fiscais — AT (Art.º 15.º-A EBF){years_label}"
            ))
        );
        println!(
            "  Total líquido: {} em {} registos",
            pal.yellow_bold(&fmt_eur(bf.valor_total)),
            fmt_int(bf.total_registos)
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
                        fmt_int(i.num_registos)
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
                .map(|c| format!(" [{}]", clean(c)))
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
        print_financas_municipais(&pal, fm);
    }

    if !p.analise.is_empty() {
        println!("{}", pal.section("Análise & Rede de Parceiros"));
        print_analytics_body(&pal, &p.analise, 5);
    }

    println!(
        "\n{}",
        pal.dim(&format!(
            "Fontes oficiais: dados.gov.pt, AT, Comissão Europeia, GLEIF, Banco de Portugal (BPstat) & INE · snapshot {}",
            fmt_snapshot_ts(p.built_at.as_deref())
        ))
    );
}

pub fn print_vies_result(v: &ViesCheckResult) {
    let pal = Palette::stdout();
    println!(
        "{}",
        pal.section("EU VIES — Validação IVA Intracomunitário (tempo real)")
    );
    let badge = match v.status {
        ViesStatus::Valid => pal.green_bold("✓ VÁLIDO"),
        ViesStatus::Invalid => pal.red_bold("✗ NÃO REGISTADO"),
        ViesStatus::Unavailable => pal.yellow_bold("⚠ INDISPONÍVEL"),
    };
    println!("  {} ({}) — {}", v.vat_number, badge, v.status.label_pt());
    if let Some(name) = &v.name {
        println!("  Nome VIES:   {}", clean(name));
    }
    if let Some(addr) = &v.address {
        println!("  Morada VIES: {}", clean(addr));
    }
    if let Some(msg) = &v.message {
        println!("  Nota:        {}", clean(msg));
    }
    if let Some(dt) = &v.request_date {
        println!("  Consultado:  {dt}");
    }
}

pub fn print_search_hits(hits: &[SearchHit]) {
    let pal = Palette::stdout();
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
            tags.push(clean(sede));
        }
        if let Some(cae) = &h.cae {
            tags.push(format!("CAE {}", clean(cae)));
        }
        let extra = if tags.is_empty() {
            String::new()
        } else {
            format!(" {}", pal.dim(&format!("({})", tags.join(" · "))))
        };
        println!(
            "{}  {}{}",
            pal.yellow_bold(&h.nif),
            clean(&h.nome_principal),
            extra
        );
    }
}

fn format_contract_extra_tags(c: &nifrs_core::query::BaseContractItem) -> String {
    let mut parts = Vec::new();
    if let Some(pct) = c.variacao_vs_base_pct {
        parts.push(format!("{} vs base", fmt_pct_signed(pct)));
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
        parts.push(format!("{} preço", fmt_pct_signed(pct)));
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
