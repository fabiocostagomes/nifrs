use super::*;
use rusqlite::{Connection, params};

// NIF coletivos válidos, atribuídos a nomes fictícios.
const A: &str = "500100144";
const B: &str = "500391670";
const C: &str = "504615947";

fn base() -> Connection {
    let c = Connection::open_in_memory().unwrap();
    crate::schema::init_schema(&c).unwrap();
    for nif in [A, B, C] {
        c.execute(
            "INSERT INTO entidades(nif,kind,nome_principal) VALUES(?1,'pessoa_coletiva','E'||?1)",
            [nif],
        )
        .unwrap();
    }
    c
}

/// Fundo, nota, CAE e beneficiários, cada um com a sua parte do fundo.
fn operacao(
    c: &Connection,
    id: &str,
    (aviso, designacao): (&str, &str),
    fundo: f64,
    nota: Option<f64>,
    cae: &str,
    entidades: &[(&str, f64)],
) {
    c.execute(
        "INSERT INTO pt2030_operacoes(codigo_operacao,nome,programa,estado,aviso_codigo,
                aviso_designacao,custo_elegivel_aprovado,fundo_aprovado,fundo_executado,fundo_pago,
                nota_candidatura,cae_codigo)
             VALUES(?1,'Projeto de Fulano','P','Aprovada',?2,?3,?4,?5,?6,?6,?7,?8)",
        params![
            id,
            aviso,
            designacao,
            fundo * 2.0,
            fundo,
            fundo / 4.0,
            nota,
            cae
        ],
    )
    .unwrap();
    for (nif, share) in entidades {
        c.execute(
            "INSERT INTO pt2030_entidades(codigo_operacao,nif,fundo_aprovado) VALUES(?1,?2,?3)",
            params![id, nif, share],
        )
        .unwrap();
    }
}

fn open(c: Connection) -> Database {
    Database::from_connection(c, ":memory:".into()).unwrap()
}

#[test]
fn cached_summaries_follow_the_snapshot_of_each_database() {
    let (file, tmp) =
        crate::http::create_unique_temp_file(&std::env::temp_dir(), "nifrs-avisos").unwrap();
    drop(file);
    let writer = Connection::open(tmp.path()).unwrap();
    crate::schema::init_schema(&writer).unwrap();
    writer.execute_batch("PRAGMA journal_mode=WAL").unwrap();
    let call = ("MPr-2024-2", "Atividade");
    operacao(&writer, "1", call, 100., None, "25120", &[]);
    let db = Database::open_readonly(tmp.path()).unwrap();
    let reader = Database::open_readonly(tmp.path()).unwrap();
    {
        let _read = db.read_snapshot().unwrap();
        assert_eq!(db.pesquisar_avisos(None, 1).unwrap().total, 1);
        assert_eq!(db.aviso(call.0, 1).unwrap().unwrap().fundo_aprovado, 100.);
        operacao(&writer, "2", call, 50., None, "01111", &[]);
        projeto(&writer, "01/C05-i14/2025.P1", 10., None, &[]);
        // A leitura iniciada antes do commit permanece coerente, incluindo o
        // detalhe que é sempre lido do SQLite.
        let first = db.aviso(call.0, 1).unwrap().unwrap();
        assert_eq!(
            (first.total_operacoes, first.operacoes_sem_entidade),
            (1, 1)
        );
        assert_eq!(reader.pesquisar_avisos(None, 1).unwrap().total, 2);
    }
    let after = db.aviso(call.0, 1).unwrap().unwrap();
    assert_eq!(
        (
            after.total_operacoes,
            after.operacoes_sem_entidade,
            after.fundo_aprovado
        ),
        (2, 2, 150.)
    );
    assert_eq!(db.pesquisar_avisos(None, 1).unwrap().total, 2);
    writer
        .execute_batch("DELETE FROM pt2030_operacoes")
        .unwrap();
    assert_eq!(db.pesquisar_avisos(None, 1).unwrap().total, 1);
    assert_eq!(reader.pesquisar_avisos(None, 1).unwrap().total, 1);
}

