use nifrs_core::query::CompareEntityItem;

use super::{
    Palette, char_len, clean, fmt_compact_eur, fmt_eur, fmt_int, pad_left, pad_right, truncate,
};

// =============================================================================
// Comparação lado-a-lado (2–4 NIFs) e empilhada (5–10 NIFs)
// =============================================================================

pub fn print_comparison(items: &[CompareEntityItem]) {
    let pal = Palette::stdout();
    print!("{}", format_comparison(items, &pal));
}

pub(super) fn format_comparison(items: &[CompareEntityItem], pal: &Palette) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{}",
        pal.cyan_bold(&format!("Comparação de entidades ({} NIFs)", items.len()))
    );

    for summary in items
        .iter()
        .filter_map(|i| i.summary.as_ref())
        .filter(|s| s.pt2020_sem_estimativa_count > 0)
    {
        let _ = writeln!(
            out,
            "PT2020 / MAR2020 · {} · Sem estimativa em {} de {} operações",
            summary.nif, summary.pt2020_sem_estimativa_count, summary.pt2020_operacoes_count
        );
    }

    for it in items {
        if let (Some(s), Some(c)) = (&it.summary, &it.cobertura) {
            for (name, missing, total) in [
                (
                    "BASE · preço base",
                    c.anuncios_sem_preco_base,
                    s.base_anuncios_count,
                ),
                (
                    "EU FTS · contratado ou estimado",
                    c.eu_fts_sem_contratado_ou_estimado,
                    s.eu_fts_registos_count,
                ),
                (
                    "EU FTS · consumido",
                    c.eu_fts_sem_consumido,
                    s.eu_fts_registos_count,
                ),
            ] {
                if missing > 0 {
                    let _ = writeln!(
                        out,
                        "{name} · {} · Com valor em {} de {total} registos",
                        s.nif,
                        total.saturating_sub(missing)
                    );
                }
            }
        }
    }

    let reported = |s: &nifrs_core::query::EntityCompactSummary,
                    value: f64,
                    total: u64,
                    gap: fn(&nifrs_core::query::ComparisonCoverage) -> u64| {
        let c = items
            .iter()
            .find(|it| it.nif == s.nif)
            .and_then(|it| it.cobertura.as_ref());
        (!c.is_some_and(|c| gap(c) >= total)).then_some(value)
    };

    if items.len() <= 4 && !items.is_empty() {
        // Tabela lado-a-lado alinhada com destaque do líder por linha e contagens preservadas
        let label_w = 24usize;
        let col_w = match items.len() {
            1..=2 => 30usize,
            3 => 27usize,
            _ => 23usize,
        };
        let total_w = label_w + items.len() * (col_w + 3);
        let _ = writeln!(out, "{}", pal.heavy_rule(total_w));

        // Cabeçalho com nomes e NIFs
        let mut h1 = pad_right("INDICADOR", label_w);
        let mut h2 = pad_right("", label_w);
        for it in items {
            let name = it
                .summary
                .as_ref()
                .map(|s| truncate(&s.nome_principal, col_w))
                .unwrap_or_else(|| "[Sem registo]".into());
            h1.push_str(" │ ");
            h1.push_str(&pal.bold(&pad_left(&name, col_w)));
            h2.push_str(" │ ");
            h2.push_str(&pal.yellow_bold(&pad_left(&it.nif, col_w)));
        }
        let _ = writeln!(out, "{h1}");
        let _ = writeln!(out, "{h2}");
        let _ = writeln!(out, "{}", pal.light_rule(total_w));

        let push_text_row =
            |out: &mut String, lbl: &str, f: &dyn Fn(&CompareEntityItem) -> String| {
                let mut line = pal.dim(&pad_right(lbl, label_w));
                for it in items {
                    let v = truncate(&f(it), col_w);
                    line.push_str(" │ ");
                    line.push_str(&pad_left(&v, col_w));
                }
                let _ = writeln!(out, "{line}");
            };

        let push_money_row =
            |out: &mut String,
             lbl: &str,
             val_fn: &dyn Fn(&nifrs_core::query::EntityCompactSummary) -> Option<f64>,
             cnt_fn: Option<&dyn Fn(&nifrs_core::query::EntityCompactSummary) -> u64>| {
                let vals: Vec<Option<f64>> = items
                    .iter()
                    .map(|it| it.summary.as_ref().and_then(val_fn))
                    .collect();
                let max_pos = vals
                    .iter()
                    .flatten()
                    .copied()
                    .filter(|&v| v > 0.005)
                    .reduce(f64::max);
                let max_cnt = max_pos
                    .map(|m| {
                        vals.iter()
                            .flatten()
                            .filter(|&&v| (v - m).abs() < 0.005)
                            .count()
                    })
                    .unwrap_or(0);

                let mut line = pad_right(lbl, label_w);
                for (i, it) in items.iter().enumerate() {
                    let cell = match it.summary.as_ref().zip(vals[i]) {
                        Some((s, v)) => {
                            let suffix = cnt_fn
                                .map(|f| format!(" ({})", fmt_int(f(s))))
                                .unwrap_or_default();
                            let full = format!("{}{suffix}", fmt_eur(v));
                            let txt = if char_len(&full) > col_w {
                                let compact = format!("{}{suffix}", fmt_compact_eur(v));
                                if char_len(&compact) > col_w {
                                    truncate(&compact, col_w)
                                } else {
                                    compact
                                }
                            } else {
                                full
                            };
                            let padded = pad_left(&txt, col_w);
                            if max_cnt == 1 && max_pos.is_some_and(|m| (v - m).abs() < 0.005) {
                                pal.green_bold(&padded)
                            } else {
                                padded
                            }
                        }
                        None => pad_left("—", col_w),
                    };
                    line.push_str(" │ ");
                    line.push_str(&cell);
                }
                let _ = writeln!(out, "{line}");
            };

        push_text_row(&mut out, "Sede / CAE", &|it| {
            it.summary
                .as_ref()
                .map(|s| {
                    let mut p = Vec::new();
                    if let Some(sd) = &s.sede {
                        p.push(clean(sd));
                    }
                    if let Some(c) = &s.cae {
                        p.push(format!("CAE {c}"));
                    }
                    if p.is_empty() {
                        "—".into()
                    } else {
                        p.join(" · ")
                    }
                })
                .unwrap_or_else(|| "—".into())
        });
        push_text_row(&mut out, "PME / Startup / IRS", &|it| {
            it.summary
                .as_ref()
                .map(|s| {
                    let mut p = Vec::new();
                    if let Some(pme) = s.pme {
                        p.push(if pme { "PME" } else { "Não PME" });
                    }
                    if s.is_startup {
                        p.push("Startup");
                    }
                    if s.is_consignacao_irs {
                        p.push("IRS");
                    }
                    if p.is_empty() {
                        "—".into()
                    } else {
                        p.join(" · ")
                    }
                })
                .unwrap_or_else(|| "—".into())
        });
        push_text_row(&mut out, "GLEIF (LEI)", &|it| {
            it.summary
                .as_ref()
                .and_then(|s| s.lei.as_deref())
                .unwrap_or("—")
                .to_string()
        });
        let _ = writeln!(out, "{}", pal.light_rule(total_w));
        push_money_row(
            &mut out,
            "PRR (Benef. Final)",
            &|s| Some(s.prr_beneficiario_final_eur),
            Some(&|s| s.prr_projetos_count),
        );
        push_money_row(
            &mut out,
            "PT2030 (Fundo aprov.)",
            &|s| Some(s.pt2030_fundo_aprovado_eur),
            Some(&|s| s.pt2030_operacoes_count),
        );
        push_money_row(
            &mut out,
            "PT2020 (Quota est.)",
            &|s| s.pt2020_estimado(),
            Some(&|s| s.pt2020_operacoes_count),
        );
        push_money_row(
            &mut out,
            "Fundos UE (EU FTS)",
            &|s| {
                reported(s, s.eu_fts_contratado_eur, s.eu_fts_registos_count, |c| {
                    c.eu_fts_sem_contratado_ou_estimado
                })
            },
            Some(&|s| s.eu_fts_registos_count),
        );
        push_money_row(
            &mut out,
            "EU FTS (Consumido)",
            &|s| {
                reported(s, s.eu_fts_consumido_eur, s.eu_fts_registos_count, |c| {
                    c.eu_fts_sem_consumido
                })
            },
            None,
        );
        push_money_row(
            &mut out,
            "BASE (Adjudicatário)",
            &|s| Some(s.base_hist_adjudicatario_eur),
            Some(&|s| s.base_hist_adjudicatario_count),
        );
        push_money_row(
            &mut out,
            "BASE (Adjudicante)",
            &|s| Some(s.base_hist_adjudicante_eur),
            Some(&|s| s.base_hist_adjudicante_count),
        );
        push_money_row(
            &mut out,
            "BASE (Mod. Δ preço)",
            &|s| Some(s.base_mod_delta_preco_eur),
            Some(&|s| s.base_mod_count),
        );
        push_money_row(
            &mut out,
            "BASE (Anúncios)",
            &|s| {
                reported(
                    s,
                    s.base_anuncios_preco_base_eur,
                    s.base_anuncios_count,
                    |c| c.anuncios_sem_preco_base,
                )
            },
            Some(&|s| s.base_anuncios_count),
        );
        push_money_row(
            &mut out,
            "IGF (Recebido)",
            &|s| Some(s.igf_recebido_eur),
            Some(&|s| s.igf_recebido_count),
        );
        push_money_row(
            &mut out,
            "Benefícios Fiscais AT",
            &|s| Some(s.bf_total_eur),
            Some(&|s| s.bf_registos_count),
        );
        let _ = writeln!(out, "{}", pal.heavy_rule(total_w));
        return out;
    }

    // Layout empilhado para 5–10 entidades
    let _ = writeln!(out, "{}", pal.heavy_rule(84));
    for item in items {
        match &item.summary {
            Some(s) => {
                let mut tags = Vec::new();
                if let Some(sede) = &s.sede {
                    tags.push(clean(sede));
                }
                if let Some(cae) = &s.cae {
                    tags.push(format!("CAE {}", clean(cae)));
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
                let _ = writeln!(
                    out,
                    "{}  {}{}",
                    pal.yellow_bold(&s.nif),
                    pal.bold(&clean(&s.nome_principal)),
                    meta
                );
                let _ = writeln!(
                    out,
                    "  PRR Benef. Final: {:>18} ({:>3}) | PT2030: {:>18} ({:>3}) | PT2020: {:>18} ({:>3})",
                    fmt_eur(s.prr_beneficiario_final_eur),
                    s.prr_projetos_count,
                    fmt_eur(s.pt2030_fundo_aprovado_eur),
                    s.pt2030_operacoes_count,
                    super::fmt_amount(s.pt2020_estimado()),
                    s.pt2020_operacoes_count,
                );
                if s.eu_fts_registos_count > 0 {
                    let _ = writeln!(
                        out,
                        "  Fundos UE (FTS):  {:>18} ({:>3}) | Consumido UE: {:>18}",
                        super::fmt_amount(reported(
                            s,
                            s.eu_fts_contratado_eur,
                            s.eu_fts_registos_count,
                            |c| c.eu_fts_sem_contratado_ou_estimado
                        )),
                        s.eu_fts_registos_count,
                        super::fmt_amount(reported(
                            s,
                            s.eu_fts_consumido_eur,
                            s.eu_fts_registos_count,
                            |c| c.eu_fts_sem_consumido
                        )),
                    );
                }
                let _ = writeln!(
                    out,
                    "  BASE Adjudicat.:  {:>18} ({:>4}) | BASE Adjudic.: {:>18} ({:>4}) | Mod Δ: {:>16} ({:>3})",
                    fmt_eur(s.base_hist_adjudicatario_eur),
                    s.base_hist_adjudicatario_count,
                    fmt_eur(s.base_hist_adjudicante_eur),
                    s.base_hist_adjudicante_count,
                    fmt_eur(s.base_mod_delta_preco_eur),
                    s.base_mod_count,
                );
                let _ = writeln!(
                    out,
                    "  BASE Anúncios:    {:>18} ({:>4}) | IGF Recebido:  {:>18} ({:>4}) | Benef. Fisc.: {:>16} ({:>3})",
                    super::fmt_amount(reported(
                        s,
                        s.base_anuncios_preco_base_eur,
                        s.base_anuncios_count,
                        |c| c.anuncios_sem_preco_base
                    )),
                    s.base_anuncios_count,
                    fmt_eur(s.igf_recebido_eur),
                    s.igf_recebido_count,
                    fmt_eur(s.bf_total_eur),
                    s.bf_registos_count,
                );
            }
            None => {
                let _ = writeln!(
                    out,
                    "{}  [Sem registo na base de dados local]",
                    pal.yellow(&item.nif)
                );
            }
        }
        let _ = writeln!(out, "{}", pal.light_rule(84));
    }
    out
}
