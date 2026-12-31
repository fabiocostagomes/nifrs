use nifrs_core::query::{
    Aviso, AvisoResumo, BeneficiariosPlano, CorrespondenciaAviso, FonteAviso, PesquisaAvisos,
    PlanoAvisos,
};

use super::{Palette, fmt_compact_eur, fmt_eur, fmt_int, fmt_pct};

fn avisos_oficiais(fonte: FonteAviso) -> &'static str {
    match fonte {
        FonteAviso::Pt2030 => "https://portugal2030.pt/avisos/",
        FonteAviso::Prr => "https://recuperarportugal.gov.pt/candidaturas-prr/",
    }
}

fn plural(n: u64, one: &str, many: &str) -> String {
    format!("{} {}", fmt_int(n), if n == 1 { one } else { many })
}

fn aviso_edicao(fonte: FonteAviso, date: Option<&str>) -> String {
    let name = fonte.nome();
    date.map_or_else(
        || format!("dados do {name}"),
        |d| format!("dados do {name} publicados em {d}"),
    )
}

fn aviso_linha(aviso: &AvisoResumo) -> String {
    format!(
        "{:<22} {:>7} op. {:>14} {:>14} {:>7}",
        aviso.codigo,
        fmt_int(aviso.total_operacoes),
        fmt_compact_eur(aviso.fundo_aprovado),
        aviso
            .fundo_mediano
            .map_or_else(|| "—".into(), fmt_compact_eur),
        aviso.pago_pct.map_or_else(|| "—".into(), fmt_pct),
    )
}

fn aviso_colunas() -> String {
    format!(
        "{:<22} {:>11} {:>14} {:>14} {:>7}",
        "Aviso", "Aprovadas", "Fundo", "Mediana", "Pago"
    )
}

pub fn print_aviso_ausente(code: &str, fonte: FonteAviso, date: Option<&str>) {
    println!(
        "Sem operações aprovadas no aviso {code} · {}",
        aviso_edicao(fonte, date)
    );
    println!(
        "Pode não haver ainda aprovações ou o código não existir. Confirma em {}",
        avisos_oficiais(fonte)
    );
}

pub fn print_avisos(found: &PesquisaAvisos, text: &str) {
    let sources = [
        (FonteAviso::Pt2030, found.edicoes.pt2030.as_deref()),
        (FonteAviso::Prr, found.edicoes.prr.as_deref()),
    ];
    if found.total == 0 {
        println!("Nenhum aviso com operações aprovadas corresponde a «{text}».");
        println!("Consulta todos os avisos nas páginas oficiais.");
        for (source, _) in sources {
            println!("  {:<14} {}", source.nome(), avisos_oficiais(source));
        }
        return;
    }
    let pal = Palette::stdout();
    println!(
        "{} com operações aprovadas",
        plural(found.total, "aviso", "avisos")
    );
    // Só interessam as datas das fontes com avisos na lista.
    let editions: Vec<_> = sources
        .into_iter()
        .filter(|(source, _)| found.avisos.iter().any(|a| a.fonte == *source))
        .map(|(source, date)| aviso_edicao(source, date))
        .collect();
    println!("{}", pal.dim(&editions.join(" · ")));
    println!("\n{}  Designação", aviso_colunas());
    for aviso in &found.avisos {
        println!("{}  {}", aviso_linha(aviso), pal.dim(&aviso.designacao));
    }
    if found.avisos.iter().any(|a| a.fonte == FonteAviso::Prr) {
        println!("\n{}", pal.dim(DESIGNACAO_PRR));
    }
    if (found.avisos.len() as u64) < found.total {
        println!(
            "\nMostrados os {} mais recentes. Usa --limit para ver mais.",
            fmt_int(found.avisos.len() as u64)
        );
    }
}

const DESIGNACAO_PRR: &str =
    "Nos avisos do PRR, a designação é a do investimento. A fonte não publica o nome do aviso.";
/// Avisos relacionados apresentados no texto. O JSON inclui todos.
const MAX_RELACIONADOS: usize = 10;

const SEM_REPARTICAO: &str =
    "Há fundo aprovado nas operações, mas a base regista 0 € para cada entidade.";

