use nifrs_core::query::{
    CohortTotals, RankingResult, RegionRankEntry, RegionSummary, SectorRankEntry, SectorSummary,
};

use super::analytics::{print_bpstat_benchmark, print_financas_municipais};
use super::{Palette, char_len, clean, fmt_eur, fmt_int, pad_left, pad_right, truncate};

pub fn print_ranking(res: &RankingResult) {
    let pal = Palette::stdout();
    println!(
        "{} — {}",
        pal.cyan_bold(&format!("Ranking [{}]", res.fonte)),
        pal.bold(&res.metrica)
    );
    if res.entries.is_empty() {
        println!("Nenhuma entidade encontrada para os filtros indicados.");
        return;
    }
    let w_val = res
        .entries
        .iter()
        .map(|e| char_len(&fmt_eur(e.valor_principal)))
        .max()
        .unwrap_or(14)
        .max(14);
    let w_reg = res
        .entries
        .iter()
        .map(|e| char_len(&fmt_int(e.registos)))
        .max()
        .unwrap_or(4)
        .max(4);
    println!("{}", pal.heavy_rule(92));
    for e in &res.entries {
        let mut tags = Vec::new();
        if e.is_startup {
            tags.push("Startup".to_string());
        }
        if let Some(sede) = &e.sede {
            tags.push(clean(sede));
        }
        if let Some(cae) = &e.cae {
            tags.push(format!("CAE {}", clean(cae)));
        }
        let meta = if tags.is_empty() {
            String::new()
        } else {
            format!(" {}", pal.dim(&format!("({})", tags.join(" · "))))
        };
        println!(
            "{:>3}. {}  {}  ({} reg.)  {}{}",
            e.rank,
            pal.yellow_bold(&e.nif),
            pal.green_bold(&pad_left(&fmt_eur(e.valor_principal), w_val)),
            pad_left(&fmt_int(e.registos), w_reg),
            truncate(&e.nome_principal, 46),
            meta
        );
    }
}

pub fn print_sector_list(list: &[SectorRankEntry]) {
    let pal = Palette::stdout();
    println!(
        "{}",
        pal.cyan_bold("Setores económicos (divisões CAE) mais representados")
    );
    if list.is_empty() {
        println!("Nenhum setor encontrado.");
        return;
    }
    let w_ent = list
        .iter()
        .map(|s| char_len(&fmt_int(s.total_entidades)))
        .max()
        .unwrap_or(5)
        .max(5);
    let w_pme = list
        .iter()
        .map(|s| char_len(&fmt_int(s.entidades_pme)))
        .max()
        .unwrap_or(4)
        .max(4);
    let w_base = list
        .iter()
        .map(|s| char_len(&fmt_eur(s.base_adjudicatario_eur)))
        .max()
        .unwrap_or(14)
        .max(14);
    println!("{}", pal.heavy_rule(102));
    for (idx, s) in list.iter().enumerate() {
        println!(
            "{:>3}. {} {} │ {} ent. ({} PME) │ BASE: {}",
            idx + 1,
            pal.yellow_bold(&format!("CAE {}", s.cae_divisao)),
            pad_right(&truncate(&s.designacao, 44), 44),
            pad_left(&fmt_int(s.total_entidades), w_ent),
            pad_left(&fmt_int(s.entidades_pme), w_pme),
            pal.green(&pad_left(&fmt_eur(s.base_adjudicatario_eur), w_base)),
        );
    }
}

pub fn print_region_list(list: &[RegionRankEntry]) {
    let pal = Palette::stdout();
    println!("{}", pal.cyan_bold("Concelhos / Sedes mais representados"));
    if list.is_empty() {
        println!("Nenhum concelho encontrado.");
        return;
    }
    let w_ent = list
        .iter()
        .map(|r| char_len(&fmt_int(r.total_entidades)))
        .max()
        .unwrap_or(5)
        .max(5);
    let w_pme = list
        .iter()
        .map(|r| char_len(&fmt_int(r.entidades_pme)))
        .max()
        .unwrap_or(4)
        .max(4);
    let w_base = list
        .iter()
        .map(|r| char_len(&fmt_eur(r.base_adjudicatario_eur)))
        .max()
        .unwrap_or(14)
        .max(14);
    println!("{}", pal.heavy_rule(94));
    for (idx, r) in list.iter().enumerate() {
        println!(
            "{:>3}. {} │ {} ent. ({} PME) │ BASE adjudicat.: {}",
            idx + 1,
            pal.bold(&pad_right(&truncate(&r.sede, 32), 32)),
            pad_left(&fmt_int(r.total_entidades), w_ent),
            pad_left(&fmt_int(r.entidades_pme), w_pme),
            pal.green(&pad_left(&fmt_eur(r.base_adjudicatario_eur), w_base)),
        );
    }
}

fn print_cohort_totals(pal: &Palette, t: &CohortTotals) {
    println!(
        "  Entidades:   {} (PME: {} · Não-PME: {} · Startups: {} · Consignação IRS: {} · LEI GLEIF: {})",
        pal.bold(&fmt_int(t.total_entidades)),
        fmt_int(t.entidades_pme),
        fmt_int(t.entidades_nao_pme),
        fmt_int(t.entidades_startup),
        fmt_int(t.entidades_consignacao_irs),
        fmt_int(t.entidades_gleif),
    );
    println!(
        "  Portal BASE: Adjudicatário {} ({} contr.) | Adjudicante {} ({} contr.)",
        pal.green_bold(&fmt_eur(t.base_adjudicatario_eur)),
        fmt_int(t.base_adjudicatario_contratos),
        pal.yellow_bold(&fmt_eur(t.base_adjudicante_eur)),
        fmt_int(t.base_adjudicante_contratos),
    );
    println!(
        "  Fundos:      PRR {} ({} ent.) | PT2030 {} ({} ent.) | PT2020 {} ({} ent.) | EU FTS {} ({} ent.)",
        fmt_eur(t.prr_contratado_eur),
        fmt_int(t.prr_entidades),
        fmt_eur(t.pt2030_fundo_aprovado_eur),
        fmt_int(t.pt2030_entidades),
        fmt_eur(t.pt2020_quota_estimada_eur),
        fmt_int(t.pt2020_entidades),
        fmt_eur(t.eu_fts_contratado_eur),
        fmt_int(t.eu_fts_entidades),
    );
    println!(
        "  Fiscal/IGF:  Benefícios Fiscais AT {} ({} ent.) | Subvenções IGF {} ({} ent.)",
        fmt_eur(t.bf_total_eur),
        fmt_int(t.bf_entidades),
        fmt_eur(t.igf_recebido_eur),
        fmt_int(t.igf_entidades),
    );
}

