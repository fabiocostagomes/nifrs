use std::env;
use std::io::IsTerminal;

use nifrs_core::nif::sanitize_cp1252_control_chars;
use nifrs_core::query::{
    Aviso, AvisoResumo, BaseProcurementSignals, BatchEntityRow, BpstatBenchmarkInfo, CohortTotals,
    CompareEntityItem, EntityAnalytics, EntityAnalyticsReport, EntityProfile, FonteAviso,
    GleifGroupInfo, GleifRelationNode, IneFinancasMunicipaisSummary, Mercado, PartnerSummary,
    PesquisaAvisos, ProcurementIndicators, RankingResult, RegionRankEntry, RegionSummary,
    SearchHit, SectorRankEntry, SectorSummary, StatusReport,
};
use nifrs_core::vies::{ViesCheckResult, ViesStatus};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

// =============================================================================
// Cor ANSI consciente de TTY e `NO_COLOR` (zero dependências externas)
// =============================================================================

#[derive(Debug, Clone, Copy)]
struct Palette {
    color: bool,
}

impl Palette {
    fn stdout() -> Self {
        let is_tty = std::io::stdout().is_terminal();
        let no_color = env::var_os("NO_COLOR").is_some();
        let dumb = env::var("TERM").is_ok_and(|t| t == "dumb");
        Self {
            color: is_tty && !no_color && !dumb,
        }
    }

    #[cfg(test)]
    fn plain() -> Self {
        Self { color: false }
    }

    fn paint(&self, code: &str, text: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }

    fn bold(&self, s: &str) -> String {
        self.paint("1", s)
    }

    fn dim(&self, s: &str) -> String {
        self.paint("2", s)
    }

    fn cyan_bold(&self, s: &str) -> String {
        self.paint("1;36", s)
    }

    fn yellow_bold(&self, s: &str) -> String {
        self.paint("1;33", s)
    }

    fn green_bold(&self, s: &str) -> String {
        self.paint("1;32", s)
    }

    fn green(&self, s: &str) -> String {
        self.paint("32", s)
    }

    fn yellow(&self, s: &str) -> String {
        self.paint("33", s)
    }

    fn red_bold(&self, s: &str) -> String {
        self.paint("1;31", s)
    }

    fn magenta_bold(&self, s: &str) -> String {
        self.paint("1;35", s)
    }

    fn heavy_rule(&self, width: usize) -> String {
        self.dim(&"━".repeat(width))
    }

    fn light_rule(&self, width: usize) -> String {
        self.dim(&"─".repeat(width))
    }

    fn section(&self, title: &str) -> String {
        format!("\n{} {}", self.cyan_bold("▸"), self.cyan_bold(title))
    }
}

// =============================================================================
// Formatação pt-PT unificada (reutilizada pela CLI e TUI)
// =============================================================================

