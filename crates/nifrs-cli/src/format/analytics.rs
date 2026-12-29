use nifrs_core::query::{
    BaseProcurementSignals, BpstatBenchmarkInfo, EntityAnalytics, EntityAnalyticsReport,
    GleifGroupInfo, GleifRelationNode, IneFinancasMunicipaisSummary, PartnerSummary,
    ProcurementIndicators,
};

use super::{
    Palette, char_len, clean, fmt_dec1, fmt_eur, fmt_eur_signed, fmt_int, fmt_pct, fmt_pct_signed,
    pad_left, truncate,
};

pub fn print_analytics_report(r: &EntityAnalyticsReport) {
    let pal = Palette::stdout();
    println!("{}", pal.heavy_rule(84));
    println!(
        "{} — {}  {}",
        pal.cyan_bold("ANÁLISE & REDE DE PARCEIROS"),
        pal.bold(&clean(&r.nome_principal)),
        pal.yellow_bold(&format!("[NIF {}]", r.nif))
    );
    let mut meta = vec![r.kind.label_pt().to_string()];
    if let Some(sede) = &r.sede {
        meta.push(format!("Sede: {}", clean(sede)));
    }
    if let Some(cae) = &r.cae {
        meta.push(format!("CAE: {}", clean(cae)));
    }
    println!("{}", meta.join(" · "));
    println!("{}", pal.heavy_rule(84));
    if r.analise.is_empty() {
        println!("Sem indicadores de contratação BASE nem relações de parceiros suficientes.");
        return;
    }
    print_analytics_body(&pal, &r.analise, usize::MAX);
}

pub(super) fn print_analytics_body(pal: &Palette, a: &EntityAnalytics, max_partners: usize) {
    for (label, value) in a.detalhes_base(max_partners) {
        println!("{}  {}", pal.cyan_bold(label), clean(&value));
    }
    if let Some(sig) = &a.base_como_adjudicatario {
        print_base_signals(pal, "Portal BASE como Adjudicatário (Fornecedor)", sig);
    }
    if let Some(sig) = &a.base_como_adjudicante {
        print_base_signals(pal, "Portal BASE como Adjudicante (Comprador)", sig);
    }
    if let Some(ind) = &a.indicadores_contratacao {
        print_procurement_indicators(pal, ind, max_partners);
    }
    print_partner_list(
        pal,
        "Principais Compradores (Portal BASE — Adjudicantes)",
        &a.top_compradores_base,
        max_partners,
    );
    print_partner_list(
        pal,
        "Principais Fornecedores (Portal BASE — Adjudicatários)",
        &a.top_fornecedores_base,
        max_partners,
    );
    print_partner_list(
        pal,
        "Principais Parceiros em Consórcios (PRR / PT2030 / PT2020 / EU FTS)",
        &a.top_parceiros_consorcio,
        max_partners,
    );
    print_partner_list(
        pal,
        "Principais Entidades Concedentes (Subvenções IGF)",
        &a.top_concedentes_igf,
        max_partners,
    );
    if let Some(grp) = &a.grupo_economico {
        print_gleif_group(pal, grp, max_partners);
    }
    if let Some(bm) = &a.benchmark_setor {
        print_bpstat_benchmark(pal, bm);
    }
}

pub(super) fn print_bpstat_benchmark(pal: &Palette, bm: &BpstatBenchmarkInfo) {
    let s = &bm.setor;
    let nat = bm.media_nacional_snf.as_ref();
    let fmt_pct_cmp = |v: Option<f64>, n: Option<f64>| -> Option<String> {
        let val = v?;
        match n {
            Some(nv) => {
                let d = val - nv;
                let norm = if d.abs() < 0.05 { 0.0 } else { d };
                let sign = if norm > 0.0 { "+" } else { "" };
                Some(format!(
                    "{} (SNF {} · {sign}{} pp)",
                    fmt_pct(val),
                    fmt_pct(nv),
                    fmt_dec1(norm)
                ))
            }
            None => Some(fmt_pct(val)),
        }
    };
    println!(
        "  • {} (BPstat {} · CAE {} → {}):",
        pal.bold("Benchmark do Setor (Banco de Portugal · CAE do PRR)"),
        bm.ano,
        bm.cae_entidade,
        clean(&bm.setor_nome)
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
        row2.push(format!("Empresas no setor: {}", fmt_int(ne as u64)));
    }
    if !row2.is_empty() {
        println!("      {}", row2.join(" | "));
    }
}