#[test]
fn portrait_counts_consortia_once_and_flags_missing_beneficiaries() {
    let c = base();
    let call = ("MPr-2024-2", "SICE – Inovação Produtiva – Baixa Densidade");
    operacao(
        &c,
        "1",
        call,
        100.0,
        Some(3.0),
        "25120",
        &[(A, 60.0), (B, 40.0)],
    );
    operacao(&c, "2", call, 300.0, Some(4.0), "25620", &[(A, 300.0)]);
    operacao(&c, "3", call, 800.0, None, "31010", &[]);
    let before = (
        "MPr-2023-2",
        "SICE - Inovação Produtiva -- Baixa  densidade",
    );
    operacao(
        &c,
        "4",
        before,
        50.0,
        None,
        "25120",
        &[(B, 25.0), (C, 25.0)],
    );
    // A mesma designação noutro programa não é outra edição.
    operacao(
        &c,
        "5",
        ("NORTE2030-2024-2", call.1),
        50.0,
        None,
        "25120",
        &[(A, 50.0)],
    );
    c.execute(
        "INSERT INTO pt2020_beneficiarios(codigo_operacao,nif) VALUES('x',?1)",
        [A],
    )
    .unwrap();
    c.execute(
            "INSERT INTO fontes_sync(fonte,entidade_oficial,dataset_slug,resource_title,resource_url,
                license,last_modified,sha256,rows_total,rows_kept,rows_filtered_rgpd,orphans,synced_at)
             VALUES('pt2030_operacoes','','','','','','2026-12-15T14:43:06+00:00','',0,0,0,0,'')",
            [],
        )
        .unwrap();
    let db = open(c);

    let report = db.aviso(" mpr-2024-02 ", 1).unwrap().unwrap();
    assert_eq!(
        (report.codigo.as_str(), report.edicao.as_deref()),
        ("MPr-2024-2", Some("2026-12-15"))
    );
    assert_eq!(
        (report.total_operacoes, report.operacoes_sem_entidade),
        (3, 1)
    );
    assert_eq!((report.total_entidades, report.entidades_pt2020), (2, 1));
    assert_eq!(
        (report.fundo_aprovado, report.custo_elegivel_aprovado),
        (1200.0, Some(2400.0))
    );
    assert_eq!(
        (report.cofinanciamento_pct, report.execucao_pct),
        (Some(50.0), Some(25.0))
    );
    assert_eq!((report.fundo_pago, report.pago_pct), (300.0, Some(25.0)));
    let funds = report.fundo_por_operacao.unwrap();
    assert_eq!(
        (funds.operacoes, funds.minimo, funds.mediana, funds.maximo),
        (3, 100.0, 300.0, 800.0)
    );
    let scores = report.nota.unwrap();
    assert_eq!((scores.operacoes, scores.mediana), (2, 3.5));
    let activity = &report.atividades[0];
    assert_eq!(
        (
            activity.cae_divisao.as_str(),
            activity.operacoes,
            activity.operacoes_pct
        ),
        ("25", 2, 66.7)
    );
    // O limite não altera os totais. A entidade soma as suas partes.
    assert_eq!(report.entidades.len(), 1);
    let first = &report.entidades[0];
    assert_eq!(
        (first.nif.as_str(), first.operacoes, first.fundo_aprovado),
        (A, 2, 360.0)
    );
    assert_eq!(report.avisos_relacionados.len(), 1);
    let edition = &report.avisos_relacionados[0];
    assert_eq!(
        (edition.aviso.codigo.as_str(), edition.entidades_comuns),
        ("MPr-2023-2", 1)
    );
}

#[test]
fn operation_names_never_reach_the_output() {
    // Nas operações sem NIF, o nome do projeto pode identificar uma pessoa.
    let c = base();
    operacao(
        &c,
        "OP-1",
        ("MAR2030-2026-7", "Pesca"),
        10.0,
        None,
        "03111",
        &[],
    );
    let db = open(c);
    let report = db.aviso("MAR2030-2026-7", 10).unwrap().unwrap();
    assert_eq!(report.operacoes_sem_entidade, 1);
    let text = serde_json::to_string(&report).unwrap();
    assert!(!text.contains("Fulano") && !text.contains("OP-1"), "{text}");
}