/// Formata inteiros com separador de milhares por espaço (ex.: `347 966`).
pub fn fmt_int(n: u64) -> String {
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

/// Formata decimais com 1 casa em pt-PT (vírgula decimal, normalizando `-0,0` → `0,0`).
pub fn fmt_dec1(v: f64) -> String {
    if !v.is_finite() {
        return "—".to_string();
    }
    let norm = if v.abs() < 0.05 { 0.0 } else { v };
    format!("{norm:.1}").replace('.', ",")
}

/// Formata percentagens em pt-PT (ex.: `74,9%`, nunca `-0,0%`).
pub fn fmt_pct(v: f64) -> String {
    if !v.is_finite() {
        return "—".to_string();
    }
    format!("{}%", fmt_dec1(v))
}

/// Formata percentagens com sinal explícito em pt-PT (ex.: `+25,0%`, `-4,2%`, `0,0%`).
pub fn fmt_pct_signed(v: f64) -> String {
    if !v.is_finite() {
        return "—".to_string();
    }
    let norm = if v.abs() < 0.05 { 0.0 } else { v };
    if norm > 0.0 {
        format!("+{}%", fmt_dec1(norm))
    } else {
        format!("{}%", fmt_dec1(norm))
    }
}

/// Formata valores em euros ao estilo legível português (ex.: `1 234 567,89 €`), sem `-0,00 €`.
pub fn fmt_eur(v: f64) -> String {
    if !v.is_finite() {
        return "—".to_string();
    }
    let norm = if v.abs() < 0.005 { 0.0 } else { v };
    let neg = norm < 0.0;
    let abs = norm.abs();
    let cents = (abs * 100.0).round() as u64;
    let whole = cents / 100;
    let frac = cents % 100;

    let grouped = fmt_int(whole);
    if neg {
        format!("-{grouped},{frac:02} €")
    } else {
        format!("{grouped},{frac:02} €")
    }
}

/// Formata um preço opcional em euros, distinguindo valores ausentes (`s/ preço`) de `0,00 €`.
pub fn fmt_opt_eur(v: Option<f64>) -> String {
    match v {
        Some(x) if x.is_finite() => fmt_eur(x),
        _ => "s/ preço".to_string(),
    }
}

/// Formata euros com sinal `+` explícito para variações positivas.
pub fn fmt_eur_signed(v: f64) -> String {
    if !v.is_finite() {
        return "—".to_string();
    }
    if v > 0.005 {
        format!("+{}", fmt_eur(v))
    } else {
        fmt_eur(v)
    }
}

/// Formata euros em notação compacta pt-PT (`1,26 mil M€`, `466,0 M€`, `74,5 k€`).
pub fn fmt_compact_eur(v: f64) -> String {
    if !v.is_finite() {
        return "—".to_string();
    }
    let norm = if v.abs() < 0.005 { 0.0 } else { v };
    let sign = if norm < 0.0 { "-" } else { "" };
    let abs = norm.abs();
    if abs >= 1_000_000_000.0 {
        format!(
            "{sign}{} mil M€",
            format!("{:.2}", abs / 1_000_000_000.0).replace('.', ",")
        )
    } else if abs >= 1_000_000.0 {
        format!(
            "{sign}{} M€",
            format!("{:.1}", abs / 1_000_000.0).replace('.', ",")
        )
    } else if abs >= 10_000.0 {
        format!(
            "{sign}{} k€",
            format!("{:.1}", abs / 1_000.0).replace('.', ",")
        )
    } else {
        fmt_eur(norm)
    }
}

/// Micro-barra horizontal Unicode proporcional (`█░`) para percentagens `0..=100`.
pub fn fmt_bar(pct: f64, width: usize) -> String {
    let clamped = if pct.is_finite() {
        pct.clamp(0.0, 100.0)
    } else {
        0.0
    };
    let filled = ((clamped / 100.0) * width as f64).round() as usize;
    let filled = filled.min(width);
    format!("{}{}", "█".repeat(filled), "░".repeat(width - filled))
}

pub fn fmt_mb(bytes: u64) -> String {
    format!(
        "{} MB",
        format!("{:.1}", bytes as f64 / (1024.0 * 1024.0)).replace('.', ",")
    )
}

fn clean(s: &str) -> String {
    sanitize_cp1252_control_chars(s)
}

fn display_width(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}

fn truncate(s: &str, max_cols: usize) -> String {
    let cleaned = sanitize_cp1252_control_chars(s);
    if max_cols == 0 {
        return String::new();
    }
    if display_width(&cleaned) <= max_cols {
        return cleaned;
    }
    if max_cols == 1 {
        return "…".to_string();
    }
    let limit = max_cols - 1;
    let mut out = String::new();
    let mut used = 0usize;
    for g in cleaned.graphemes(true) {
        let gw = display_width(g);
        if used + gw > limit {
            break;
        }
        out.push_str(g);
        used += gw;
    }
    out.push('…');
    out
}

fn char_len(s: &str) -> usize {
    display_width(s)
}

fn pad_left(s: &str, width: usize) -> String {
    let len = char_len(s);
    if len >= width {
        s.to_string()
    } else {
        format!("{}{s}", " ".repeat(width - len))
    }
}

fn pad_right(s: &str, width: usize) -> String {
    let len = char_len(s);
    if len >= width {
        s.to_string()
    } else {
        format!("{s}{}", " ".repeat(width - len))
    }
}

fn fmt_snapshot_ts(raw: Option<&str>) -> String {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return "-".to_string();
    };
    if s.len() >= 16 && s.is_char_boundary(10) && s.is_char_boundary(16) && s.as_bytes()[10] == b'T'
    {
        format!("{} {} UTC", &s[..10], &s[11..16])
    } else {
        s.to_string()
    }
}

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
                fmt_pct(op.percentagem.unwrap_or(100.0)),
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
            pal.green_bold(&fmt_eur(p.pt2020.apoio_aprovado_proporcional_estimado)),
            fmt_eur(p.pt2020.apoio_executado_proporcional_estimado),
        );
        for op in &p.pt2020.operacoes {
            let nome = truncate(op.designacao.as_deref().unwrap_or("-"), 60);
            let geo = op
                .concelho
                .as_deref()
                .or(op.distrito.as_deref())
                .map(|g| format!(" · {}", clean(g)))
                .unwrap_or_default();
            println!(
                "    - [{} | {}] {} ({}{}) | apoio operação: {} [{}]",
                op.programa_fonte,
                op.codigo_operacao,
                nome,
                fmt_pct(op.percentagem.unwrap_or(100.0)),
                geo,
                fmt_eur(op.operacao_apoio_aprovado.unwrap_or(0.0)),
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
            "  Registos: {} ({} projetos) | contratado: {} | consumido: {}",
            fmt_int(fts.total_registos),
            fmt_int(fts.total_projetos_distintos),
            pal.green_bold(&fmt_eur(fts.montante_contratado_total)),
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

fn age(days: Option<i64>) -> String {
    match days {
        Some(0) => "hoje".into(),
        Some(1) => "ontem".into(),
        Some(n) if n < 0 => "data futura".into(),
        Some(n) => format!("há {n} dias"),
        None => "sem data".into(),
    }
}

pub fn print_status(report: &StatusReport) {
    let st = &report.database;
    let pal = Palette::stdout();
    println!("{}", pal.heavy_rule(84));
    println!(
        "{}  {}",
        pal.cyan_bold("nifrs"),
        pal.dim(&format!("v{}", nifrs_core::VERSION))
    );
    println!(
        "  Base de dados: {} · {} · {}",
        st.db_path,
        report.variant,
        age(report.snapshot_age_days)
    );
    for coverage in &report.indicator_coverage {
        println!(
            "  {} · {} · {} de {} entidades elegíveis ({:.1}%) · {} registos",
            coverage.source.to_uppercase(),
            clean(&coverage.period),
            fmt_int(coverage.matched_entities),
            fmt_int(coverage.eligible_entities),
            coverage.match_pct,
            fmt_int(coverage.observations)
        );
    }
    for warning in &report.warnings {
        println!("  {} · {}", pal.yellow("Aviso"), clean(warning));
    }
    println!(
        "  Tamanho:       {} · Entidades: {} · Snapshot: {}",
        pal.bold(&fmt_mb(st.db_size_bytes)),
        pal.green_bold(&fmt_int(st.total_entities)),
        fmt_snapshot_ts(st.built_at.as_deref())
    );
    println!("{}", pal.heavy_rule(84));
    println!(
        "\n{} ({}):",
        pal.bold("Fontes ingeridas"),
        fmt_int(st.sources.len() as u64)
    );
    let w_fonte = st
        .sources
        .iter()
        .map(|s| char_len(&s.fonte))
        .max()
        .unwrap_or(12)
        .max(12);
    let w_lic = st
        .sources
        .iter()
        .map(|s| char_len(&s.license))
        .max()
        .unwrap_or(8)
        .max(8);
    let w_kept = st
        .sources
        .iter()
        .map(|s| char_len(&fmt_int(s.rows_kept)))
        .max()
        .unwrap_or(7)
        .max(7);
    let w_rgpd = st
        .sources
        .iter()
        .map(|s| char_len(&fmt_int(s.rows_filtered_rgpd)))
        .max()
        .unwrap_or(6)
        .max(6);
    for s in &st.sources {
        println!(
            "  • {} │ {} │ mantidas: {} │ rgpd: {} │ órfãos: {:>4} │ {} │ {}",
            pal.yellow(&pad_right(&s.fonte, w_fonte)),
            pal.dim(&pad_right(&s.license, w_lic)),
            pad_left(&fmt_int(s.rows_kept), w_kept),
            pad_left(&fmt_int(s.rows_filtered_rgpd), w_rgpd),
            s.orphans,
            age(report.source_age_days[&s.fonte]),
            clean(&s.entidade_oficial)
        );
    }
}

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

fn print_analytics_body(pal: &Palette, a: &EntityAnalytics, max_partners: usize) {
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

fn print_bpstat_benchmark(pal: &Palette, bm: &BpstatBenchmarkInfo) {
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

fn print_financas_municipais(pal: &Palette, fm: &IneFinancasMunicipaisSummary) {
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

pub fn print_market(report: &Mercado, chosen: bool) {
    let share = |v: Option<f64>| v.map_or_else(|| "—".into(), fmt_pct);
    let period = match (report.ano_inicio, report.ano_fim) {
        (Some(a), Some(b)) if a != b => format!("{a}–{b}"),
        (Some(a), _) => a.to_string(),
        _ => "sem contratos".into(),
    };
    println!("{} · {} · Portal BASE {period}", report.nome, report.nif);
    if report.concentracao.is_empty() {
        println!("Sem contratos para esta entidade.");
        return;
    }
    for role in &report.concentracao {
        let (title, partner) = if role.papel == "adjudicante" {
            ("Como comprador", "fornecedor")
        } else {
            ("Como fornecedor", "comprador")
        };
        println!("\n{title} · peso do principal {partner} e dos três principais no valor");
        for year in role.anos.iter().chain([&role.periodo]) {
            let label = year.ano.map_or_else(|| "Total".into(), |y| y.to_string());
            println!(
                "{:<6} {:>7} contratos {:>20} {:>9} {:>9}  {}",
                format!("{label}{}", if year.parcial { "*" } else { "" }),
                fmt_int(year.contratos),
                fmt_eur(year.valor_total),
                share(year.top1_pct),
                share(year.top3_pct),
                year.principal.as_ref().map_or("—", |p| p.nome.as_str()),
            );
        }
        if role.anos.iter().any(|y| y.parcial) {
            println!("* Ano incompleto");
        }
    }
    if chosen && report.comparacao.is_empty() {
        println!("\nSem contratos nesta categoria.");
    }
    for cmp in &report.comparacao {
        let title = if cmp.papel == "adjudicante" {
            "Compras"
        } else {
            "Vendas"
        };
        println!("\n{title} · CPV {} · {}", cmp.cpv, cmp.descricao);
        println!(
            "{} contratos · {} · posição {} entre {} entidades · {} do valor da categoria",
            fmt_int(cmp.contratos),
            fmt_eur(cmp.valor_total),
            fmt_int(cmp.posicao),
            fmt_int(cmp.entidades),
            cmp.quota_valor_pct.map_or_else(|| "—".into(), fmt_quota),
        );
        if cmp.contratos_sem_contraparte > 0 {
            println!(
                "{} contratos sem contraparte identificada",
                fmt_int(cmp.contratos_sem_contraparte)
            );
        }
        if cmp.metricas.is_empty() {
            println!("Sem entidades semelhantes suficientes para calcular medianas.");
        } else {
            println!(
                "Medianas de {} entidades com valor semelhante",
                cmp.semelhantes.len()
            );
            for m in &cmp.metricas {
                let (label, money, pct) = match m.nome {
                    "contratos" => ("Contratos", false, false),
                    "valor_medio" => ("Valor médio por contrato", true, false),
                    "contrapartes" => ("Contrapartes", false, false),
                    "top1_pct" => ("Peso da principal contraparte", false, true),
                    _ => ("Ajustes diretos", false, true),
                };
                let show = |v: Option<f64>| match v {
                    None => "—".into(),
                    Some(v) if money => fmt_eur(v),
                    Some(v) if pct => fmt_pct(v),
                    Some(v) if v.fract() == 0.0 => fmt_int(v as u64),
                    Some(v) => fmt_dec1(v),
                };
                println!(
                    "{label:<30} {:>18}  mediana {:>18}",
                    show(m.valor),
                    show(m.mediana)
                );
            }
            for peer in cmp.semelhantes.iter().take(10) {
                println!(
                    "{}  {:>18} {:>7} contratos  {}",
                    peer.nif,
                    fmt_eur(peer.valor_total),
                    fmt_int(peer.contratos),
                    peer.nome
                );
            }
        }
        let others: Vec<_> = cmp
            .categorias
            .iter()
            .filter(|c| c.cpv != cmp.cpv)
            .map(|c| format!("{} {}", c.cpv, c.descricao))
            .collect();
        if !others.is_empty() {
            println!("Outras categorias (--cpv): {}", others.join(" · "));
        }
    }
}

fn avisos_oficiais(fonte: FonteAviso) -> &'static str {
    match fonte {
        FonteAviso::Pt2030 => "https://portugal2030.pt/avisos/",
        FonteAviso::Prr => "https://recuperarportugal.gov.pt/candidaturas-prr/",
    }
}

fn plural(n: u64, one: &str, many: &str) -> String {
    format!("{} {}", fmt_int(n), if n == 1 { one } else { many })
}

fn aviso_edicao(fonte: FonteAviso, date: Option<&str>) -> String {
    let name = fonte.nome();
    date.map_or_else(
        || format!("dados do {name}"),
        |d| format!("dados do {name} publicados em {d}"),
    )
}

fn aviso_linha(aviso: &AvisoResumo) -> String {
    format!(
        "{:<22} {:>7} op. {:>14} {:>14} {:>7}",
        aviso.codigo,
        fmt_int(aviso.total_operacoes),
        fmt_compact_eur(aviso.fundo_aprovado),
        aviso
            .fundo_mediano
            .map_or_else(|| "—".into(), fmt_compact_eur),
        aviso.pago_pct.map_or_else(|| "—".into(), fmt_pct),
    )
}

fn aviso_colunas() -> String {
    format!(
        "{:<22} {:>11} {:>14} {:>14} {:>7}",
        "Aviso", "Aprovadas", "Fundo", "Mediana", "Pago"
    )
}

pub fn print_aviso_ausente(code: &str, fonte: FonteAviso, date: Option<&str>) {
    println!(
        "Sem operações aprovadas no aviso {code} · {}",
        aviso_edicao(fonte, date)
    );
    println!(
        "Pode não haver ainda aprovações ou o código não existir. Confirma em {}",
        avisos_oficiais(fonte)
    );
}

pub fn print_avisos(found: &PesquisaAvisos, text: &str) {
    let sources = [
        (FonteAviso::Pt2030, found.edicoes.pt2030.as_deref()),
        (FonteAviso::Prr, found.edicoes.prr.as_deref()),
    ];
    if found.total == 0 {
        println!("Nenhum aviso com operações aprovadas corresponde a «{text}».");
        println!("Consulta todos os avisos nas páginas oficiais.");
        for (source, _) in sources {
            println!("  {:<14} {}", source.nome(), avisos_oficiais(source));
        }
        return;
    }
    let pal = Palette::stdout();
    println!(
        "{} com operações aprovadas",
        plural(found.total, "aviso", "avisos")
    );
    // Só interessam as datas das fontes com avisos na lista.
    let editions: Vec<_> = sources
        .into_iter()
        .filter(|(source, _)| found.avisos.iter().any(|a| a.fonte == *source))
        .map(|(source, date)| aviso_edicao(source, date))
        .collect();
    println!("{}", pal.dim(&editions.join(" · ")));
    println!("\n{}  Designação", aviso_colunas());
    for aviso in &found.avisos {
        println!("{}  {}", aviso_linha(aviso), pal.dim(&aviso.designacao));
    }
    if found.avisos.iter().any(|a| a.fonte == FonteAviso::Prr) {
        println!("\n{}", pal.dim(DESIGNACAO_PRR));
    }
    if (found.avisos.len() as u64) < found.total {
        println!(
            "\nMostrados os {} mais recentes. Usa --limit para ver mais.",
            fmt_int(found.avisos.len() as u64)
        );
    }
}

const DESIGNACAO_PRR: &str =
    "Nos avisos do PRR, a designação é a do investimento. A fonte não publica o nome do aviso.";
/// Avisos relacionados apresentados no texto. O JSON inclui todos.
const MAX_RELACIONADOS: usize = 10;

pub fn print_aviso(report: &Aviso) {
    let pal = Palette::stdout();
    let prr = report.fonte == FonteAviso::Prr;
    if report.designacao.is_empty() {
        println!("{}", pal.bold(&report.codigo));
    } else {
        println!("{} · {}", pal.bold(&report.codigo), report.designacao);
    }
    let programs = match report.programas.as_slice() {
        [] => String::new(),
        [only] => format!("{only} · "),
        [first, others @ ..] => format!(
            "{first} e mais {} · ",
            plural(others.len() as u64, "programa", "programas")
        ),
    };
    println!(
        "{programs}{}\n",
        aviso_edicao(report.fonte, report.edicao.as_deref())
    );

    let row = |label: &str, value: String| println!("{label:<22}{value}");
    row(
        "Operações aprovadas",
        match report.operacoes_sem_entidade {
            0 => fmt_int(report.total_operacoes),
            n => format!(
                "{} · {} sem entidade identificada",
                fmt_int(report.total_operacoes),
                fmt_int(n)
            ),
        },
    );
    if report.total_entidades > 0 {
        row(
            "Entidades",
            format!(
                "{} · {} já com fundos do Portugal 2020",
                fmt_int(report.total_entidades),
                fmt_int(report.entidades_pt2020)
            ),
        );
    }
    row(
        "Fundo aprovado",
        report.custo_elegivel_aprovado.map_or_else(
            || fmt_compact_eur(report.fundo_aprovado),
            |cost| {
                format!(
                    "{} para {} de custo elegível{}",
                    fmt_compact_eur(report.fundo_aprovado),
                    fmt_compact_eur(cost),
                    report
                        .cofinanciamento_pct
                        .map_or_else(String::new, |v| format!(" ({})", fmt_pct(v)))
                )
            },
        ),
    );
    if let Some(d) = &report.fundo_por_operacao {
        let half = if d.operacoes < 4 {
            format!(
                "de {} a {}",
                fmt_compact_eur(d.minimo),
                fmt_compact_eur(d.maximo)
            )
        } else {
            format!(
                "metade entre {} e {}",
                fmt_compact_eur(d.q1),
                fmt_compact_eur(d.q3)
            )
        };
        row(
            "Fundo por operação",
            format!("mediana {} · {half}", fmt_compact_eur(d.mediana)),
        );
    }
    row(
        "Nota das aprovadas",
        report.nota.as_ref().map_or_else(
            || "não publicada".into(),
            |d| {
                let dec2 = |v: f64| format!("{v:.2}").replace('.', ",");
                let partial = if d.operacoes < report.total_operacoes {
                    format!(" · em {}", plural(d.operacoes, "operação", "operações"))
                } else {
                    String::new()
                };
                format!(
                    "de {} a {} · mediana {}{partial}",
                    dec2(d.minimo),
                    dec2(d.maximo),
                    dec2(d.mediana)
                )
            },
        ),
    );
    for (label, share) in [
        ("Executado", report.execucao_pct),
        ("Pago", report.pago_pct),
    ] {
        if let Some(v) = share {
            row(label, format!("{} do fundo", fmt_pct(v)));
        }
    }

    if !report.atividades.is_empty() {
        let title = if prr {
            "Operações por atividade da entidade (CAE)"
        } else {
            "Atividade das operações (CAE)"
        };
        println!("\n{}", pal.bold(title));
        for a in report.atividades.iter().take(5) {
            println!(
                "{} {:>6} {:>7}  {}",
                a.cae_divisao,
                fmt_int(a.operacoes),
                fmt_pct(a.operacoes_pct),
                a.designacao
            );
        }
    }
    if !report.entidades.is_empty() {
        println!("\n{}", pal.bold("Entidades com mais fundo aprovado"));
        for e in &report.entidades {
            println!(
                "{} {:>18} {:>5} op.  {}",
                e.nif,
                fmt_eur(e.fundo_aprovado),
                fmt_int(e.operacoes),
                e.nome
            );
        }
        let hidden = report.total_entidades - report.entidades.len() as u64;
        if hidden > 0 {
            println!(
                "{}",
                pal.dim(&format!(
                    "e mais {}. Usa --limit para ver mais.",
                    plural(hidden, "entidade", "entidades")
                ))
            );
        }
    }
    if !report.avisos_relacionados.is_empty() {
        let title = if prr {
            "Outros avisos do mesmo investimento"
        } else {
            "Outros avisos com a mesma designação"
        };
        println!("\n{}", pal.bold(title));
        println!("{}  Entidades em comum", aviso_colunas());
        for other in report.avisos_relacionados.iter().take(MAX_RELACIONADOS) {
            println!(
                "{}  {}",
                aviso_linha(&other.aviso),
                fmt_int(other.entidades_comuns)
            );
        }
        let hidden = report
            .avisos_relacionados
            .len()
            .saturating_sub(MAX_RELACIONADOS);
        if hidden > 0 {
            let more = plural(hidden as u64, "aviso", "avisos");
            println!("{}", pal.dim(&format!("e mais {more} em --json.")));
        }
    }
    println!(
        "\n{}",
        pal.dim("A fonte só inclui operações aprovadas. A nota mais baixa não é a nota de corte.")
    );
    if prr {
        println!("{}", pal.dim(DESIGNACAO_PRR));
    }
}

fn fmt_quota(v: f64) -> String {
    if v > 0.0 && v < 0.05 {
        "menos de 0,1%".into()
    } else {
        fmt_pct(v)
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

// =============================================================================
// Comparação lado-a-lado (2–4 NIFs) e empilhada (5–10 NIFs)
// =============================================================================

pub fn print_comparison(items: &[CompareEntityItem]) {
    let pal = Palette::stdout();
    print!("{}", format_comparison(items, &pal));
}

fn format_comparison(items: &[CompareEntityItem], pal: &Palette) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{}",
        pal.cyan_bold(&format!("Comparação de entidades ({} NIFs)", items.len()))
    );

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
             val_fn: &dyn Fn(&nifrs_core::query::EntityCompactSummary) -> f64,
             cnt_fn: Option<&dyn Fn(&nifrs_core::query::EntityCompactSummary) -> u64>| {
                let vals: Vec<Option<f64>> = items
                    .iter()
                    .map(|it| it.summary.as_ref().map(val_fn))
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
                    let cell = match it.summary.as_ref() {
                        Some(s) => {
                            let v = vals[i].unwrap_or(0.0);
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
            &|s| s.prr_beneficiario_final_eur,
            Some(&|s| s.prr_projetos_count),
        );
        push_money_row(
            &mut out,
            "PT2030 (Fundo aprov.)",
            &|s| s.pt2030_fundo_aprovado_eur,
            Some(&|s| s.pt2030_operacoes_count),
        );
        push_money_row(
            &mut out,
            "PT2020 (Quota est.)",
            &|s| s.pt2020_quota_estimada_eur,
            Some(&|s| s.pt2020_operacoes_count),
        );
        push_money_row(
            &mut out,
            "Fundos UE (EU FTS)",
            &|s| s.eu_fts_contratado_eur,
            Some(&|s| s.eu_fts_registos_count),
        );
        push_money_row(
            &mut out,
            "EU FTS (Consumido)",
            &|s| s.eu_fts_consumido_eur,
            None,
        );
        push_money_row(
            &mut out,
            "BASE (Adjudicatário)",
            &|s| s.base_hist_adjudicatario_eur,
            Some(&|s| s.base_hist_adjudicatario_count),
        );
        push_money_row(
            &mut out,
            "BASE (Adjudicante)",
            &|s| s.base_hist_adjudicante_eur,
            Some(&|s| s.base_hist_adjudicante_count),
        );
        push_money_row(
            &mut out,
            "BASE (Mod. Δ preço)",
            &|s| s.base_mod_delta_preco_eur,
            Some(&|s| s.base_mod_count),
        );
        push_money_row(
            &mut out,
            "BASE (Anúncios)",
            &|s| s.base_anuncios_preco_base_eur,
            Some(&|s| s.base_anuncios_count),
        );
        push_money_row(
            &mut out,
            "IGF (Recebido)",
            &|s| s.igf_recebido_eur,
            Some(&|s| s.igf_recebido_count),
        );
        push_money_row(
            &mut out,
            "Benefícios Fiscais AT",
            &|s| s.bf_total_eur,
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
                    fmt_eur(s.pt2020_quota_estimada_eur),
                    s.pt2020_operacoes_count,
                );
                if s.eu_fts_registos_count > 0 {
                    let _ = writeln!(
                        out,
                        "  Fundos UE (FTS):  {:>18} ({:>3}) | Consumido UE: {:>18}",
                        fmt_eur(s.eu_fts_contratado_eur),
                        s.eu_fts_registos_count,
                        fmt_eur(s.eu_fts_consumido_eur),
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
                    fmt_eur(s.base_anuncios_preco_base_eur),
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

#[cfg(test)]
mod tests {
    use super::*;
    use nifrs_core::nif::EntityKind;
    use nifrs_core::query::EntityCompactSummary;

    #[test]
    fn formats_pt_pt_numbers_and_normalizes_negative_zero() {
        assert_eq!(fmt_int(347_966), "347 966");
        assert_eq!(fmt_eur(1_261_654_000.0), "1 261 654 000,00 €");
        assert_eq!(fmt_eur(-0.001), "0,00 €");
        assert_eq!(fmt_eur_signed(125.5), "+125,50 €");
        assert_eq!(fmt_pct(74.9), "74,9%");
        assert_eq!(fmt_pct(-0.01), "0,0%");
        assert_eq!(fmt_pct_signed(-0.01), "0,0%");
        assert_eq!(fmt_pct_signed(12.34), "+12,3%");
        assert_eq!(fmt_compact_eur(1_261_654_000.0), "1,26 mil M€");
        assert_eq!(fmt_compact_eur(466_032_622.92), "466,0 M€");
        assert_eq!(fmt_compact_eur(74_500.0), "74,5 k€");
        assert_eq!(fmt_bar(50.0, 10), "█████░░░░░");
        assert_eq!(truncate("A \u{0093}B\u{0094}", 10), "A “B”");
        assert_eq!(truncate("abcdefgh", 5), "abcd…");
        assert_eq!(display_width(&truncate("abcdefgh", 5)), 5);
        // Acento decomposto (e + U+0301) mede 1 célula e não é partido a meio do grafema
        assert_eq!(display_width("e\u{0301}x"), 2);
        assert_eq!(truncate("e\u{0301}bcdef", 3), "e\u{0301}b…");
        assert_eq!(fmt_opt_eur(None), "s/ preço");
        assert_eq!(fmt_opt_eur(Some(0.0)), "0,00 €");
        assert_eq!(
            fmt_snapshot_ts(Some("2026-12-26T14:35:00Z")),
            "2026-12-26 14:35 UTC"
        );
        assert_eq!(
            fmt_snapshot_ts(Some("Não aplicável — T123")),
            "Não aplicável — T123"
        );
    }

    #[test]
    fn renders_side_by_side_comparison_without_ansi_when_plain() {
        let make = |nif: &str, nome: &str, base: f64| CompareEntityItem {
            nif: nif.into(),
            found: true,
            summary: Some(EntityCompactSummary {
                nif: nif.into(),
                kind: EntityKind::PessoaColetiva,
                nome_principal: nome.into(),
                sede: Some("Lisboa".into()),
                cae: Some("62010".into()),
                pme: Some(true),
                is_startup: false,
                is_consignacao_irs: false,
                lei: None,
                prr_projetos_count: 0,
                prr_beneficiario_final_eur: 0.0,
                pt2030_operacoes_count: 0,
                pt2030_fundo_aprovado_eur: 0.0,
                pt2020_operacoes_count: 0,
                pt2020_quota_estimada_eur: 0.0,
                eu_fts_registos_count: 0,
                eu_fts_contratado_eur: 0.0,
                eu_fts_consumido_eur: 0.0,
                base_hist_adjudicatario_count: 10,
                base_hist_adjudicatario_eur: base,
                base_hist_adjudicante_count: 0,
                base_hist_adjudicante_eur: 0.0,
                base_mod_count: 0,
                base_mod_delta_preco_eur: 0.0,
                base_anuncios_count: 0,
                base_anuncios_preco_base_eur: 0.0,
                igf_recebido_count: 0,
                igf_recebido_eur: 0.0,
                bf_registos_count: 0,
                bf_total_eur: 0.0,
            }),
        };
        let items = vec![
            make("500391670", "Empresa A", 1_500_000.0),
            make("504615947", "Empresa B", 2_500_000_000.0),
        ];
        let plain = format_comparison(&items, &Palette::plain());
        assert!(!plain.contains('\x1b'));
        assert!(plain.contains("INDICADOR"));
        assert!(plain.contains("GLEIF (LEI)"));
        assert!(plain.contains("EU FTS (Consumido)"));
        assert!(plain.contains("Empresa A"));
        assert!(plain.contains("Empresa B"));
        assert!(plain.contains("2 500 000 000,00 € (10)"));

        // 5 entidades usa o layout empilhado
        let five = vec![
            make("500391670", "A", 1.0),
            make("504615947", "B", 2.0),
            make("500051070", "C", 3.0),
            make("501373357", "D", 4.0),
            make("516010085", "E", 5.0),
        ];
        let stacked = format_comparison(&five, &Palette::plain());
        assert!(!stacked.contains("INDICADOR"));
        assert!(stacked.contains("PRR Benef. Final:"));
    }
}
