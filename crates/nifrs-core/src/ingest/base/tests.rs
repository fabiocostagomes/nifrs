use super::*;
use crate::schema::init_schema;

#[test]
fn normalizes_portuguese_base_dates() {
    assert_eq!(
        normalize_base_date(Some("21/05/2026 00:00:00")),
        Some("2026-05-21".into())
    );
    assert_eq!(
        normalize_base_date(Some("2026-05-21T10:00:00Z")),
        Some("2026-05-21".into())
    );
    assert_eq!(
        normalize_base_date(Some("2026-05-2é")),
        Some("2026-05-2é".into())
    );
    assert_eq!(normalize_base_date(Some("")), None);
}

#[test]
fn ingests_base_modificacoes_linked_only_to_existing_contracts() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    conn.execute(
        "INSERT INTO base_contratos (id_contrato, ano, objeto, preco_contratual, prazo_execucao) VALUES ('12404873', 2026, 'Fornecimento', 1000.0, 365)",
        [],
    )
    .unwrap();

    let tmp = std::env::temp_dir().join("nifrs_test_base_mod.json");
    std::fs::write(
        &tmp,
        r#"[
              {
                "idcontrato":"12404873",
                "Ano":2026,
                "modifContratoData":"21/05/2026 00:00:00",
                "modifDataPublicacao":"22/05/2026 00:00:00",
                "modifContratoTipoAto":"Acordo entre as partes",
                "modifContratoFundamento":"Alteração anormal",
                "modifContratoPrecoAlterado":1500.0,
                "modifPrazoExecucao":"400",
                "modifJustNContratEscrito":"Art. 95.º",
                "modifEntidadesSubcontrat":[
                  {"NIPCEntidade":"509257585","Entidade":"Construgomes, Engenharia, S.A."},
                  {"NIPCEntidade":"215123140","Entidade":"Pessoa Singular Filtrada"}
                ]
              },
              {"idcontrato":"99999999","Ano":2026,"modifContratoData":"21/05/2026 00:00:00","modifContratoPrecoAlterado":200.0,"modifPrazoExecucao":"30"}
            ]"#,
    )
    .unwrap();

    let stats = ingest_base_modificacoes_json(&mut conn, &tmp, 2026).unwrap();
    let _ = std::fs::remove_file(&tmp);

    assert_eq!(stats.rows_total, 2);
    assert_eq!(stats.rows_kept, 1);

    let (dt, preco, prazo, sub, justif): (String, f64, i64, Option<String>, Option<String>) =
        conn.query_row(
            "SELECT data_modificacao, preco_alterado, prazo_alterado, subcontratados, justif_nao_escrito FROM base_modificacoes WHERE id_contrato = '12404873'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap();
    assert_eq!(dt, "2026-05-21");
    assert!((preco - 1500.0).abs() < 1e-6);
    assert_eq!(prazo, 400);
    // Apenas a pessoa coletiva (509257585) é mantida; pessoa singular (215123140) é excluída por RGPD
    assert_eq!(
        sub.as_deref(),
        Some("509257585 - Construgomes, Engenharia, S.A.")
    );
    assert_eq!(justif.as_deref(), Some("Art. 95.º"));
}

#[test]
fn parses_nivel1_base_helpers() {
    assert_eq!(parse_pt_bool(Some("Sim")), Some(1));
    assert_eq!(parse_pt_bool(Some("Não")), Some(0));
    assert_eq!(parse_pt_bool(Some("")), None);
    assert_eq!(
        build_acordo_quadro(Some("AQ-1"), Some("Energia")),
        Some("AQ-1 - Energia".into())
    );
    assert_eq!(build_acordo_quadro(Some(""), Some("-")), None);
    assert_eq!(
        opt_clean_text(Some("Justificação ref. 215123140")),
        Some("Justificação ref. [NIF-RGPD]".into())
    );
    assert_eq!(notice_price(&Some(serde_json::json!(0.0))), Some(0.0));
    assert_eq!(notice_price(&Some(serde_json::json!(1250.5))), Some(1250.5));
}

