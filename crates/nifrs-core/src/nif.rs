use std::borrow::Cow;

use serde::{Deserialize, Serialize};

/// Classificação legal do NIF admitido no `nifrs` (apenas pessoas coletivas e entidades públicas).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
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

/// Classifica um NIF já extraído em 9 bytes ASCII válidos Mod 11.
fn classify_nif_bytes(bytes: &[u8; 9]) -> NifParseOutcome {
    if !is_valid_mod11_bytes(bytes) {
        return NifParseOutcome::InvalidOrNonPt;
    }
    let d0 = bytes[0];
    let d1 = bytes[1];
    let make_accepted = |kind: EntityKind| NifParseOutcome::Accepted {
        // Todos os bytes são garantidamente dígitos ASCII ('0'..='9')
        nif: String::from_utf8(bytes.to_vec()).unwrap(),
        kind,
    };

    match d0 {
        b'5' => make_accepted(EntityKind::PessoaColetiva),
        b'6' => make_accepted(EntityKind::AdministracaoPublica),
        b'7' => match d1 {
            // 71: não residentes coletivos; 72: fundos de investimento; 77/78/79: regimes coletivos especiais
            b'1' | b'2' | b'7' | b'8' | b'9' => make_accepted(EntityKind::EntidadeEspecialColetiva),
            // 70, 74, 75: heranças indivisas / empresários coletivos potencialmente ligados a singulares
            _ => NifParseOutcome::FilteredPersonal,
        },
        b'9' => match d1 {
            b'0' | b'1' | b'8' | b'9' => make_accepted(EntityKind::EntidadeColetivaOutros),
            _ => NifParseOutcome::InvalidOrNonPt,
        },
        // 1, 2, 3 (singulares), 45 (singulares não residentes), 8 (antigos ENI)
        b'1' | b'2' | b'3' | b'8' => NifParseOutcome::FilteredPersonal,
        b'4' if d1 == b'5' => NifParseOutcome::FilteredPersonal,
        _ => NifParseOutcome::InvalidOrNonPt,
    }
}

/// Verifica sem alocações se 9 dígitos ASCII formam um NIF português pessoal/singular (excluído por RGPD).
fn is_personal_nif_bytes(bytes: &[u8; 9]) -> bool {
    let personal_prefix = match bytes[0] {
        b'1' | b'2' | b'3' | b'8' => true,
        b'4' => bytes[1] == b'5',
        b'7' => !matches!(bytes[1], b'1' | b'2' | b'7' | b'8' | b'9'),
        _ => false,
    };
    personal_prefix && is_valid_mod11_bytes(bytes)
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

    // Beneficiários estrangeiros IGF começam por 'E'; códigos anonimizados MAR2020 por letras (ex. "AB0000776").
    // Fazemos validação de letras e extração dos 9 dígitos em buffer de stack numa única passagem (0 alocações para rejeições).
    let mut digits = [0u8; 9];
    let mut count = 0usize;
    for ch in without_pt.chars() {
        if ch.is_ascii_digit() {
            if count == 9 {
                return NifParseOutcome::InvalidOrNonPt;
            }
            digits[count] = ch as u8;
            count += 1;
        } else if ch.is_alphabetic() {
            return NifParseOutcome::InvalidOrNonPt;
        }
    }
    if count != 9 {
        return NifParseOutcome::InvalidOrNonPt;
    }

    classify_nif_bytes(&digits)
}

fn is_valid_mod11_bytes(bytes: &[u8; 9]) -> bool {
    let mut sum: u32 = 0;
    for (i, &b) in bytes[..8].iter().enumerate() {
        if !b.is_ascii_digit() {
            return false;
        }
        sum += (b - b'0') as u32 * (9 - i as u32);
    }
    if !bytes[8].is_ascii_digit() {
        return false;
    }
    let rem = sum % 11;
    let expected = if rem < 2 { 0 } else { 11 - rem };
    let actual = (bytes[8] - b'0') as u32;
    expected == actual
}

/// Valida o dígito de controlo oficial de um NIF português de 9 dígitos (módulo 11).
pub fn is_valid_mod11(digits: &str) -> bool {
    let Ok(bytes): Result<&[u8; 9], _> = digits.as_bytes().try_into() else {
        return false;
    };
    is_valid_mod11_bytes(bytes)
}

