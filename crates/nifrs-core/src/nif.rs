use serde::{Deserialize, Serialize};

/// Classificação legal do NIF admitido no `nifrs` (apenas pessoas coletivas e entidades públicas).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    /// Prefixo 5: Pessoa coletiva (empresas, associações, fundações, cooperativas).
    PessoaColetiva,
    /// Prefixo 6: Administração Pública (Estado, municípios, institutos públicos, universidades).
    AdministracaoPublica,
    /// Prefixos 71, 72, 77, 78, 79: Fundos de investimento, coletivos não residentes e regimes especiais coletivos.
    EntidadeEspecialColetiva,
    /// Prefixos 90, 91, 98, 99: Condomínios, sociedades irregulares, sociedades civis, não residentes coletivos.
    EntidadeColetivaOutros,
}

impl EntityKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::PessoaColetiva => "pessoa_coletiva",
            Self::AdministracaoPublica => "administracao_publica",
            Self::EntidadeEspecialColetiva => "entidade_especial_coletiva",
            Self::EntidadeColetivaOutros => "entidade_coletiva_outros",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "administracao_publica" => Self::AdministracaoPublica,
            "entidade_especial_coletiva" => Self::EntidadeEspecialColetiva,
            "entidade_coletiva_outros" => Self::EntidadeColetivaOutros,
            _ => Self::PessoaColetiva,
        }
    }

    pub fn label_pt(&self) -> &'static str {
        match self {
            Self::PessoaColetiva => "Pessoa Coletiva",
            Self::AdministracaoPublica => "Administração Pública",
            Self::EntidadeEspecialColetiva => "Entidade Especial Coletiva",
            Self::EntidadeColetivaOutros => "Outra Entidade Coletiva",
        }
    }
}

/// Resultado da classificação de um NIF bruto proveniente de um dataset oficial.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NifParseOutcome {
    /// NIF português válido de pessoa coletiva ou entidade pública.
    Accepted { nif: String, kind: EntityKind },
    /// NIF de pessoa singular (1, 2, 3, 45, 8) ou herança indivisa (70, 74, 75) — excluído por RGPD.
    FilteredPersonal,
    /// Valor vazio, estrangeiro (`E...`), anonimizado (`RGPD`, 8 dígitos, `AB...`), ou dígito de controlo inválido.
    InvalidOrNonPt,
}

/// Normaliza, valida o dígito de controlo (Mod 11) e aplica o filtro RGPD de pessoas coletivas/públicas.
pub fn parse_collective_nif(raw: &str) -> NifParseOutcome {
    let trimmed = raw
        .trim_matches(|c: char| c.is_whitespace() || c == '\u{00A0}')
        .trim();

    if trimmed.is_empty() || trimmed == "-" {
        return NifParseOutcome::InvalidOrNonPt;
    }

    // Remove prefixo opcional "PT" (ex.: "PT501234567" ou "PT 501 234 567")
    let without_pt = trimmed
        .strip_prefix("PT")
        .or_else(|| trimmed.strip_prefix("pt"))
        .unwrap_or(trimmed);

    // Beneficiários estrangeiros IGF começam por 'E'; códigos anonimizados MAR2020 por letras (ex. "AB0000776")
    if without_pt.chars().any(|c| c.is_alphabetic()) {
        return NifParseOutcome::InvalidOrNonPt;
    }

    // Extrai apenas dígitos (remove espaços internos ou separadores ocasionais)
    let digits: String = without_pt.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() != 9 {
        return NifParseOutcome::InvalidOrNonPt;
    }

    if !is_valid_mod11(&digits) {
        return NifParseOutcome::InvalidOrNonPt;
    }

    let bytes = digits.as_bytes();
    let d0 = bytes[0];
    let prefix2 = &digits[0..2];

    match d0 {
        b'5' => NifParseOutcome::Accepted {
            nif: digits,
            kind: EntityKind::PessoaColetiva,
        },
        b'6' => NifParseOutcome::Accepted {
            nif: digits,
            kind: EntityKind::AdministracaoPublica,
        },
        b'7' => match prefix2 {
            // 71: não residentes coletivos; 72: fundos de investimento; 77/78/79: regimes coletivos especiais
            "71" | "72" | "77" | "78" | "79" => NifParseOutcome::Accepted {
                nif: digits,
                kind: EntityKind::EntidadeEspecialColetiva,
            },
            // 70, 74, 75: heranças indivisas / empresários coletivos potencialmente ligados a singulares
            _ => NifParseOutcome::FilteredPersonal,
        },
        b'9' => match prefix2 {
            "90" | "91" | "98" | "99" => NifParseOutcome::Accepted {
                nif: digits,
                kind: EntityKind::EntidadeColetivaOutros,
            },
            _ => NifParseOutcome::InvalidOrNonPt,
        },
        // 1, 2, 3 (singulares), 45 (singulares não residentes), 8 (antigos ENI)
        b'1' | b'2' | b'3' | b'8' => NifParseOutcome::FilteredPersonal,
        b'4' if prefix2 == "45" => NifParseOutcome::FilteredPersonal,
        _ => NifParseOutcome::InvalidOrNonPt,
    }
}