#[test]
fn equivalent_codes_are_a_single_call() {
    let c = base();
    operacao(&c, "1", ("PACS-2025-04", "X"), 1.0, None, "25", &[(A, 1.0)]);
    operacao(&c, "2", ("PACS-2025-4", "X"), 2.0, None, "25", &[(A, 2.0)]);
    operacao(&c, "3", ("pacs-2025-4", "X"), 4.0, None, "25", &[(B, 4.0)]);
    operacao(&c, "4", ("PACS-2025-4", "X"), 8.0, None, "25", &[]);
    projeto(&c, "01/C05-i14.01/2025.P1", 10.0, None, &[(A, 10.0, "0")]);
    projeto(&c, "1/c05-I14-01/2025.P2", 20.0, None, &[(A, 20.0, "0")]);
    projeto(&c, "1/c05-I14-01/2025.P3", 30.0, None, &[(B, 30.0, "0")]);
    c.execute(
        "INSERT INTO prr_contratualizacao(cd_contrato,ds_contrato,nif)
             VALUES('C05-i14.01','Inovação',?1)",
        [C],
    )
    .unwrap();
    let db = open(c);
    for raw in ["PACS-2025-4", "pacs-2025-04"] {
        let report = db.aviso(raw, 9).unwrap().unwrap();
        // A forma mais comum representa o aviso.
        assert_eq!(
            report.codigos_origem,
            ["PACS-2025-4", "PACS-2025-04", "pacs-2025-4"]
        );
        assert_eq!(report.codigo, "PACS-2025-4");
        assert_eq!(
            (report.total_operacoes, report.operacoes_sem_entidade),
            (4, 1)
        );
        assert_eq!(
            (report.fundo_aprovado, report.custo_elegivel_aprovado),
            (15.0, Some(30.0))
        );
        let entities: Vec<_> = report
            .entidades
            .iter()
            .map(|e| (e.nif.as_str(), e.operacoes, e.fundo_aprovado))
            .collect();
        assert_eq!(entities, [(B, 1, 4.0), (A, 2, 3.0)]);
        // Uma variante não é um aviso relacionado.
        assert!(report.avisos_relacionados.is_empty());
    }
    let report = db.aviso("01/C05-i14.01/2025", 9).unwrap().unwrap();
    assert_eq!(
        report.codigos_origem,
        ["1/c05-I14-01/2025", "01/C05-i14.01/2025"]
    );
    assert_eq!(
        (report.codigo.as_str(), report.designacao.as_str()),
        ("1/c05-I14-01/2025", "Inovação")
    );
    assert_eq!((report.total_operacoes, report.fundo_aprovado), (3, 60.0));
    assert_eq!((report.total_entidades, report.entidades.len()), (2, 2));
    assert!(report.avisos_relacionados.is_empty());
    assert_eq!(db.pesquisar_avisos(Some("2025"), 9).unwrap().total, 2);
}

#[test]
fn prr_entities_without_a_project_are_ignored() {
    // A importação conserva estas entidades e só regista quantas são.
    let c = base();
    projeto(&c, "01/C05-i14/2025.P1", 10.0, None, &[(A, 10.0, "25620")]);
    for project in ["01/C05-i14/2025.P2", "01/C05-i14/2025.P3"] {
        c.execute(
            "INSERT INTO prr_entidades(cd_projeto,nif,papel_entidade,valor_contratado,cae)
                 VALUES(?1,?2,'Beneficiário Final',99.0,'10110')",
            [project, B],
        )
        .unwrap();
    }
    let report = open(c).aviso("01/C05-i14/2025", 9).unwrap().unwrap();
    assert_eq!(
        (report.total_operacoes, report.operacoes_sem_entidade),
        (1, 0)
    );
    assert_eq!(report.total_entidades, 1);
    assert_eq!(report.entidades[0].nif, A);
    assert_eq!(report.atividades.len(), 1);
}

#[test]
fn search_matches_word_starts_and_lists_recent_calls_first() {
    let c = base();
    for (i, call) in [
        (
            "MPr-2023-7",
            "SIID - I&D Empresarial - Operações em Copromoção",
        ),
        ("MPr-2025-9", "SICE – Inovação Produtiva"),
        ("MPr-2024-2", "SICE – Inovação Produtiva"),
        ("ALT2030-2025-3", "Inovação social e idosos"),
    ]
    .into_iter()
    .enumerate()
    {
        operacao(
            &c,
            &i.to_string(),
            call,
            10.0 + i as f64,
            None,
            "62010",
            &[],
        );
    }
    let db = open(c);
    let codes = |text: &str, limit| {
        let found = db.pesquisar_avisos(Some(text), limit).unwrap();
        let list: Vec<_> = found.avisos.into_iter().map(|a| a.codigo).collect();
        (found.total, list.join(" "))
    };
    assert_eq!(
        codes("INOVACAO prod", 9),
        (2, "MPr-2025-9 MPr-2024-2".into())
    );
    assert_eq!(
        codes("inovação", 2),
        (3, "ALT2030-2025-3 MPr-2025-9".into())
    );
    // «i d» não pode encontrar «idosos» nem palavras soltas.
    assert_eq!(codes("I&D", 9), (1, "MPr-2023-7".into()));
    assert_eq!(codes("mpr-2024", 9), (1, "MPr-2024-2".into()));
    assert_eq!(codes("produtiva social", 9), (0, String::new()));
    assert!(db.pesquisar_avisos(Some(" – "), 9).is_err());
    // Um código completo encontra só o seu aviso.
    assert_eq!(codes("mpr-2024-02", 9), (1, "MPr-2024-2".into()));
    assert_eq!(codes("MPr-2024-9", 9), (0, String::new()));
    // Sem texto, a lista começa no ano mais recente.
    let recent = db.pesquisar_avisos(None, 2).unwrap();
    assert_eq!((recent.total, recent.avisos.len()), (4, 2));
    assert_eq!(recent.avisos[0].codigo, "ALT2030-2025-3");
}

