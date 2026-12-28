//! Reparação conservadora de textos das fontes oficiais.
use std::borrow::Cow;

use crate::nif::fold_pt_text;

/// Descodifica entidades HTML e acentos UTF-8 lidos como Windows-1252.
/// Só altera sequências inequívocas. O restante texto mantém-se igual.
pub(crate) fn repair_text(raw: &str) -> Cow<'_, str> {
    let mut text = Cow::Borrowed(raw);
    // Algumas fontes codificam o mesmo texto mais do que uma vez.
    for _ in 0..3 {
        let Some(next) = decode_html(&text) else {
            break;
        };
        text = Cow::Owned(next);
    }
    for _ in 0..3 {
        let Some(next) = decode_mojibake(&text) else {
            break;
        };
        text = Cow::Owned(next);
    }
    text
}

fn decode_html(s: &str) -> Option<String> {
    let mut rest = s;
    let mut out = String::new();
    let mut changed = false;
    while let Some(start) = rest.find('&') {
        let tail = &rest[start + 1..];
        let decoded = tail
            .bytes()
            .take(10)
            .position(|b| b == b';')
            .and_then(|end| Some((html_entity(&tail[..end])?, end)));
        if let Some((ch, end)) = decoded {
            out.push_str(&rest[..start]);
            out.push(ch);
            rest = &tail[end + 1..];
            changed = true;
        } else {
            out.push_str(&rest[..=start]);
            rest = tail;
        }
    }
    changed.then(|| out + rest)
}

fn html_entity(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        return match code {
            // Marca de lista do tipo de letra Symbol. Os restantes símbolos
            // de uso privado não têm um equivalente seguro.
            0xF0B7 => Some('•'),
            0 | 0xE000..=0xF8FF => None,
            _ => char::from_u32(code),
        };
    }
    Some(match name.to_ascii_lowercase().as_str() {
        "amp" => '&',
        "quot" => '"',
        "apos" => '\'',
        "lt" => '<',
        "gt" => '>',
        "nbsp" => ' ',
        _ => return None,
    })
}

