//! Formatação pt-PT dos dossiês em Markdown e HTML.

pub(super) fn format_gleif_address(g: &crate::query::GleifInfo) -> Option<String> {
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

pub(super) fn format_snapshot_ts(raw: Option<&str>) -> String {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return "—".to_string();
    };
    if s.len() >= 16 && s.is_char_boundary(10) && s.is_char_boundary(16) && s.as_bytes()[10] == b'T'
    {
        format!("{} {} UTC", &s[..10], &s[11..16])
    } else {
        s.to_string()
    }
}

pub(super) fn format_year_range(years: &[i64]) -> String {
    if years.is_empty() {
        return "-".to_string();
    }
    let mut sorted: Vec<i64> = years.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut ranges = Vec::new();
    let mut start = sorted[0];
    let mut prev = sorted[0];
    for &y in &sorted[1..] {
        if y == prev + 1 {
            prev = y;
        } else {
            ranges.push(if start == prev {
                start.to_string()
            } else {
                format!("{start}–{prev}")
            });
            start = y;
            prev = y;
        }
    }
    ranges.push(if start == prev {
        start.to_string()
    } else {
        format!("{start}–{prev}")
    });
    ranges.join(", ")
}

pub(super) fn fmt_int(n: u64) -> String {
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

pub(super) fn fmt_dec1(v: f64) -> String {
    if !v.is_finite() {
        return "—".to_string();
    }
    let norm = if v.abs() < 0.05 { 0.0 } else { v };
    format!("{norm:.1}").replace('.', ",")
}

pub(super) fn fmt_pct(v: f64) -> String {
    if !v.is_finite() {
        return "—".to_string();
    }
    format!("{}%", fmt_dec1(v))
}

pub(super) fn fmt_quota(percentage: Option<f64>) -> String {
    match percentage.filter(|v| v.is_finite()) {
        Some(v) => {
            let percent = format!("{v:.4}");
            format!(
                "{}%",
                percent
                    .trim_end_matches('0')
                    .trim_end_matches('.')
                    .replace('.', ",")
            )
        }
        None => "—".to_owned(),
    }
}

pub(super) fn fmt_montante(value: Option<f64>) -> String {
    value.map(fmt_eur).unwrap_or_else(|| "—".to_owned())
}

pub(super) fn fmt_pct_signed(v: f64) -> String {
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

pub(super) fn fmt_eur(v: f64) -> String {
    if !v.is_finite() {
        return "—".to_string();
    }
    let norm = if v.abs() < 0.005 { 0.0 } else { v };
    let sign = if norm < 0.0 { "-" } else { "" };
    let abs = norm.abs();
    let whole = abs.trunc() as u64;
    let cents = ((abs - abs.trunc()) * 100.0).round() as u64;
    let (whole, cents) = if cents == 100 {
        (whole + 1, 0)
    } else {
        (whole, cents)
    };
    format!("{sign}{},{cents:02} €", fmt_int(whole))
}

pub(super) fn fmt_eur_signed(v: f64) -> String {
    if !v.is_finite() {
        return "—".to_string();
    }
    if v > 0.005 {
        format!("+{}", fmt_eur(v))
    } else {
        fmt_eur(v)
    }
}

pub(super) fn fmt_compact_eur(v: f64) -> String {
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

pub(super) fn fmt_compact_eur_signed(v: f64) -> String {
    if v > 0.005 {
        format!("+{}", fmt_compact_eur(v))
    } else {
        fmt_compact_eur(v)
    }
}