#[test]
fn codes_are_recognised_despite_case_dashes_and_zeros() {
    for (raw, expected) in [
        ("MPr-2024-2", Some("MPR-2024-2")),
        (" pacs–2025–04", Some("PACS-2025-4")),
        ("COMPETE2030-2023-10", Some("COMPETE2030-2023-10")),
        ("mpr-2026-02A", Some("MPR-2026-2A")),
        ("MPr-2024-00", Some("MPR-2024-0")),
        ("0/C05-i14/2025", Some("0/C05-I14/2025")),
        ("MPr-2026-2ab", None),
        ("MPr-2026-2é", None),
        ("MPr-2024", None),
        ("MPr-24-2", None),
        ("MPr-2024-2-1", None),
        ("MPr-2024-x", None),
        ("-2024-2", None),
        ("Inovação-2024-2", None),
        ("inovação produtiva", None),
        ("01/C05-i14.01/2025", Some("1/C05-I14-01/2025")),
        ("Aviso N.º 1 / c05-i14-01 / 2025", Some("1/C05-I14-01/2025")),
        ("02/C21-i11.01–RAM/2024", Some("2/C21-I11-01-RAM/2024")),
        ("01/C05-i14.01/2025.P123", None),
        ("01/C05-i14.01/25", None),
        ("01/C05/2025", None),
        ("01/X05-i14/2025", None),
        ("1a/C05-i14/2025", None),
        ("01/C05-i14/2025/1", None),
        ("I&D/2025", None),
        ("serviços/obras", None),
    ] {
        assert_eq!(normalizar_aviso(raw).as_deref(), expected, "{raw}");
        if let Some(code) = expected {
            assert_eq!(normalizar_aviso(code).as_deref(), expected, "{code}");
        }
    }
    // Um código com zeros na base continua a ser encontrado.
    let c = base();
    operacao(&c, "1", ("PACS-2025-04", "X"), 1.0, None, "", &[]);
    let db = open(c);
    let report = db.aviso("PACS-2025-4", 5).unwrap().unwrap();
    assert_eq!(report.codigo, "PACS-2025-04");
    assert!(report.atividades.is_empty() && report.nota.is_none());
    assert!(db.aviso("PACS-2025-5", 5).unwrap().is_none());
    assert!(db.aviso("PACS", 5).is_err());
    assert!(ordem("MPr-2026-10") > ordem("MPr-2026-2a"));
    assert!(ordem("MPr-2026-2a") > ordem("MPr-2025-30"));
    assert!(ordem("10/C05-i14/2025") > ordem("02/C05-i14/2025"));
    assert!(ordem("01/C05-i14/2026") > ordem("MPr-2025-30"));
}

#[test]
fn missing_data_is_an_error_and_not_an_absent_call() {
    let db = open(base());
    for text in [
        db.aviso("MPr-2024-2", 5).unwrap_err().to_string(),
        db.aviso("01/C05-i14.01/2025", 5).unwrap_err().to_string(),
        db.pesquisar_avisos(Some("x"), 5).unwrap_err().to_string(),
    ] {
        assert!(text.contains("não inclui"), "{text}");
    }
    let c = base();
    c.execute_batch("ALTER TABLE pt2030_operacoes DROP COLUMN cofinanciamento_pct")
        .unwrap();
    let text = open(c).aviso("MPr-2024-2", 5).unwrap_err().to_string();
    assert!(text.contains("nifrs update"), "{text}");
    // Basta uma das fontes para pesquisar.
    let c = base();
    projeto(&c, "01/C02-i01/2021.P1", 10.0, None, &[]);
    assert_eq!(open(c).pesquisar_avisos(Some("2021"), 5).unwrap().total, 1);
}

/// Projeto do PRR com um intermediário e os beneficiários finais indicados.
fn projeto(c: &Connection, id: &str, valor: f64, nota: Option<f64>, finais: &[(&str, f64, &str)]) {
    c.execute(
        "INSERT INTO prr_projetos(cd_projeto,ds_projeto,valor_aprovado,valor_pago,
                nota_final_candidatura) VALUES(?1,'Projeto de Fulano',?2,?3,?4)",
        params![id, valor, valor / 2.0, nota],
    )
    .unwrap();
    let add = |nif: &str, papel: &str, valor: f64, cae: &str| {
        c.execute(
            "INSERT INTO prr_entidades(cd_projeto,nif,papel_entidade,valor_contratado,cae)
                 VALUES(?1,?2,?3,?4,?5)",
            params![id, nif, papel, valor, cae],
        )
        .unwrap();
    };
    add(C, "Beneficiário Intermediário", valor, "84113");
    for (nif, share, cae) in finais {
        add(nif, "Beneficiário Final", *share, cae);
    }
}

