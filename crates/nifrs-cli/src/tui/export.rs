use std::fs;
use std::path::{Path, PathBuf};

use nifrs_core::query::EntityProfile;

/// Exporta o perfil completo da entidade para `nifrs-<NIF>.json` na pasta indicada.
pub fn export_json(profile: &EntityProfile, dir: &Path) -> std::io::Result<PathBuf> {
    let path = dir.join(format!("nifrs-{}.json", profile.nif));
    let body = serde_json::to_string_pretty(profile).map_err(std::io::Error::other)?;
    fs::write(&path, body)?;
    Ok(path)
}

/// Exporta todos os registos detalhados da entidade para um CSV UTF-8 limpo (`nifrs-<NIF>.csv`).
pub fn export_csv(profile: &EntityProfile, dir: &Path) -> std::io::Result<PathBuf> {
    let path = dir.join(format!("nifrs-{}.csv", profile.nif));
    let mut out = String::from(
        "nif,entidade,fonte,codigo_ou_id,papel,percentagem,valor_entidade_eur,valor_total_projeto_eur,data,estado_ou_tipo,descricao\n",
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
            ],
        );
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
            ],
        );
    }

    for op in &profile.pt2030.operacoes {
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
            ],
        );
    }

    for op in &profile.pt2020.operacoes {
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
            ],
        );
    }

    for c in &profile.portal_base.como_adjudicatario.contratos {
        push_csv_row(
            &mut out,
            &[
                nif,
                ent,
                "Portal BASE",
                &c.id_contrato,
                "Adjudicatário",
                "",
                &opt_f64(c.preco_contratual),
                &opt_f64(c.preco_total_efetivo),
                c.data_celebracao.as_deref().unwrap_or(""),
                c.tipo_procedimento.as_deref().unwrap_or(""),
                c.objeto.as_deref().unwrap_or(""),
            ],
        );
    }

    for c in &profile.portal_base.como_adjudicante.contratos {
        push_csv_row(
            &mut out,
            &[
                nif,
                ent,
                "Portal BASE",
                &c.id_contrato,
                "Adjudicante",
                "",
                &opt_f64(c.preco_contratual),
                &opt_f64(c.preco_total_efetivo),
                c.data_celebracao.as_deref().unwrap_or(""),
                c.tipo_procedimento.as_deref().unwrap_or(""),
                c.objeto.as_deref().unwrap_or(""),
            ],
        );
    }

    for m in &profile.portal_base.modificacoes.registos {
        let base_desc = m
            .fundamento
            .as_deref()
            .or(m.objeto.as_deref())
            .unwrap_or("");
        let mut desc = match m.delta_prazo_dias {
            Some(days) if !base_desc.is_empty() => format!("[{days:+}d prazo] {base_desc}"),
            Some(days) => format!("[{days:+}d prazo]"),
            None => base_desc.to_string(),
        };
        if let Some(sub) = m.subcontratados.as_deref() {
            if !desc.is_empty() {
                desc.push_str(" | ");
            }
            desc.push_str("Subcontratados: ");
            desc.push_str(sub);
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
            ],
        );
    }

    fs::write(&path, out)?;
    Ok(path)
}

fn opt_f64(v: Option<f64>) -> String {
    v.map(|x| format!("{x:.2}")).unwrap_or_default()
}

/// Colunas numéricas no CSV exportado (`percentagem`, `valor_entidade_eur`, `valor_total_projeto_eur`).
const NUMERIC_CSV_COLS: [usize; 3] = [5, 6, 7];

/// Neutraliza prefixos interpretáveis como fórmula em folhas de cálculo (CWE-1236) em colunas textuais.
fn sanitize_csv_text(col: &str) -> std::borrow::Cow<'_, str> {
    if col.starts_with(['=', '+', '-', '@', '\t', '\r']) {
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
}