#[inline]
fn map_cp1252_control_char(ch: char) -> Option<char> {
    match ch as u32 {
        0x80 => Some('€'),
        0x82 => Some('‚'),
        0x83 => Some('ƒ'),
        0x84 => Some('„'),
        0x85 => Some('…'),
        0x86 => Some('†'),
        0x87 => Some('‡'),
        0x88 => Some('ˆ'),
        0x89 => Some('‰'),
        0x8A => Some('Š'),
        0x8B => Some('‹'),
        0x8C => Some('Œ'),
        0x8E => Some('Ž'),
        0x91 => Some('‘'),
        0x92 => Some('’'),
        0x93 => Some('“'),
        0x94 => Some('”'),
        0x95 => Some('•'),
        0x96 => Some('–'),
        0x97 => Some('—'),
        0x98 => Some('˜'),
        0x99 => Some('™'),
        0x9A => Some('š'),
        0x9B => Some('›'),
        0x9C => Some('œ'),
        0x9E => Some('ž'),
        0x9F => Some('Ÿ'),
        u if (u < 0x20 && !matches!(ch, '\n' | '\r' | '\t')) || (0x7F..=0x9F).contains(&u) => None,
        _ => Some(ch),
    }
}

#[inline]
fn has_cp1252_control_chars(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if (b < 0x20 && !matches!(b, b'\n' | b'\r' | b'\t')) || b == 0x7F {
            return true;
        }
        if b == 0xC2 && i + 1 < bytes.len() && (0x80..=0x9F).contains(&bytes[i + 1]) {
            return true;
        }
        i += 1;
    }
    false
}

/// Limpa espaços extra e prefixos numéricos de lotes do Portal BASE (ex.: `"1 - MEO - ..."` -> `"MEO - ..."`).
/// Descodifica também entidades HTML e acentos corrompidos na origem.
pub fn clean_entity_name(raw: &str) -> String {
    let raw = crate::texto::repair_text(raw);
    let mut collapsed = String::with_capacity(raw.len());
    let mut pending_space = false;

    for ch in raw.chars() {
        let Some(mapped) = map_cp1252_control_char(ch) else {
            continue;
        };
        if mapped == '\u{00A0}' || mapped.is_whitespace() {
            if !collapsed.is_empty() {
                pending_space = true;
            }
        } else {
            if pending_space {
                collapsed.push(' ');
                pending_space = false;
            }
            collapsed.push(mapped);
        }
    }

    // Remove prefixos numéricos de lote tipo "1 - " ou encadeados "1 - 2 - " (idempotente)
    let mut s = collapsed.as_str();
    while let Some(pos) = s.find(" - ") {
        let prefix = &s[..pos];
        if !prefix.is_empty() && prefix.len() <= 3 && prefix.bytes().all(|b| b.is_ascii_digit()) {
            let rest = s[pos + 3..].trim();
            if !rest.is_empty() {
                s = rest;
                continue;
            }
        }
        break;
    }
    if s.len() != collapsed.len() {
        return s.to_string();
    }

    collapsed
}

/// Normaliza texto em português para comparações insensíveis a maiúsculas e acentos (`"Évora"` -> `"evora"`).
pub fn fold_pt_text(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_lowercase();
    }
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii() {
            out.push(c.to_ascii_lowercase());
        } else {
            match c {
                'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => {
                    out.push('a')
                }
                'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => out.push('e'),
                'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => out.push('i'),
                'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => {
                    out.push('o')
                }
                'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => out.push('u'),
                'ç' | 'Ç' => out.push('c'),
                'ñ' | 'Ñ' => out.push('n'),
                other => {
                    for lc in other.to_lowercase() {
                        match lc {
                            'á' | 'à' | 'â' | 'ã' | 'ä' => out.push('a'),
                            'é' | 'è' | 'ê' | 'ë' => out.push('e'),
                            'í' | 'ì' | 'î' | 'ï' => out.push('i'),
                            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => out.push('o'),
                            'ú' | 'ù' | 'û' | 'ü' => out.push('u'),
                            'ç' => out.push('c'),
                            'ñ' => out.push('n'),
                            x => out.push(x),
                        }
                    }
                }
            }
        }
    }
    out
}

