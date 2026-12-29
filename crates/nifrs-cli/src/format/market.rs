use nifrs_core::query::Mercado;

use super::{fmt_dec1, fmt_eur, fmt_int, fmt_pct};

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

fn fmt_quota(v: f64) -> String {
    if v > 0.0 && v < 0.05 {
        "menos de 0,1%".into()
    } else {
        fmt_pct(v)
    }
}
