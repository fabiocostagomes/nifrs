//! Geração de dossiê / relatório exportável por NIF em **Markdown** (`.md`) ou
//! **HTML autónomo imprimível em PDF** (`.html`), reutilizável na CLI, API HTTP, MCP e Web UI.

use std::fmt::Write as _;

use crate::error::{NifrsError, Result};
use crate::query::{
    BaseContractItem, BaseProcurementSignals, BpstatBenchmarkInfo, EntityProfile,
    IneFinancasMunicipaisSummary, PartnerSummary, ProcurementIndicators,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportFormat {
    Markdown,
    Html,
}

impl ReportFormat {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "md" | "markdown" => Ok(Self::Markdown),
            "html" | "htm" => Ok(Self::Html),
            other => Err(NifrsError::Other(format!(
                "Formato de relatório desconhecido '{other}'. Usa: md | html"
            ))),
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Markdown => "md",
            Self::Html => "html",
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            Self::Markdown => "text/markdown; charset=utf-8",
            Self::Html => "text/html; charset=utf-8",
        }
    }
}

/// Gera o dossiê completo de uma entidade no formato pedido (Markdown ou HTML autónomo).
pub fn render_entity_report(profile: &EntityProfile, format: ReportFormat) -> String {
    match format {
        ReportFormat::Markdown => render_markdown(profile),
        ReportFormat::Html => render_html(profile),
    }
}

