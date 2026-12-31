mod analytics;
mod avisos;
mod batch;
mod comparison;
mod market;
mod operacao;
mod profile;
mod rankings;
mod status;

use std::env;
use std::io::IsTerminal;

use nifrs_core::nif::sanitize_cp1252_control_chars;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub use analytics::print_analytics_report;
pub use avisos::{print_aviso, print_aviso_ausente, print_avisos, print_plano};
pub use batch::{format_batch_csv, print_batch_table};
pub use comparison::print_comparison;
pub use market::print_market;
pub use operacao::print_operacao;
pub use profile::{print_profile, print_search_hits, print_vies_result};
pub use rankings::{
    print_ranking, print_region_list, print_region_summary, print_sector_list, print_sector_summary,
};
pub use status::print_status;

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

/// Montantes de financiamento desconhecidos não são preços em falta.
pub fn fmt_amount(value: Option<f64>) -> String {
    value.map(fmt_eur).unwrap_or_else(|| "—".to_owned())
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

#[cfg(test)]
mod tests;
