use super::*;

fn assert_savepoint_rollback_under_mode(force_journal_off: bool) {
    let conn = Connection::open_in_memory().unwrap();
    configure_bulk_load_pragmas(&conn).unwrap();
    init_tables(&conn).unwrap();
    if force_journal_off {
        conn.execute_batch("PRAGMA journal_mode = OFF;").unwrap();
    }
    conn.execute(
        "INSERT INTO entidades (nif, kind, nome_principal) VALUES ('500391670', 'pessoa_coletiva', 'TESTE SA')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO base_contratos (id_contrato, ano, preco_contratual) VALUES ('c1', 2025, 100.0)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO base_contrato_partes (id_contrato, nif, papel) VALUES ('c1', '500391670', 'adjudicatario')",
        [],
    )
    .unwrap();

    // Trigger falha exatamente no segundo INSERT (rollup ano = 0), após o INSERT anual já ter corrido.
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS base_nif_papel_ano_resumo (
                papel         TEXT NOT NULL,
                ano           INTEGER NOT NULL,
                nif           TEXT NOT NULL,
                num_contratos INTEGER NOT NULL,
                valor_total   REAL NOT NULL,
                PRIMARY KEY (papel, ano, nif)
            ) WITHOUT ROWID;
            CREATE TRIGGER fail_rollup BEFORE INSERT ON base_nif_papel_ano_resumo
            WHEN NEW.ano = 0
            BEGIN
                SELECT RAISE(ABORT, 'falha simulada no rollup');
            END;",
    )
    .unwrap();

    assert!(finalize_canonical_and_fts(&conn).is_err());

    // Rollback tem de ter revertido integralmente os registos anuais parciais e o marcador ready.
    let resumo_rows: i64 = conn
        .query_row("SELECT COUNT(*) FROM base_nif_papel_ano_resumo", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(
        resumo_rows, 0,
        "registos anuais parciais não foram revertidos"
    );
    let ready: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM meta WHERE key = 'base_resumo_ready'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(ready, 0);

    // Após remover a falha, a nova execução tem de completar com sucesso (ambas as linhas: ano 2025 + rollup 0).
    conn.execute_batch("DROP TRIGGER fail_rollup;").unwrap();
    finalize_canonical_and_fts(&conn).unwrap();
    let final_rows: i64 = conn
        .query_row("SELECT COUNT(*) FROM base_nif_papel_ano_resumo", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(final_rows, 2);
}

#[test]
fn finalize_savepoint_rolls_back_cleanly_under_bulk_load_and_journal_off() {
    assert_savepoint_rollback_under_mode(false);
    assert_savepoint_rollback_under_mode(true);
}

#[test]
fn finalize_rejects_external_transaction_with_journal_mode_off() {
    let conn = Connection::open_in_memory().unwrap();
    configure_bulk_load_pragmas(&conn).unwrap();
    init_tables(&conn).unwrap();
    conn.execute_batch("PRAGMA journal_mode = OFF;").unwrap();
    conn.execute(
        "INSERT INTO entidades (nif, kind, nome_principal) VALUES ('500391670', 'pessoa_coletiva', 'TESTE SA')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO base_contratos (id_contrato, ano, preco_contratual) VALUES ('c1', 2025, 100.0)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO base_contrato_partes (id_contrato, nif, papel) VALUES ('c1', '500391670', 'adjudicatario')",
        [],
    )
    .unwrap();

    conn.execute_batch("BEGIN;").unwrap();
    let err = finalize_canonical_and_fts(&conn).unwrap_err();
    assert!(
        err.to_string().contains("journal_mode = OFF"),
        "esperado erro explícito sobre journal_mode = OFF em transação externa: {err}"
    );
    let resumo_rows: i64 = conn
        .query_row("SELECT COUNT(*) FROM base_nif_papel_ano_resumo", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(resumo_rows, 0);
    let _ = conn.execute_batch("COMMIT;");
}

#[test]
fn finalize_replaces_names_cut_at_the_source() {
    let conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    conn.execute_batch(
        "INSERT INTO entidades (nif,kind,nome_principal) VALUES
                ('504223933','pessoa_coletiva','ortugal, Lda.'),
                ('509845479','pessoa_coletiva','engwork');
             INSERT INTO entidade_nomes VALUES
                ('504223933','ortugal, Lda.','base_entidades',15),
                ('504223933','MEDTRONIC PORTUGAL, UNIPESSOAL, LDA','prr',20),
                ('504223933','Medtronic Portugal, Lda.','base_contratos',45),
                ('509845479','engwork','base_entidades',15),
                ('509845479','ARLENGWORK, LDA','base_contratos',45);",
    )
    .unwrap();
    finalize_canonical_and_fts(&conn).unwrap();
    let name = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap();
    for table in ["entidades", "entidades_fts"] {
        assert_eq!(
            name(&format!(
                "SELECT nome_principal FROM {table} WHERE nif='504223933'"
            )),
            "MEDTRONIC PORTUGAL, UNIPESSOAL, LDA"
        );
        assert_eq!(
            name(&format!(
                "SELECT nome_principal FROM {table} WHERE nif='509845479'"
            )),
            "engwork"
        );
    }
}