fn render_markdown(p: &EntityProfile) -> String {
    let mut out = String::with_capacity(8192);
    let _ = writeln!(out, "# {} (`NIF {}`)\n", p.nome_principal, p.nif);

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
    for (k, v) in meta_rows {
        let _ = writeln!(out, "| {k} | {} |", escape_md_cell(&v));
    }
    let _ = writeln!(out);

    // Resumo Executivo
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
            "| PT2030 (AD&C) | {} | {} (fundo aprovado) |",
            fmt_int(p.pt2030.total_operacoes),
            fmt_eur(p.pt2030.entidade_fundo_aprovado_total),
        );
    }
    if p.pt2020.total_operacoes > 0 {
        let _ = writeln!(
            out,
            "| PT2020 / MAR2020 (AD&C) | {} | {} (quota estimada) |",
            fmt_int(p.pt2020.total_operacoes),
            fmt_eur(p.pt2020.apoio_aprovado_proporcional_estimado),
        );
    }
    if p.eu_fts.total_registos > 0 {
        let _ = writeln!(
            out,
            "| Fundos UE diretos (EU FTS) | {} ({} projetos) | {} (contratado) |",
            fmt_int(p.eu_fts.total_registos),
            fmt_int(p.eu_fts.total_projetos_distintos),
            fmt_eur(p.eu_fts.montante_contratado_total),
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
    if p.portal_base.anuncios.total_anuncios > 0 {
        let an = &p.portal_base.anuncios;
        let _ = writeln!(
            out,
            "<tr><td>Portal BASE — Anúncios</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
            fmt_int(an.total_anuncios),
            escape_html(&fmt_eur(an.preco_base_total)),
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

    // 3. Fundos Europeus & Nacionais
    if !p.prr.projetos.is_empty()
        || !p.prr.contratualizacao.is_empty()
        || !p.pt2030.operacoes.is_empty()
        || !p.pt2020.operacoes.is_empty()
        || !p.eu_fts.registos.is_empty()
    {
        let _ = writeln!(out, "## 3. Fundos Europeus e Nacionais\n");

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
                "| Fonte | Código | Programa | Quota | Apoio Operação |"
            );
            let _ = writeln!(out, "| :--- | :--- | :--- | ---: | ---: |");
            for op in &p.pt2020.operacoes {
                let _ = writeln!(
                    out,
                    "| {} | `{}` | {} | {:.0}% | {} |",
                    escape_md_cell(&op.programa_fonte),
                    escape_md_cell(&op.codigo_operacao),
                    escape_md_cell(op.programa_operacional.as_deref().unwrap_or("-")),
                    op.percentagem.unwrap_or(100.0),
                    fmt_eur(op.operacao_apoio_aprovado.unwrap_or(0.0)),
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

    // 4. Portal BASE
    let base = &p.portal_base;
    if !base.como_adjudicatario.contratos.is_empty()
        || !base.como_adjudicante.contratos.is_empty()
        || !base.modificacoes.registos.is_empty()
        || !base.anuncios.registos.is_empty()
    {
        let _ = writeln!(out, "## 4. Contratação Pública — Portal BASE (IMPIC)\n");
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
                    (Some(d), Some(pct)) => format!("{} ({pct:+.1}%)", fmt_eur_signed(d)),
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

    // 5. Benefícios Fiscais & Subvenções IGF
    if p.beneficios_fiscais.total_registos > 0 || !p.subvencoes.recebidas.is_empty() {
        let _ = writeln!(out, "## 5. Benefícios Fiscais (AT) & Subvenções (IGF)\n");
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

    // 6. Finanças Municipais (INE) — apenas municípios
    if let Some(fm) = &p.financas_municipais {
        write_md_financas_municipais(&mut out, fm);
    }

    // 7. Análise, Indicadores Objetivos, Rede, GLEIF L2 & Benchmark BdP
    if !p.analise.is_empty() {
        let a = &p.analise;
        let _ = writeln!(
            out,
            "## 6. Análise de Contratação, Rede de Parceiros & Benchmarks\n"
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
        p.built_at.as_deref().unwrap_or("-"),
    );

    out
}

fn write_md_base_contracts(out: &mut String, heading: &str, items: &[BaseContractItem]) {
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

fn write_md_signals(out: &mut String, heading: &str, s: &BaseProcurementSignals) {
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
        "| Ajuste direto | {:.1}% ({} · {:.1}% €) |",
        s.ajustes_diretos_pct, s.ajustes_diretos_count, s.ajustes_diretos_valor_pct
    );
    let _ = writeln!(
        out,
        "| Consulta prévia | {:.1}% ({} · {:.1}% €) |",
        s.consultas_previas_pct, s.consultas_previas_count, s.consultas_previas_valor_pct
    );
    let _ = writeln!(
        out,
        "| Concurso público/limitado | {:.1}% ({} · {:.1}% €) |",
        s.concursos_pct, s.concursos_count, s.concursos_valor_pct
    );
    if let Some(v) = s.variacao_media_vs_base_pct {
        let _ = writeln!(out, "| Variação média vs. preço base | {v:+.1}% |");
    }
    if let Some(c) = s.media_concorrentes {
        let _ = writeln!(out, "| Média de concorrentes | {c:.1} |");
    }
    if let Some(t1) = s.concentracao_top1_pct {
        let t3 = s
            .concentracao_top3_pct
            .map(|v| format!(" / Top-3: {v:.1}%"))
            .unwrap_or_default();
        let _ = writeln!(out, "| Concentração | Top-1: {t1:.1}%{t3} |");
    }
    let _ = writeln!(out);
}

fn write_md_procurement_indicators(out: &mut String, ind: &ProcurementIndicators) {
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
            "- **Concursos com 1 concorrente (como adjudicatário):** {} de {} ({:.1}%) · {}",
            fmt_int(sb.concursos_1_concorrente),
            fmt_int(sb.total_concursos_com_dados),
            sb.pct_1_concorrente,
            fmt_eur(sb.valor_1_concorrente),
        );
    }
    if let Some(sb) = &ind.concursos_concorrente_unico_adjudicante {
        let _ = writeln!(
            out,
            "- **Concursos com 1 concorrente (como adjudicante):** {} de {} ({:.1}%) · {}",
            fmt_int(sb.concursos_1_concorrente),
            fmt_int(sb.total_concursos_com_dados),
            sb.pct_1_concorrente,
            fmt_eur(sb.valor_1_concorrente),
        );
    }
    for c in &ind.concentracoes_elevadas {
        let _ = writeln!(
            out,
            "- **Concentração elevada (como {}):** {:.1}% do valor ({} de {} contratos · {}) com `{}` ({})",
            c.papel_entidade,
            c.quota_valor_pct,
            c.num_contratos_parceiro,
            c.total_contratos_papel,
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
                cl.num_contratos,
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
                (Some(v), Some(pct)) => format!("{} ({pct:+.1}%)", fmt_eur_signed(v)),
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
            p.quota_valor_pct
                .map(|q| format!("{q:.1}%"))
                .unwrap_or_else(|| "-".into()),
        );
    }
    let _ = writeln!(out);
}

fn write_md_benchmark(out: &mut String, bm: &BpstatBenchmarkInfo) {
    let s = &bm.setor;
    let nat = bm.media_nacional_snf.as_ref();
    let _ = writeln!(
        out,
        "### Benchmark do Setor (Banco de Portugal · BPstat {} · CAE `{}` → {})\n",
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
            "%",
        ),
        (
            "Autonomia financeira",
            s.autonomia_financeira_pct,
            nat.and_then(|n| n.autonomia_financeira_pct),
            "%",
        ),
        (
            "Rendibilidade dos capitais próprios (ROE)",
            s.rendibilidade_cp_pct,
            nat.and_then(|n| n.rendibilidade_cp_pct),
            "%",
        ),
        (
            "Endividamento",
            s.endividamento_pct,
            nat.and_then(|n| n.endividamento_pct),
            "%",
        ),
        (
            "Peso dos gastos com pessoal",
            s.peso_gastos_pessoal_pct,
            nat.and_then(|n| n.peso_gastos_pessoal_pct),
            "%",
        ),
    ];
    for (lbl, sv, nv, unit) in rows {
        if let Some(val) = sv {
            let _ = writeln!(
                out,
                "| {lbl} | {val:.1}{unit} | {} |",
                nv.map(|n| format!("{n:.1}{unit}"))
                    .unwrap_or_else(|| "-".into())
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

fn write_md_financas_municipais(out: &mut String, fm: &IneFinancasMunicipaisSummary) {
    let _ = writeln!(
        out,
        "## Finanças Municipais — INE ({} · DICO `{}` · {})\n",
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
                .map(|v| format!("{v:.1}%"))
                .unwrap_or_else(|| "-".into()),
            y.despesas_pessoal_pct
                .map(|v| format!("{v:.1}%"))
                .unwrap_or_else(|| "-".into()),
            y.racio_rec_desp_nf_pct
                .map(|v| format!("{v:.1}%"))
                .unwrap_or_else(|| "-".into()),
            y.receita_nf_por_habitante_eur
                .map(fmt_eur)
                .unwrap_or_else(|| "-".into()),
        );
    }
    let _ = writeln!(out);
}

fn render_html(p: &EntityProfile) -> String {
    let mut out = String::with_capacity(16384);
    let title = format!("{} (NIF {}) — Dossiê nifrs", p.nome_principal, p.nif);
    let _ = writeln!(
        out,
        r#"<!doctype html>
<html lang="pt-PT">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{}</title>
<style>
  :root {{ --ink:#111827; --muted:#4b5563; --edge:#d1d5db; --bg:#ffffff; --tint:#f9fafb; --accent:#0f766e; --warn:#b45309; }}
  * {{ box-sizing: border-box; }}
  body {{ font-family: system-ui, -apple-system, Segoe UI, Roboto, sans-serif; color: var(--ink); background: var(--bg); margin: 0; padding: 28px; line-height: 1.48; font-size: 14px; }}
  .wrap {{ max-width: 980px; margin: 0 auto; }}
  header {{ border-bottom: 2px solid var(--ink); padding-bottom: 14px; margin-bottom: 20px; display: flex; justify-content: space-between; align-items: flex-start; gap: 16px; flex-wrap: wrap; }}
  h1 {{ margin: 0 0 6px; font-size: 22px; letter-spacing: -0.01em; }}
  h2 {{ font-size: 16px; margin: 24px 0 10px; border-bottom: 1px solid var(--edge); padding-bottom: 4px; color: var(--accent); }}
  h3 {{ font-size: 14px; margin: 16px 0 8px; color: var(--ink); }}
  .badges {{ display: flex; flex-wrap: wrap; gap: 6px; margin-top: 6px; }}
  .badge {{ display: inline-block; padding: 2px 8px; border: 1px solid var(--edge); border-radius: 4px; font-size: 12px; background: var(--tint); }}
  .badge.accent {{ border-color: var(--accent); color: var(--accent); font-weight: 600; }}
  .badge.warn {{ border-color: var(--warn); color: var(--warn); font-weight: 600; }}
  .mono {{ font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-variant-numeric: tabular-nums; }}
  .num {{ text-align: right; font-variant-numeric: tabular-nums; white-space: nowrap; }}
  .meta-grid {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); gap: 8px 18px; background: var(--tint); border: 1px solid var(--edge); border-radius: 6px; padding: 12px 14px; margin-bottom: 18px; }}
  .meta-item dt {{ font-size: 11px; text-transform: uppercase; letter-spacing: 0.04em; color: var(--muted); }}
  .meta-item dd {{ margin: 2px 0 0; font-weight: 500; }}
  table {{ width: 100%; border-collapse: collapse; margin: 8px 0 14px; font-size: 13px; }}
  th, td {{ border-bottom: 1px solid var(--edge); padding: 6px 8px; text-align: left; vertical-align: top; }}
  th {{ background: var(--tint); font-weight: 600; font-size: 12px; color: var(--muted); }}
  .note {{ background: var(--tint); border-left: 3px solid var(--warn); padding: 8px 12px; font-size: 12.5px; color: var(--muted); margin: 8px 0 12px; }}
  .print-btn {{ padding: 6px 12px; border: 1px solid var(--accent); background: var(--accent); color: #fff; border-radius: 4px; cursor: pointer; font-size: 12.5px; }}
  footer {{ margin-top: 28px; padding-top: 12px; border-top: 1px solid var(--edge); font-size: 12px; color: var(--muted); }}
  section {{ break-inside: avoid-page; }}
  @media print {{
    body {{ padding: 0; font-size: 11.5px; }}
    .no-print {{ display: none !important; }}
    header {{ break-after: avoid; }}
    table {{ font-size: 11px; }}
  }}
</style>
</head>
<body>
<div class="wrap">
<header>
  <div>
    <h1>{}</h1>
    <div class="badges">
      <span class="badge accent mono">NIF {}</span>
      <span class="badge">{}</span>"#,
        escape_html(&title),
        escape_html(&p.nome_principal),
        escape_html(&p.nif),
        escape_html(p.kind.label_pt()),
    );

    if let Some(cae) = &p.cae {
        let _ = writeln!(
            out,
            r#"      <span class="badge mono">CAE {}</span>"#,
            escape_html(cae)
        );
    }
    if let Some(sede) = &p.sede {
        let _ = writeln!(
            out,
            r#"      <span class="badge">{}</span>"#,
            escape_html(sede)
        );
    }
    if let Some(pme) = p.pme {
        let _ = writeln!(
            out,
            r#"      <span class="badge">PME: {}</span>"#,
            if pme { "Sim" } else { "Não" }
        );
    }
    if let Some(st) = &p.startup {
        let _ = writeln!(
            out,
            r#"      <span class="badge accent">{}</span>"#,
            escape_html(&st.estatuto)
        );
    }
    if let Some(c) = &p.consignacao_irs {
        let lbl = if c.ativo_ultimo_ano_disponivel {
            format!("Consignação IRS/IVA ({})", c.ultimo_ano)
        } else {
            format!("Consignação IRS/IVA (até {})", c.ultimo_ano)
        };
        let _ = writeln!(
            out,
            r#"      <span class="badge accent">{}</span>"#,
            escape_html(&lbl)
        );
    }
    if let Some(g) = &p.gleif {
        let _ = writeln!(
            out,
            r#"      <span class="badge mono">LEI {}</span>"#,
            escape_html(&g.lei)
        );
    }

    let _ = writeln!(
        out,
        r#"    </div>
  </div>
  <button class="print-btn no-print" onclick="window.print()">Imprimir / Guardar PDF</button>
</header>"#
    );

    // Metadados adicionais (GLEIF / morada / nomes alternativos)
    let mut extras: Vec<(&str, String)> = Vec::new();
    if let Some(g) = &p.gleif {
        if let Some(st) = &g.entity_status {
            extras.push(("Estado GLEIF", st.clone()));
        }
        if let Some(addr) = format_gleif_address(g) {
            extras.push(("Morada Legal (GLEIF)", addr));
        }
        if let Some(bic) = &g.bic {
            extras.push(("BIC (SWIFT)", bic.clone()));
        }
    }
    if let Some(c) = &p.consignacao_irs {
        extras.push((
            "Anos Consignação IRS/IVA",
            format_year_range(&c.anos_autorizados),
        ));
    }
    if !p.nomes_alternativos.is_empty() {
        extras.push(("Nomes Alternativos", p.nomes_alternativos.join(" ; ")));
    }
    if !extras.is_empty() {
        let _ = writeln!(out, r#"<dl class="meta-grid">"#);
        for (k, v) in extras {
            let _ = writeln!(
                out,
                r#"  <div class="meta-item"><dt>{}</dt><dd>{}</dd></div>"#,
                escape_html(k),
                escape_html(&v)
            );
        }
        let _ = writeln!(out, "</dl>");
    }

    // Resumo Executivo
    let _ = writeln!(
        out,
        "<section><h2>Resumo Executivo</h2><table><thead><tr><th>Fonte Oficial</th><th class=\"num\">Registos</th><th class=\"num\">Montante Principal</th></tr></thead><tbody>"
    );
    for r in &p.prr.totais_por_papel {
        let _ = writeln!(
            out,
            "<tr><td>PRR ({})</td><td class=\"num\">{}</td><td class=\"num\">{} <small>(pago: {})</small></td></tr>",
            escape_html(&r.papel),
            fmt_int(r.num_projetos),
            escape_html(&fmt_eur(r.valor_contratado)),
            escape_html(&fmt_eur(r.valor_pago)),
        );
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
            "<tr><td>PRR (Contratualização)</td><td class=\"num\">{}</td><td class=\"num\">{} <small>(pago: {})</small></td></tr>",
            fmt_int(p.prr.contratualizacao.len() as u64),
            escape_html(&fmt_eur(total_contr)),
            escape_html(&fmt_eur(total_pago)),
        );
    }
    if p.pt2030.total_operacoes > 0 {
        let _ = writeln!(
            out,
            "<tr><td>PT2030 (AD&amp;C)</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
            fmt_int(p.pt2030.total_operacoes),
            escape_html(&fmt_eur(p.pt2030.entidade_fundo_aprovado_total)),
        );
    }
    if p.pt2020.total_operacoes > 0 {
        let _ = writeln!(
            out,
            "<tr><td>PT2020 / MAR2020 (AD&amp;C)</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
            fmt_int(p.pt2020.total_operacoes),
            escape_html(&fmt_eur(p.pt2020.apoio_aprovado_proporcional_estimado)),
        );
    }
    if p.eu_fts.total_registos > 0 {
        let _ = writeln!(
            out,
            "<tr><td>Fundos UE diretos (EU FTS)</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
            fmt_int(p.eu_fts.total_registos),
            escape_html(&fmt_eur(p.eu_fts.montante_contratado_total)),
        );
    }
    if let Some(h) = &p.portal_base.resumo_historico {
        if h.tot_adjudicatario > 0 {
            let _ = writeln!(
                out,
                "<tr><td>Portal BASE — Adjudicatário (histórico)</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                fmt_int(h.tot_adjudicatario),
                escape_html(&fmt_eur(h.tot_valor_adjudicatario)),
            );
        }
        if h.tot_adjudicante > 0 {
            let _ = writeln!(
                out,
                "<tr><td>Portal BASE — Adjudicante (histórico)</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                fmt_int(h.tot_adjudicante),
                escape_html(&fmt_eur(h.tot_valor_adjudicante)),
            );
        }
    }
    if p.portal_base.modificacoes.total_modificacoes > 0 {
        let m = &p.portal_base.modificacoes;
        let _ = writeln!(
            out,
            "<tr><td>Portal BASE — Modificações</td><td class=\"num\">{}</td><td class=\"num\">{} (Δ prazo {:+}d)</td></tr>",
            fmt_int(m.total_modificacoes),
            escape_html(&fmt_eur_signed(m.delta_preco_total)),
            m.delta_prazo_dias_total,
        );
    }
    if p.portal_base.anuncios.total_anuncios > 0 {
        let an = &p.portal_base.anuncios;
        let _ = writeln!(
            out,
            "<tr><td>Portal BASE — Anúncios</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
            fmt_int(an.total_anuncios),
            escape_html(&fmt_eur(an.preco_base_total)),
        );
    }
    if p.subvencoes.total_recebidas > 0 {
        let _ = writeln!(
            out,
            "<tr><td>Subvenções &amp; Doações (IGF — recebidas)</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
            fmt_int(p.subvencoes.total_recebidas),
            escape_html(&fmt_eur(p.subvencoes.valor_total_recebido)),
        );
    }
    if p.subvencoes.total_concedidas > 0 {
        let _ = writeln!(
            out,
            "<tr><td>Subvenções &amp; Doações (IGF — concedidas)</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
            fmt_int(p.subvencoes.total_concedidas),
            escape_html(&fmt_eur(p.subvencoes.valor_total_concedido)),
        );
    }
    if p.beneficios_fiscais.total_registos > 0 {
        let _ = writeln!(
            out,
            "<tr><td>Benefícios Fiscais (AT · Art.º 15.º-A EBF)</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
            fmt_int(p.beneficios_fiscais.total_registos),
            escape_html(&fmt_eur(p.beneficios_fiscais.valor_total)),
        );
    }
    let _ = writeln!(out, "</tbody></table></section>");

    // Secções detalhadas de Fundos Europeus e Nacionais (paridade completa com Markdown)
    if !p.prr.projetos.is_empty()
        || !p.prr.contratualizacao.is_empty()
        || !p.pt2030.operacoes.is_empty()
        || !p.pt2020.operacoes.is_empty()
        || !p.eu_fts.registos.is_empty()
    {
        let _ = writeln!(out, "<section><h2>Fundos Europeus e Nacionais</h2>");
        if !p.prr.projetos.is_empty() {
            let _ = writeln!(
                out,
                "<h3>PRR — Recuperar Portugal (Projetos)</h3><table><thead><tr><th>Código</th><th>Papel</th><th>Projeto</th><th class=\"num\">Contratado</th><th class=\"num\">Pago</th></tr></thead><tbody>"
            );
            for pr in &p.prr.projetos {
                let _ = writeln!(
                    out,
                    "<tr><td class=\"mono\">{}</td><td>{}</td><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                    escape_html(&pr.cd_projeto),
                    escape_html(pr.papel_entidade.as_deref().unwrap_or("-")),
                    escape_html(pr.ds_projeto.as_deref().unwrap_or("-")),
                    escape_html(&fmt_eur(pr.entidade_valor_contratado.unwrap_or(0.0))),
                    escape_html(&fmt_eur(pr.entidade_valor_pago.unwrap_or(0.0))),
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }
        if !p.prr.contratualizacao.is_empty() {
            let _ = writeln!(
                out,
                "<h3>PRR — Contratualização</h3><table><thead><tr><th>Código</th><th>Investimento</th><th>Contrato</th><th>Assinatura</th><th class=\"num\">Contratualizado</th><th class=\"num\">Pago</th><th>Estado</th></tr></thead><tbody>"
            );
            for c in &p.prr.contratualizacao {
                let _ = writeln!(
                    out,
                    "<tr><td class=\"mono\">{}</td><td class=\"mono\">{}</td><td>{}</td><td class=\"mono\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td>{}</td></tr>",
                    escape_html(c.cd_contrato.as_deref().unwrap_or("-")),
                    escape_html(c.cd_investimento.as_deref().unwrap_or("-")),
                    escape_html(c.ds_contrato.as_deref().unwrap_or("-")),
                    escape_html(c.dt_assinatura.as_deref().unwrap_or("-")),
                    escape_html(&fmt_eur(c.montante_contratualizado.unwrap_or(0.0))),
                    escape_html(&fmt_eur(c.valor_pago.unwrap_or(0.0))),
                    escape_html(c.estado.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }
        if !p.pt2030.operacoes.is_empty() {
            let _ = writeln!(
                out,
                "<h3>PT2030 — AD&amp;C</h3><table><thead><tr><th>Código</th><th>Operação</th><th>Papel</th><th class=\"num\">Fundo Aprovado</th><th>Estado</th></tr></thead><tbody>"
            );
            for op in &p.pt2030.operacoes {
                let _ = writeln!(
                    out,
                    "<tr><td class=\"mono\">{}</td><td>{}</td><td>{}</td><td class=\"num\">{}</td><td>{}</td></tr>",
                    escape_html(&op.codigo_operacao),
                    escape_html(op.nome.as_deref().unwrap_or("-")),
                    escape_html(op.papel.as_deref().unwrap_or("-")),
                    escape_html(&fmt_eur(op.entidade_fundo_aprovado.unwrap_or(0.0))),
                    escape_html(op.estado.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }
        if !p.pt2020.operacoes.is_empty() {
            let _ = writeln!(
                out,
                "<h3>PT2020 / MAR2020 — AD&amp;C</h3><table><thead><tr><th>Fonte</th><th>Código</th><th>Programa</th><th class=\"num\">Quota</th><th class=\"num\">Apoio Operação</th></tr></thead><tbody>"
            );
            for op in &p.pt2020.operacoes {
                let _ = writeln!(
                    out,
                    "<tr><td>{}</td><td class=\"mono\">{}</td><td>{}</td><td class=\"num\">{:.0}%</td><td class=\"num\">{}</td></tr>",
                    escape_html(&op.programa_fonte),
                    escape_html(&op.codigo_operacao),
                    escape_html(op.programa_operacional.as_deref().unwrap_or("-")),
                    op.percentagem.unwrap_or(100.0),
                    escape_html(&fmt_eur(op.operacao_apoio_aprovado.unwrap_or(0.0))),
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }
        if !p.eu_fts.registos.is_empty() {
            let _ = writeln!(
                out,
                "<h3>Fundos UE Diretos — EU FTS (Comissão Europeia)</h3><table><thead><tr><th class=\"num\">Ano</th><th>Programa</th><th>Projeto / Assunto</th><th class=\"num\">Contratado</th><th class=\"num\">Consumido</th></tr></thead><tbody>"
            );
            for g in &p.eu_fts.registos {
                let subj = g
                    .acronimo
                    .as_deref()
                    .or(g.assunto.as_deref())
                    .unwrap_or("-");
                let _ = writeln!(
                    out,
                    "<tr><td class=\"num mono\">{}</td><td>{}</td><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                    g.ano,
                    escape_html(g.programa.as_deref().unwrap_or("-")),
                    escape_html(subj),
                    escape_html(&fmt_eur(
                        g.montante_contratado.or(g.montante_estimado).unwrap_or(0.0)
                    )),
                    escape_html(
                        &g.montante_consumido
                            .map(fmt_eur)
                            .unwrap_or_else(|| "-".into())
                    ),
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }
        let _ = writeln!(out, "</section>");
    }

    // Secção detalhada Portal BASE (Contratos, Modificações e Anúncios)
    let base = &p.portal_base;
    if !base.como_adjudicatario.contratos.is_empty()
        || !base.como_adjudicante.contratos.is_empty()
        || !base.modificacoes.registos.is_empty()
        || !base.anuncios.registos.is_empty()
    {
        let _ = writeln!(
            out,
            "<section><h2>Contratação Pública — Portal BASE (IMPIC)</h2>"
        );
        for (heading, items) in [
            (
                "Contratos como Adjudicatário (Fornecedor)",
                &base.como_adjudicatario.contratos,
            ),
            (
                "Contratos como Adjudicante (Comprador)",
                &base.como_adjudicante.contratos,
            ),
        ] {
            if items.is_empty() {
                continue;
            }
            let _ = writeln!(
                out,
                "<h3>{}</h3><table><thead><tr><th>Contrato</th><th>Data</th><th>Procedimento</th><th class=\"num\">Preço</th><th>Objeto</th></tr></thead><tbody>",
                heading
            );
            for c in items {
                let _ = writeln!(
                    out,
                    "<tr><td class=\"mono\">#{}</td><td class=\"mono\">{}</td><td>{}</td><td class=\"num\">{}</td><td>{}</td></tr>",
                    escape_html(&c.id_contrato),
                    escape_html(c.data_celebracao.as_deref().unwrap_or("-")),
                    escape_html(c.tipo_procedimento.as_deref().unwrap_or("-")),
                    escape_html(&fmt_eur(c.preco_contratual.unwrap_or(0.0))),
                    escape_html(c.objeto.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }
        if !base.modificacoes.registos.is_empty() {
            let _ = writeln!(
                out,
                "<h3>Modificações Contratuais</h3><table><thead><tr><th>Contrato</th><th>Data</th><th>Papel</th><th class=\"num\">Δ Preço</th><th class=\"num\">Δ Prazo</th><th>Fundamento</th></tr></thead><tbody>"
            );
            for m in &base.modificacoes.registos {
                let dp = match (m.delta_preco, m.delta_preco_pct) {
                    (Some(d), Some(pct)) => format!("{} ({pct:+.1}%)", fmt_eur_signed(d)),
                    (Some(d), None) => fmt_eur_signed(d),
                    _ => "-".into(),
                };
                let dd = m
                    .delta_prazo_dias
                    .map(|d| format!("{d:+}d"))
                    .unwrap_or_else(|| "-".into());
                let _ = writeln!(
                    out,
                    "<tr><td class=\"mono\">#{}</td><td class=\"mono\">{}</td><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td>{}</td></tr>",
                    escape_html(&m.id_contrato),
                    escape_html(m.data_modificacao.as_deref().unwrap_or("-")),
                    escape_html(&m.papel),
                    escape_html(&dp),
                    escape_html(&dd),
                    escape_html(m.fundamento.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }
        if !base.anuncios.registos.is_empty() {
            let _ = writeln!(
                out,
                "<h3>Anúncios Publicados (Entidade Adjudicante)</h3><table><thead><tr><th>Anúncio</th><th>Data Pub.</th><th>Modelo</th><th class=\"num\">Preço Base</th><th>Limite</th><th>Descrição</th></tr></thead><tbody>"
            );
            for an in &base.anuncios.registos {
                let num_lbl = an.n_anuncio.as_deref().unwrap_or(&an.id_anuncio);
                let _ = writeln!(
                    out,
                    "<tr><td class=\"mono\">{}</td><td class=\"mono\">{}</td><td>{}</td><td class=\"num\">{}</td><td class=\"mono\">{}</td><td>{}</td></tr>",
                    escape_html(num_lbl),
                    escape_html(an.data_publicacao.as_deref().unwrap_or("-")),
                    escape_html(an.modelo_anuncio.as_deref().unwrap_or("-")),
                    escape_html(&an.preco_base.map(fmt_eur).unwrap_or_else(|| "-".into())),
                    escape_html(an.data_limite_propostas.as_deref().unwrap_or("-")),
                    escape_html(an.descricao.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }
        let _ = writeln!(out, "</section>");
    }

    // Secção detalhada Benefícios Fiscais AT & Subvenções IGF
    if p.beneficios_fiscais.total_registos > 0 || !p.subvencoes.recebidas.is_empty() {
        let _ = writeln!(
            out,
            "<section><h2>Benefícios Fiscais (AT) &amp; Subvenções (IGF)</h2>"
        );
        if !p.beneficios_fiscais.totais_por_imposto.is_empty() {
            let _ = writeln!(
                out,
                "<h3>Benefícios Fiscais por Imposto (Total: {})</h3><table><thead><tr><th>Imposto</th><th class=\"num\">Registos</th><th class=\"num\">Valor Total</th></tr></thead><tbody>",
                escape_html(&fmt_eur(p.beneficios_fiscais.valor_total)),
            );
            for i in &p.beneficios_fiscais.totais_por_imposto {
                let _ = writeln!(
                    out,
                    "<tr><td class=\"mono\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                    escape_html(&i.imposto),
                    fmt_int(i.num_registos),
                    escape_html(&fmt_eur(i.valor_total)),
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }
        if !p.subvencoes.recebidas.is_empty() {
            let _ = writeln!(
                out,
                "<h3>Subvenções &amp; Doações Recebidas (IGF)</h3><table><thead><tr><th class=\"num\">Ano</th><th>Tipo</th><th>Concedente</th><th class=\"num\">Valor</th><th>Finalidade</th></tr></thead><tbody>"
            );
            for s in &p.subvencoes.recebidas {
                let _ = writeln!(
                    out,
                    "<tr><td class=\"num mono\">{}</td><td>{}</td><td>{}</td><td class=\"num\">{}</td><td>{}</td></tr>",
                    s.ano,
                    escape_html(&s.tipo),
                    escape_html(s.contraparte_nome.as_deref().unwrap_or("-")),
                    escape_html(&fmt_eur(s.valor.unwrap_or(0.0))),
                    escape_html(s.finalidade.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }
        let _ = writeln!(out, "</section>");
    }

    // Finanças Municipais
    if let Some(fm) = &p.financas_municipais {
        let _ = writeln!(
            out,
            "<section><h2>Finanças Municipais — INE ({} · DICO {})</h2><table><thead><tr><th>Ano</th><th class=\"num\">Receitas</th><th class=\"num\">Despesas</th><th class=\"num\">Rec. Próprias</th><th class=\"num\">Pessoal</th><th class=\"num\">Rácio NF</th><th class=\"num\">Rec./Hab.</th></tr></thead><tbody>",
            escape_html(&fm.municipio_nome),
            escape_html(&fm.dico),
        );
        for y in &fm.evolucao_anual {
            let _ = writeln!(
                out,
                "<tr><td class=\"mono\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                y.ano,
                escape_html(
                    &y.receitas_total_eur
                        .map(fmt_eur)
                        .unwrap_or_else(|| "-".into())
                ),
                escape_html(
                    &y.despesas_total_eur
                        .map(fmt_eur)
                        .unwrap_or_else(|| "-".into())
                ),
                escape_html(
                    &y.receitas_proprias_pct
                        .map(|v| format!("{v:.1}%"))
                        .unwrap_or_else(|| "-".into())
                ),
                escape_html(
                    &y.despesas_pessoal_pct
                        .map(|v| format!("{v:.1}%"))
                        .unwrap_or_else(|| "-".into())
                ),
                escape_html(
                    &y.racio_rec_desp_nf_pct
                        .map(|v| format!("{v:.1}%"))
                        .unwrap_or_else(|| "-".into())
                ),
                escape_html(
                    &y.receita_nf_por_habitante_eur
                        .map(fmt_eur)
                        .unwrap_or_else(|| "-".into())
                ),
            );
        }
        let _ = writeln!(out, "</tbody></table></section>");
    }

    // Análise & Indicadores Objetivos
    if !p.analise.is_empty() {
        let a = &p.analise;
        let _ = writeln!(
            out,
            "<section><h2>Análise de Contratação &amp; Indicadores Objetivos</h2>"
        );

        if let Some(ind) = &a.indicadores_contratacao {
            let _ = writeln!(
                out,
                r#"<div class="note"><strong>Nota metodológica:</strong> os indicadores abaixo refletem exclusivamente padrões objetivos nos registos públicos do Portal BASE e não constituem juízo de ilegalidade ou irregularidade.</div>"#
            );
            if let Some(sb) = &ind.concursos_concorrente_unico_adjudicatario {
                let _ = writeln!(
                    out,
                    "<p><span class=\"badge warn\">Concursos 1 concorrente (adjudicatário)</span> {} de {} ({:.1}%) · <span class=\"mono\">{}</span></p>",
                    fmt_int(sb.concursos_1_concorrente),
                    fmt_int(sb.total_concursos_com_dados),
                    sb.pct_1_concorrente,
                    escape_html(&fmt_eur(sb.valor_1_concorrente)),
                );
            }
            if let Some(sb) = &ind.concursos_concorrente_unico_adjudicante {
                let _ = writeln!(
                    out,
                    "<p><span class=\"badge warn\">Concursos 1 concorrente (adjudicante)</span> {} de {} ({:.1}%) · <span class=\"mono\">{}</span></p>",
                    fmt_int(sb.concursos_1_concorrente),
                    fmt_int(sb.total_concursos_com_dados),
                    sb.pct_1_concorrente,
                    escape_html(&fmt_eur(sb.valor_1_concorrente)),
                );
            }
            for c in &ind.concentracoes_elevadas {
                let _ = writeln!(
                    out,
                    "<p><span class=\"badge warn\">Concentração ({})</span> {:.1}% ({} de {} contratos · <span class=\"mono\">{}</span>) com <span class=\"mono\">{}</span> — {}</p>",
                    escape_html(&c.papel_entidade),
                    c.quota_valor_pct,
                    c.num_contratos_parceiro,
                    c.total_contratos_papel,
                    escape_html(&fmt_eur(c.valor_parceiro)),
                    escape_html(&c.contraparte_nif),
                    escape_html(&c.contraparte_nome),
                );
            }
            if !ind.ajustes_diretos_acima_limiar.is_empty() {
                let _ = writeln!(
                    out,
                    "<h3>Ajustes Diretos Sucessivos Acima do Limiar CCP (Soma Anual)</h3><table><thead><tr><th>Ano</th><th>Papel</th><th>Contraparte</th><th>Categoria</th><th class=\"num\">Contratos</th><th class=\"num\">Soma Anual</th></tr></thead><tbody>"
                );
                for cl in &ind.ajustes_diretos_acima_limiar {
                    let cat = if cl.categoria == "empreitada" {
                        "Empreitada (30 000 €)"
                    } else {
                        "Bens/Serviços (20 000 €)"
                    };
                    let _ = writeln!(
                        out,
                        "<tr><td class=\"mono\">{}</td><td>{}</td><td><span class=\"mono\">{}</span> {}</td><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                        cl.ano,
                        escape_html(&cl.papel_entidade),
                        escape_html(&cl.contraparte_nif),
                        escape_html(&cl.contraparte_nome),
                        cat,
                        cl.num_contratos,
                        escape_html(&fmt_eur(cl.valor_total)),
                    );
                }
                let _ = writeln!(out, "</tbody></table>");
            }
            if !ind.derrapagens_relevantes.is_empty() {
                let _ = writeln!(
                    out,
                    "<h3>Modificações com Derrapagem Relevante (Δ Preço ≥ +25% ou Δ Prazo ≥ +180d)</h3><table><thead><tr><th>Contrato</th><th>Ano</th><th>Papel</th><th class=\"num\">Δ Preço</th><th class=\"num\">Δ Prazo</th><th>Objeto</th></tr></thead><tbody>"
                );
                for d in &ind.derrapagens_relevantes {
                    let dp = match (d.delta_preco, d.delta_preco_pct) {
                        (Some(v), Some(pct)) => format!("{} ({pct:+.1}%)", fmt_eur_signed(v)),
                        (Some(v), None) => fmt_eur_signed(v),
                        _ => "-".into(),
                    };
                    let dd = d
                        .delta_prazo_dias
                        .map(|x| format!("{x:+}d"))
                        .unwrap_or_else(|| "-".into());
                    let _ = writeln!(
                        out,
                        "<tr><td class=\"mono\">#{}</td><td class=\"mono\">{}</td><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td>{}</td></tr>",
                        escape_html(&d.id_contrato),
                        escape_html(&d.ano.map(|x| x.to_string()).unwrap_or_else(|| "-".into())),
                        escape_html(&d.papel_entidade),
                        escape_html(&dp),
                        escape_html(&dd),
                        escape_html(d.objeto.as_deref().unwrap_or("-")),
                    );
                }
                let _ = writeln!(out, "</tbody></table>");
            }
        }

        // Benchmark BdP
        if let Some(bm) = &a.benchmark_setor {
            let s = &bm.setor;
            let nat = bm.media_nacional_snf.as_ref();
            let _ = writeln!(
                out,
                "<h3>Benchmark do Setor (Banco de Portugal · {} · {})</h3><table><thead><tr><th>Rácio</th><th class=\"num\">Setor</th><th class=\"num\">Média SNF</th></tr></thead><tbody>",
                bm.ano,
                escape_html(&bm.setor_nome),
            );
            for (lbl, sv, nv) in [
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
                    "ROE",
                    s.rendibilidade_cp_pct,
                    nat.and_then(|n| n.rendibilidade_cp_pct),
                ),
                (
                    "Endividamento",
                    s.endividamento_pct,
                    nat.and_then(|n| n.endividamento_pct),
                ),
                (
                    "Peso gastos c/ pessoal",
                    s.peso_gastos_pessoal_pct,
                    nat.and_then(|n| n.peso_gastos_pessoal_pct),
                ),
            ] {
                if let Some(v) = sv {
                    let _ = writeln!(
                        out,
                        "<tr><td>{}</td><td class=\"num\">{:.1}%</td><td class=\"num\">{}</td></tr>",
                        lbl,
                        v,
                        nv.map(|n| format!("{n:.1}%")).unwrap_or_else(|| "-".into()),
                    );
                }
            }
            let _ = writeln!(out, "</tbody></table>");
        }

        // Parceiros principais
        for (title, partners) in [
            (
                "Principais Compradores (Portal BASE)",
                &a.top_compradores_base,
            ),
            (
                "Principais Fornecedores (Portal BASE)",
                &a.top_fornecedores_base,
            ),
            (
                "Principais Parceiros em Consórcios",
                &a.top_parceiros_consorcio,
            ),
            ("Principais Concedentes (IGF)", &a.top_concedentes_igf),
        ] {
            if partners.is_empty() {
                continue;
            }
            let _ = writeln!(
                out,
                "<h3>{}</h3><table><thead><tr><th>NIF</th><th>Entidade</th><th class=\"num\">Registos</th><th class=\"num\">Valor</th><th class=\"num\">Quota</th></tr></thead><tbody>",
                title
            );
            for pt in partners {
                let _ = writeln!(
                    out,
                    "<tr><td class=\"mono\">{}</td><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                    escape_html(&pt.nif),
                    escape_html(&pt.nome),
                    fmt_int(pt.contagem),
                    escape_html(&fmt_eur(pt.valor_total)),
                    pt.quota_valor_pct
                        .map(|q| format!("{q:.1}%"))
                        .unwrap_or_else(|| "-".into()),
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }

        // Grupo Económico GLEIF Level 2
        if let Some(grp) = &a.grupo_economico {
            let _ = writeln!(
                out,
                "<h3>Grupo Económico (GLEIF Level 2)</h3><table><thead><tr><th>Tipo</th><th>ID</th><th>Entidade</th><th>País</th><th>Relação</th></tr></thead><tbody>"
            );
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
                        .map(|x| format!("NIF {x}"))
                        .unwrap_or_else(|| format!("LEI {}", n.lei));
                    let _ = writeln!(
                        out,
                        "<tr><td>{}</td><td class=\"mono\">{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                        kind_lbl,
                        escape_html(&id),
                        escape_html(&n.nome),
                        escape_html(&n.pais),
                        escape_html(&n.rel_label_pt),
                    );
                }
            }
            let _ = writeln!(out, "</tbody></table>");
        }

        let _ = writeln!(out, "</section>");
    }

    let _ = writeln!(
        out,
        r#"<footer>
  Relatório gerado por <code>nifrs v{}</code> a partir de dados abertos oficiais (dados.gov.pt, AT, Comissão Europeia, GLEIF, Banco de Portugal e INE). Snapshot: <code>{}</code>. Pessoas singulares excluídas por conformidade RGPD.
</footer>
</div>
</body>
</html>"#,
        escape_html(crate::VERSION),
        escape_html(p.built_at.as_deref().unwrap_or("-")),
    );

    out
}

fn format_gleif_address(g: &crate::query::GleifInfo) -> Option<String> {
    let parts: Vec<&str> = [
        g.legal_address.as_deref(),
        g.legal_postal_code.as_deref(),
        g.legal_city.as_deref(),
    ]
    .into_iter()
    .flatten()
    .filter(|s| !s.trim().is_empty())
    .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(", "))
    }
}

fn format_year_range(years: &[i64]) -> String {
    if years.is_empty() {
        return "-".to_string();
    }
    let min_y = years.iter().min().copied().unwrap_or(0);
    let max_y = years.iter().max().copied().unwrap_or(0);
    if min_y == max_y {
        min_y.to_string()
    } else {
        format!("{min_y}–{max_y}")
    }
}

fn fmt_int(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

fn fmt_eur(v: f64) -> String {
    let sign = if v < 0.0 { "-" } else { "" };
    let abs = v.abs();
    let whole = abs.trunc() as u64;
    let cents = ((abs - abs.trunc()) * 100.0).round() as u64;
    let (whole, cents) = if cents == 100 {
        (whole + 1, 0)
    } else {
        (whole, cents)
    };
    format!("{sign}{},{cents:02} €", fmt_int(whole))
}

fn fmt_eur_signed(v: f64) -> String {
    if v > 0.005 {
        format!("+{}", fmt_eur(v))
    } else {
        fmt_eur(v)
    }
}

fn escape_md_cell(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace('`', "\\`")
        .replace('\r', "")
        .replace('\n', " ")
}

fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nif::EntityKind;
    use crate::query::{
        BaseAnuncioItem, BaseAnunciosSummary, BeneficiosFiscaisSummary,
        DirectAwardThresholdCluster, EntityAnalytics, EuFtsSummary, PortalBaseSummary,
        PrrContratualizacaoItem, PrrSummary, Pt2020Summary, Pt2030Summary, SingleBidderStats,
        SubvencoesSummary,
    };

    #[test]
    fn renders_markdown_and_xss_safe_html_with_procurement_indicators() {
        let profile = EntityProfile {
            nif: "504615947".into(),
            kind: EntityKind::PessoaColetiva,
            nome_principal: "Empresa <script>alert(1)</script> | Teste".into(),
            nomes_alternativos: vec![],
            cae: Some("62010".into()),
            sede: Some("Lisboa".into()),
            pme: Some(true),
            pais: Some("Portugal".into()),
            startup: None,
            consignacao_irs: None,
            gleif: None,
            financas_municipais: None,
            pt2030: Pt2030Summary::default(),
            pt2020: Pt2020Summary::default(),
            prr: PrrSummary {
                contratualizacao: vec![PrrContratualizacaoItem {
                    cd_contrato: Some("C05-i01".into()),
                    ds_contrato: Some("Agenda Verde PRR".into()),
                    cd_investimento: Some("C05".into()),
                    dt_assinatura: Some("2024-02-01".into()),
                    montante_contratualizado: Some(500_000.0),
                    valor_transferido: Some(300_000.0),
                    valor_pago: Some(250_000.0),
                    estado: Some("Em Execução".into()),
                }],
                ..Default::default()
            },
            eu_fts: EuFtsSummary::default(),
            portal_base: PortalBaseSummary {
                anuncios: BaseAnunciosSummary {
                    total_anuncios: 1,
                    preco_base_total: 120_000.0,
                    registos: vec![BaseAnuncioItem {
                        id_anuncio: "A1".into(),
                        n_anuncio: Some("1234/2026".into()),
                        ano: Some(2026),
                        modelo_anuncio: Some("Concurso público".into()),
                        tipo_ato: None,
                        tipos_contrato: None,
                        descricao: Some("Aquisição de servidores".into()),
                        data_publicacao: Some("2026-03-01".into()),
                        data_limite_propostas: Some("2026-03-31".into()),
                        prazo_propostas: Some(30),
                        preco_base: Some(120_000.0),
                        cpv: None,
                        acordo_quadro: None,
                        criterio_ambiental: None,
                        sistema_dinamico: None,
                        url_dr: None,
                        link_pecas: None,
                    }],
                },
                ..Default::default()
            },
            subvencoes: SubvencoesSummary::default(),
            beneficios_fiscais: BeneficiosFiscaisSummary::default(),
            analise: EntityAnalytics {
                indicadores_contratacao: Some(ProcurementIndicators {
                    ajustes_diretos_acima_limiar: vec![DirectAwardThresholdCluster {
                        papel_entidade: "adjudicante".into(),
                        contraparte_nif: "500391670".into(),
                        contraparte_nome: "Fornecedor X".into(),
                        ano: 2025,
                        categoria: "bens_servicos".into(),
                        limiar_ccp_eur: 20_000.0,
                        num_contratos: 3,
                        valor_total: 48_000.0,
                        valor_medio: 16_000.0,
                    }],
                    concursos_concorrente_unico_adjudicante: Some(SingleBidderStats {
                        total_concursos_com_dados: 10,
                        concursos_1_concorrente: 4,
                        pct_1_concorrente: 40.0,
                        valor_1_concorrente: 250_000.0,
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
            built_at: Some("2026-12-26T12:00:00Z".into()),
        };

        let md = render_entity_report(&profile, ReportFormat::Markdown);
        assert!(md.contains("# Empresa <script>alert(1)</script> | Teste (`NIF 504615947`)"));
        assert!(md.contains("Indicadores Objetivos de Contratação Pública"));
        assert!(md.contains("48 000,00 €"));
        assert!(md.contains("Fornecedor X"));
        assert!(md.contains("PRR — Contratualização"));
        assert!(md.contains("Agenda Verde PRR"));
        assert!(md.contains("Anúncios Publicados"));
        assert!(md.contains("1234/2026"));

        let html = render_entity_report(&profile, ReportFormat::Html);
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(html.contains("@media print"));
        assert!(html.contains("Ajustes Diretos Sucessivos Acima do Limiar CCP"));
        assert!(html.contains("Concursos 1 concorrente (adjudicante)"));
        assert!(html.contains("PRR — Contratualização"));
        assert!(html.contains("Agenda Verde PRR"));
        assert!(html.contains("Anúncios Publicados"));
        assert!(html.contains("1234/2026"));
    }
}