/// Valida o dígito de controlo oficial de um NIF português de 9 dígitos (módulo 11).
pub fn is_valid_mod11(digits: &str) -> bool {
    if digits.len() != 9 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let bytes = digits.as_bytes();
    let mut sum: u32 = 0;
    for (i, &b) in bytes[..8].iter().enumerate() {
        let digit = (b - b'0') as u32;
        sum += digit * (9 - i as u32);
    }
    let rem = sum % 11;
    let expected = if rem < 2 { 0 } else { 11 - rem };
    let actual = (bytes[8] - b'0') as u32;
    expected == actual
}

/// Limpa espaços extra e prefixos numéricos de lotes do Portal BASE (ex.: `"1 - MEO - ..."` -> `"MEO - ..."`).
pub fn clean_entity_name(raw: &str) -> String {
    let cleaned = sanitize_cp1252_control_chars(raw);
    let collapsed: String = cleaned
        .replace('\u{00A0}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    // Remove prefixo tipo "1 - " ou "12 - " que surge em múltiplos adjudicatários do BASE
    if let Some(pos) = collapsed.find(" - ") {
        let prefix = &collapsed[..pos];
        if !prefix.is_empty() && prefix.len() <= 3 && prefix.bytes().all(|b| b.is_ascii_digit()) {
            let rest = collapsed[pos + 3..].trim();
            if !rest.is_empty() {
                return rest.to_string();
            }
        }
    }

    collapsed
}

/// Normaliza texto em português para comparações insensíveis a maiúsculas e acentos (`"Évora"` -> `"evora"`).
pub fn fold_pt_text(s: &str) -> String {
    s.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            other => other,
        })
        .collect()
}

/// Repara caracteres de controlo C1 oriundos de bytes Windows-1252 decodificados como Latin-1
/// (ex.: `\u{0093}`/`\u{0094}` → aspas curvas `“`/`”`, `\u{0096}` → travessão `–`, frequentes no Portal BASE)
/// e remove outros caracteres de controlo invisíveis (preservando `\n`, `\r` e `\t`).
pub fn sanitize_cp1252_control_chars(raw: &str) -> String {
    if !raw.chars().any(|c| {
        let u = c as u32;
        (u < 0x20 && !matches!(c, '\n' | '\r' | '\t')) || (0x7F..=0x9F).contains(&u)
    }) {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch as u32 {
            0x80 => out.push('€'),
            0x82 => out.push('‚'),
            0x83 => out.push('ƒ'),
            0x84 => out.push('„'),
            0x85 => out.push('…'),
            0x86 => out.push('†'),
            0x87 => out.push('‡'),
            0x88 => out.push('ˆ'),
            0x89 => out.push('‰'),
            0x8A => out.push('Š'),
            0x8B => out.push('‹'),
            0x8C => out.push('Œ'),
            0x8E => out.push('Ž'),
            0x91 => out.push('‘'),
            0x92 => out.push('’'),
            0x93 => out.push('“'),
            0x94 => out.push('”'),
            0x95 => out.push('•'),
            0x96 => out.push('–'),
            0x97 => out.push('—'),
            0x98 => out.push('˜'),
            0x99 => out.push('™'),
            0x9A => out.push('š'),
            0x9B => out.push('›'),
            0x9C => out.push('œ'),
            0x9E => out.push('ž'),
            0x9F => out.push('Ÿ'),
            u if (u < 0x20 && !matches!(ch, '\n' | '\r' | '\t')) || (0x7F..=0x9F).contains(&u) => {}
            _ => out.push(ch),
        }
    }
    out
}

