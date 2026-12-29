use rusqlite::Connection;

use crate::query::{Database, RankingFilter, RankingSource};

#[test]
fn phase2_base_resumo_parity_orphans_null_years_and_legacy_fallback() {
    let dir = std::env::temp_dir().join(format!(
        "nifrs-phase2-resumo-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let db_path = dir.join("p2.sqlite");
    {
        let conn = Connection::open(&db_path).unwrap();
        crate::schema::init_schema(&conn).unwrap();
        conn.execute_batch(
            r#"
                INSERT INTO entidades (nif, kind, nome_principal, sede, cae, pme) VALUES
                    ('500391670', 'pessoa_coletiva', 'ALFA LISBOA SA', 'Lisboa', '62010', 1),
                    ('501373357', 'pessoa_coletiva', 'BETA PORTO SA', 'Porto', '47110', 0),
                    ('600000001', 'administracao_publica', 'MINISTERIO TESTE', 'Lisboa', '84110', 0);

                INSERT INTO entidade_nomes (nif, nome, fonte, prioridade) VALUES
                    ('500391670', 'ALFA LISBOA SA', 'startup', 10),
                    ('500391670', 'Alfa Lisboa Consultoria', 'base_contratos', 45),
                    ('500391670', 'Alfa Lisboa Consultoria', 'prr', 20),
                    ('500391670', 'Alfa Lisboa Engenharia', 'pt2020', 30),
                    ('501373357', 'BETA PORTO SA', 'base', 15),
                    ('600000001', 'MINISTERIO TESTE', 'base', 15);

                INSERT INTO base_contratos (id_contrato, ano, preco_contratual) VALUES
                    ('C1', 2025, 100000.0),
                    ('C2', 2024, 50000.0),
                    ('C3', NULL, 25000.0),
                    ('C4', 2025, 80000.0),
                    ('C_ORPHAN', 2025, 999999.0);

                -- C1 duplica 500391670 em base_contrato_partes (deve deduplicar!)
                -- C_ORPHAN pertence a um NIF que não existe em `entidades` (999999990)
                INSERT INTO base_contrato_partes (id_contrato, nif, papel) VALUES
                    ('C1', '500391670', 'adjudicatario'),
                    ('C1', '500391670', 'adjudicatario'),
                    ('C1', '600000001', 'adjudicante'),
                    ('C2', '500391670', 'adjudicatario'),
                    ('C2', '600000001', 'adjudicante'),
                    ('C3', '500391670', 'adjudicatario'),
                    ('C3', '600000001', 'adjudicante'),
                    ('C4', '501373357', 'adjudicatario'),
                    ('C4', '600000001', 'adjudicante'),
                    ('C_ORPHAN', '999999990', 'adjudicatario');
                "#,
        )
        .unwrap();
        crate::schema::finalize_canonical_and_fts(&conn).unwrap();
    }

    let db_v11 = Database::open_readonly(&db_path).unwrap();
    assert!(db_v11.is_base_resumo_ready().unwrap());

    // Cria uma segunda ligação simulando snapshot v10 (sem base_resumo_ready) para provar paridade 100%
    let legacy_path = dir.join("p2_legacy.sqlite");
    std::fs::copy(&db_path, &legacy_path).unwrap();
    {
        let conn = Connection::open(&legacy_path).unwrap();
        conn.execute("DELETE FROM meta WHERE key = 'base_resumo_ready'", [])
            .unwrap();
        conn.execute("DROP TABLE base_nif_papel_ano_resumo", [])
            .unwrap();
    }
    let db_v10 = Database::open_readonly(&legacy_path).unwrap();
    assert!(!db_v10.is_base_resumo_ready().unwrap());

    let filters = vec![
        // Sem ano (deve incluir C3 com ano = NULL -> 175k para 500391670) + limit=1 com NIF órfão de 999k
        RankingFilter {
            source: RankingSource::Base,
            ano: None,
            imposto: None,
            papel: Some("adjudicatario".into()),
            sede: None,
            cae: None,
            pme: None,
            only_startup: false,
            limit: 1,
        },
        // Todos sem ano
        RankingFilter {
            source: RankingSource::Base,
            ano: None,
            imposto: None,
            papel: Some("adjudicatario".into()),
            sede: None,
            cae: None,
            pme: None,
            only_startup: false,
            limit: 10,
        },
        // Ano 2025 (exclui C2 e C3)
        RankingFilter {
            source: RankingSource::Base,
            ano: Some(2025),
            imposto: None,
            papel: Some("adjudicatario".into()),
            sede: None,
            cae: None,
            pme: None,
            only_startup: false,
            limit: 10,
        },
        // Filtrado por sede + CAE + PME
        RankingFilter {
            source: RankingSource::Base,
            ano: None,
            imposto: None,
            papel: Some("adjudicatario".into()),
            sede: Some("Lisboa".into()),
            cae: Some("62".into()),
            pme: Some(true),
            only_startup: false,
            limit: 10,
        },
        // Papel adjudicante
        RankingFilter {
            source: RankingSource::Base,
            ano: None,
            imposto: None,
            papel: Some("adjudicante".into()),
            sede: None,
            cae: None,
            pme: None,
            only_startup: false,
            limit: 10,
        },
    ];

    for flt in &filters {
        let fast = db_v11.top_entities(flt).unwrap();
        let legacy = db_v10.top_entities(flt).unwrap();
        assert_eq!(fast.entries.len(), legacy.entries.len());
        for (a, b) in fast.entries.iter().zip(legacy.entries.iter()) {
            assert_eq!(a.nif, b.nif);
            assert_eq!(a.registos, b.registos);
            assert!((a.valor_principal - b.valor_principal).abs() < 1e-6);
        }
    }

    // Verifica explicitamente que limit=1 ignorou o órfão (999k) e incluiu C3 (ano NULL) -> 175k
    let top1 = db_v11.top_entities(&filters[0]).unwrap();
    assert_eq!(top1.entries.len(), 1);
    assert_eq!(top1.entries[0].nif, "500391670");
    assert_eq!(top1.entries[0].registos, 3);
    assert!((top1.entries[0].valor_principal - 175_000.0).abs() < 1e-6);

    // Verifica que `entidade_nomes` WITHOUT ROWID serve nomes alternativos por MIN(prioridade)
    // (mesmo quando o nome aparece em múltiplas fontes) e pesquisa FTS normalmente
    let prof = db_v11.lookup_nif("500391670", 5).unwrap().unwrap();
    assert_eq!(prof.nome_principal, "ALFA LISBOA SA");
    assert_eq!(
        prof.nomes_alternativos,
        vec!["Alfa Lisboa Consultoria", "Alfa Lisboa Engenharia"]
    );
    let hits = db_v11.search_entities("alfa lisboa", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].nif, "500391670");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn phase2_ties_multiyear_decimals_atomicity_invalidation_and_bundle_version() {
    let dir = std::env::temp_dir().join(format!(
        "nifrs-phase2-deep-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let db_path = dir.join("deep.sqlite");
    {
        let conn = Connection::open(&db_path).unwrap();
        crate::schema::init_schema(&conn).unwrap();
        conn.execute_batch(
            r#"
                INSERT INTO entidades (nif, kind, nome_principal, sede, cae, pme) VALUES
                    ('500391670', 'pessoa_coletiva', 'TMP1', 'Lisboa', '62010', 1),
                    ('501373357', 'pessoa_coletiva', 'TMP2', 'Lisboa', '62010', 1),
                    ('504615947', 'pessoa_coletiva', 'TMP3', 'Lisboa', '62010', 1),
                    ('509257585', 'pessoa_coletiva', 'TMP4', 'Porto',  '47110', 0);

                INSERT INTO startups (nif, firma, estatuto) VALUES
                    ('500391670', 'ALPHA EMPRESA', 'StartUp'),
                    ('501373357', 'BETA EMPRESA', 'StartUp');

                -- Empate de prioridade (30) e comprimento (14) -> `nome ASC` escolhe 'ALPHA EMPRESA!'
                INSERT INTO entidade_nomes (nif, nome, fonte, prioridade) VALUES
                    ('500391670', 'ZEBRA EMPRESA!', 'pt2020_b', 30),
                    ('500391670', 'ALPHA EMPRESA!', 'pt2020_a', 30),
                    ('501373357', 'BETA EMPRESA', 'base', 15),
                    ('504615947', 'GAMA EMPRESA', 'base', 15),
                    ('509257585', 'DELTA EMPRESA', 'base', 15);

                -- Empates de valor na fronteira do LIMIT (1000.00):
                -- 501373357: 2 contratos = 1000.00 (ganha por num_contratos DESC!)
                -- 500391670: 1 contrato  = 1000.00 (ganha a 504615947 por nif ASC!)
                -- 504615947: 1 contrato  = 1000.00
                -- 509257585: decimais multi-ano (10.10 + 20.20 + 30.30) + ano=0 + ano=-1 + preco NULL + negativo
                INSERT INTO base_contratos (id_contrato, ano, preco_contratual) VALUES
                    ('T1', 2025, 600.0),
                    ('T2', 2025, 400.0),
                    ('T3', 2025, 1000.0),
                    ('T4', 2025, 1000.0),
                    ('D1', 2024, 16358.37),
                    ('D2', 2025, 2857.25),
                    ('D3', 2026, 784.38),
                    ('Z0', 0,    50.0),
                    ('ZN', -1,   25.0),
                    ('PN', 2025, NULL),
                    ('PG', 2025, -75.0);

                INSERT INTO base_contrato_partes (id_contrato, nif, papel) VALUES
                    ('T1', '501373357', 'adjudicatario'),
                    ('T2', '501373357', 'adjudicatario'),
                    ('T3', '500391670', 'adjudicatario'),
                    ('T4', '504615947', 'adjudicatario'),
                    ('D1', '509257585', 'adjudicatario'),
                    ('D2', '509257585', 'adjudicatario'),
                    ('D3', '509257585', 'adjudicatario'),
                    ('Z0', '509257585', 'adjudicatario'),
                    ('ZN', '509257585', 'adjudicatario'),
                    ('PN', '509257585', 'adjudicatario'),
                    ('PG', '509257585', 'adjudicatario');
                "#,
        )
        .unwrap();
        crate::schema::finalize_canonical_and_fts(&conn).unwrap();
        // Idempotência: 2.ª finalização deve funcionar sem erros
        crate::schema::finalize_canonical_and_fts(&conn).unwrap();
    }

    // Prepara cópia legada (sem resumo, e com tabela rowid `entidade_nomes`)
    let legacy_path = dir.join("deep_legacy.sqlite");
    std::fs::copy(&db_path, &legacy_path).unwrap();
    {
        let conn = Connection::open(&legacy_path).unwrap();
        conn.execute_batch(
            r#"
                DELETE FROM meta WHERE key = 'base_resumo_ready';
                DROP TABLE base_nif_papel_ano_resumo;
                UPDATE meta SET value = '10' WHERE key = 'schema_version';
                CREATE TABLE entidade_nomes_rowid (
                    nif TEXT NOT NULL, nome TEXT NOT NULL, fonte TEXT NOT NULL, prioridade INTEGER NOT NULL DEFAULT 50,
                    PRIMARY KEY (nif, nome, fonte)
                );
                INSERT INTO entidade_nomes_rowid SELECT * FROM entidade_nomes ORDER BY nome DESC;
                DROP TABLE entidade_nomes;
                ALTER TABLE entidade_nomes_rowid RENAME TO entidade_nomes;
                "#,
        )
        .unwrap();
    }

    let db_v11 = Database::open_readonly(&db_path).unwrap();
    let db_v10 = Database::open_readonly(&legacy_path).unwrap();
    assert_eq!(db_v11.schema_version().unwrap(), Some(11));
    assert_eq!(db_v10.schema_version().unwrap(), Some(10));

    // A1: desempate determinístico por `nome ASC` produz 'ALPHA EMPRESA!'
    assert_eq!(
        db_v11
            .lookup_nif("500391670", 5)
            .unwrap()
            .unwrap()
            .nome_principal,
        "ALPHA EMPRESA!"
    );

    // A2 + M1 + anos 0/-1 + preços NULL/negativos + only_startup: paridade exata v10 == v11
    let check_filters = vec![
        // Empate de valor (1000 €) na fronteira LIMIT=2: 509257585 (20k) -> 501373357 (2x, 1k) -> 500391670 (1x, 1k)
        RankingFilter {
            source: RankingSource::Base,
            ano: Some(2025),
            imposto: None,
            papel: Some("adjudicatario".into()),
            sede: None,
            cae: None,
            pme: None,
            only_startup: false,
            limit: 3,
        },
        RankingFilter {
            source: RankingSource::Base,
            ano: None,
            imposto: None,
            papel: Some("adjudicatario".into()),
            sede: Some("Lisboa".into()),
            cae: Some("620".into()),
            pme: Some(true),
            only_startup: false,
            limit: 2,
        },
        RankingFilter {
            source: RankingSource::Base,
            ano: None,
            imposto: None,
            papel: Some("adjudicatario".into()),
            sede: None,
            cae: None,
            pme: None,
            only_startup: true,
            limit: 1,
        },
        RankingFilter {
            source: RankingSource::Base,
            ano: None,
            imposto: None,
            papel: Some("adjudicatario".into()),
            sede: None,
            cae: None,
            pme: None,
            only_startup: false,
            limit: 10,
        },
        // Filtro explícito por ano = 0 (deve cair no fallback e devolver apenas Z0 = 50 €)
        RankingFilter {
            source: RankingSource::Base,
            ano: Some(0),
            imposto: None,
            papel: Some("adjudicatario".into()),
            sede: None,
            cae: None,
            pme: None,
            only_startup: false,
            limit: 10,
        },
        // Filtro explícito por ano = -1 (deve cair no fallback e devolver apenas ZN = 25 €)
        RankingFilter {
            source: RankingSource::Base,
            ano: Some(-1),
            imposto: None,
            papel: Some("adjudicatario".into()),
            sede: None,
            cae: None,
            pme: None,
            only_startup: false,
            limit: 10,
        },
    ];

    for flt in &check_filters {
        let r11 = db_v11.top_entities(flt).unwrap();
        let r10 = db_v10.top_entities(flt).unwrap();
        assert_eq!(r11.entries.len(), r10.entries.len());
        for (a, b) in r11.entries.iter().zip(r10.entries.iter()) {
            assert_eq!(a.nif, b.nif);
            assert_eq!(a.registos, b.registos);
            assert!(
                (a.valor_principal - b.valor_principal).abs() <= 1e-12,
                "valor diferiu para {}: v11={} vs v10={}",
                a.nif,
                a.valor_principal,
                b.valor_principal
            );
        }
    }
    // Verifica ordem de desempate explícita (501373357 com 2 contratos antes de 500391670 com 1)
    let r_lisboa = db_v11.top_entities(&check_filters[1]).unwrap();
    assert_eq!(r_lisboa.entries[0].nif, "501373357");
    assert_eq!(r_lisboa.entries[1].nif, "500391670");
    // Verifica only_startup limit=1
    let r_startup = db_v11.top_entities(&check_filters[2]).unwrap();
    assert_eq!(r_startup.entries.len(), 1);
    assert_eq!(r_startup.entries[0].nif, "501373357");

    // M2: falha simulada durante a reconstrução do resumo faz rollback atómico e permite retry limpo
    {
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            r#"
                CREATE TRIGGER fail_rollup BEFORE INSERT ON base_nif_papel_ano_resumo
                WHEN NEW.ano = 0
                BEGIN
                    SELECT RAISE(ABORT, 'falha simulada no rollup');
                END;
                "#,
        )
        .unwrap();
        assert!(crate::schema::finalize_canonical_and_fts(&conn).is_err());
        // Rollback preservou o resumo válido anterior (incl. ano = 0) e o marcador
        let ready: String = conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'base_resumo_ready'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(ready, "1");
        let rollup_cnt: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM base_nif_papel_ano_resumo WHERE ano = 0",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rollup_cnt, 4);
        // Remover trigger e repetir finalização deve funcionar sem erro `tmp table already exists`
        conn.execute_batch("DROP TRIGGER fail_rollup;").unwrap();
        crate::schema::finalize_canonical_and_fts(&conn).unwrap();
    }

    // M3: `create_bundle` sobre snapshot v10 grava `schema_version = 10` no manifesto
    let bundle_dir = dir.join("bundle_v10");
    let (_, _, manifest) = crate::bundle::create_bundle(&legacy_path, &bundle_dir).unwrap();
    assert_eq!(manifest.schema_version, 10);

    // M4 + revalidação em leitores já abertos: nova ingestão de contratos BASE invalida `base_resumo_ready`
    // e uma `Database` aberta ANTES da ingestão passa imediatamente a usar o caminho direto (vendo o novo contrato).
    {
        let ranking_all = RankingFilter {
            source: RankingSource::Base,
            ano: None,
            imposto: None,
            papel: Some("adjudicatario".into()),
            sede: None,
            cae: None,
            pme: None,
            only_startup: false,
            limit: 10,
        };
        let before_val = db_v11
            .top_entities(&ranking_all)
            .unwrap()
            .entries
            .into_iter()
            .find(|e| e.nif == "500391670")
            .unwrap()
            .valor_principal;

        let zip_path = dir.join("extra_2026.zip");
        let f = std::fs::File::create(&zip_path).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        zw.start_file("contratos.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        use std::io::Write;
        zw.write_all(
            br#"[{
                    "idcontrato": "EXTRA50",
                    "Ano": 2026,
                    "precoContratual": 50.0,
                    "adjudicante": [{"nifEntContrato": "600000001", "descEntContrato": "MUNICIPIO"}],
                    "adjudicatarios": [{"nifEntContrato": "500391670", "descEntContrato": "ALFA"}]
                }]"#,
        )
        .unwrap();
        zw.finish().unwrap();

        let mut conn = Connection::open(&db_path).unwrap();
        crate::ingest::base::ingest_base_contratos_zip(&mut conn, &zip_path, 2026).unwrap();

        // A instância `db_v11` já aberta tem de detetar a invalidação e refletir os +50 EUR imediatamente
        assert!(!db_v11.is_base_resumo_ready().unwrap());
        let after_val_open_reader = db_v11
            .top_entities(&ranking_all)
            .unwrap()
            .entries
            .into_iter()
            .find(|e| e.nif == "500391670")
            .unwrap()
            .valor_principal;
        assert!(
            (after_val_open_reader - (before_val + 50.0)).abs() < 1e-9,
            "leitor já aberto devolveu valor obsoleto: antes={before_val}, depois={after_val_open_reader}"
        );

        let db_after = Database::open_readonly(&db_path).unwrap();
        assert!(!db_after.is_base_resumo_ready().unwrap());
    }

    let _ = std::fs::remove_dir_all(&dir);
}
