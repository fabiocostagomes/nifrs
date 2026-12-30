use super::{fmt_int, fmt_opt_eur};
use nifrs_core::query::{FonteOperacao, Operacao};

pub fn print_operacao(op: &Operacao) {
    println!("{} · {}", op.fonte.nome(), op.codigo);
    if let Some(title) = &op.designacao {
        println!("{title}");
    }
    if !op.beneficiario_identificado {
        println!("Título omitido por falta de beneficiário coletivo identificado.");
    }
    if let Some(date) = &op.edicao {
        println!("Edição de {date}");
    }
    for (label, value) in [
        ("Aviso", &op.aviso_codigo),
        ("Programa", &op.programa),
        ("Fundo", &op.fundo),
        ("Investimento", &op.investimento),
        ("Estado", &op.estado),
        ("Início previsto", &op.inicio_previsto),
        ("Início", &op.inicio),
        ("Conclusão prevista", &op.conclusao_prevista),
        ("Conclusão", &op.conclusao),
    ] {
        if let Some(value) = value {
            println!("{label} · {value}");
        }
    }
    println!("\nApoio global da operação");
    for (label, value) in [
        ("Aprovado", op.aprovado),
        ("Executado", op.executado),
        ("Pago", op.pago),
    ] {
        if value.is_some() || label == "Aprovado" {
            println!("  {label} · {}", fmt_opt_eur(value));
        }
    }
    println!(
        "\nEntidades identificadas · {}",
        fmt_int(op.total_entidades)
    );
    if op.edicao_entidades != op.edicao
        && let Some(date) = &op.edicao_entidades
    {
        println!("Edição das entidades de {date}");
    }
    if op.fonte == FonteOperacao::Mar2020 {
        println!(
            "Estimativa MAR 2020. A importação atribui 100 % ao beneficiário principal quando está identificado."
        );
    } else if op.quotas_estimadas {
        println!("Quotas individuais estimadas a partir das percentagens publicadas.");
    }
    if op.fonte == FonteOperacao::Prr {
        println!("O mesmo projeto pode figurar em vários papéis. Não somes os seus montantes.");
    }
    for p in &op.participacoes {
        println!(
            "{}  {} · {}",
            p.nif,
            p.nome,
            p.papel.as_deref().unwrap_or("Papel não indicado")
        );
        let mut line = Vec::new();
        if let Some(pct) = p.percentagem {
            line.push(format!("{} %", pct.to_string().replace('.', ",")));
        }
        for (label, value) in [
            ("Contratado", p.contratado),
            ("Aprovado", p.aprovado),
            ("Executado", p.executado),
            ("Pago", p.pago),
        ] {
            if value.is_some() {
                line.push(format!("{label} {}", fmt_opt_eur(value)));
            }
        }
        if p.parcelas > 1 {
            line.push(format!("{} parcelas", fmt_int(p.parcelas)));
        }
        if !line.is_empty() {
            println!("  {}", line.join(" · "));
        }
    }
    println!("A lista pode não cobrir todo o financiamento.");
}