#[test]
fn activity_coverage_is_counted_once_per_project_without_using_the_intermediary() {
    let c = base();
    projeto(
        &c,
        "02/C05-i14/2026.P1",
        10.,
        None,
        &[(A, 4., "2100"), (B, 6., "10110")],
    );
    projeto(
        &c,
        "02/C05-i14/2026.P2",
        10.,
        None,
        &[(A, 4., "0"), (B, 6., "00000")],
    );
    projeto(&c, "02/C05-i14/2026.P3", 10., None, &[]);
    let pt = ("MPr-2024-2", "Atividade");
    operacao(&c, "1", pt, 5., None, "25120", &[]);
    operacao(&c, "2", pt, 5., None, "0", &[(A, 5.)]);
    operacao(&c, "3", pt, 5., None, "", &[]);
    let db = open(c);
    let prr = db.aviso("02/C05-i14/2026", 1).unwrap().unwrap();
    assert_eq!(
        (prr.operacoes_sem_entidade, prr.operacoes_sem_atividade),
        (1, 2)
    );
    let divisions: Vec<_> = prr
        .atividades
        .iter()
        .map(|a| (a.cae_divisao.as_str(), a.operacoes))
        .collect();
    assert_eq!(divisions, [("02", 1), ("10", 1)]);
    let pt = db.aviso(pt.0, 1).unwrap().unwrap();
    assert_eq!(
        (pt.operacoes_sem_entidade, pt.operacoes_sem_atividade),
        (2, 2)
    );
    assert_eq!(pt.atividades.len(), 1);
    assert_eq!(pt.atividades[0].cae_divisao, "25");
}

