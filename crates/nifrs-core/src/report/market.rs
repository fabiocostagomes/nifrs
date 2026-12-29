use super::ReportBlock;
use super::formatting::{fmt_dec1, fmt_eur, fmt_int, fmt_pct};
use crate::query::Mercado;

pub(super) fn market_blocks(m: &Mercado) -> Vec<ReportBlock> {
    let share = |v: Option<f64>| v.map_or_else(|| "—".into(), fmt_pct);
    let mut blocks = vec![];
    for role in &m.concentracao {
        let (title, partner) = market_role(role.papel);
        let mut rows: Vec<_> = role.anos.iter().collect();
        if rows.len() > 1 {
            rows.push(&role.periodo);
        }
        let mut notes = vec![];
        if role.anos.iter().any(|y| y.parcial) {
            notes.push("O ano assinalado com * está incompleto.".into());
        }
        if role.periodo.contratos_sem_contraparte > 0 {
            notes.push(format!(
                "Contratos sem {partner} identificado · {}. Contam para o valor total.",
                fmt_int(role.periodo.contratos_sem_contraparte)
            ));
        }
        blocks.push(ReportBlock {
            title: format!("Concentração por ano · {title}"),
            headers: vec![
                ("Ano".into(), false),
                ("Contratos".into(), true),
                ("Valor".into(), true),
                (format!("Peso do principal {partner}"), true),
                ("Peso dos três principais".into(), true),
                (format!("Principal {partner}"), false),
            ],
            rows: rows
                .into_iter()
                .map(|y| {
                    vec![
                        y.ano.map_or_else(
                            || "Total".into(),
                            |ano| format!("{ano}{}", if y.parcial { "*" } else { "" }),
                        ),
                        fmt_int(y.contratos),
                        fmt_eur(y.valor_total),
                        share(y.top1_pct),
                        share(y.top3_pct),
                        y.principal
                            .as_ref()
                            .map_or_else(|| "—".into(), |p| format!("{} · {}", p.nome, p.nif)),
                    ]
                })
                .collect(),
            notes,
        });
    }
    for c in &m.comparacao {
        let (title, partner) = market_role(c.papel);
        let mut notes = vec![format!(
            "Posição {} entre {} entidades nesta categoria, por valor · {} · {}.",
            fmt_int(c.posicao),
            fmt_int(c.entidades),
            match c.contratos {
                1 => "1 contrato".into(),
                n => format!("{} contratos", fmt_int(n)),
            },
            fmt_eur(c.valor_total)
        )];
        if c.metricas.is_empty() {
            notes.push("Não há entidades semelhantes suficientes para calcular medianas.".into());
        } else {
            notes.push(format!(
                "Medianas de {} entidades com um valor próximo na mesma categoria. A semelhança não significa que concorram entre si.",
                c.semelhantes.len()
            ));
        }
        let show = |name: &str, v: Option<f64>| match v {
            None => "—".into(),
            Some(v) if name == "valor_medio" => fmt_eur(v),
            Some(v) if name.ends_with("_pct") => fmt_pct(v),
            Some(v) if v.fract() == 0.0 => fmt_int(v as u64),
            Some(v) => fmt_dec1(v),
        };
        blocks.push(ReportBlock {
            title: format!("Comparação · {title} · CPV {} {}", c.cpv, c.descricao),
            headers: ["Indicador", "Esta entidade", "Mediana", "Metade central"]
                .into_iter()
                .enumerate()
                .map(|(i, h)| (h.into(), i > 0))
                .collect(),
            rows: c
                .metricas
                .iter()
                .map(|x| {
                    vec![
                        match x.nome {
                            "contratos" => "Contratos".into(),
                            "valor_medio" => "Valor médio por contrato".into(),
                            "contrapartes" if c.papel == "adjudicante" => "Fornecedores".into(),
                            "contrapartes" => "Compradores".into(),
                            "top1_pct" => format!("Peso do principal {partner}"),
                            _ => "Ajustes diretos".into(),
                        },
                        show(x.nome, x.valor),
                        show(x.nome, x.mediana),
                        match (x.q1, x.q3) {
                            (Some(_), Some(_)) => {
                                format!("{} a {}", show(x.nome, x.q1), show(x.nome, x.q3))
                            }
                            _ => "—".into(),
                        },
                    ]
                })
                .collect(),
            notes,
        });
        if !c.semelhantes.is_empty() {
            blocks.push(ReportBlock {
                title: format!("Entidades mais próximas · CPV {}", c.cpv),
                headers: vec![
                    ("Entidade".into(), false),
                    ("Contratos".into(), true),
                    ("Valor".into(), true),
                    (format!("Peso do principal {partner}"), true),
                ],
                rows: c
                    .semelhantes
                    .iter()
                    .take(10)
                    .map(|x| {
                        vec![
                            format!("{} · {}", x.nome, x.nif),
                            fmt_int(x.contratos),
                            fmt_eur(x.valor_total),
                            share(x.top1_pct),
                        ]
                    })
                    .collect(),
                notes: vec![],
            });
        }
    }
    blocks
}

fn market_role(papel: &str) -> (&'static str, &'static str) {
    if papel == "adjudicante" {
        ("como comprador", "fornecedor")
    } else {
        ("como fornecedor", "comprador")
    }
}