/// Versão opcional de [`sanitize_cp1252_control_chars`] para campos de texto vindos do SQLite.
pub fn sanitize_opt_text(opt: Option<String>) -> Option<String> {
    opt.map(|s| sanitize_cp1252_control_chars(&s))
}

/// Faz parse de valores monetários portugueses em texto (ex.: `"12.825,00"`, `"7 020,62 €"`, `"15630.3"`).
pub fn parse_pt_number(raw: &str) -> Option<f64> {
    let s = raw.replace(['€', '\u{00A0}', ' '], "").trim().to_string();
    if s.is_empty() || s == "-" {
        return None;
    }

    // Se tiver vírgula, assume formato europeu (ponto = milhares, vírgula = decimal)
    let normalized = if s.contains(',') {
        s.replace('.', "").replace(',', ".")
    } else {
        s
    };

    normalized.parse::<f64>().ok()
}

/// Limpa uma string de cabeçalho de Excel/ODS (remove NBSP e espaços extra).
pub fn normalize_header(raw: &str) -> String {
    raw.replace('\u{00A0}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Remove eventuais NIFs de pessoas singulares (9 dígitos válidos Mod 11 de prefixo singular/ENI)
/// que surjam incidentalmente em campos de texto livre (ex.: justificações, designações ou anúncios),
/// incluindo formatos com separadores (`215 123 140`, `215-123-140`, `215.123.140`).
///
/// Mantém intactos NIFs de pessoas coletivas/entidades públicas e números que não sejam
/// NIFs pessoais válidos (ex.: datas, códigos de procedimento ou números com 10+ dígitos).
pub fn redact_personal_nifs_in_text(raw: &str) -> String {
    if !raw.bytes().any(|b| b.is_ascii_digit()) {
        return raw.to_string();
    }
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let prev_is_digit = i > 0 && bytes[i - 1].is_ascii_digit();
            if !prev_is_digit && let Some(end_idx) = match_personal_nif_span(bytes, i) {
                out.push_str("[NIF-RGPD]");
                i = end_idx;
                continue;
            }
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            out.push_str(&raw[start..i]);
        } else {
            let ch = raw[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Se a partir de `start` existir uma sequência de exatamente 9 dígitos (contíguos ou separados por
/// um único `' '`, `'-'` ou `'.'`) não seguida por outro dígito, e esses 9 dígitos formarem um NIF
/// pessoal português válido (Mod 11), devolve o índice byte imediatamente após o 9.º dígito.
fn match_personal_nif_span(bytes: &[u8], start: usize) -> Option<usize> {
    let mut digits = [0u8; 9];
    let mut count = 0usize;
    let mut j = start;
    let mut last_was_sep = false;

    while j < bytes.len() && count < 9 {
        let b = bytes[j];
        if b.is_ascii_digit() {
            digits[count] = b;
            count += 1;
            last_was_sep = false;
            j += 1;
        } else if count > 0 && !last_was_sep && matches!(b, b' ' | b'-' | b'.') {
            last_was_sep = true;
            j += 1;
        } else {
            break;
        }
    }

    if count != 9 {
        return None;
    }
    if j < bytes.len() && bytes[j].is_ascii_digit() {
        return None;
    }
    let candidate = std::str::from_utf8(&digits).ok()?;
    if parse_collective_nif(candidate) == NifParseOutcome::FilteredPersonal {
        Some(j)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_collective_and_public_nifs() {
        // 501373357 = IAPMEI (Pessoa Coletiva / IP)
        assert_eq!(
            parse_collective_nif("501373357"),
            NifParseOutcome::Accepted {
                nif: "501373357".into(),
                kind: EntityKind::PessoaColetiva,
            }
        );
        // Com prefixo PT e espaços à direita (como no PT2020)
        assert_eq!(
            parse_collective_nif("PT 512058407                                         "),
            NifParseOutcome::Accepted {
                nif: "512058407".into(),
                kind: EntityKind::PessoaColetiva,
            }
        );
        // Administração Pública (prefixo 6)
        assert_eq!(
            parse_collective_nif("600052737"),
            NifParseOutcome::Accepted {
                nif: "600052737".into(),
                kind: EntityKind::AdministracaoPublica,
            }
        );
        // Outras coletivas (prefixo 90)
        assert_eq!(
            parse_collective_nif("902232657"),
            NifParseOutcome::Accepted {
                nif: "902232657".into(),
                kind: EntityKind::EntidadeColetivaOutros,
            }
        );
    }

    #[test]
    fn filters_personal_nifs_for_rgpd() {
        // NIF singular real (prefixo 2) encontrado em doacoes_2025.ods
        assert_eq!(
            parse_collective_nif("215123140"),
            NifParseOutcome::FilteredPersonal
        );
    }

    #[test]
    fn redacts_incidental_personal_nifs_in_free_text_only() {
        assert_eq!(
            redact_personal_nifs_in_text("Ajuste direto NIF 215123140 vs coletivo 509257585"),
            "Ajuste direto NIF [NIF-RGPD] vs coletivo 509257585"
        );
        // Formatos com separadores (espaços, hífen, ponto) também são mascarados
        assert_eq!(
            redact_personal_nifs_in_text(
                "NIF 215 123 140 / 215-123-140 / 215.123.140 / 509 257 585"
            ),
            "NIF [NIF-RGPD] / [NIF-RGPD] / [NIF-RGPD] / 509 257 585"
        );
        assert_eq!(
            redact_personal_nifs_in_text("Lote 12 NIF 215 123 140 em 2026-04-17"),
            "Lote 12 NIF [NIF-RGPD] em 2026-04-17"
        );
        // Número de 10 dígitos ou 9 dígitos com checksum inválido não é alterado
        assert_eq!(
            redact_personal_nifs_in_text("Ref 2151231401 e código 215123141"),
            "Ref 2151231401 e código 215123141"
        );
    }

    #[test]
    fn rejects_invalid_foreign_and_anonymized_ids() {
        assert_eq!(
            parse_collective_nif("85653004"),
            NifParseOutcome::InvalidOrNonPt
        );
        assert_eq!(
            parse_collective_nif("AB0000776"),
            NifParseOutcome::InvalidOrNonPt
        );
        assert_eq!(
            parse_collective_nif("E501373357"),
            NifParseOutcome::InvalidOrNonPt
        );
        assert_eq!(
            parse_collective_nif("501373358"),
            NifParseOutcome::InvalidOrNonPt
        );
        assert_eq!(parse_collective_nif("-"), NifParseOutcome::InvalidOrNonPt);
    }

    #[test]
    fn cleans_base_lot_prefix_from_names() {
        assert_eq!(
            clean_entity_name("1 - MEO - SERVIÇOS DE COMUNICAÇÕES E MULTIMÉDIA, S.A."),
            "MEO - SERVIÇOS DE COMUNICAÇÕES E MULTIMÉDIA, S.A."
        );
        assert_eq!(
            clean_entity_name("  FUNDAÇÃO   GASPAR FRUTUOSO, FP "),
            "FUNDAÇÃO GASPAR FRUTUOSO, FP"
        );
    }

    #[test]
    fn parses_portuguese_and_iso_numbers() {
        assert_eq!(parse_pt_number("12.825,00"), Some(12825.0));
        assert_eq!(parse_pt_number("7 020,62 €"), Some(7020.62));
        assert_eq!(parse_pt_number("15630.3"), Some(15630.3));
        assert_eq!(parse_pt_number("-"), None);
    }

    #[test]
    fn sanitizes_cp1252_c1_control_chars_from_base_text() {
        let raw = "Empreitada - \u{0093}Reabilitação\u{0094} \u{0096} Lisboa\u{0085}";
        assert_eq!(
            sanitize_cp1252_control_chars(raw),
            "Empreitada - “Reabilitação” – Lisboa…"
        );
        assert_eq!(fold_pt_text("Évora / São João"), "evora / sao joao");
    }
}