#[test]
fn prr_projects_are_grouped_by_the_call_in_their_code() {
    let c = base();
    let call = "01/C05-i14.01/2025";
    // A mesma atividade nas duas entidades conta uma vez por projeto.
    projeto(
        &c,
        &format!("{call}.P1"),
        100.0,
        Some(70.0),
        &[(A, 60.0, "2100"), (B, 40.0, "02200")],
    );
    projeto(
        &c,
        &format!("{call}.PRR-I/2.B"),
        300.0,
        Some(90.0),
        &[(A, 300.0, "25620")],
    );
    projeto(&c, &format!("{call}.P3"), 5.0, None, &[]);
    // Outro aviso do mesmo investimento, um código com o mesmo início, outro
    // investimento e um contrato direto.
    projeto(&c, "05/C05-i14.01/2026.P4", 50.0, None, &[(B, 50.0, "0")]);
    projeto(&c, "101/C05-i14.01/2025.P5", 7.0, None, &[(C, 7.0, "0")]);
    projeto(&c, "01/C05-i14.02/2025.P6", 9.0, None, &[(A, 9.0, "0")]);
    projeto(&c, "C05-i14.01", 999.0, None, &[(A, 999.0, "0")]);
    c.execute(
        "INSERT INTO prr_contratualizacao(cd_contrato,ds_contrato,nif)
             VALUES('C05-I14.01','Inovação e
 Competitividade',?1)",
        [C],
    )
    .unwrap();
    let db = open(c);

    let report = db.aviso("n.º 1/c05-i14.01/2025", 9).unwrap().unwrap();
    assert_eq!(
        (
            report.fonte,
            report.codigo.as_str(),
            report.designacao.as_str()
        ),
        (FonteAviso::Prr, call, "Inovação e Competitividade")
    );
    assert_eq!(
        (report.total_operacoes, report.operacoes_sem_entidade),
        (3, 1)
    );
    assert_eq!(
        (report.fundo_aprovado, report.fundo_pago, report.pago_pct),
        (405.0, 202.5, Some(50.0))
    );
    // O PRR não publica o custo elegível nem a execução.
    assert_eq!(
        (report.custo_elegivel_aprovado, report.cofinanciamento_pct),
        (None, None)
    );
    assert_eq!((report.fundo_executado, report.execucao_pct), (None, None));
    assert_eq!(report.nota.unwrap().mediana, 80.0);
    // O intermediário não é uma entidade apoiada.
    let entities: Vec<_> = report
        .entidades
        .iter()
        .map(|e| (e.nif.as_str(), e.operacoes, e.fundo_aprovado))
        .collect();
    assert_eq!(entities, [(A, 2, 360.0), (B, 1, 40.0)]);
    let activities: Vec<_> = report
        .atividades
        .iter()
        .map(|a| (a.cae_divisao.as_str(), a.operacoes))
        .collect();
    assert_eq!(activities, [("02", 1), ("25", 1)]);
    let related: Vec<_> = report
        .avisos_relacionados
        .iter()
        .map(|r| (r.aviso.codigo.as_str(), r.entidades_comuns))
        .collect();
    assert_eq!(
        related,
        [("05/C05-i14.01/2026", 1), ("101/C05-i14.01/2025", 0)]
    );

    // A pesquisa junta as fontes e usa o nome do investimento.
    let found = db.pesquisar_avisos(Some("prr competitividade"), 9).unwrap();
    assert_eq!(found.total, 3);
    assert_eq!(found.avisos[0].codigo, "05/C05-i14.01/2026");
    assert_eq!(db.pesquisar_avisos(Some("C05-i14"), 9).unwrap().total, 4);
    let one = db.pesquisar_avisos(Some("Aviso N.º 01/C05-i14-01/2025"), 9);
    assert_eq!(one.unwrap().avisos[0].codigo, call);
    assert!(db.aviso("02/C05-i14.01/2025", 9).unwrap().is_none());
    assert!(db.aviso("MPr-2024-2", 9).is_err());
    let text = serde_json::to_string(&db.aviso(call, 9).unwrap()).unwrap();
    assert!(!text.contains("Fulano") && !text.contains(".P1"), "{text}");
}

#[test]
fn entity_projects_name_their_call() {
    let c = base();
    let call = ("MPr-2024-2", "SICE");
    operacao(&c, "1", call, 20.0, None, "62010", &[(A, 20.0)]);
    operacao(&c, "2", ("", ""), 10.0, None, "62010", &[(A, 10.0)]);
    projeto(&c, "01/C05-i14/2025.P1", 9.0, None, &[(A, 9.0, "0")]);
    projeto(&c, "C05-i16.P2", 5.0, None, &[(A, 5.0, "0")]);
    // Sem o projeto na base, o aviso não teria nada para mostrar.
    c.execute(
        "INSERT INTO prr_entidades(cd_projeto,nif,papel_entidade,valor_contratado)
             VALUES('02/C05-i14/2025.P3',?1,'Beneficiário Final',1)",
        [A],
    )
    .unwrap();
    let profile = open(c).lookup_nif(A, 9).unwrap().unwrap();
    let operations = profile.pt2030.operacoes.iter();
    let codes: Vec<_> = operations.map(|o| o.aviso_codigo.as_deref()).collect();
    assert_eq!(codes, [Some("MPr-2024-2"), None]);
    let projects = profile.prr.projetos.iter();
    let codes: Vec<_> = projects.map(|p| p.aviso_codigo.as_deref()).collect();
    assert_eq!(codes, [Some("01/C05-i14/2025"), None, None]);
}

fn plano_base() -> Connection {
    let c = base();
    c.execute_batch(
        "INSERT INTO fontes_sync VALUES
         ('pt2030_plano','','','','https://portugal2030.pt/p.xlsx','','2026-09-14',NULL,2,2,0,0,''),
         ('pt2030_operacoes','','','','','','2026-12-15T10:00:00Z',NULL,3,3,0,0,'');",
    )
    .unwrap();
    c
}

#[test]
fn plano_separa_edicoes_programas_e_operacoes_com_varios_beneficiarios() {
    use plano::CorrespondenciaAviso::*;
    let c = plano_base();
    c.execute_batch(
        "INSERT INTO pt2030_plano(id,designacao,programa,inicio_previsto,regioes,tipo_beneficiario)
         VALUES ('83','Reforço da gestão de resíduos','SUSTENTAVEL2030','2027-01-04','Centro','Pública'),
                ('85','Reforço da gestão de resíduos','NORTE2030','2027-02-01','Norte','Pública');"
    ).unwrap();
    let name = "REFORÇO – Gestão dos Resíduos";
    operacao(
        &c,
        "a",
        ("PACS-2025-01", name),
        100.,
        None,
        "",
        &[(A, 60.), (B, 40.)],
    );
    operacao(&c, "b", ("pacs-2025-1", name), 400., None, "", &[]);
    for (code, title) in [
        ("PACS-2024-2", name),
        ("PACS-2026-1", "Reforço da gestão de resíduos urbanos"),
        ("PACS-2027-1", name),
        ("PACS-2028-3", name),
        ("CENTRO2030-2025-1", name),
        ("PACS-2024-4", "Gestão de transportes"),
    ] {
        operacao(&c, code, (code, title), 900., None, "", &[(C, 900.)]);
    }
    let db = open(c);
    let list = db
        .avisos_previstos(Some("gestao publica"), Some("2027-01-04"), 1)
        .unwrap();
    assert_eq!((list.total, list.avisos.len()), (2, 1));
    assert_eq!(list.edicao.as_deref(), Some("2026-09-14"));
    assert_eq!(list.edicao_operacoes.as_deref(), Some("2026-12-15"));
    assert_eq!(list.fonte, "https://portugal2030.pt/p.xlsx");
    let item = &list.avisos[0];
    assert_eq!(item.id, "83");
    let history = &item.historico;
    assert_eq!(history.len(), 3);
    let first = &history[0];
    assert_eq!(first.correspondencia, MesmaDesignacao);
    assert_eq!(first.aviso.total_operacoes, 2);
    assert_eq!(first.aviso.fundo_mediano, Some(250.));
    assert_eq!(first.aviso.fundo_aprovado, 500.);
    assert_eq!(first.total_entidades, 2);
    let full = db.aviso(&first.aviso.codigo, 3).unwrap().unwrap();
    assert_eq!(first.entidades, full.entidades);
    assert_eq!(first.entidades[0].fundo_aprovado, 60.);
    assert_eq!(history[1].aviso.codigo, "PACS-2024-2");
    assert_eq!(history[2].correspondencia, Sugestao);
    assert_eq!(history[2].aviso.codigo, "PACS-2026-1");
    assert!(!serde_json::to_string(&list).unwrap().contains("Fulano"));
    let later = db.avisos_previstos(None, Some("2027-01-05"), 10).unwrap();
    assert_eq!(later.total, 1);
    assert_eq!(later.avisos[0].id, "85");
    assert!(later.avisos[0].historico.is_empty());
    assert_eq!(
        db.avisos_previstos(Some("83 sustentavel 2030 centro"), None, 10)
            .unwrap()
            .total,
        1
    );
    assert_eq!(
        db.avisos_previstos(Some("desconhecido"), None, 10)
            .unwrap()
            .total,
        0
    );
    assert!(db.avisos_previstos(None, Some("2027-02-29"), 10).is_err());
    assert!(db.avisos_previstos(Some("---"), None, 10).is_err());
}

#[test]
fn plano_por_nif_filtra_antes_do_limite_e_inclui_entidades_fora_dos_exemplos() {
    use plano::BeneficiariosPlano::*;
    let c = plano_base();
    c.execute_batch(
        "INSERT INTO fontes_sync VALUES
          ('pt2030_entidades','','','','','','2026-12-15',NULL,8,8,0,0,'');
         INSERT INTO pt2030_plano(id,designacao,programa,inicio_previsto) VALUES
         ('10','Apoio local','NORTE2030','2027-01-01'),
         ('11','Cursos técnicos','NORTE2030','2027-01-02'),
         ('12','Cursos técnicos','NORTE2030','2027-03-01');",
    )
    .unwrap();
    let d = "502286296";
    let full = &[(A, 100.), (B, 90.), (C, 80.), (d, 0.), (d, 0.)];
    operacao(
        &c,
        "a",
        ("NORTE2030-2025-01", "Cursos técnicos"),
        270.,
        None,
        "",
        full,
    );
    operacao(
        &c,
        "b",
        ("norte2030-2025-1", "Cursos técnicos"),
        50.,
        None,
        "",
        &[(d, 0.)],
    );
    operacao(
        &c,
        "c",
        ("NORTE2030-2024-2", "Cursos técnicos profissionais"),
        50.,
        None,
        "",
        &[(d, 50.)],
    );
    operacao(
        &c,
        "d",
        ("NORTE2030-2024-3", "Apoio local"),
        50.,
        None,
        "",
        &[(A, 50.)],
    );
    let db = open(c);
    let read =
        |mode, limit| db.avisos_previstos_com_beneficiarios(None, Some("2027-01-01"), limit, mode);
    let sample = read(Exemplos, 10).unwrap();
    assert_eq!(sample.total, 3);
    let example = &sample.avisos[1].historico[0];
    assert_eq!(example.total_entidades, 4);
    assert_eq!(example.entidades.len(), 3);
    assert!(example.entidades.iter().all(|e| e.nif != d));
    let all = read(Todos, 10).unwrap();
    let complete = &all.avisos[1].historico[0];
    assert_eq!(complete.entidades.len(), 4);
    let report = read(Nif("PT 502 286 296"), 1).unwrap();
    assert_eq!((report.total, report.avisos.len()), (2, 1));
    assert_eq!(report.avisos[0].id, "11");
    let history = &report.avisos[0].historico;
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].total_entidades, 4);
    assert_eq!(history[0].aviso.total_operacoes, 2);
    assert_eq!(history[0].entidades, complete.entidades[3..]);
    assert_eq!(history[0].entidades[0].operacoes, 2);
    assert_eq!(history[0].entidades[0].fundo_aprovado, 0.);
    assert_eq!(read(Nif(d), 0).unwrap().total, 2);
    assert_eq!(read(Nif("599999993"), 10).unwrap().total, 0);
    for raw in ["", "abc", "502286297", "215123140"] {
        assert!(matches!(
            read(Nif(raw), 10),
            Err(NifrsError::InvalidOrFilteredNif(_))
        ));
    }
}