pub fn print_plano(plan: &PlanoAvisos, beneficiarios: BeneficiariosPlano<'_>) {
    let pal = Palette::stdout();
    println!(
        "Plano Anual de Avisos do Portugal 2030 · {} · {}",
        plan.edicao.as_deref().unwrap_or("edição sem data"),
        plural(plan.total, "aviso previsto", "avisos previstos")
    );
    println!("{}", pal.dim(&plan.fonte));
    println!(
        "Datas previstas. Confirma a abertura em {}",
        avisos_oficiais(FonteAviso::Pt2030)
    );
    if let Some(date) = &plan.edicao_operacoes {
        println!("Histórico de aprovações publicado em {date}");
    }
    let filtered = matches!(beneficiarios, BeneficiariosPlano::Nif(_));
    if filtered {
        println!(
            "Participação em edições com a mesma designação e os mesmos programas. O histórico não confirma elegibilidade."
        );
        if plan.total == 0 {
            println!("Sem participações identificadas para este NIF nos avisos pesquisados.");
        }
    }
    for item in &plan.avisos {
        println!(
            "\n{} · {} · ID {}",
            pal.bold(&item.designacao),
            item.programa,
            item.id
        );
        let amount = item.dotacao_fundo.map_or_else(|| "—".into(), fmt_eur);
        println!(
            "  Previsão de {} a {} · Dotação {} {}",
            item.inicio_previsto.as_deref().unwrap_or("—"),
            item.fim_previsto.as_deref().unwrap_or("—"),
            amount,
            item.fundo.as_deref().unwrap_or("")
        );
        let fields = [
            &item.natureza,
            &item.tipo_beneficiario,
            &item.modalidade,
            &item.regioes,
        ]
        .into_iter()
        .filter_map(|s| s.as_deref())
        .collect::<Vec<_>>();
        if !fields.is_empty() {
            println!("  {}", fields.join(" · "));
        }
        if let Some(obj) = &item.objetivo_especifico {
            println!("  {obj}");
        }
        if item.historico.is_empty() {
            println!("  {}", pal.dim("Sem histórico comparável na base."));
        }
        for entry in &item.historico {
            let call = &entry.aviso;
            let label = match entry.correspondencia {
                CorrespondenciaAviso::MesmaDesignacao => "Mesma designação",
                CorrespondenciaAviso::SugestaoProgramas => {
                    "Sugestão · aprovações em parte dos programas"
                }
                CorrespondenciaAviso::Sugestao => "Sugestão a confirmar",
            };
            println!(
                "  {label} · {} · {} · mediana {} por operação · {}",
                pal.bold(&call.codigo),
                plural(
                    call.total_operacoes,
                    "operação aprovada",
                    "operações aprovadas"
                ),
                call.fundo_mediano.map_or_else(|| "—".into(), fmt_eur),
                plural(entry.total_entidades, "entidade", "entidades")
            );
            if entry.correspondencia == CorrespondenciaAviso::Sugestao {
                println!("    {}", call.designacao);
            }
            if !filtered
                && call.fundo_aprovado > 0.
                && entry
                    .entidades
                    .first()
                    .is_some_and(|e| e.fundo_aprovado == 0.)
            {
                println!("    {}", pal.dim(SEM_REPARTICAO));
            }
            for entity in &entry.entidades {
                println!(
                    "    {}  {} · {}",
                    entity.nif,
                    pal.dim(&entity.nome),
                    plural(entity.operacoes, "operação", "operações")
                );
            }
        }
    }
    if plan.avisos.len() < plan.total as usize {
        println!(
            "\nMostrados {} de {} avisos. Usa --limit para ver mais.",
            plan.avisos.len(),
            plan.total
        );
    }
    if let Some(first) = plan.avisos.iter().flat_map(|a| &a.historico).next() {
        if beneficiarios == BeneficiariosPlano::Exemplos {
            println!("\nMostram-se até três entidades por edição.");
        }
        println!(
            "Para consultar o retrato, usa o código, por exemplo `nifrs aviso {}`.",
            first.aviso.codigo
        );
    }
}