#[test]
fn ingests_base_anuncios_with_rgpd_and_dedup() {
    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();

    let tmp = std::env::temp_dir().join("nifrs_test_base_anuncios.json");
    std::fs::write(
        &tmp,
        r#"[
              {
                "IDAnuncio": "404565",
                "nAnuncio": "9969/2026",
                "Ano": 2026,
                "nifEntidade": "500051054",
                "designacaoEntidade": "Município de Almada",
                "modeloAnuncio": "Concurso público",
                "tipoActo": "Anúncio de procedimento",
                "tiposContrato": ["Aquisição de serviços", "Aquisição de serviços"],
                "descricaoAnuncio": "Concurso ref. NIF 215123140 para obra",
                "dataPublicacao": "2026-04-17",
                "DataLimitePropostas": "2026-05-21",
                "PrazoPropostas": 34,
                "PrecoBase": 250000.0,
                "CPVs": ["79341200-8 - Publicidade"],
                "AcordoQuadro": "Não",
                "CriterAmbient": "Sim",
                "sistemaAquisicaoDinamico": "Não",
                "url": "https://files.diariodarepublica.pt/cp_hora/2026/04/075/419958342.pdf",
                "PecasProcedimento": "javascript:alert(1)"
              },
              {
                "IDAnuncio": "404566",
                "Ano": 2026,
                "nifEntidade": "215123140",
                "designacaoEntidade": "Pessoa Singular"
              }
            ]"#,
    )
    .unwrap();

    let stats = ingest_base_anuncios_json(&mut conn, &tmp, 2026).unwrap();
    let _ = std::fs::remove_file(&tmp);

    assert_eq!(stats.rows_total, 2);
    assert_eq!(stats.rows_kept, 1);
    assert_eq!(stats.rows_filtered_rgpd, 1);

    let (desc, tipos, amb, url_dr, link_pecas): (
        String,
        String,
        i64,
        Option<String>,
        Option<String>,
    ) = conn
        .query_row(
            "SELECT descricao, tipos_contrato, criterio_ambiental, url_dr, link_pecas FROM base_anuncios WHERE id_anuncio = '404565'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap();
    assert_eq!(desc, "Concurso ref. NIF [NIF-RGPD] para obra");
    assert_eq!(tipos, "Aquisição de serviços");
    assert_eq!(amb, 1);
    assert!(url_dr.unwrap().starts_with("https://"));
    assert_eq!(link_pecas, None);
}