fn print_top_compact_entities(
    pal: &Palette,
    heading: &str,
    items: &[nifrs_core::query::EntityCompactSummary],
) {
    if items.is_empty() {
        return;
    }
    println!("{}", pal.section(heading));
    let w_base = items
        .iter()
        .map(|e| char_len(&fmt_eur(e.base_hist_adjudicatario_eur)))
        .max()
        .unwrap_or(14)
        .max(14);
    let w_prr = items
        .iter()
        .map(|e| char_len(&fmt_eur(e.prr_beneficiario_final_eur)))
        .max()
        .unwrap_or(12)
        .max(12);
    let w_bf = items
        .iter()
        .map(|e| char_len(&fmt_eur(e.bf_total_eur)))
        .max()
        .unwrap_or(12)
        .max(12);
    for (idx, e) in items.iter().enumerate() {
        println!(
            "  {:>2}. {}  {} │ BASE: {} │ PRR: {} │ BF: {}",
            idx + 1,
            pal.yellow_bold(&e.nif),
            pad_right(&truncate(&e.nome_principal, 38), 38),
            pal.green(&pad_left(&fmt_eur(e.base_hist_adjudicatario_eur), w_base)),
            pad_left(&fmt_eur(e.prr_beneficiario_final_eur), w_prr),
            pad_left(&fmt_eur(e.bf_total_eur), w_bf),
        );
    }
}

pub fn print_sector_summary(s: &SectorSummary) {
    let pal = Palette::stdout();
    println!("{}", pal.heavy_rule(92));
    println!(
        "{} — {}",
        pal.cyan_bold(&format!("SETOR CAE {}", s.cae_prefixo)),
        pal.bold(&clean(&s.designacao_divisao))
    );
    println!("{}", pal.heavy_rule(92));
    if let Some(latest) = s.ine_portugal.first() {
        println!(
            "{} · CAE Rev. {} · {} · {}",
            pal.cyan_bold("INE · Portugal"),
            latest.revisao,
            latest.cae,
            clean(&latest.designacao)
        );
        let count = |v: Option<i64>| v.map_or_else(|| "—".into(), |x| fmt_int(x as u64));
        let euros = |v: Option<i64>| v.map_or_else(|| "—".into(), |x| fmt_eur(x as f64));
        for row in &s.ine_portugal {
            println!(
                "  {} · Empresas {} · Pessoal ao serviço {} · Volume de negócios {} · VAB {}",
                row.ano,
                count(row.empresas),
                count(row.pessoal_ao_servico),
                euros(row.volume_negocios_eur),
                euros(row.vab_eur)
            );
            if !row.notas.is_empty() {
                println!("    {}", clean(&row.notas.join(" · ")));
            }
        }
        println!(
            "\n{}",
            pal.cyan_bold("Entidades da base local · cobertura parcial")
        );
    }
    print_cohort_totals(&pal, &s.totais);
    if let Some(bm) = &s.benchmark_setor {
        println!();
        print_bpstat_benchmark(&pal, bm);
    }
    if !s.top_sedes.is_empty() {
        let parts: Vec<String> = s
            .top_sedes
            .iter()
            .take(8)
            .map(|b| format!("{} ({})", clean(&b.designacao), fmt_int(b.contagem)))
            .collect();
        println!(
            "{}\n  {}",
            pal.section("Principais Sedes/Concelhos"),
            parts.join(" · ")
        );
    }
    print_top_compact_entities(&pal, "Principais Entidades no Setor", &s.top_entidades);
}

pub fn print_region_summary(r: &RegionSummary) {
    let pal = Palette::stdout();
    println!("{}", pal.heavy_rule(92));
    println!(
        "{} {} {}",
        pal.cyan_bold("CONCELHO / SEDE:"),
        pal.bold(&clean(&r.sede_canonica)),
        pal.dim(&format!("(correspondência {})", r.correspondencia))
    );
    println!("{}", pal.heavy_rule(92));
    print_cohort_totals(&pal, &r.totais);
    if let Some(fm) = &r.financas_municipais {
        print_financas_municipais(&pal, fm);
    }
    if !r.top_caes.is_empty() {
        println!("{}", pal.section("Principais Divisões CAE no Concelho"));
        let w_cnt = r
            .top_caes
            .iter()
            .take(8)
            .map(|b| char_len(&fmt_int(b.contagem)))
            .max()
            .unwrap_or(4)
            .max(4);
        for b in r.top_caes.iter().take(8) {
            println!(
                "  • {} ({} ent.) — {}",
                pal.yellow(&format!("CAE {}", b.chave)),
                pad_left(&fmt_int(b.contagem), w_cnt),
                truncate(&b.designacao, 54)
            );
        }
    }
    print_top_compact_entities(&pal, "Principais Entidades no Concelho", &r.top_entidades);
}
