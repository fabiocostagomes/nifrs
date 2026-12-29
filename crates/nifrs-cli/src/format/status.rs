use nifrs_core::query::StatusReport;

use super::{Palette, char_len, clean, fmt_int, fmt_mb, fmt_snapshot_ts, pad_left, pad_right};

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