/// Versão sem cópia (`Cow`) de [`sanitize_cp1252_control_chars`] para caminhos quentes de leitura/renderização.
pub fn sanitize_cp1252_cow(raw: &str) -> Cow<'_, str> {
    if !has_cp1252_control_chars(raw) {
        return Cow::Borrowed(raw);
    }
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if let Some(mapped) = map_cp1252_control_char(ch) {
            out.push(mapped);
        }
    }
    Cow::Owned(out)
}

/// Repara caracteres de controlo C1 oriundos de bytes Windows-1252 decodificados como Latin-1
/// (ex.: `\u{0093}`/`\u{0094}` → aspas curvas `“`/`”`, `\u{0096}` → travessão `–`, frequentes no Portal BASE)
/// e remove outros caracteres de controlo invisíveis (preservando `\n`, `\r` e `\t`).
pub fn sanitize_cp1252_control_chars(raw: &str) -> String {
    sanitize_cp1252_cow(raw).into_owned()
}

/// Versão opcional de [`sanitize_cp1252_control_chars`] para campos de texto vindos do SQLite
/// (reutiliza a `String` sem realocar no caso comum em que não há caracteres de controlo).
pub fn sanitize_opt_text(opt: Option<String>) -> Option<String> {
    opt.map(|s| {
        if !has_cp1252_control_chars(&s) {
            s
        } else {
            sanitize_cp1252_control_chars(&s)
        }
    })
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
pub fn redact_personal_nifs_cow(raw: &str) -> Cow<'_, str> {
    let bytes = raw.as_bytes();
    let mut out: Option<String> = None;
    let mut last_copied = 0usize;
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let prev_is_digit = i > 0 && bytes[i - 1].is_ascii_digit();
            if !prev_is_digit && let Some(end_idx) = match_personal_nif_span(bytes, i) {
                let buf = out.get_or_insert_with(|| String::with_capacity(raw.len()));
                buf.push_str(&raw[last_copied..i]);
                buf.push_str("[NIF-RGPD]");
                i = end_idx;
                last_copied = i;
                continue;
            }
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
        } else {
            i += 1;
        }
    }

    match out {
        Some(mut buf) => {
            buf.push_str(&raw[last_copied..]);
            Cow::Owned(buf)
        }
        None => Cow::Borrowed(raw),
    }
}

pub fn redact_personal_nifs_in_text(raw: &str) -> String {
    redact_personal_nifs_cow(raw).into_owned()
}

/// Se a partir de `start` existir uma sequência de exatamente 9 dígitos (contíguos ou separados por
/// um único `' '`, `'-'`, `'.'`, espaço inseparável `U+00A0`, espaços finos Unicode ou travessões)
/// não seguida por outro dígito, e esses 9 dígitos formarem um NIF pessoal português válido (Mod 11),
/// devolve o índice byte imediatamente após o 9.º dígito.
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
        } else if count > 0 && !last_was_sep {
            if matches!(b, b' ' | b'-' | b'.') {
                last_was_sep = true;
                j += 1;
            } else if b == 0xC2 && j + 1 < bytes.len() && bytes[j + 1] == 0xA0 {
                // U+00A0 (non-breaking space) em UTF-8
                last_was_sep = true;
                j += 2;
            } else if b == 0xE2
                && j + 2 < bytes.len()
                && bytes[j + 1] == 0x80
                && matches!(bytes[j + 2], 0x80..=0x8A | 0x90..=0x94 | 0xAF)
            {
                // Espaços Unicode finos (U+2000..=U+200A, U+202F) e hífens/travessões (U+2010..=U+2014)
                last_was_sep = true;
                j += 3;
            } else {
                break;
            }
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
    if is_personal_nif_bytes(&digits) {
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
        // Separadores Unicode (NBSP U+00A0, espaço fino U+202F e travessão U+2013) também são redigidos
        assert_eq!(
            redact_personal_nifs_in_text("215\u{00A0}123\u{00A0}140 / 215\u{2013}123\u{2013}140"),
            "[NIF-RGPD] / [NIF-RGPD]"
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
        // Prefixos numéricos encadeados são removidos de forma idempotente numa só chamada
        let chained = clean_entity_name("1 - 2 - Empresa");
        assert_eq!(chained, "Empresa");
        assert_eq!(clean_entity_name(&chained), "Empresa");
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