pub fn print_aviso(report: &Aviso) {
    let pal = Palette::stdout();
    let prr = report.fonte == FonteAviso::Prr;
    if report.designacao.is_empty() {
        println!("{}", pal.bold(&report.codigo));
    } else {
        println!("{} · {}", pal.bold(&report.codigo), report.designacao);
    }
    let programs = match report.programas.as_slice() {
        [] => String::new(),
        [only] => format!("{only} · "),
        [first, others @ ..] => format!(
            "{first} e mais {} · ",
            plural(others.len() as u64, "programa", "programas")
        ),
    };
    println!(
        "{programs}{}\n",
        aviso_edicao(report.fonte, report.edicao.as_deref())
    );

    let row = |label: &str, value: String| println!("{label:<22}{value}");
    row(
        "Operações aprovadas",
        match report.operacoes_sem_entidade {
            0 => fmt_int(report.total_operacoes),
            n => format!(
                "{} · {} sem entidade identificada",
                fmt_int(report.total_operacoes),
                fmt_int(n)
            ),
        },
    );
    if report.total_entidades > 0 {
        row(
            "Entidades",
            format!(
                "{} · {} já com fundos do Portugal 2020",
                fmt_int(report.total_entidades),
                fmt_int(report.entidades_pt2020)
            ),
        );
    }
    row(
        "Fundo aprovado",
        report.custo_elegivel_aprovado.map_or_else(
            || fmt_compact_eur(report.fundo_aprovado),
            |cost| {
                format!(
                    "{} para {} de custo elegível{}",
                    fmt_compact_eur(report.fundo_aprovado),
                    fmt_compact_eur(cost),
                    report
                        .cofinanciamento_pct
                        .map_or_else(String::new, |v| format!(" ({})", fmt_pct(v)))
                )
            },
        ),
    );
    if let Some(d) = &report.fundo_por_operacao {
        let half = if d.operacoes < 4 {
            format!(
                "de {} a {}",
                fmt_compact_eur(d.minimo),
                fmt_compact_eur(d.maximo)
            )
        } else {
            format!(
                "metade entre {} e {}",
                fmt_compact_eur(d.q1),
                fmt_compact_eur(d.q3)
            )
        };
        row(
            "Fundo por operação",
            format!("mediana {} · {half}", fmt_compact_eur(d.mediana)),
        );
    }
    row(
        "Nota das aprovadas",
        report.nota.as_ref().map_or_else(
            || "não publicada".into(),
            |d| {
                let dec2 = |v: f64| format!("{v:.2}").replace('.', ",");
                let partial = if d.operacoes < report.total_operacoes {
                    format!(" · em {}", plural(d.operacoes, "operação", "operações"))
                } else {
                    String::new()
                };
                format!(
                    "de {} a {} · mediana {}{partial}",
                    dec2(d.minimo),
                    dec2(d.maximo),
                    dec2(d.mediana)
                )
            },
        ),
    );
    for (label, share) in [
        ("Executado", report.execucao_pct),
        ("Pago", report.pago_pct),
    ] {
        if let Some(v) = share {
            row(label, format!("{} do fundo", fmt_pct(v)));
        }
    }

    if report.operacoes_sem_atividade > 0 || !report.atividades.is_empty() {
        let title = if prr {
            "Operações por atividade da entidade (CAE)"
        } else {
            "Atividade das operações (CAE)"
        };
        println!("\n{}", pal.bold(title));
        if report.operacoes_sem_atividade > 0 {
            println!(
                "Com atividade identificada  {} de {} operações",
                fmt_int(report.total_operacoes - report.operacoes_sem_atividade),
                fmt_int(report.total_operacoes)
            );
        }
        if prr && report.atividades.len() > 1 {
            println!("Um projeto pode ter beneficiários finais de várias atividades.");
        }
        for a in report.atividades.iter().take(5) {
            println!(
                "{} {:>6} {:>7}  {}",
                a.cae_divisao,
                fmt_int(a.operacoes),
                fmt_pct(a.operacoes_pct),
                a.designacao
            );
        }
    }
    if !report.entidades.is_empty() {
        if !prr && report.fundo_aprovado > 0. && report.entidades[0].fundo_aprovado == 0. {
            println!("\n{}", pal.bold("Entidades beneficiárias"));
            println!("{}", pal.dim(SEM_REPARTICAO));
        } else {
            println!("\n{}", pal.bold("Entidades com mais fundo aprovado"));
        }
        for e in &report.entidades {
            println!(
                "{} {:>18} {:>5} op.  {}",
                e.nif,
                fmt_eur(e.fundo_aprovado),
                fmt_int(e.operacoes),
                e.nome
            );
        }
        let hidden = report.total_entidades - report.entidades.len() as u64;
        if hidden > 0 {
            println!(
                "{}",
                pal.dim(&format!(
                    "e mais {}. Usa --limit para ver mais.",
                    plural(hidden, "entidade", "entidades")
                ))
            );
        }
    }
    if !report.avisos_relacionados.is_empty() {
        let title = if prr {
            "Outros avisos do mesmo investimento"
        } else {
            "Outros avisos com a mesma designação"
        };
        println!("\n{}", pal.bold(title));
        println!("{}  Entidades em comum", aviso_colunas());
        for other in report.avisos_relacionados.iter().take(MAX_RELACIONADOS) {
            println!(
                "{}  {}",
                aviso_linha(&other.aviso),
                fmt_int(other.entidades_comuns)
            );
        }
        let hidden = report
            .avisos_relacionados
            .len()
            .saturating_sub(MAX_RELACIONADOS);
        if hidden > 0 {
            let more = plural(hidden as u64, "aviso", "avisos");
            println!("{}", pal.dim(&format!("e mais {more} em --json.")));
        }
    }
    println!(
        "\n{}",
        pal.dim("A fonte só inclui operações aprovadas. A nota mais baixa não é a nota de corte.")
    );
    if prr {
        println!("{}", pal.dim(DESIGNACAO_PRR));
    }
}
