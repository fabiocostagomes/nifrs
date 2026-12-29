use std::fmt::Write as _;

use super::escape_md_cell;
use crate::query::{BaseContractItem, BaseProcurementSignals, ProcurementIndicators};
use crate::report::formatting::{
    fmt_dec1, fmt_eur, fmt_eur_signed, fmt_int, fmt_pct, fmt_pct_signed,
};

pub(super) fn write_md_base_contracts(out: &mut String, heading: &str, items: &[BaseContractItem]) {
    if items.is_empty() {
        return;
    }
    let _ = writeln!(out, "### {heading}\n");
    let _ = writeln!(
        out,
        "| Contrato | Data | Procedimento | Preço Contratual | Objeto |"
    );
    let _ = writeln!(out, "| :--- | :--- | :--- | ---: | :--- |");
    for c in items {
        let _ = writeln!(
            out,
            "| `#{}` | {} | {} | {} | {} |",
            escape_md_cell(&c.id_contrato),
            escape_md_cell(c.data_celebracao.as_deref().unwrap_or("-")),
            escape_md_cell(c.tipo_procedimento.as_deref().unwrap_or("-")),
            fmt_eur(c.preco_contratual.unwrap_or(0.0)),
            escape_md_cell(c.objeto.as_deref().unwrap_or("-")),
        );
    }
    let _ = writeln!(out);
}

pub(super) fn write_md_signals(out: &mut String, heading: &str, s: &BaseProcurementSignals) {
    let _ = writeln!(
        out,
        "### {heading} ({} contratos · {})\n",
        fmt_int(s.total_contratos),
        fmt_eur(s.valor_total)
    );
    let _ = writeln!(out, "| Indicador | Valor |");
    let _ = writeln!(out, "| :--- | ---: |");
    let _ = writeln!(
        out,
        "| Ajuste direto | {} ({} · {} €) |",
        fmt_pct(s.ajustes_diretos_pct),
        fmt_int(s.ajustes_diretos_count),
        fmt_pct(s.ajustes_diretos_valor_pct),
    );
    let _ = writeln!(
        out,
        "| Consulta prévia | {} ({} · {} €) |",
        fmt_pct(s.consultas_previas_pct),
        fmt_int(s.consultas_previas_count),
        fmt_pct(s.consultas_previas_valor_pct),
    );
    let _ = writeln!(
        out,
        "| Concurso público/limitado | {} ({} · {} €) |",
        fmt_pct(s.concursos_pct),
        fmt_int(s.concursos_count),
        fmt_pct(s.concursos_valor_pct),
    );
    if let Some(v) = s.variacao_media_vs_base_pct {
        let _ = writeln!(
            out,
            "| Variação média vs. preço base | {} |",
            fmt_pct_signed(v)
        );
    }
    if let Some(c) = s.media_concorrentes {
        let _ = writeln!(out, "| Média de concorrentes | {} |", fmt_dec1(c));
    }
    if let Some(cv) = s.media_convidados {
        let _ = writeln!(out, "| Média de convidados | {} |", fmt_dec1(cv));
    }
    if s.contratos_modificados_count > 0 {
        let _ = writeln!(
            out,
            "| Contratos modificados | {} ({}) |",
            fmt_int(s.contratos_modificados_count),
            fmt_pct(s.contratos_modificados_pct),
        );
    }
    if s.contratos_ecologicos_count > 0 {
        let _ = writeln!(
            out,
            "| Contratos ecológicos | {} ({}) |",
            fmt_int(s.contratos_ecologicos_count),
            fmt_pct(s.contratos_ecologicos_pct),
        );
    }
    if let Some(t1) = s.concentracao_top1_pct {
        let t3 = s
            .concentracao_top3_pct
            .map(|v| format!(" / Top-3: {}", fmt_pct(v)))
            .unwrap_or_default();
        let _ = writeln!(out, "| Concentração | Top-1: {}{t3} |", fmt_pct(t1));
    }
    let _ = writeln!(out);
}

