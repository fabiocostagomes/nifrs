mod procurement;

use std::fmt::Write as _;

use super::ReportBlock;
use super::formatting::{
    fmt_eur, fmt_eur_signed, fmt_int, fmt_montante, fmt_pct, fmt_pct_signed, fmt_quota,
    format_gleif_address, format_snapshot_ts, format_year_range,
};
use crate::nif::sanitize_cp1252_control_chars;
use crate::query::{
    BpstatBenchmarkInfo, EntityProfile, Indicadores, IneFinancasMunicipaisSummary, PartnerSummary,
};
use procurement::{write_md_base_contracts, write_md_procurement_indicators, write_md_signals};

pub(super) fn render_markdown(
    p: &EntityProfile,
    indicators: Option<&Indicadores>,
    market: &[ReportBlock],
) -> String {
    let mut out = String::with_capacity(8192);
    let clean_name = sanitize_cp1252_control_chars(&p.nome_principal);
    let _ = writeln!(out, "# {clean_name} (`NIF {}`)\n", p.nif);

    let mut meta_rows: Vec<(&str, String)> = vec![
        ("NIF / NIPC", format!("`{}`", p.nif)),
        ("Tipo", p.kind.label_pt().to_string()),
    ];
    if let Some(cae) = &p.cae {
        meta_rows.push(("CAE", format!("`{cae}`")));
    }
    if let Some(sede) = &p.sede {
        meta_rows.push(("Sede", sede.clone()));
    }
    if let Some(pme) = p.pme {
        meta_rows.push(("PME", if pme { "Sim" } else { "Não" }.to_string()));
    }
    if let Some(pais) = &p.pais {
        meta_rows.push(("País", pais.clone()));
    }
    if let Some(st) = &p.startup {
        meta_rows.push((
            "Estatuto Startup Portugal",
            format!("{} ({})", st.estatuto, st.firma),
        ));
    }
    if let Some(c) = &p.consignacao_irs {
        let anos = format_year_range(&c.anos_autorizados);
        let estado = if c.ativo_ultimo_ano_disponivel {
            format!("Ativa ({}) · {anos}", c.ultimo_ano)
        } else {
            format!("Histórico ({anos})")
        };
        meta_rows.push(("Consignação IRS/IVA (AT)", estado));
    }
    if let Some(g) = &p.gleif {
        let mut ginfo = format!("`{}`", g.lei);
        if let Some(st) = &g.entity_status {
            let _ = write!(ginfo, " · {st}");
        }
        if let Some(elf) = &g.legal_form_elf {
            let _ = write!(ginfo, " · ELF `{elf}`");
        }
        if let Some(bic) = &g.bic {
            let _ = write!(ginfo, " · BIC `{bic}`");
        }
        meta_rows.push(("GLEIF (LEI)", ginfo));
        if let Some(addr) = format_gleif_address(g) {
            meta_rows.push(("Morada legal (GLEIF)", addr));
        }
    }
    if !p.nomes_alternativos.is_empty() {
        meta_rows.push(("Nomes alternativos", p.nomes_alternativos.join(" ; ")));
    }

    let _ = writeln!(out, "## 1. Identificação Oficial\n");
    let _ = writeln!(out, "| Campo | Valor |");
    let _ = writeln!(out, "| :--- | :--- |");
    meta_rows.extend(p.detalhes_identidade());
    for (k, v) in meta_rows {
        let _ = writeln!(out, "| {k} | {} |", escape_md_cell(&v));
    }
    let _ = writeln!(out);

    // 2. Resumo Executivo
    let _ = writeln!(out, "## 2. Resumo Executivo por Fonte\n");
    let _ = writeln!(
        out,
        "| Fonte Oficial | Registos / Projetos | Montante Principal |"
    );
    let _ = writeln!(out, "| :--- | ---: | ---: |");
    if !p.prr.totais_por_papel.is_empty() {
        for r in &p.prr.totais_por_papel {
            let _ = writeln!(
                out,
                "| PRR ({}) | {} | {} (pago: {}) |",
                escape_md_cell(&r.papel),
                fmt_int(r.num_projetos),
                fmt_eur(r.valor_contratado),
                fmt_eur(r.valor_pago),
            );
        }
    }
    if !p.prr.contratualizacao.is_empty() {
        let total_contr: f64 = p
            .prr
            .contratualizacao
            .iter()
            .filter_map(|c| c.montante_contratualizado)
            .sum();
        let total_pago: f64 = p
            .prr
            .contratualizacao
            .iter()
            .filter_map(|c| c.valor_pago)
            .sum();
        let _ = writeln!(
            out,
            "| PRR (Contratualização) | {} | {} (pago: {}) |",
            fmt_int(p.prr.contratualizacao.len() as u64),
            fmt_eur(total_contr),
            fmt_eur(total_pago),
        );
    }
    if p.pt2030.total_operacoes > 0 {
        let _ = writeln!(
            out,
            "| PT2030 (AD&C) | {} | {} (fundo aprovado · pago: {}) |",
            fmt_int(p.pt2030.total_operacoes),
            fmt_eur(p.pt2030.entidade_fundo_aprovado_total),
            fmt_eur(p.pt2030.entidade_fundo_pago_total),
        );
    }
    if p.pt2020.total_operacoes > 0 {
        let _ = writeln!(
            out,
            "| PT2020 / MAR2020 (AD&C) | {} | {} (quota estimada · exec.: {}){} |",
            fmt_int(p.pt2020.total_operacoes),
            fmt_montante(p.pt2020.aprovado_estimado()),
            fmt_montante(p.pt2020.executado_estimado()),
            p.pt2020
                .nota_cobertura()
                .map(|note| format!(" · {note}"))
                .unwrap_or_default(),
        );
    }
    if p.eu_fts.total_registos > 0 {
        let _ = writeln!(
            out,
            "| Fundos UE diretos (EU FTS) | {} ({} projetos) | {} (contratado · cons.: {}) |",
            fmt_int(p.eu_fts.total_registos),
            fmt_int(p.eu_fts.total_projetos_distintos),
            fmt_eur(p.eu_fts.montante_contratado_total),
            fmt_eur(p.eu_fts.montante_consumido_total),
        );
    }
    if let Some(h) = &p.portal_base.resumo_historico {
        if h.tot_adjudicatario > 0 {
            let _ = writeln!(
                out,
                "| Portal BASE — Adjudicatário (histórico) | {} | {} |",
                fmt_int(h.tot_adjudicatario),
                fmt_eur(h.tot_valor_adjudicatario),
            );
        }
        if h.tot_adjudicante > 0 {
            let _ = writeln!(
                out,
                "| Portal BASE — Adjudicante (histórico) | {} | {} |",
                fmt_int(h.tot_adjudicante),
                fmt_eur(h.tot_valor_adjudicante),
            );
        }
    }
    if p.portal_base.modificacoes.total_modificacoes > 0 {
        let m = &p.portal_base.modificacoes;
        let _ = writeln!(
            out,
            "| Portal BASE — Modificações | {} ({} contratos) | {} (Δ prazo: {:+}d) |",
            fmt_int(m.total_modificacoes),
            fmt_int(m.total_contratos_modificados),
            fmt_eur_signed(m.delta_preco_total),
            m.delta_prazo_dias_total,
        );
    }
    if p.portal_base.anuncios.total_anuncios > 0 {
        let an = &p.portal_base.anuncios;
        let _ = writeln!(
            out,
            "| Portal BASE — Anúncios | {} | {} (preço base) |",
            fmt_int(an.total_anuncios),
            fmt_eur(an.preco_base_total),
        );
    }
    if p.subvencoes.total_recebidas > 0 {
        let _ = writeln!(
            out,
            "| Subvenções & Doações (IGF — recebidas) | {} | {} |",
            fmt_int(p.subvencoes.total_recebidas),
            fmt_eur(p.subvencoes.valor_total_recebido),
        );
    }
    if p.subvencoes.total_concedidas > 0 {
        let _ = writeln!(
            out,
            "| Subvenções & Doações (IGF — concedidas) | {} | {} |",
            fmt_int(p.subvencoes.total_concedidas),
            fmt_eur(p.subvencoes.valor_total_concedido),
        );
    }
    if p.beneficios_fiscais.total_registos > 0 {
        let _ = writeln!(
            out,
            "| Benefícios Fiscais (AT · Art.º 15.º-A EBF) | {} | {} |",
            fmt_int(p.beneficios_fiscais.total_registos),
            fmt_eur(p.beneficios_fiscais.valor_total),
        );
    }
    let _ = writeln!(out);

    let mut sec_num: u32 = 3;

    // Fundos Europeus & Nacionais
    if !p.prr.projetos.is_empty()
        || !p.prr.contratualizacao.is_empty()
        || !p.pt2030.operacoes.is_empty()
        || !p.pt2020.operacoes.is_empty()
        || !p.eu_fts.registos.is_empty()
    {
        let _ = writeln!(out, "## {sec_num}. Fundos Europeus e Nacionais\n");
        sec_num += 1;

        if !p.prr.projetos.is_empty() {
            let _ = writeln!(out, "### PRR — Recuperar Portugal (Projetos)\n");
            let _ = writeln!(
                out,
                "| Código | Papel | Projeto | Contratado (Entidade) | Pago (Entidade) |"
            );
            let _ = writeln!(out, "| :--- | :--- | :--- | ---: | ---: |");
            for pr in &p.prr.projetos {
                let _ = writeln!(
                    out,
                    "| `{}` | {} | {} | {} | {} |",
                    escape_md_cell(&pr.cd_projeto),
                    escape_md_cell(pr.papel_entidade.as_deref().unwrap_or("-")),
                    escape_md_cell(pr.ds_projeto.as_deref().unwrap_or("-")),
                    fmt_eur(pr.entidade_valor_contratado.unwrap_or(0.0)),
                    fmt_eur(pr.entidade_valor_pago.unwrap_or(0.0)),
                );
            }
            let _ = writeln!(out);
        }

        if !p.prr.contratualizacao.is_empty() {
            let _ = writeln!(out, "### PRR — Contratualização\n");
            let _ = writeln!(
                out,
                "| Código | Investimento | Contrato | Assinatura | Contratualizado | Pago | Estado |"
            );
            let _ = writeln!(out, "| :--- | :--- | :--- | :--- | ---: | ---: | :--- |");
            for c in &p.prr.contratualizacao {
                let _ = writeln!(
                    out,
                    "| `{}` | {} | {} | {} | {} | {} | {} |",
                    escape_md_cell(c.cd_contrato.as_deref().unwrap_or("-")),
                    escape_md_cell(c.cd_investimento.as_deref().unwrap_or("-")),
                    escape_md_cell(c.ds_contrato.as_deref().unwrap_or("-")),
                    escape_md_cell(c.dt_assinatura.as_deref().unwrap_or("-")),
                    fmt_eur(c.montante_contratualizado.unwrap_or(0.0)),
                    fmt_eur(c.valor_pago.unwrap_or(0.0)),
                    escape_md_cell(c.estado.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out);
        }

        if !p.pt2030.operacoes.is_empty() {
            let _ = writeln!(out, "### PT2030 — AD&C\n");
            let _ = writeln!(
                out,
                "| Código | Operação | Papel | Fundo Aprovado | Estado |"
            );
            let _ = writeln!(out, "| :--- | :--- | :--- | ---: | :--- |");
            for op in &p.pt2030.operacoes {
                let _ = writeln!(
                    out,
                    "| `{}` | {} | {} | {} | {} |",
                    escape_md_cell(&op.codigo_operacao),
                    escape_md_cell(op.nome.as_deref().unwrap_or("-")),
                    escape_md_cell(op.papel.as_deref().unwrap_or("-")),
                    fmt_eur(op.entidade_fundo_aprovado.unwrap_or(0.0)),
                    escape_md_cell(op.estado.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out);
        }

        if !p.pt2020.operacoes.is_empty() {
            let _ = writeln!(out, "### PT2020 / MAR2020 — AD&C\n");
            let _ = writeln!(
                out,
                "| Fonte | Código | Programa | Quota | Apoio à operação | Parte estimada |"
            );
            let _ = writeln!(out, "| :--- | :--- | :--- | ---: | ---: | ---: |");
            for op in &p.pt2020.operacoes {
                let _ = writeln!(
                    out,
                    "| {} | `{}` | {} | {} | {} | {} |",
                    escape_md_cell(&op.programa_fonte),
                    escape_md_cell(&op.codigo_operacao),
                    escape_md_cell(op.programa_operacional.as_deref().unwrap_or("-")),
                    fmt_quota(op.percentagem),
                    fmt_montante(op.operacao_apoio_aprovado),
                    fmt_montante(op.aprovado_estimado()),
                );
            }
            let _ = writeln!(out);
        }

        if !p.eu_fts.registos.is_empty() {
            let _ = writeln!(out, "### Fundos UE Diretos — EU FTS (Comissão Europeia)\n");
            let _ = writeln!(
                out,
                "| Ano | Programa | Projeto / Assunto | Contratado | Consumido |"
            );
            let _ = writeln!(out, "| ---: | :--- | :--- | ---: | ---: |");
            for g in &p.eu_fts.registos {
                let subj = g
                    .acronimo
                    .as_deref()
                    .or(g.assunto.as_deref())
                    .unwrap_or("-");
                let _ = writeln!(
                    out,
                    "| {} | {} | {} | {} | {} |",
                    g.ano,
                    escape_md_cell(g.programa.as_deref().unwrap_or("-")),
                    escape_md_cell(subj),
                    fmt_eur(g.montante_contratado.or(g.montante_estimado).unwrap_or(0.0)),
                    g.montante_consumido
                        .map(fmt_eur)
                        .unwrap_or_else(|| "-".into()),
                );
            }
            let _ = writeln!(out);
        }
    }

    // Portal BASE
    let base = &p.portal_base;
    if !base.como_adjudicatario.contratos.is_empty()
        || !base.como_adjudicante.contratos.is_empty()
        || !base.modificacoes.registos.is_empty()
        || !base.anuncios.registos.is_empty()
    {
        let _ = writeln!(
            out,
            "## {sec_num}. Contratação Pública — Portal BASE (IMPIC)\n"
        );
        sec_num += 1;
        write_md_base_contracts(
            &mut out,
            "Contratos como Adjudicatário (Fornecedor)",
            &base.como_adjudicatario.contratos,
        );
        write_md_base_contracts(
            &mut out,
            "Contratos como Adjudicante (Comprador)",
            &base.como_adjudicante.contratos,
        );
        if !base.modificacoes.registos.is_empty() {
            let _ = writeln!(out, "### Modificações Contratuais\n");
            let _ = writeln!(
                out,
                "| Contrato | Data | Papel | Δ Preço | Δ Prazo | Fundamento |"
            );
            let _ = writeln!(out, "| :--- | :--- | :--- | ---: | ---: | :--- |");
            for m in &base.modificacoes.registos {
                let dp = match (m.delta_preco, m.delta_preco_pct) {
                    (Some(d), Some(pct)) => {
                        format!("{} ({})", fmt_eur_signed(d), fmt_pct_signed(pct))
                    }
                    (Some(d), None) => fmt_eur_signed(d),
                    _ => "-".to_string(),
                };
                let dd = m
                    .delta_prazo_dias
                    .map(|d| format!("{d:+}d"))
                    .unwrap_or_else(|| "-".into());
                let _ = writeln!(
                    out,
                    "| `#{}` | {} | {} | {} | {} | {} |",
                    escape_md_cell(&m.id_contrato),
                    escape_md_cell(m.data_modificacao.as_deref().unwrap_or("-")),
                    escape_md_cell(&m.papel),
                    dp,
                    dd,
                    escape_md_cell(m.fundamento.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out);
        }
        if !base.anuncios.registos.is_empty() {
            let _ = writeln!(out, "### Anúncios Publicados (Entidade Adjudicante)\n");
            let _ = writeln!(
                out,
                "| Anúncio | Data Pub. | Modelo | Preço Base | Limite Propostas | Descrição |"
            );
            let _ = writeln!(out, "| :--- | :--- | :--- | ---: | :--- | :--- |");
            for an in &base.anuncios.registos {
                let num_lbl = an.n_anuncio.as_deref().unwrap_or(&an.id_anuncio);
                let _ = writeln!(
                    out,
                    "| `{}` | {} | {} | {} | {} | {} |",
                    escape_md_cell(num_lbl),
                    escape_md_cell(an.data_publicacao.as_deref().unwrap_or("-")),
                    escape_md_cell(an.modelo_anuncio.as_deref().unwrap_or("-")),
                    an.preco_base.map(fmt_eur).unwrap_or_else(|| "-".into()),
                    escape_md_cell(an.data_limite_propostas.as_deref().unwrap_or("-")),
                    escape_md_cell(an.descricao.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out);
        }
    }

    // Benefícios Fiscais & Subvenções IGF
    if p.beneficios_fiscais.total_registos > 0 || !p.subvencoes.recebidas.is_empty() {
        let _ = writeln!(
            out,
            "## {sec_num}. Benefícios Fiscais (AT) & Subvenções (IGF)\n"
        );
        sec_num += 1;
        if p.beneficios_fiscais.total_registos > 0 {
            let bf = &p.beneficios_fiscais;
            let _ = writeln!(
                out,
                "### Benefícios Fiscais — AT (Total líquido: {} em {} registos)\n",
                fmt_eur(bf.valor_total),
                fmt_int(bf.total_registos)
            );
            if !bf.totais_por_imposto.is_empty() {
                let _ = writeln!(out, "| Imposto | Registos | Valor Total |");
                let _ = writeln!(out, "| :--- | ---: | ---: |");
                for i in &bf.totais_por_imposto {
                    let _ = writeln!(
                        out,
                        "| {} | {} | {} |",
                        escape_md_cell(&i.imposto),
                        fmt_int(i.num_registos),
                        fmt_eur(i.valor_total)
                    );
                }
                let _ = writeln!(out);
            }
        }
        if !p.subvencoes.recebidas.is_empty() {
            let _ = writeln!(out, "### Subvenções & Doações Recebidas (IGF)\n");
            let _ = writeln!(out, "| Ano | Tipo | Concedente | Valor | Finalidade |");
            let _ = writeln!(out, "| ---: | :--- | :--- | ---: | :--- |");
            for s in &p.subvencoes.recebidas {
                let _ = writeln!(
                    out,
                    "| {} | {} | {} | {} | {} |",
                    s.ano,
                    escape_md_cell(&s.tipo),
                    escape_md_cell(s.contraparte_nome.as_deref().unwrap_or("-")),
                    fmt_eur(s.valor.unwrap_or(0.0)),
                    escape_md_cell(s.finalidade.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out);
        }
    }

    // Finanças Municipais (INE) — apenas municípios
    if let Some(fm) = &p.financas_municipais {
        write_md_financas_municipais(&mut out, sec_num, fm);
        sec_num += 1;
    }

    if let Some(data) = indicators {
        let _ = writeln!(out, "## {sec_num}. Evolução da contratação — Portal BASE\n");
        sec_num += 1;
        if !data.anos.is_empty() {
            out.push_str(
                "| Ano | Papel | Contratos | Valor contratual |\n| ---: | --- | ---: | ---: |\n",
            );
            for row in &data.anos {
                let _ = writeln!(
                    out,
                    "| {} | {} | {} | {} |",
                    row.ano,
                    escape_md_cell(&row.papel),
                    row.contratos,
                    fmt_eur(row.valor_total)
                );
            }
            out.push('\n');
        }
        if data.anuncios > 0 {
            let _ = writeln!(
                out,
                "Tempo até à primeira assinatura. Anúncios publicados {} · excluídos por falta de ligação ou datas válidas {}.\n",
                data.anuncios, data.anuncios_excluidos
            );
            if !data.prazos_assinatura.is_empty() {
                out.push_str(
                    "| Procedimento | Anúncios | Mediana em dias |\n| --- | ---: | ---: |\n",
                );
                for row in &data.prazos_assinatura {
                    let _ = writeln!(
                        out,
                        "| {} | {} | {} |",
                        escape_md_cell(&row.procedimento),
                        row.anuncios,
                        row.mediana_dias.to_string().replace('.', ",")
                    );
                }
                out.push('\n');
            }
        }
    }

    if !market.is_empty() {
        let _ = writeln!(
            out,
            "## {sec_num}. Concentração e comparação — Portal BASE\n"
        );
        sec_num += 1;
        write_md_blocks(&mut out, market);
    }

    // Análise, Indicadores Objetivos, Rede, GLEIF L2 & Benchmark BdP
    if !p.analise.is_empty() {
        let a = &p.analise;
        let _ = writeln!(
            out,
            "## {sec_num}. Análise de Contratação, Rede de Parceiros & Benchmarks\n"
        );
        for (lbl, sig_opt) in [
            ("Portal BASE como Adjudicatário", &a.base_como_adjudicatario),
            ("Portal BASE como Adjudicante", &a.base_como_adjudicante),
        ] {
            if let Some(s) = sig_opt {
                write_md_signals(&mut out, lbl, s);
            }
        }
        if let Some(ind) = &a.indicadores_contratacao {
            write_md_procurement_indicators(&mut out, ind);
        }
        for (k, v) in a.detalhes_base(usize::MAX) {
            let _ = writeln!(out, "- **{k}** · {}", escape_md_cell(&v));
        }
        let _ = writeln!(out);
        write_md_partners(
            &mut out,
            "Principais Compradores (BASE)",
            &a.top_compradores_base,
        );
        write_md_partners(
            &mut out,
            "Principais Fornecedores (BASE)",
            &a.top_fornecedores_base,
        );
        write_md_partners(
            &mut out,
            "Principais Parceiros em Consórcios",
            &a.top_parceiros_consorcio,
        );
        write_md_partners(
            &mut out,
            "Principais Concedentes (IGF)",
            &a.top_concedentes_igf,
        );

        if let Some(grp) = &a.grupo_economico {
            let _ = writeln!(out, "### Grupo Económico (GLEIF Level 2)\n");
            let _ = writeln!(out, "| Tipo | Identificador | Entidade | País | Relação |");
            let _ = writeln!(out, "| :--- | :--- | :--- | :--- | :--- |");
            for (kind_lbl, nodes) in [
                ("Mãe direta", &grp.empresa_mae_direta),
                ("Mãe última", &grp.empresa_mae_ultima),
                ("Subsidiária", &grp.subsidiarias),
                ("Outra", &grp.outras_relacoes),
            ] {
                for n in nodes {
                    let id = n
                        .nif
                        .as_deref()
                        .map(|x| format!("NIF `{x}`"))
                        .unwrap_or_else(|| format!("LEI `{}`", n.lei));
                    let _ = writeln!(
                        out,
                        "| {kind_lbl} | {id} | {} | {} | {} |",
                        escape_md_cell(&n.nome),
                        escape_md_cell(&n.pais),
                        escape_md_cell(&n.rel_label_pt),
                    );
                }
            }
            let _ = writeln!(out);
        }

        if let Some(bm) = &a.benchmark_setor {
            write_md_benchmark(&mut out, bm);
        }
    }

    let _ = writeln!(out, "---\n");
    let _ = writeln!(
        out,
        "*Relatório gerado por `nifrs v{}` a partir de dados abertos oficiais (`dados.gov.pt`, AT, Comissão Europeia, GLEIF, Banco de Portugal e INE). Snapshot: `{}`. Exclui pessoas singulares por conformidade RGPD. Os indicadores objetivos de contratação pública baseiam-se exclusivamente nos registos publicados no Portal BASE e não constituem juízo de ilegalidade.*",
        crate::VERSION,
        format_snapshot_ts(p.built_at.as_deref()),
    );

    out
}

pub(super) fn write_md_blocks(out: &mut String, blocks: &[ReportBlock]) {
    for block in blocks {
        let _ = writeln!(out, "### {}\n", escape_md_cell(&block.title));
        if !block.rows.is_empty() {
            for (name, _) in &block.headers {
                let _ = write!(out, "| {} ", escape_md_cell(name));
            }
            out.push_str("|\n");
            for (_, number) in &block.headers {
                out.push_str(if *number { "| ---: " } else { "| --- " });
            }
            out.push_str("|\n");
            for row in &block.rows {
                for cell in row {
                    let _ = write!(out, "| {} ", escape_md_cell(cell));
                }
                out.push_str("|\n");
            }
            out.push('\n');
        }
        for note in &block.notes {
            let _ = writeln!(out, "{}\n", escape_md_cell(note));
        }
    }
}

fn write_md_partners(out: &mut String, heading: &str, partners: &[PartnerSummary]) {
    if partners.is_empty() {
        return;
    }
    let _ = writeln!(out, "### {heading}\n");
    let _ = writeln!(
        out,
        "| NIF | Entidade | Ocorrências | Valor Total | Quota |"
    );
    let _ = writeln!(out, "| :--- | :--- | ---: | ---: | ---: |");
    for p in partners {
        let _ = writeln!(
            out,
            "| `{}` | {} | {} | {} | {} |",
            escape_md_cell(&p.nif),
            escape_md_cell(&p.nome),
            fmt_int(p.contagem),
            fmt_eur(p.valor_total),
            p.quota_valor_pct.map(fmt_pct).unwrap_or_else(|| "-".into()),
        );
    }
    let _ = writeln!(out);
}

fn write_md_benchmark(out: &mut String, bm: &BpstatBenchmarkInfo) {
    let s = &bm.setor;
    let nat = bm.media_nacional_snf.as_ref();
    let _ = writeln!(
        out,
        "### Benchmark do Setor (Banco de Portugal · BPstat {} · CAE `{}` do PRR → {})\n",
        bm.ano,
        escape_md_cell(&bm.cae_entidade),
        escape_md_cell(&bm.setor_nome),
    );
    let _ = writeln!(out, "| Rácio Financeiro | Setor | Média Nacional SNF |");
    let _ = writeln!(out, "| :--- | ---: | ---: |");
    let rows = [
        (
            "Margem EBITDA",
            s.margem_ebitda_pct,
            nat.and_then(|n| n.margem_ebitda_pct),
        ),
        (
            "Autonomia financeira",
            s.autonomia_financeira_pct,
            nat.and_then(|n| n.autonomia_financeira_pct),
        ),
        (
            "Rendibilidade dos capitais próprios (ROE)",
            s.rendibilidade_cp_pct,
            nat.and_then(|n| n.rendibilidade_cp_pct),
        ),
        (
            "Endividamento",
            s.endividamento_pct,
            nat.and_then(|n| n.endividamento_pct),
        ),
        (
            "Peso dos gastos com pessoal",
            s.peso_gastos_pessoal_pct,
            nat.and_then(|n| n.peso_gastos_pessoal_pct),
        ),
        (
            "Margem líquida",
            s.margem_liquida_pct,
            nat.and_then(|n| n.margem_liquida_pct),
        ),
    ];
    for (lbl, sv, nv) in rows {
        if let Some(val) = sv {
            let _ = writeln!(
                out,
                "| {lbl} | {} | {} |",
                fmt_pct(val),
                nv.map(fmt_pct).unwrap_or_else(|| "-".into())
            );
        }
    }
    if let Some(vn) = s.volume_negocios_medio_eur {
        let _ = writeln!(
            out,
            "| Volume de negócios médio / empresa | {} | {} |",
            fmt_eur(vn),
            nat.and_then(|n| n.volume_negocios_medio_eur)
                .map(fmt_eur)
                .unwrap_or_else(|| "-".into())
        );
    }
    if let Some(n) = s.num_empresas {
        let _ = writeln!(
            out,
            "| Empresas no setor | {} | {} |",
            fmt_int(n as u64),
            nat.and_then(|m| m.num_empresas)
                .map(|m| fmt_int(m as u64))
                .unwrap_or_else(|| "-".into())
        );
    }
    let _ = writeln!(out);
}

fn write_md_financas_municipais(out: &mut String, sec_num: u32, fm: &IneFinancasMunicipaisSummary) {
    let _ = writeln!(
        out,
        "## {sec_num}. Finanças Municipais — INE ({} · DICO `{}` · {})\n",
        escape_md_cell(&fm.municipio_nome),
        escape_md_cell(&fm.dico),
        fm.ultimo_ano
    );
    let _ = writeln!(
        out,
        "| Ano | Receitas Totais | Despesas Totais | Rec. Próprias | Desp. Pessoal | Rácio NF | Rec./Hab. |"
    );
    let _ = writeln!(out, "| ---: | ---: | ---: | ---: | ---: | ---: | ---: |");
    for y in &fm.evolucao_anual {
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} | {} |",
            y.ano,
            y.receitas_total_eur
                .map(fmt_eur)
                .unwrap_or_else(|| "-".into()),
            y.despesas_total_eur
                .map(fmt_eur)
                .unwrap_or_else(|| "-".into()),
            y.receitas_proprias_pct
                .map(fmt_pct)
                .unwrap_or_else(|| "-".into()),
            y.despesas_pessoal_pct
                .map(fmt_pct)
                .unwrap_or_else(|| "-".into()),
            y.racio_rec_desp_nf_pct
                .map(fmt_pct)
                .unwrap_or_else(|| "-".into()),
            y.receita_nf_por_habitante_eur
                .map(fmt_eur)
                .unwrap_or_else(|| "-".into()),
        );
    }
    let _ = writeln!(out);
}

fn escape_md_cell(s: &str) -> String {
    sanitize_cp1252_control_chars(s)
        .replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace('`', "\\`")
        .replace('\r', "")
        .replace('\n', " ")
}