#[test]
fn plano_parcial_informa_que_falta_a_fonte_ao_filtrar_por_nif() {
    let c = plano_base();
    c.execute_batch(
        "INSERT INTO pt2030_plano(id,designacao,programa,inicio_previsto) VALUES
        ('10','Apoio local','NORTE2030','2027-01-01');",
    )
    .unwrap();
    let db = open(c);
    assert_eq!(db.avisos_previstos(None, None, 10).unwrap().total, 1);
    let error = db
        .avisos_previstos_com_beneficiarios(None, None, 10, plano::BeneficiariosPlano::Nif(A))
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("exige uma base com operações e beneficiários")
    );
}

#[test]
fn plano_mpr_exige_programas_compativeis_e_distingue_sugestoes() {
    use plano::CorrespondenciaAviso::*;
    let c = plano_base();
    c.execute_batch(
        "INSERT INTO pt2030_plano(id,designacao,programa,inicio_previsto)
         VALUES ('1','SICE Internacionalização das PME em conjunto','LISBOA2030 | COMPETE2030','2027-03-01');"
    ).unwrap();
    let name = "SICE - Internacionalização das PME em conjunto";
    let compete = "Programa Inovação e Transição Digital";
    let lisboa = "Programa Regional de Lisboa";
    for (id, code, title, program) in [
        ("a", "MPr-2024-5", name, compete),
        ("b", "MPr-2024-05", name, lisboa),
        ("c", "MPr-2023-1", name, lisboa),
        ("d", "MPr-2025-4", name, compete),
        ("e", "MPr-2025-4", name, "Programa Regional do Centro"),
        ("f", "COMPETE2030-2024-1", name, compete),
        (
            "g",
            "MPr-2025-2",
            "SICE Internacionalização das PME individuais",
            compete,
        ),
        (
            "h",
            "MPr-2025-2",
            "SICE Internacionalização das PME individuais",
            lisboa,
        ),
    ] {
        operacao(&c, id, (code, title), 100., None, "", &[]);
        c.execute(
            "UPDATE pt2030_operacoes SET programa=?1 WHERE codigo_operacao=?2",
            [program, id],
        )
        .unwrap();
    }
    let plan = open(c).avisos_previstos(None, None, 10).unwrap();
    let matches = &plan.avisos[0].historico;
    assert_eq!(matches.len(), 2);
    assert_eq!(matches[0].correspondencia, MesmaDesignacao);
    assert_eq!(matches[0].aviso.total_operacoes, 2);
    assert_eq!(matches[1].correspondencia, SugestaoProgramas);
    assert_eq!(matches[1].aviso.codigo, "MPr-2023-1");
}

