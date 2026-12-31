use nifrs_core::query::BatchEntityRow;

use super::{Palette, char_len, clean, fmt_eur, pad_left, pad_right, truncate};

pub fn print_batch_table(rows: &[BatchEntityRow]) {
    let pal = Palette::stdout();
    let w_prr = rows
        .iter()
        .filter_map(|r| r.summary.as_ref())
        .map(|s| char_len(&fmt_eur(s.prr_beneficiario_final_eur)))
        .max()
        .unwrap_or(14)
        .max(14);
    let w_pt30 = rows
        .iter()
        .filter_map(|r| r.summary.as_ref())
        .map(|s| char_len(&fmt_eur(s.pt2030_fundo_aprovado_eur)))
        .max()
        .unwrap_or(14)
        .max(14);
    let w_base = rows
        .iter()
        .filter_map(|r| r.summary.as_ref())
        .map(|s| char_len(&fmt_eur(s.base_hist_adjudicatario_eur)))
        .max()
        .unwrap_or(14)
        .max(14);
    let w_bf = rows
        .iter()
        .filter_map(|r| r.summary.as_ref())
        .map(|s| char_len(&fmt_eur(s.bf_total_eur)))
        .max()
        .unwrap_or(14)
        .max(14);
    let total_w = 10 + 1 + 13 + 1 + 32 + 1 + w_prr + 1 + w_pt30 + 1 + w_base + 1 + w_bf;
    println!(
        "{} {} {} {} {} {} {}",
        pal.dim(&pad_right("NIF", 10)),
        pal.dim(&pad_right("ESTADO", 13)),
        pal.dim(&pad_right("ENTIDADE", 32)),
        pal.dim(&pad_left("PRR", w_prr)),
        pal.dim(&pad_left("PT2030", w_pt30)),
        pal.dim(&pad_left("BASE ADJ.", w_base)),
        pal.dim(&pad_left("BENEF. FISC.", w_bf)),
    );
    println!("{}", pal.heavy_rule(total_w.min(136)));
    for r in rows {
        match &r.summary {
            Some(s) => {
                println!(
                    "{} {} {} {} {} {} {}",
                    pal.yellow_bold(&pad_right(&r.nif, 10)),
                    pad_right(r.status.as_str(), 13),
                    pad_right(&truncate(&s.nome_principal, 32), 32),
                    pad_left(&fmt_eur(s.prr_beneficiario_final_eur), w_prr),
                    pad_left(&fmt_eur(s.pt2030_fundo_aprovado_eur), w_pt30),
                    pal.green(&pad_left(&fmt_eur(s.base_hist_adjudicatario_eur), w_base)),
                    pad_left(&fmt_eur(s.bf_total_eur), w_bf),
                );
            }
            None => {
                println!(
                    "{} {} -",
                    pad_right(&r.nif, 10),
                    pad_right(r.status.as_str(), 13)
                );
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
                clean(&s.nome_principal),
                s.sede.as_deref().map(clean).unwrap_or_default(),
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
                s.pt2020_estimado()
                    .map(|value| format!("{value:.2}"))
                    .unwrap_or_default(),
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
            let safe: std::borrow::Cow<'_, str> = if !NUM_COLS.contains(&i) {
                crate::tui::export::sanitize_csv_text(col)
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
