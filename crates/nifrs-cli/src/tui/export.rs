use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use nifrs_core::query::EntityProfile;

/// Cria um ficheiro novo de forma exclusiva (`create_new`, sem sobrescrever ficheiros
/// existentes nem seguir symlinks), acrescentando sufixo `-2`, `-3`, … em caso de colisão.
fn write_unique_file(
    dir: &Path,
    stem: &str,
    ext: &str,
    content: &[u8],
) -> std::io::Result<PathBuf> {
    for idx in 1..=999u32 {
        let name = if idx == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem}-{idx}.{ext}")
        };
        let path = dir.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                file.write_all(content)?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        format!("Demasiados ficheiros existentes com o prefixo '{stem}.{ext}'"),
    ))
}

/// Exporta o perfil completo da entidade para `nifrs-<NIF>.json` na pasta indicada.
pub fn export_json(profile: &EntityProfile, dir: &Path) -> std::io::Result<PathBuf> {
    let body = serde_json::to_string_pretty(profile).map_err(std::io::Error::other)?;
    write_unique_file(
        dir,
        &format!("nifrs-{}", profile.nif),
        "json",
        body.as_bytes(),
    )
}

/// Exporta o dossiê executivo completo da entidade em HTML/PDF A4 (`nifrs-<NIF>.html`).
pub fn export_report_html(
    db: &nifrs_core::query::Database,
    profile: &EntityProfile,
    dir: &Path,
) -> std::io::Result<PathBuf> {
    let html = nifrs_core::report::render_database_report(
        db,
        profile,
        nifrs_core::report::ReportFormat::Html,
    );
    write_unique_file(
        dir,
        &format!("nifrs-{}", profile.nif),
        "html",
        html.as_bytes(),
    )
}