pub(super) fn write_md_procurement_indicators(out: &mut String, ind: &ProcurementIndicators) {
    if ind.is_empty() {
        return;
    }
    let _ = writeln!(
        out,
        "### Indicadores Objetivos de Contratação Pública (Portal BASE)\n"
    );
    let _ = writeln!(
        out,
        "> *Nota metodológica:* sinais puramente factuais derivados dos contratos publicados no Portal BASE — não constituem juízo de ilegalidade ou irregularidade.\n"
    );
    if let Some(sb) = &ind.concursos_concorrente_unico_adjudicatario {
        let _ = writeln!(
            out,
            "- **Concursos com 1 concorrente (como adjudicatário):** {} de {} ({}) · {}",
            fmt_int(sb.concursos_1_concorrente),
            fmt_int(sb.total_concursos_com_dados),
            fmt_pct(sb.pct_1_concorrente),
            fmt_eur(sb.valor_1_concorrente),
        );
    }
    if let Some(sb) = &ind.concursos_concorrente_unico_adjudicante {
        let _ = writeln!(
            out,
            "- **Concursos com 1 concorrente (como adjudicante):** {} de {} ({}) · {}",
            fmt_int(sb.concursos_1_concorrente),
            fmt_int(sb.total_concursos_com_dados),
            fmt_pct(sb.pct_1_concorrente),
            fmt_eur(sb.valor_1_concorrente),
        );
    }
    for c in &ind.concentracoes_elevadas {
        let _ = writeln!(
            out,
            "- **Concentração elevada (como {}):** {} do valor ({} de {} contratos · {}) com `{}` ({})",
            c.papel_entidade,
            fmt_pct(c.quota_valor_pct),
            fmt_int(c.num_contratos_parceiro),
            fmt_int(c.total_contratos_papel),
            fmt_eur(c.valor_parceiro),
            c.contraparte_nif,
            escape_md_cell(&c.contraparte_nome),
        );
    }
    if !ind.ajustes_diretos_acima_limiar.is_empty() {
        let _ = writeln!(
            out,
            "\n**Ajustes diretos sucessivos abaixo do limiar CCP cuja soma anual o ultrapassa:**\n"
        );
        let _ = writeln!(
            out,
            "| Ano | Papel | Contraparte | Categoria (Limiar) | Contratos | Soma Anual |"
        );
        let _ = writeln!(out, "| ---: | :--- | :--- | :--- | ---: | ---: |");
        for cl in &ind.ajustes_diretos_acima_limiar {
            let cat_lbl = if cl.categoria == "empreitada" {
                "Empreitada (30 000 €)"
            } else {
                "Bens/Serviços (20 000 €)"
            };
            let _ = writeln!(
                out,
                "| {} | {} | `{}` {} | {} | {} | {} |",
                cl.ano,
                escape_md_cell(&cl.papel_entidade),
                escape_md_cell(&cl.contraparte_nif),
                escape_md_cell(&cl.contraparte_nome),
                cat_lbl,
                fmt_int(cl.num_contratos),
                fmt_eur(cl.valor_total),
            );
        }
    }
    if !ind.derrapagens_relevantes.is_empty() {
        let _ = writeln!(
            out,
            "\n**Modificações com derrapagem relevante (Δ preço ≥ +25% ou Δ prazo ≥ +180 dias):**\n"
        );
        let _ = writeln!(
            out,
            "| Contrato | Ano | Papel | Δ Preço | Δ Prazo | Objeto |"
        );
        let _ = writeln!(out, "| :--- | ---: | :--- | ---: | ---: | :--- |");
        for d in &ind.derrapagens_relevantes {
            let dp = match (d.delta_preco, d.delta_preco_pct) {
                (Some(v), Some(pct)) => {
                    format!("{} ({})", fmt_eur_signed(v), fmt_pct_signed(pct))
                }
                (Some(v), None) => fmt_eur_signed(v),
                _ => "-".into(),
            };
            let dd = d
                .delta_prazo_dias
                .map(|x| format!("{x:+}d"))
                .unwrap_or_else(|| "-".into());
            let _ = writeln!(
                out,
                "| `#{}` | {} | {} | {} | {} | {} |",
                escape_md_cell(&d.id_contrato),
                d.ano.map(|a| a.to_string()).unwrap_or_else(|| "-".into()),
                escape_md_cell(&d.papel_entidade),
                dp,
                dd,
                escape_md_cell(d.objeto.as_deref().unwrap_or("-")),
            );
        }
    }
    let _ = writeln!(out);
}