pub(super) fn print_financas_municipais(pal: &Palette, fm: &IneFinancasMunicipaisSummary) {
    let u = &fm.ultimo;
    println!(
        "{}",
        pal.section(&format!(
            "Finanças Municipais — INE ({} · DICO {} · {})",
            clean(&fm.municipio_nome),
            fm.dico,
            fm.ultimo_ano
        ))
    );
    println!(
        "  Receitas totais: {} | Despesas totais: {}{}",
        u.receitas_total_eur
            .map(|v| pal.green_bold(&fmt_eur(v)))
            .unwrap_or_else(|| "-".into()),
        u.despesas_total_eur
            .map(|v| pal.yellow_bold(&fmt_eur(v)))
            .unwrap_or_else(|| "-".into()),
        u.receita_nf_por_habitante_eur
            .map(|v| format!(" | Receita/hab.: {}", fmt_eur(v)))
            .unwrap_or_default(),
    );
    let mut ratios = Vec::new();
    if let Some(v) = u.receitas_proprias_pct {
        ratios.push(format!("Receitas próprias: {}", fmt_pct(v)));
    }
    if let Some(v) = u.despesas_pessoal_pct {
        ratios.push(format!("Despesas c/ pessoal: {}", fmt_pct(v)));
    }
    if let Some(v) = u.racio_rec_desp_nf_pct {
        ratios.push(format!("Rec./Desp. não fin.: {}", fmt_pct(v)));
    }
    if let Some(v) = u.peso_impostos_pct {
        ratios.push(format!("Peso impostos: {}", fmt_pct(v)));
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

fn print_procurement_indicators(pal: &Palette, ind: &ProcurementIndicators, max_items: usize) {
    if ind.is_empty() {
        return;
    }
    println!(
        "  • {} {}",
        pal.yellow_bold("Indicadores Objetivos de Contratação Pública (Portal BASE)"),
        pal.dim("· sinais factuais, sem juízo de ilegalidade")
    );
    if let Some(sb) = &ind.concursos_concorrente_unico_adjudicatario {
        println!(
            "      Concursos c/ 1 concorrente (adjudicatário): {} de {} ({}) · {}",
            fmt_int(sb.concursos_1_concorrente),
            fmt_int(sb.total_concursos_com_dados),
            pal.yellow_bold(&fmt_pct(sb.pct_1_concorrente)),
            fmt_eur(sb.valor_1_concorrente),
        );
    }
    if let Some(sb) = &ind.concursos_concorrente_unico_adjudicante {
        println!(
            "      Concursos c/ 1 concorrente (adjudicante):   {} de {} ({}) · {}",
            fmt_int(sb.concursos_1_concorrente),
            fmt_int(sb.total_concursos_com_dados),
            pal.yellow_bold(&fmt_pct(sb.pct_1_concorrente)),
            fmt_eur(sb.valor_1_concorrente),
        );
    }
    for c in &ind.concentracoes_elevadas {
        println!(
            "      Concentração elevada ({}): {} ({} de {} contratos · {}) com {} ({})",
            c.papel_entidade,
            pal.yellow_bold(&fmt_pct(c.quota_valor_pct)),
            fmt_int(c.num_contratos_parceiro),
            fmt_int(c.total_contratos_papel),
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
                tags.push(format!("{} ({})", fmt_eur_signed(dp), fmt_pct_signed(pct)));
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

fn print_gleif_group(pal: &Palette, grp: &GleifGroupInfo, max_items: usize) {
    println!(
        "  • {} (LEI {}):",
        pal.bold("Grupo Económico (GLEIF Level 2)"),
        grp.lei
    );
    let print_nodes = |heading: &str, nodes: &[GleifRelationNode]| {
        if nodes.is_empty() {
            return;
        }
        println!("      {}:", pal.yellow(heading));
        for n in nodes.iter().take(max_items) {
            let id = n
                .nif
                .as_deref()
                .map(|x| format!("NIF {x}"))
                .unwrap_or_else(|| format!("LEI {}", n.lei));
            let pct = n
                .ownership_pct
                .map(|p| format!(" ({})", fmt_pct(p)))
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
            format!(
                "Subsidiárias ({} de {})",
                fmt_int(shown as u64),
                fmt_int(grp.total_subsidiarias)
            )
        } else {
            format!("Subsidiárias ({})", fmt_int(grp.total_subsidiarias))
        };
        print_nodes(&heading, &grp.subsidiarias);
    }
    print_nodes("Outras relações (fundos / sucursais)", &grp.outras_relacoes);
}

fn print_base_signals(pal: &Palette, label: &str, s: &BaseProcurementSignals) {
    let has_monetary = s.valor_total.is_finite() && s.valor_total > 0.005;
    let total_val = if has_monetary {
        pal.green(&fmt_eur(s.valor_total))
    } else {
        pal.dim("preço indisponível")
    };
    println!(
        "  • {}: {} contratos ({})",
        pal.bold(label),
        fmt_int(s.total_contratos),
        total_val
    );
    let fmt_val = |pct: f64| -> String {
        if has_monetary {
            format!(" · {} €", fmt_pct(pct))
        } else {
            String::new()
        }
    };
    println!(
        "      Procedimentos: Ajuste direto {} ({}{}) | Consulta prévia {} ({}{}) | Concurso {} ({}{})",
        fmt_pct(s.ajustes_diretos_pct),
        fmt_int(s.ajustes_diretos_count),
        fmt_val(s.ajustes_diretos_valor_pct),
        fmt_pct(s.consultas_previas_pct),
        fmt_int(s.consultas_previas_count),
        fmt_val(s.consultas_previas_valor_pct),
        fmt_pct(s.concursos_pct),
        fmt_int(s.concursos_count),
        fmt_val(s.concursos_valor_pct),
    );
    let mut extras = Vec::new();
    if let Some(var) = s.variacao_media_vs_base_pct {
        extras.push(format!("Var. média vs base: {}", fmt_pct_signed(var)));
    }
    if let Some(c) = s.media_concorrentes {
        extras.push(format!("Média concorrentes: {}", fmt_dec1(c)));
    }
    if let Some(inv) = s.media_convidados {
        extras.push(format!("Média convidados: {}", fmt_dec1(inv)));
    }
    if s.contratos_modificados_count > 0 {
        extras.push(format!(
            "Modificados: {} ({})",
            fmt_int(s.contratos_modificados_count),
            fmt_pct(s.contratos_modificados_pct)
        ));
    }
    if s.contratos_ecologicos_count > 0 {
        extras.push(format!(
            "Ecológicos: {} ({})",
            fmt_int(s.contratos_ecologicos_count),
            fmt_pct(s.contratos_ecologicos_pct)
        ));
    }
    if s.contratos_regime_especial_count > 0 {
        extras.push(format!(
            "Regime especial/PRR: {}",
            fmt_int(s.contratos_regime_especial_count)
        ));
    }
    if let Some(t1) = s.concentracao_top1_pct {
        let t3 = s
            .concentracao_top3_pct
            .map(|v| format!(" / Top-3: {}", fmt_pct(v)))
            .unwrap_or_default();
        extras.push(format!("Concentração Top-1: {}{t3}", fmt_pct(t1)));
    }
    if !extras.is_empty() {
        println!("      {}", pal.dim(&extras.join(" · ")));
    }
}

fn print_partner_list(pal: &Palette, title: &str, list: &[PartnerSummary], max_items: usize) {
    if list.is_empty() {
        return;
    }
    println!("  • {}:", pal.bold(title));
    let slice: Vec<&PartnerSummary> = list.iter().take(max_items).collect();
    let w_val = slice
        .iter()
        .map(|p| char_len(&fmt_eur(p.valor_total)))
        .max()
        .unwrap_or(14)
        .max(14);
    for p in slice {
        let quota = p
            .quota_valor_pct
            .map(|q| format!(" ({})", fmt_pct(q)))
            .unwrap_or_default();
        let fontes =
            if p.fontes.len() > 1 || p.fontes.first().map(String::as_str) != Some("Portal BASE") {
                format!(" [{}]", p.fontes.join(", "))
            } else {
                String::new()
            };
        println!(
            "      - {}  {}{}  ({:>3}x)  {}{}",
            pal.yellow(&p.nif),
            pal.green(&pad_left(&fmt_eur(p.valor_total), w_val)),
            quota,
            p.contagem,
            truncate(&p.nome, 48),
            fontes,
        );
    }
}