#[test]
fn plano_sem_aprovacoes_sem_data_e_bases_anteriores() {
    let c = plano_base();
    c.execute_batch(
        "INSERT INTO pt2030_plano(id,designacao,programa,inicio_previsto)
         VALUES ('1','Cursos','PESSOAS2030',NULL),('2','Cursos','PESSOAS2030','2023-02-01'),
                ('3','Cursos','PESSOAS2030','2099-01-01');",
    )
    .unwrap();
    let db = open(c);
    let result = db.avisos_previstos(None, None, 10).unwrap();
    assert_eq!(
        result
            .avisos
            .iter()
            .map(|p| p.id.as_str())
            .collect::<Vec<_>>(),
        ["3", "2", "1"]
    );
    assert!(result.avisos.iter().all(|p| p.historico.is_empty()));
    assert_eq!(
        db.avisos_previstos(None, Some("2020-01-01"), 10)
            .unwrap()
            .total,
        2
    );
    for legacy in [true, false] {
        let c = base();
        if legacy {
            c.execute_batch("DROP TABLE pt2030_plano").unwrap();
        }
        operacao(&c, "1", ("PESSOAS-2023-1", "Cursos"), 30., None, "", &[]);
        let db = open(c);
        assert!(matches!(
            db.avisos_previstos(None, None, 10),
            Err(NifrsError::PlanoIndisponivel)
        ));
        assert_eq!(db.pesquisar_avisos(None, 10).unwrap().total, 1);
    }
}