fn decode_mojibake(s: &str) -> Option<String> {
    if !s.contains(['Ã', 'Â', 'â']) {
        return None;
    }
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut changed = false;
    let mut i = 0;
    while i < chars.len() {
        if let Some((ch, used)) = mojibake_char(&chars, i) {
            out.push(ch);
            i += used;
            changed = true;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    changed.then_some(out)
}

fn mojibake_char(chars: &[char], i: usize) -> Option<(char, usize)> {
    let next = *chars.get(i + 1)?;
    let after = chars.get(i + 2).copied();
    let bytes = match chars[i] {
        'Â' => vec![0xC2, cp1252_continuation_byte(next)?],
        'Ã' => {
            let letter_after = after.is_some_and(char::is_alphabetic);
            let safe = match next {
                // Pontuação normal depois de «SÃ» ou «MAMÃ».
                '’' | '–' | '—' | '…' | '™' => false,
                '‘' | '“' | '”' | '•' | '‹' | '›' | '«' | '»' => letter_after,
                '\u{00A0}' => i == 0 || !chars[i - 1].is_alphabetic(),
                _ => true,
            };
            if !safe {
                return None;
            }
            vec![0xC3, cp1252_continuation_byte(next)?]
        }
        'â' if matches!(next, '€' | '‚' | '„') => vec![
            0xE2,
            cp1252_continuation_byte(next)?,
            cp1252_continuation_byte(after?)?,
        ],
        _ => return None,
    };
    let decoded = std::str::from_utf8(&bytes).ok()?.chars().next()?;
    Some((decoded, bytes.len()))
}

/// Mapeia caracteres Unicode cuja codificação em Windows-1252 corresponde a um byte de continuação UTF-8 (`0x80..=0xBF`).
fn cp1252_continuation_byte(ch: char) -> Option<u8> {
    match ch {
        '\u{20AC}' => Some(0x80),
        '\u{201A}' => Some(0x82),
        '\u{0192}' => Some(0x83),
        '\u{201E}' => Some(0x84),
        '\u{2026}' => Some(0x85),
        '\u{2020}' => Some(0x86),
        '\u{2021}' => Some(0x87),
        '\u{02C6}' => Some(0x88),
        '\u{2030}' => Some(0x89),
        '\u{0160}' => Some(0x8A),
        '\u{2039}' => Some(0x8B),
        '\u{0152}' => Some(0x8C),
        '\u{017D}' => Some(0x8E),
        '\u{2018}' => Some(0x91),
        '\u{2019}' => Some(0x92),
        '\u{201C}' => Some(0x93),
        '\u{201D}' => Some(0x94),
        '\u{2022}' => Some(0x95),
        '\u{2013}' => Some(0x96),
        '\u{2014}' => Some(0x97),
        '\u{02DC}' => Some(0x98),
        '\u{2122}' => Some(0x99),
        '\u{0161}' => Some(0x9A),
        '\u{203A}' => Some(0x9B),
        '\u{0153}' => Some(0x9C),
        '\u{017E}' => Some(0x9E),
        '\u{0178}' => Some(0x9F),
        '\u{0080}'..='\u{00BF}' => Some(ch as u8),
        _ => None,
    }
}

/// Palavras sem acentos, maiúsculas nem pontuação, separadas por um espaço.
pub(crate) fn words(s: &str) -> String {
    fold_pt_text(s)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, PartialEq, Eq)]
enum Cut {
    Start,
    End,
}

// «S.A.» e «S.P. R.L.» ficam separadas por letras em `words`.
const LEGAL_FORMS: &[&str] = &[
    "a",
    "crl",
    "l",
    "lda",
    "limitada",
    "p",
    "r",
    "rl",
    "s",
    "sa",
    "sociedade",
    "sociedades",
    "sp",
    "sucursal",
    "unip",
    "unipessoal",
];

/// Compara duas designações do mesmo NIF. Uma marca ou um nome anterior não
/// são cortes, por isso exige um sinal na escrita e a confirmação do outro nome.
fn cut_against(name: &str, other: &str) -> Option<Cut> {
    let starts_lower = name.chars().next().is_some_and(char::is_lowercase);
    // Limites observados nos campos de origem do BASE.
    let at_limit = matches!(name.chars().count(), 50 | 60);
    if !starts_lower && !at_limit {
        return None;
    }
    let (short, long) = (words(name), words(other));
    if short.len() < 4 || long.len() <= short.len() {
        return None;
    }
    if starts_lower
        && let Some(prefix) = long.strip_suffix(&short)
        && !prefix.ends_with(' ')
    {
        return Some(Cut::Start);
    }
    let rest = long.strip_prefix(&short).filter(|_| at_limit)?;
    // Um nome completo pode ter 50 ou 60 caracteres. O outro registo pode
    // ainda identificar um polo ou uma sucursal.
    let last = short.rsplit(' ').next().unwrap_or_default();
    let unfinished = name.trim_end().ends_with([',', '-', '–'])
        || !name.ends_with('.')
            && matches!(
                last,
                "a" | "as"
                    | "com"
                    | "da"
                    | "das"
                    | "de"
                    | "do"
                    | "dos"
                    | "e"
                    | "em"
                    | "o"
                    | "os"
                    | "para"
            );
    let cut = if !rest.starts_with(' ') {
        last.len() == 1 || !LEGAL_FORMS.contains(&last)
    } else {
        unfinished || rest.split_whitespace().all(|w| LEGAL_FORMS.contains(&w))
    };
    cut.then_some(Cut::End)
}

pub(crate) fn may_be_cut(name: &str) -> bool {
    name.chars().next().is_some_and(char::is_lowercase) || matches!(name.chars().count(), 50 | 60)
}

/// `names` vem por ordem de preferência. Devolve o substituto do primeiro nome
/// apenas quando outro registo do mesmo NIF confirma que está cortado.
pub(crate) fn uncut_name(names: &[String]) -> Option<&str> {
    let (chosen, others) = names.split_first()?;
    let cut = others.iter().find_map(|o| cut_against(chosen, o))?;
    others
        .iter()
        .filter(|o| cut == Cut::Start || cut_against(chosen, o) == Some(Cut::End))
        .find(|o| names.iter().all(|n| cut_against(o, n).is_none()))
        .map(String::as_str)
}

/// Indica se `current` é apenas a versão reparada de `previous`.
pub(crate) fn is_name_repair(previous: &str, current: &str) -> bool {
    crate::nif::clean_entity_name(previous) == current || cut_against(previous, current).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repairs_encoded_text_without_touching_valid_portuguese() {
        for (raw, expected) in [
            ("Barata &amp; Marcelino", "Barata & Marcelino"),
            ("A &amp;amp; B &#8211; &quot;C&#x22;", "A & B – \"C\""),
            ("&#61623; Gasóleo", "• Gasóleo"),
            ("CONSTRUÃ‡Ã•ES", "CONSTRUÇÕES"),
            ("MUNICIPIO DE GUIMARÃƒES", "MUNICIPIO DE GUIMARÃES"),
            (
                "IAPMEI - AGÃŠNCIA PARA A INOVAÇÃƒO",
                "IAPMEI - AGÊNCIA PARA A INOVAÇÃO",
            ),
            ("ClÃƒÂ\u{ad}nica VeterinÃƒÂ¡ria", "Clínica Veterinária"),
            ("BaleiaÂ´s, N.Âº 5", "Baleia´s, N.º 5"),
            ("PROJETO â€œÂNCORAS", "PROJETO “ÂNCORAS"),
            ("RENEWABLES Â– CENTRO", "RENEWABLES \u{96} CENTRO"),
            ("ESPAÃ‘A", "ESPAÑA"),
        ] {
            assert_eq!(repair_text(raw), expected);
            assert_eq!(repair_text(expected), expected);
        }
        for valid in [
            "INOVAÇÃO E GESTÃO DE MÃOS DADAS, ÂNGELO & CÂMARA; LDA",
            "“JORNADAS MENTE SÃ”",
            "embarcação “S MAMÃ” – PRT",
            "IRMÃ–LDA",
            "IRMÃ\u{a0}LÚCIA",
            "A&B; C&",
            "&#61692; &#0; &#99999999;",
            "&ção;",
        ] {
            assert!(matches!(repair_text(valid), Cow::Borrowed(s) if s == valid));
        }
    }

    fn pick(names: &[&str]) -> Option<String> {
        let names: Vec<String> = names.iter().map(|s| s.to_string()).collect();
        uncut_name(&names).map(str::to_owned)
    }

    #[test]
    fn replaces_only_names_confirmed_as_cut() {
        assert_eq!(
            pick(&[
                "ortugal, Lda.",
                "MEDTRONIC PORTUGAL, UNIPESSOAL, LDA",
                "Medtronic Portugal, Lda.",
            ])
            .as_deref(),
            Some("MEDTRONIC PORTUGAL, UNIPESSOAL, LDA")
        );
        assert_eq!(
            pick(&[
                "Labelec - Estudos, Desenvolvimento E Actividades L",
                "LABELEC",
                "LABELEC ESTUDOS DESENVOLVIMENTO E ACTIVIDADES LABORATORIAIS SA",
            ])
            .as_deref(),
            Some("LABELEC ESTUDOS DESENVOLVIMENTO E ACTIVIDADES LABORATORIAIS SA")
        );
        for (short, full) in [
            (
                "VILAROUCHA - PRODUCAO E COMERCIALIZACAO DE VINHOS,",
                "VILAROUCHA-PRODUÇÃO E COMERCIALIZAÇÃO DE VINHOS LDA",
            ),
            (
                "Korisana – Representações e Comércio de Mobiliário",
                "KORISANA REPRESENTAÇÕES E COMERCIO DE MOBILIARIO LDA",
            ),
            (
                "MR DECOR - IMPORTAÇÃO E EXPORTAÇÃO DE ARTIGOS PARA",
                "MR DECOR - IMPORTAÇÃO E EXPORTAÇÃO DE ARTIGOS PARA O LAR LDA",
            ),
        ] {
            assert_eq!(pick(&[short, full]).as_deref(), Some(full));
        }
        for keep in [
            vec!["engwork", "ARLENGWORK, LDA"],
            vec!["Diocese de Braga", "ARQUIDIOCESE DE BRAGA"],
            vec!["a Tentativa", "MANUEL JOSÉ HENRIQUES, LDA"],
            vec!["g9 portugal,sa", "G9 TELECOM, S.A."],
            vec![
                "Digidelta Software - Análise e Programação, Unipessoal, Lda.",
                "DIGIDELTA SOFTWARE - ANÁLISE E PROGRAMAÇÃO, UNIPESSOAL LDA (ZONA FRANCA)",
            ],
            vec![
                "AERLIS, Associação Empresarial da Região de Lisboa",
                "AERLIS-ASSOCIAÇAO EMPRESARIAL DA REGIAO DE LISBOA-POLO TECNICO DE SINTRA",
            ],
            vec![
                "ARYTUBO - CONSTRUÇÃO, REPARAÇÃO E MONTAGEM DE TUBAGENS, S.A.",
                "ARYTUBO - CONSTRUÇÃO, REPARAÇÃO E MONTAGEM DE TUBAGENS, S.A. (ZONA FRANCA DA MADEIRA)",
            ],
            vec!["ortugal, Lda."],
            vec![],
        ] {
            assert_eq!(pick(&keep), None, "{keep:?}");
        }
    }
}