#[test]
fn ingests_base_contratos_zip_typed_deserializers_cpv_invites_and_rgpd() {
    let dir = std::env::temp_dir().join(format!(
        "nifrs-test-base-typed-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let zip_path = dir.join("contratos2025.zip");
    {
        let f = File::create(&zip_path).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        zw.start_file("contratos.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        use std::io::Write;
        zw.write_all(
            r#"[
                  {
                    "idcontrato": 9001,
                    "idprocedimento": "777",
                    "Ano": "2025",
                    "tipoprocedimento": "Concurso público",
                    "tipoContrato": ["Aquisição de serviços", "Aquisição de serviços", "Locação de bens móveis", "Obras", "Extra 4"],
                    "objectoContrato": "Serviços TI",
                    "precoBaseProcedimento": "12.500,50 €",
                    "precoContratual": 10000.0,
                    "prazoExecucao": "120",
                    "CPV": [
                      {"cpvID": "72200000-7", "cpvdescricao": "Programação"},
                      "72000000-5 - Serviços TI",
                      "48000000-8 - Software",
                      "30200000-1 - Hardware"
                    ],
                    "concorrentes": [{"nif": "a"}, {"nif": "b"}, {"nif": "c"}],
                    "entidadesConvidadas": [
                      {"AliasPais": "PRT", "NIPCEntidade": 501373357, "Entidade": "Convidada Alfa  215  123  140"},
                      {"AliasPais": "PRT", "NIPCEntidade": "215123140", "Entidade": "Singular"},
                      {"AliasPais": "ESP", "NIPCEntidade": "B12345678", "Entidade": "Estrangeira"}
                    ],
                    "adjudicante": [{"nifEntContrato": "600000001", "descEntContrato": "Entidade Pública"}],
                    "adjudicatarios": [{"nifEntContrato": "500391670", "descEntContrato": "1 - 2 - Fornecedor SA", "adjudicatarioPME": "Sim"}]
                  },
                  {
                    "idcontrato": "9002",
                    "idprocedimento": null,
                    "Ano": 2025,
                    "precoContratual": "500,00",
                    "concorrentes": null,
                    "entidadesConvidadas": [],
                    "adjudicante": [{"nifEntContrato": "600000001", "descEntContrato": "Entidade Pública"}],
                    "adjudicatarios": [{"nifEntContrato": "215123140", "descEntContrato": "Singular Filtrado"}]
                  }
                ]"#
            .as_bytes(),
        )
        .unwrap();
        zw.finish().unwrap();
    }

    let mut conn = Connection::open_in_memory().unwrap();
    crate::schema::configure_bulk_load_pragmas(&conn).unwrap();
    crate::schema::init_tables(&conn).unwrap();
    let stats = ingest_base_contratos_zip(&mut conn, &zip_path, 2025).unwrap();
    crate::schema::finalize_canonical_and_fts(&conn).unwrap();
    crate::schema::create_indexes(&conn).unwrap();
    crate::schema::compact_database(&conn).unwrap();

    assert_eq!(stats.rows_total, 2);
    assert_eq!(stats.rows_kept, 1);
    // 1 convidado singular + 1 contrato adjudicado só a singular
    assert_eq!(stats.rows_filtered_rgpd, 2);

    struct ContractCheck {
        pb: Option<f64>,
        pc: Option<f64>,
        prazo: Option<i64>,
        nc: Option<i64>,
        nv: Option<i64>,
        cpv_str: Option<String>,
        tipo_str: Option<String>,
    }
    let row = conn
        .query_row(
            "SELECT preco_base, preco_contratual, prazo_execucao, num_concorrentes, num_convidados, cpv, tipo_contrato FROM base_contratos WHERE id_contrato = '9001'",
            [],
            |r| {
                Ok(ContractCheck {
                    pb: r.get(0)?,
                    pc: r.get(1)?,
                    prazo: r.get(2)?,
                    nc: r.get(3)?,
                    nv: r.get(4)?,
                    cpv_str: r.get(5)?,
                    tipo_str: r.get(6)?,
                })
            },
        )
        .unwrap();
    assert_eq!(row.pb, Some(12500.5));
    assert_eq!(row.pc, Some(10000.0));
    assert_eq!(row.prazo, Some(120));
    assert_eq!(row.nc, Some(3));
    assert_eq!(row.nv, Some(3));
    assert_eq!(
        row.cpv_str.as_deref(),
        Some("72200000-7 - Programação ; 72000000-5 - Serviços TI ; 48000000-8 - Software")
    );
    assert_eq!(
        row.tipo_str.as_deref(),
        Some("Aquisição de serviços ; Locação de bens móveis ; Obras")
    );

    // Todos os 4 CPVs indexados (mesmo o 4.º fora do resumo truncado a 3)
    let cpv_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM base_contrato_cpv WHERE id_contrato = '9001'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(cpv_count, 4);

    // Convidado PRT com NIF numérico indexado + NIF pessoal redigido no nome
    let conv_name: String = conn
        .query_row(
            "SELECT nome_principal FROM entidades WHERE nif = '501373357'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(conv_name, "Convidada Alfa [NIF-RGPD]");

    // Prefixos numéricos encadeados ("1 - 2 - Fornecedor SA") são removidos até "Fornecedor SA"
    let supp_name: String = conn
        .query_row(
            "SELECT nome_principal FROM entidades WHERE nif = '500391670'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(supp_name, "Fornecedor SA");

    // designacao em base_contrato_partes fica NULL (guardada em entidades/entidade_nomes)
    let null_desig: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM base_contrato_partes WHERE designacao IS NOT NULL",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(null_desig, 0);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn flex_string_matches_serde_json_value_to_string_across_numeric_edge_cases() {
    let cases = [
        "\"9001\"",
        "\"  9001  \"",
        "\"\"",
        "\"   \"",
        "0",
        "9001",
        "-42",
        "9223372036854775807",
        "-9223372036854775808",
        "18446744073709551615",
        "18446744073709551616",
        "9001.0",
        "0.0",
        "-0.0",
        "501373357.0",
        "12.34",
        "-0.001",
        "1e5",
        "1.5e20",
        "1e-5",
        "1e25",
        "null",
        "true",
        "false",
        "[]",
        "[1, 2]",
        "{}",
        "{\"a\": 1}",
    ];
    for raw in cases {
        let val: Option<serde_json::Value> = serde_json::from_str(raw).unwrap();
        let expected = value_to_string(&val);
        let actual = serde_json::from_str::<FlexString>(raw).unwrap().0;
        assert_eq!(actual, expected, "divergência FlexString para JSON `{raw}`");
    }
    // Confirma especificamente que 9001.0 preserva a representação de serde_json::Number
    assert_eq!(
        serde_json::from_str::<FlexString>("9001.0")
            .unwrap()
            .0
            .as_deref(),
        Some("9001.0")
    );
}

#[test]
fn previous_notices_require_unambiguous_ids_numbers_buyers_and_chronology() {
    let mut db = Connection::open_in_memory().unwrap();
    init_schema(&db).unwrap();
    let file =
        std::env::temp_dir().join(format!("nifrs_test_anterior_{}.json", std::process::id()));
    let mut rows = Vec::new();
    for i in 1..=9 {
        rows.push(serde_json::json!({
           "IDAnuncio":i,"nAnuncio":format!("{i}/2026"),"nifEntidade":"500051054",
           "dataPublicacao":format!("2026-04-0{i}"),"PrecoBase":0,
           "anuncioAnterior":[{"antIDAnuncio":"1","antNAnuncio":"1/2026"}]
        }));
    }
    rows[0]["PrecoBase"] = serde_json::json!("Inexistente");
    rows[2]["nifEntidade"] = serde_json::json!("508085888");
    rows[3]["anuncioAnterior"][0]["antNAnuncio"] = serde_json::json!("9/2026");
    rows[4]["dataPublicacao"] = serde_json::json!("2026-03-31");
    rows[5]["anuncioAnterior"] =
        serde_json::json!([{},{"antIDAnuncio":"1","antNAnuncio":"1/2026"}]);
    rows[6]["anuncioAnterior"][0]["antIDAnuncio"] = serde_json::json!("999");
    rows[7]["anuncioAnterior"][0]["antNAnuncio"] = serde_json::json!("texto privado");
    let mut replace = rows[8].clone();
    replace["anuncioAnterior"] = serde_json::Value::Null;
    rows.push(replace);
    std::fs::write(&file, serde_json::to_vec(&rows).unwrap()).unwrap();
    ingest_base_anuncios_json(&mut db, &file, 2026).unwrap();
    std::fs::remove_file(file).unwrap();
    let totals: (i64, i64) = db
        .query_row(
            "SELECT count(*),count(preco_base) FROM base_anuncios",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(totals, (9, 8));
    let found: String = db
        .query_row(
            "SELECT group_concat(id_anuncio||'/'||anterior_id) FROM base_anuncios_relacoes",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(found, "2/1");
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM base_anuncios_anteriores WHERE id_anuncio IN ('1','6','8','9')",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
}