/// Exporta todos os registos detalhados da entidade para um CSV UTF-8 limpo (`nifrs-<NIF>.csv`).
pub fn export_csv(profile: &EntityProfile, dir: &Path) -> std::io::Result<PathBuf> {
    let mut out = String::from(
        "nif,entidade,fonte,codigo_ou_id,papel,percentagem,valor_entidade_eur,valor_total_projeto_eur,data,estado_ou_tipo,descricao,localizacao,preco_base_eur,variacao_vs_base_pct,cofinanciamento_pct,nota_candidatura,metadados_extra\n",
    );

    let nif = &profile.nif;
    let ent = &profile.nome_principal;

    if let Some(st) = &profile.startup {
        push_csv_row(
            &mut out,
            &[
                nif,
                ent,
                "Startup Portugal",
                &st.estatuto,
                "Certificado",
                "",
                "",
                "",
                st.file_date.as_deref().unwrap_or(""),
                &st.estatuto,
                &st.firma,
                "",
                "",
                "",
                "",
                "",
                "",
            ],
        );
    }

    if let Some(cons) = &profile.consignacao_irs {
        let anos: Vec<String> = cons.anos_autorizados.iter().map(i64::to_string).collect();
        let estado = if cons.ativo_ultimo_ano_disponivel {
            format!("Autorizada ({})", cons.ultimo_ano)
        } else {
            format!("Histórico (último ano: {})", cons.ultimo_ano)
        };
        push_csv_row(
            &mut out,
            &[
                nif,
                ent,
                "AT Consignação IRS/IVA",
                &cons.ultimo_ano.to_string(),
                "Entidade Autorizada",
                "",
                "",
                "",
                cons.ultima_atualizacao.as_deref().unwrap_or(""),
                &estado,
                &cons.designacao,
                cons.localidade.as_deref().unwrap_or(""),
                "",
                "",
                "",
                "",
                &format!("Anos: {}", anos.join(" ")),
            ],
        );
    }

    if let Some(f) = profile.contexto.as_ref().and_then(|c| c.freguesia.as_ref()) {
        push_csv_row(
            &mut out,
            &[
                nif,
                ent,
                "DGAL",
                &f.codigo_ine,
                "Freguesia",
                "",
                "",
                "",
                "",
                "",
                &f.nome,
                &f.municipio,
                "",
                "",
                "",
                "",
                &format!("NIF do município {}", f.municipio_nif),
            ],
        );
    }
    for cpv in &profile.analise.categorias_cpv {
        let span = match (cpv.ano_inicio, cpv.ano_fim) {
            (Some(a), Some(b)) if a != b => format!("{a}–{b}"),
            (Some(a), _) => a.to_string(),
            _ => String::new(),
        };
        push_csv_row(
            &mut out,
            &[
                nif,
                ent,
                "BASE CPV",
                &cpv.codigo,
                "Adjudicatário",
                "",
                "",
                "",
                &span,
                "",
                &cpv.descricao,
                "",
                "",
                "",
                "",
                "",
                &format!("Contratos distintos {}", cpv.contratos),
            ],
        );
    }
    if let Some(invites) = &profile.analise.convites_base {
        push_csv_row(
            &mut out,
            &[
                nif,
                ent,
                "BASE Convites",
                "",
                "Convidado",
                "",
                "",
                "",
                "",
                "",
                "Procedimentos distintos",
                "",
                "",
                "",
                "",
                "",
                &invites.procedimentos.to_string(),
            ],
        );
        for buyer in &invites.compradores {
            push_csv_row(
                &mut out,
                &[
                    nif,
                    ent,
                    "BASE Convites por comprador",
                    &buyer.nif,
                    "Convidado",
                    "",
                    "",
                    "",
                    "",
                    "",
                    &buyer.nome,
                    "",
                    "",
                    "",
                    "",
                    "",
                    &format!("Procedimentos distintos {}", buyer.procedimentos),
                ],
            );
        }
    }

    if let Some(g) = &profile.gleif {
        let mut meta = Vec::new();
        if let Some(forma) = &g.forma_juridica {
            meta.push(forma.clone());
        }
        if let Some(date) = &g.creation_date {
            meta.push(format!("Criação da entidade em {date}"));
        }
        if let Some(elf) = g.legal_form_elf.as_deref() {
            meta.push(format!("ELF: {elf}"));
        }
        if let Some(bic) = g.bic.as_deref() {
            meta.push(format!("BIC: {bic}"));
        }
        if let Some(reg) = g.registration_status.as_deref() {
            meta.push(format!("Registo: {reg}"));
        }
        let loc: Vec<&str> = [
            g.legal_address.as_deref(),
            g.legal_postal_code.as_deref(),
            g.legal_city.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect();
        push_csv_row(
            &mut out,
            &[
                nif,
                ent,
                "GLEIF",
                &g.lei,
                "LEI Level 1",
                "",
                "",
                "",
                g.last_update_date.as_deref().unwrap_or(""),
                g.entity_status.as_deref().unwrap_or(""),
                &g.legal_name,
                &loc.join(", "),
                "",
                "",
                "",
                "",
                &meta.join(" | "),
            ],
        );
    }

    if let Some(grp) = &profile.analise.grupo_economico {
        for n in grp
            .empresa_mae_direta
            .iter()
            .chain(grp.empresa_mae_ultima.iter())
            .chain(grp.subsidiarias.iter())
            .chain(grp.outras_relacoes.iter())
        {
            push_csv_row(
                &mut out,
                &[
                    nif,
                    ent,
                    "GLEIF Grupo Económico",
                    &n.lei,
                    &n.rel_label_pt,
                    &opt_f64(n.ownership_pct),
                    "",
                    "",
                    n.start_date.as_deref().unwrap_or(""),
                    n.entity_status.as_deref().unwrap_or(""),
                    &n.nome,
                    &n.pais,
                    "",
                    "",
                    "",
                    "",
                    n.nif
                        .as_deref()
                        .map(|x| format!("NIF: {x}"))
                        .as_deref()
                        .unwrap_or(""),
                ],
            );
        }
    }

    if let Some(fm) = &profile.financas_municipais {
        for y in &fm.evolucao_anual {
            let mut meta = Vec::new();
            if let Some(v) = y.receitas_proprias_pct {
                meta.push(format!("Receitas próprias: {v:.1}%"));
            }
            if let Some(v) = y.despesas_pessoal_pct {
                meta.push(format!("Despesas pessoal: {v:.1}%"));
            }
            if let Some(v) = y.racio_rec_desp_nf_pct {
                meta.push(format!("Rácio NF: {v:.1}%"));
            }
            if let Some(v) = y.receita_nf_por_habitante_eur {
                meta.push(format!("Rec./hab.: {v:.2}"));
            }
            push_csv_row(
                &mut out,
                &[
                    nif,
                    ent,
                    "INE Finanças Municipais",
                    &fm.dico,
                    "Município",
                    &opt_f64(y.receitas_proprias_pct),
                    &opt_f64(y.receitas_total_eur),
                    &opt_f64(y.despesas_total_eur),
                    &y.ano.to_string(),
                    "Execução Orçamental",
                    &fm.municipio_nome,
                    &fm.municipio_nome,
                    "",
                    "",
                    "",
                    "",
                    &meta.join(" | "),
                ],
            );
        }
    }

    for p in &profile.prr.projetos {
        push_csv_row(
            &mut out,
            &[
                nif,
                ent,
                "PRR",
                &p.cd_projeto,
                p.papel_entidade.as_deref().unwrap_or(""),
                "",
                &opt_f64(p.entidade_valor_contratado),
                &opt_f64(p.projeto_valor_aprovado_total),
                p.dt_inicio.as_deref().unwrap_or(""),
                p.cd_investimento.as_deref().unwrap_or(""),
                p.ds_projeto.as_deref().unwrap_or(""),
                "",
                "",
                "",
                "",
                &opt_f64(p.nota_final_candidatura),
                "",
            ],
        );
    }

    for c in &profile.prr.contratualizacao {
        push_csv_row(
            &mut out,
            &[
                nif,
                ent,
                "PRR Contratualizacao",
                c.cd_contrato.as_deref().unwrap_or(""),
                "Entidade Contratualizada",
                "",
                &opt_f64(c.montante_contratualizado),
                &opt_f64(c.valor_pago),
                c.dt_assinatura.as_deref().unwrap_or(""),
                c.estado.as_deref().unwrap_or(""),
                c.ds_contrato.as_deref().unwrap_or(""),
                "",
                "",
                "",
                "",
                "",
                "",
            ],
        );
    }

    for op in &profile.pt2030.operacoes {
        let mut meta = Vec::new();
        if let Some(obj) = op
            .objetivo_especifico
            .as_deref()
            .or(op.objetivo_estrategico.as_deref())
        {
            meta.push(format!("Objetivo: {obj}"));
        }
        if let Some(av) = op.aviso_designacao.as_deref() {
            meta.push(format!("Aviso: {av}"));
        }
        if let Some(ce) = op.custo_elegivel_executado {
            meta.push(format!("Custo elegível exec: {ce:.2}"));
        }
        push_csv_row(
            &mut out,
            &[
                nif,
                ent,
                "PT2030",
                &op.codigo_operacao,
                op.papel.as_deref().unwrap_or(""),
                &opt_f64(op.percentagem),
                &opt_f64(op.entidade_fundo_aprovado),
                &opt_f64(op.operacao_fundo_aprovado_total),
                op.data_inicio.as_deref().unwrap_or(""),
                op.estado.as_deref().unwrap_or(""),
                op.nome.as_deref().unwrap_or(""),
                "",
                "",
                "",
                &opt_f64(op.cofinanciamento_pct),
                &opt_f64(op.nota_candidatura),
                &meta.join(" | "),
            ],
        );
    }

    for op in &profile.pt2020.operacoes {
        let loc_parts: Vec<&str> = [
            op.concelho.as_deref(),
            op.distrito.as_deref(),
            op.nuts2.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect();
        let loc = loc_parts.join(" / ");
        let meta = op
            .natureza_investimento
            .as_deref()
            .map(|n| format!("Natureza: {n}"))
            .unwrap_or_default();
        push_csv_row(
            &mut out,
            &[
                nif,
                ent,
                &op.programa_fonte,
                &op.codigo_operacao,
                if op.principal.unwrap_or(false) {
                    "Beneficiário Principal"
                } else {
                    "Co-beneficiário"
                },
                &opt_f64(op.percentagem),
                "",
                &opt_f64(op.operacao_apoio_aprovado),
                op.data_conclusao_efetiva.as_deref().unwrap_or(""),
                op.estado.as_deref().unwrap_or(""),
                op.designacao.as_deref().unwrap_or(""),
                &loc,
                "",
                "",
                "",
                "",
                &meta,
            ],
        );
    }

    for g in &profile.eu_fts.registos {
        let mut meta = Vec::new();
        if let Some(prog) = g.programa.as_deref() {
            meta.push(format!("Programa: {prog}"));
        }
        if let Some(dept) = g.departamento.as_deref() {
            meta.push(format!("Departamento: {dept}"));
        }
        if g.coordenador == Some(true) {
            meta.push("Coordenador".to_string());
        }
        if g.nfpo == Some(true) {
            meta.push("NFPO".to_string());
        }
        if g.ngo == Some(true) {
            meta.push("NGO".to_string());
        }
        if let Some(cons) = g.montante_consumido {
            meta.push(format!("Consumido: {cons:.2}"));
        }
        let loc_parts: Vec<&str> = [
            g.cidade.as_deref(),
            g.codigo_postal.as_deref(),
            g.nuts2.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect();
        push_csv_row(
            &mut out,
            &[
                nif,
                ent,
                "EU FTS",
                g.project_id
                    .as_deref()
                    .or(g.ref_compromisso_legal.as_deref())
                    .unwrap_or(""),
                if g.coordenador == Some(true) {
                    "Coordenador"
                } else {
                    "Beneficiário"
                },
                "",
                &opt_f64(g.montante_contratado.or(g.montante_estimado)),
                &opt_f64(g.compromisso_total),
                g.data_inicio.as_deref().unwrap_or(&g.ano.to_string()),
                g.tipo_contrato.as_deref().unwrap_or(""),
                g.assunto.as_deref().or(g.acronimo.as_deref()).unwrap_or(""),
                &loc_parts.join(" / "),
                "",
                "",
                "",
                "",
                &meta.join(" | "),
            ],
        );
    }

    for (papel, contratos) in [
        (
            "Adjudicatário",
            &profile.portal_base.como_adjudicatario.contratos,
        ),
        (
            "Adjudicante",
            &profile.portal_base.como_adjudicante.contratos,
        ),
    ] {
        for c in contratos {
            let meta = format_base_contract_csv_meta(c);
            push_csv_row(
                &mut out,
                &[
                    nif,
                    ent,
                    "Portal BASE",
                    &c.id_contrato,
                    papel,
                    "",
                    &opt_f64(c.preco_contratual),
                    &opt_f64(c.preco_total_efetivo),
                    c.data_celebracao.as_deref().unwrap_or(""),
                    c.tipo_procedimento.as_deref().unwrap_or(""),
                    c.objeto.as_deref().unwrap_or(""),
                    "",
                    &opt_f64(c.preco_base),
                    &opt_f64(c.variacao_vs_base_pct),
                    "",
                    "",
                    &meta,
                ],
            );
        }
    }

    for m in &profile.portal_base.modificacoes.registos {
        let base_desc = m
            .fundamento
            .as_deref()
            .or(m.objeto.as_deref())
            .unwrap_or("");
        let desc = match m.delta_prazo_dias {
            Some(days) if !base_desc.is_empty() => format!("[{days:+}d prazo] {base_desc}"),
            Some(days) => format!("[{days:+}d prazo]"),
            None => base_desc.to_string(),
        };
        let mut meta = Vec::new();
        if let Some(sub) = m.subcontratados.as_deref() {
            meta.push(format!("Subcontratados: {sub}"));
        }
        if let Some(j) = m.justif_nao_escrito.as_deref() {
            meta.push(format!("Sem escrito: {j}"));
        }
        push_csv_row(
            &mut out,
            &[
                nif,
                ent,
                "Portal BASE Modificação",
                &m.id_contrato,
                &m.papel,
                &opt_f64(m.delta_preco_pct),
                &opt_f64(m.delta_preco),
                &opt_f64(m.preco_alterado),
                m.data_modificacao.as_deref().unwrap_or(""),
                m.tipo_ato.as_deref().unwrap_or(""),
                &desc,
                "",
                "",
                "",
                "",
                "",
                &meta.join(" | "),
            ],
        );
    }

    for an in &profile.portal_base.anuncios.registos {
        let mut meta = Vec::new();
        if let Some(lim) = an.data_limite_propostas.as_deref() {
            meta.push(format!("Limite propostas: {lim}"));
        }
        if let Some(tc) = an.tipos_contrato.as_deref() {
            meta.push(tc.to_string());
        }
        if an.criterio_ambiental == Some(true) {
            meta.push("Critério ambiental".to_string());
        }
        if let Some(dr) = an.url_dr.as_deref() {
            meta.push(format!("DR: {dr}"));
        }
        push_csv_row(
            &mut out,
            &[
                nif,
                ent,
                "Portal BASE Anúncio",
                an.n_anuncio.as_deref().unwrap_or(&an.id_anuncio),
                "Adjudicante",
                "",
                "",
                "",
                an.data_publicacao.as_deref().unwrap_or(""),
                an.modelo_anuncio.as_deref().unwrap_or(""),
                an.descricao.as_deref().unwrap_or(""),
                "",
                &opt_f64(an.preco_base),
                "",
                "",
                "",
                &meta.join(" | "),
            ],
        );
    }

    for s in &profile.subvencoes.recebidas {
        push_csv_row(
            &mut out,
            &[
                nif,
                ent,
                "IGF",
                &s.ano.to_string(),
                "Beneficiário",
                "",
                &opt_f64(s.valor),
                "",
                s.data_decisao.as_deref().unwrap_or(""),
                &s.tipo,
                s.finalidade.as_deref().unwrap_or(""),
                "",
                "",
                "",
                "",
                "",
                "",
            ],
        );
    }

    for b in &profile.beneficios_fiscais.registos {
        let imp = match &b.sub_imposto {
            Some(sub) => format!("{}/{}", b.imposto, sub),
            None => b.imposto.clone(),
        };
        let papel = if b.retgs == Some(true) {
            "Beneficiário (RETGS)"
        } else {
            "Beneficiário"
        };
        push_csv_row(
            &mut out,
            &[
                nif,
                ent,
                "AT Benefícios Fiscais",
                &imp,
                papel,
                "",
                &format!("{:.2}", b.valor),
                "",
                &b.ano.to_string(),
                b.categoria.as_deref().unwrap_or(""),
                &b.beneficio,
                "",
                "",
                "",
                "",
                "",
                "",
            ],
        );
    }

    write_unique_file(
        dir,
        &format!("nifrs-{}", profile.nif),
        "csv",
        out.as_bytes(),
    )
}

fn format_base_contract_csv_meta(c: &nifrs_core::query::BaseContractItem) -> String {
    let mut parts = Vec::new();
    if let Some(n) = c.num_concorrentes {
        parts.push(format!("Concorrentes: {n}"));
    }
    if let Some(n) = c.num_convidados {
        parts.push(format!("Convidados: {n}"));
    }
    if let Some(an) = c.n_anuncio.as_deref() {
        parts.push(format!("Anúncio: {an}"));
    }
    if let Some(reg) = c.tipo_mec.as_deref().or(c.regime.as_deref()) {
        parts.push(format!("Regime: {reg}"));
    }
    if let Some(fa) = c.fundamento_ajuste_direto.as_deref() {
        parts.push(format!("Ajuste direto: {fa}"));
    }
    if let Some(aq) = c.acordo_quadro.as_deref() {
        parts.push(format!("Acordo-quadro: {aq}"));
    }
    if c.ecologico == Some(true) {
        parts.push("Ecológico".to_string());
    }
    if c.centralizado == Some(true) {
        parts.push("Centralizado".to_string());
    }
    if c.compra_conjunta == Some(true) {
        parts.push("Compra conjunta".to_string());
    }
    if let Some(df) = c.data_fecho.as_deref() {
        parts.push(format!("Fecho: {df}"));
    }
    parts.join(" | ")
}

fn opt_f64(v: Option<f64>) -> String {
    v.map(|x| format!("{x:.2}")).unwrap_or_default()
}

/// Colunas numéricas no CSV exportado (`percentagem`, `valor_entidade_eur`, `valor_total_projeto_eur`,
/// `preco_base_eur`, `variacao_vs_base_pct`, `cofinanciamento_pct`, `nota_candidatura`).
const NUMERIC_CSV_COLS: [usize; 7] = [5, 6, 7, 12, 13, 14, 15];

/// Neutraliza prefixos interpretáveis como fórmula em folhas de cálculo (CWE-1236) em colunas textuais.
pub(crate) fn sanitize_csv_text(col: &str) -> std::borrow::Cow<'_, str> {
    if col.starts_with(['=', '+', '-', '@', '\t', '\r', '\n']) {
        std::borrow::Cow::Owned(format!("'{col}"))
    } else {
        std::borrow::Cow::Borrowed(col)
    }
}

fn push_csv_row(out: &mut String, cols: &[&str]) {
    for (i, col) in cols.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let val = if NUMERIC_CSV_COLS.contains(&i) {
            std::borrow::Cow::Borrowed(*col)
        } else {
            sanitize_csv_text(col)
        };
        let needs_quote = val.contains([',', '"', '\n', '\r']);
        if needs_quote {
            out.push('"');
            for ch in val.chars() {
                if ch == '"' {
                    out.push('"');
                }
                out.push(ch);
            }
            out.push('"');
        } else {
            out.push_str(&val);
        }
    }
    out.push('\n');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_csv_quotes_and_commas() {
        let mut s = String::new();
        push_csv_row(&mut s, &["501373357", "Empresa \"A\", Lda", "ok"]);
        assert_eq!(s, "501373357,\"Empresa \"\"A\"\", Lda\",ok\n");
    }

    #[test]
    fn neutralizes_formula_prefixes_in_text_but_preserves_negative_numbers() {
        let mut s = String::new();
        push_csv_row(
            &mut s,
            &[
                "501373357",
                "=CMD|' /C calc'!A0",
                "AT Benefícios Fiscais",
                "IRC",
                "Beneficiário",
                "",
                "-2500.00",
                "",
                "2025",
                "Correção Art.º 92.º CIRC",
                "+SUM(A1:A2)",
            ],
        );
        assert_eq!(
            s,
            "501373357,'=CMD|' /C calc'!A0,AT Benefícios Fiscais,IRC,Beneficiário,,-2500.00,,2025,Correção Art.º 92.º CIRC,'+SUM(A1:A2)\n"
        );
    }

    #[test]
    fn preserves_v4_numeric_columns_and_sanitizes_extra_metadata() {
        let mut s = String::new();
        push_csv_row(
            &mut s,
            &[
                "501373357",
                "Empresa SA",
                "Portal BASE",
                "200",
                "Adjudicatário",
                "",
                "80000.00",
                "",
                "2025-01-10",
                "Concurso público",
                "Serviços",
                "Guimarães / Braga / Norte",
                "100000.00",
                "-20.00",
                "50.00",
                "4.80",
                "=HYPERLINK(\"http://evil\")",
            ],
        );
        assert_eq!(
            s,
            "501373357,Empresa SA,Portal BASE,200,Adjudicatário,,80000.00,,2025-01-10,Concurso público,Serviços,Guimarães / Braga / Norte,100000.00,-20.00,50.00,4.80,\"'=HYPERLINK(\"\"http://evil\"\")\"\n"
        );
    }

    #[test]
    fn sanitizes_leading_newline_and_avoids_overwriting_existing_exports() {
        assert_eq!(sanitize_csv_text("\n=1+1"), "'\n=1+1");

        let dir =
            std::env::temp_dir().join(format!("nifrs-export-unique-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let p1 = write_unique_file(&dir, "nifrs-500051070", "html", b"first").unwrap();
        let p2 = write_unique_file(&dir, "nifrs-500051070", "html", b"second").unwrap();
        assert_eq!(p1.file_name().unwrap(), "nifrs-500051070.html");
        assert_eq!(p2.file_name().unwrap(), "nifrs-500051070-2.html");
        assert_eq!(std::fs::read(&p1).unwrap(), b"first");
        assert_eq!(std::fs::read(&p2).unwrap(), b"second");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
