use super::*;
const ID: &str = "506811913";
fn fixture() -> Database {
    let conn = Connection::open_in_memory().unwrap();
    crate::schema::init_schema(&conn).unwrap();
    conn.execute_batch("
            INSERT INTO entidades(nif,kind,nome_principal) VALUES('506811913','pessoa_coletiva','A');
            INSERT INTO base_contratos(id_contrato,ano,preco_contratual) VALUES ('C1',2024,10.0);
            INSERT INTO base_contrato_partes(id_contrato,nif,papel) VALUES ('C1','506811913','adjudicante');
            INSERT INTO meta VALUES('built_at','2026-01-01T10:00:00Z');
        ").unwrap();
    Database::from_connection(conn, ":memory:".into()).unwrap()
}
#[test]
fn repaired_names_are_not_news() {
    let row = |nome: &str, cae: &str| {
        serde_json::json!([{"nome": nome, "cae": cae, "sede": null, "pme": null}]).to_string()
    };
    let check = |old: String, new: String| only_name_repair("entidade", Some(&old), &new).unwrap();
    assert!(check(row("A &amp; B", "1"), row("A & B", "1")));
    assert!(check(
        row("ortugal, Lda.", "1"),
        row("Medtronic Portugal, Lda.", "1")
    ));
    assert!(!check(row("A &amp; B", "1"), row("A & B", "2")));
    assert!(!check(row("A", "1"), row("B", "1")));
    assert!(!only_name_repair("base", Some("[]"), "[]").unwrap());
}
#[test]
fn history_only_starts_after_opt_in_and_is_idempotent() {
    let db = fixture();
    let mut list = WatchList::open(Path::new(":memory:")).unwrap();
    assert!(list.add(&db, "123456789").is_err());
    assert!(list.add(&db, ID).unwrap());
    assert!(!list.add(&db, ID).unwrap());
    assert!(list.changes(None, 30, 10).unwrap().is_empty());
    db.conn
        .execute_batch(
            "
            UPDATE meta SET value='2026-01-02T10:00:00Z' WHERE key='built_at';
            UPDATE base_contratos SET preco_contratual=99.0;
            INSERT INTO base_modificacoes(id_contrato,ano,tipo_ato) VALUES('C1',2026,'Modificação');
        ",
        )
        .unwrap();
    assert_eq!(list.sync(&db).unwrap(), 2);
    assert_eq!(list.sync(&db).unwrap(), 0);
    let items = list.changes(Some(ID), 1, 10).unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[1].previous.as_ref().unwrap()[0]["preco"], 10.0);
    assert_eq!(items[1].current[0]["preco"], 99.0);
    assert_eq!(items[0].source, "base_modificacoes");
    assert_eq!(items[0].kind, "amendment");
    assert_eq!(items[1].kind, "contract_changed");
    assert!(items[0].previous.is_none());
    db.conn
        .execute_batch(
            "
            UPDATE meta SET value='2026-01-03T10:00:00Z' WHERE key='built_at';
            DELETE FROM base_contrato_partes;
        ",
        )
        .unwrap();
    assert_eq!(list.sync(&db).unwrap(), 0);
    assert!(list.remove(ID).unwrap());
    assert!(list.changes(None, 1, 100).unwrap().is_empty());
}
#[test]
fn failed_refresh_is_atomic_and_older_database_does_not_reverse_history() {
    let db = fixture();
    let mut list = WatchList::open(Path::new(":memory:")).unwrap();
    list.add(&db, ID).unwrap();
    db.conn
        .execute_batch(
            "
            UPDATE meta SET value='2025-01-02T10:00:00Z' WHERE key='built_at';
            UPDATE entidades SET nome_principal='B';
        ",
        )
        .unwrap();
    assert_eq!(list.sync(&db).unwrap(), 0);
    db.conn
        .execute_batch(
            "
            UPDATE meta SET value='2026-01-02T10:00:00Z' WHERE key='built_at';
            DROP TABLE gleif_relacoes;
        ",
        )
        .unwrap();
    assert!(list.sync(&db).is_err());
    assert_eq!(list.list().unwrap()[0].name, "A");
    assert!(list.changes(None, 30, 100).unwrap().is_empty());
}
#[test]
fn upgrading_preserves_contracts_and_baselines_indicators_even_on_same_edition() {
    let mut db = fixture();
    let mut list = WatchList::open(Path::new(":memory:")).unwrap();
    list.add(&db, ID).unwrap();
    list.0
        .execute_batch(
            "UPDATE observed SET payload=json_remove(payload,
            '$[0].adjudicatario','$[0].adjudicante') WHERE source='base'",
        )
        .unwrap();
    db.conn.execute_batch(r#"
            CREATE TABLE public_indicators(nif,source,payload);
            INSERT INTO public_indicators VALUES
            ('506811913','acss','[{"ano":"2025","area":"Teste","atos":5,"requisicoes":3}]'),
            ('506811913','cordis','[{"projeto":"101004829","papel":"participant"},{"projeto":"101004829","papel":"coordinator"}]'),
            ('506811913','ted','[{"anuncio":"00129163-2025","data":"2025-02-26","pais_comprador":"ITA","contrato":"CON-0001"}]');
        "#).unwrap();
    db.caps.has_public_indicators = true;
    assert_eq!(list.sync(&db).unwrap(), 0);
    db.conn.execute_batch(r#"
            UPDATE meta SET value='2026-01-03T10:00:00Z' WHERE key='built_at';
            UPDATE public_indicators SET payload=json_set(payload,'$[0].atos',7) WHERE source='acss';
            UPDATE public_indicators SET payload=json_array(payload->1,payload->0) WHERE source='cordis';
            UPDATE public_indicators SET payload=json_set(payload,'$[0].contrato','CON-0002') WHERE source='ted';
            INSERT INTO base_contrato_partes(id_contrato,nif,papel) VALUES ('C1','506811913','adjudicatario');
        "#).unwrap();
    assert_eq!(list.sync(&db).unwrap(), 3);
    let history = list.history(Some(ID), 7, 1).unwrap();
    assert_eq!(history["summary"]["total"], 3);
    assert_eq!(history["changes"].as_array().unwrap().len(), 1);
    assert_eq!(list.summary(Some("516010085"), 7).unwrap().total, 0);
    let changes = list.changes(None, 7, 10).unwrap();
    assert_eq!(changes[0].kind, "indicator_added");
    assert_eq!(changes[1].kind, "indicator_changed");
    assert_eq!(changes[1].previous.as_ref().unwrap()[0]["atos"], 5);
    assert_eq!(changes[2].kind, "award");
    db.conn
        .execute_batch(
            "UPDATE meta SET value='2026-01-04T10:00:00Z' WHERE key='built_at';
            DELETE FROM public_indicators;",
        )
        .unwrap();
    assert_eq!(list.sync(&db).unwrap(), 0);
    assert!(list.summary(None, 0).is_err());
}

#[test]
fn pending_notifications_retry_group_and_respect_opt_out_and_removal() {
    let db = fixture();
    let mut list = WatchList::open(Path::new(":memory:")).unwrap();
    list.add(&db, ID).unwrap();
    assert_eq!(list.notification_mode().unwrap(), "off");
    let change = |list: &mut WatchList, day| {
        db.conn
            .execute_batch(&format!(
                "UPDATE meta SET value='2026-01-0{day}T10:00:00Z' WHERE key='built_at';
                 UPDATE base_contratos SET preco_contratual={day};"
            ))
            .unwrap();
        assert_eq!(list.sync(&db).unwrap(), 1);
    };
    change(&mut list, 2);
    list.set_notifications("weekly").unwrap();
    change(&mut list, 3);
    change(&mut list, 4);
    assert!(!list.deliver_pending(|_, _| panic!()).unwrap());
    list.0
        .execute_batch("UPDATE changes SET detected_at='2000-01-01T00:00:00Z'")
        .unwrap();
    change(&mut list, 5);
    assert!(
        list.deliver_pending(|_, _| Err(NifrsError::Other("sem serviço".into())))
            .is_err()
    );
    assert!(
        list.deliver_pending(|n, e| {
            assert_eq!((n, e), (2, 1));
            Ok(())
        })
        .unwrap()
    );
    assert!(!list.deliver_pending(|_, _| panic!()).unwrap());
    assert_eq!(list.summary(None, 7).unwrap().total, 1);
    list.set_notifications("off").unwrap();
    list.set_notifications("on").unwrap();
    assert!(!list.deliver_pending(|_, _| panic!()).unwrap());
    change(&mut list, 6);
    list.remove(ID).unwrap();
    assert!(!list.deliver_pending(|_, _| panic!()).unwrap());
}

#[test]
fn weekly_delivery_respects_monday_and_year_boundary() {
    let mut list = WatchList::open(Path::new(":memory:")).unwrap();
    list.add(&fixture(), ID).unwrap();
    list.set_notifications("weekly").unwrap();
    list.0
        .execute_batch(
            "
            INSERT INTO changes(nif,source,item,detected_at,current) VALUES
            ('506811913','base','A','2027-01-03T23:59:59Z','[]'),
            ('506811913','base','B','2027-01-04T00:00:00Z','[]');
        ",
        )
        .unwrap();
    let day = |d| chrono::NaiveDate::from_ymd_opt(2027, 1, d).unwrap();
    let one = |n, e| {
        assert_eq!((n, e), (1, 1));
        Ok(())
    };
    assert!(!list.deliver_at(day(3), |_, _| panic!()).unwrap());
    assert!(list.deliver_at(day(4), one).unwrap());
    assert!(!list.deliver_at(day(5), |_, _| panic!()).unwrap());
    assert!(list.deliver_at(day(11), one).unwrap());
}

#[test]
fn equivalent_dates_are_skipped_and_missing_dates_compared() {
    let db = fixture();
    let mut list = WatchList::open(Path::new(":memory:")).unwrap();
    list.add(&db, ID).unwrap();
    db.conn
        .execute_batch(
            "UPDATE meta SET value='2026-01-01T11:00:00+01:00' WHERE key='built_at';
            UPDATE entidades SET nome_principal='B'",
        )
        .unwrap();
    assert_eq!(list.sync(&db).unwrap(), 0);
    db.conn
        .execute("DELETE FROM meta WHERE key='built_at'", [])
        .unwrap();
    assert_eq!(list.sync(&db).unwrap(), 1);
    db.conn
        .execute("UPDATE entidades SET nome_principal='C'", [])
        .unwrap();
    assert_eq!(list.sync(&db).unwrap(), 1);
}

#[test]
fn interrupted_sync_and_delivery_can_be_retried() {
    use std::process::{Command, exit};
    const CHILD: &str = "NIFRS_WATCH_INTERRUPTION_FIXTURE";
    let db = fixture();
    let advance = || {
        db.conn.execute_batch("
            UPDATE meta SET value='2026-01-02T10:00:00Z' WHERE key='built_at';
            UPDATE base_contratos SET preco_contratual=99;
            WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<500)
            INSERT INTO base_contratos(id_contrato,ano) SELECT 'X'||i,2026 FROM n;
            INSERT INTO base_contrato_partes(id_contrato,nif,papel)
            SELECT id_contrato,'506811913','adjudicatario' FROM base_contratos WHERE id_contrato LIKE 'X%';
        ").unwrap()
    };
    if let Some(path) = std::env::var_os(CHILD) {
        let mut list = WatchList::open(Path::new(&path)).unwrap();
        if std::env::var_os("NIFRS_TEST_DELIVERY").is_some() {
            list.deliver_pending(|_, _| exit(87)).unwrap();
        } else {
            advance();
            // Forçar a escrita de páginas e sair antes do COMMIT, sem Drop.
            list.0
                .create_scalar_function(
                    "stop_sync",
                    0,
                    rusqlite::functions::FunctionFlags::SQLITE_UTF8,
                    |_| -> rusqlite::Result<i64> { exit(86) },
                )
                .unwrap();
            list.0.execute_batch("PRAGMA cache_size=2;
                    CREATE TEMP TRIGGER stop_sync AFTER UPDATE ON watched BEGIN SELECT stop_sync(); END;").unwrap();
            list.sync(&db).unwrap();
        }
        panic!("Não foi atingido o ponto de interrupção");
    }
    let dir = std::env::temp_dir().join(format!(
        "nifrs-watch-{}-{}",
        std::process::id(),
        Utc::now().timestamp_micros()
    ));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("watch.sqlite");
    let interrupt = |delivery| {
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.args([
            "--exact",
            "query::watch::tests::interrupted_sync_and_delivery_can_be_retried",
        ])
        .env(CHILD, &path);
        if delivery {
            cmd.env("NIFRS_TEST_DELIVERY", "1");
        }
        assert_eq!(
            cmd.status().unwrap().code(),
            Some(if delivery { 87 } else { 86 })
        );
    };
    let mut list = WatchList::open(&path).unwrap();
    list.add(&db, ID).unwrap();
    list.set_notifications("on").unwrap();
    drop(list);
    interrupt(false);
    let mut list = WatchList::open(&path).unwrap();
    assert_eq!(list.summary(None, 7).unwrap().total, 0);
    assert!(!list.deliver_pending(|_, _| panic!()).unwrap());
    advance();
    assert_eq!(list.sync(&db).unwrap(), 501);
    assert_eq!(list.sync(&db).unwrap(), 0);
    drop(list);
    interrupt(true);
    let mut list = WatchList::open(&path).unwrap();
    assert!(
        list.deliver_pending(|n, e| {
            assert_eq!((n, e), (501, 1));
            Ok(())
        })
        .unwrap()
    );
    assert!(!list.deliver_pending(|_, _| panic!()).unwrap());
    assert_eq!(list.summary(None, 7).unwrap().total, 501);
    drop(list);
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn thresholds_do_not_remove_history_or_rewrite_an_existing_queue() {
    let db = fixture();
    let mut list = WatchList::open(Path::new(":memory:")).unwrap();
    list.add(&db, ID).unwrap();
    list.set_notifications("on").unwrap();
    assert!(!list.set_threshold("516010085", 500).unwrap());
    assert!(list.set_threshold(ID, 1234).unwrap());
    let next = |day, amount: f64| {
        db.conn
            .execute_batch(&format!(
                "UPDATE meta SET value='2026-01-0{day}T10:00:00Z' WHERE key='built_at';
                UPDATE base_contratos SET preco_contratual={amount};
                UPDATE entidades SET nome_principal='A{day}';"
            ))
            .unwrap();
    };
    next(2, 12.33);
    assert_eq!(list.sync(&db).unwrap(), 2);
    assert!(!list.deliver_pending(|_, _| panic!()).unwrap());
    next(3, 12.34);
    assert_eq!(list.sync(&db).unwrap(), 2);
    list.set_threshold(ID, 9999).unwrap();
    assert!(
        list.deliver_pending(|n, e| {
            assert_eq!((n, e), (1, 1));
            Ok(())
        })
        .unwrap()
    );
    let filter = WatchFilter {
        source: Some("base".into()),
        kind: Some("contract_changed".into()),
        min_cents: Some(1234),
        ..Default::default()
    };
    let result = list.dashboard(&filter, 1).unwrap();
    assert_eq!(result["summary"]["total"], 1);
    assert_eq!(result["amounts"][0], 1234);
    assert_eq!(result["thresholds"][ID], 9999);
    assert_eq!(list.summary(None, 7).unwrap().total, 4);
    list.set_threshold(ID, 0).unwrap();
    next(4, 1.0);
    list.sync(&db).unwrap();
    assert!(
        list.deliver_pending(|n, _| {
            assert_eq!(n, 2);
            Ok(())
        })
        .unwrap()
    );
    list.set_threshold(ID, 2000).unwrap();
    list.remove(ID).unwrap();
    assert!(list.thresholds().unwrap().is_empty());
}

#[test]
fn dashboard_filters_the_whole_period_before_pagination() {
    let mut list = WatchList::open(Path::new(":memory:")).unwrap();
    list.add(&fixture(), ID).unwrap();
    list.0
        .execute_batch(
            r#"
            WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<205)
            INSERT INTO changes(nif,source,item,detected_at,current)
            SELECT '506811913','prr',i,strftime('%Y-%m-%dT%H:%M:%SZ','now'),
                 '[{"contratado":140,"pago":20},{"contratado":300,"pago":200}]' FROM n;
            INSERT INTO changes(nif,source,item,detected_at,current)
            VALUES('506811913','acss','X',strftime('%Y-%m-%dT%H:%M:%SZ','now'),'[{"atos":90000}]');
        "#,
        )
        .unwrap();
    let mut filter = WatchFilter {
        min_cents: Some(30000),
        offset: Some(200),
        ..Default::default()
    };
    let page = list.dashboard(&filter, 200).unwrap();
    assert_eq!(page["summary"]["total"], 205);
    assert_eq!(page["changes"].as_array().unwrap().len(), 5);
    assert_eq!(page["changes"][0]["key"], "5");
    assert_eq!(
        page["series"]
            .as_object()
            .unwrap()
            .values()
            .map(|row| row[1].as_u64().unwrap())
            .sum::<u64>(),
        205
    );
    filter.min_cents = Some(30001);
    assert_eq!(list.dashboard(&filter, 200).unwrap()["summary"]["total"], 0);
    filter.min_cents = None;
    filter.source = Some("acss".to_owned());
    assert_eq!(list.dashboard(&filter, 200).unwrap()["summary"]["total"], 1);
}

#[test]
fn filtered_page_is_consistent_with_dashboard_and_does_not_expose_settings() {
    let mut list = WatchList::open(Path::new(":memory:")).unwrap();
    list.add(&fixture(), ID).unwrap();
    list.set_threshold(ID, 100000).unwrap();
    list.0.execute_batch(r#"
        INSERT INTO changes(nif,source,item,detected_at,current)
        VALUES ('506811913','pt2030','A',strftime('%Y-%m-%dT%H:%M:%SZ','now'),'[{"aprovado":100,"pago":1234}]'),
               ('506811913','pt2030','B',strftime('%Y-%m-%dT%H:%M:%SZ','now'),'[{"aprovado":250}]'),
               ('506811913','pt2020','C',strftime('%Y-%m-%dT%H:%M:%SZ','now'),'[{"aprovado_operacao":200}]'),
               ('506811913','pt2030','D',strftime('%Y-%m-%dT%H:%M:%SZ','now'),'[{"aprovado":99.99}]');
    "#).unwrap();
    let mut filter = WatchFilter {
        nif: Some(ID.into()),
        source: Some("pt2030".into()),
        kind: Some("added".into()),
        min_cents: Some(10000),
        offset: Some(1),
        ..Default::default()
    };
    let page = list.page(&filter, 1).unwrap();
    assert_eq!(page.summary.total, 2);
    assert_eq!(page.changes[0].key, "A");
    assert_eq!(page.amounts, vec![Some(10000)]);
    let dashboard = list.dashboard(&filter, 1).unwrap();
    let json = serde_json::to_value(page).unwrap();
    for (field, value) in json.as_object().unwrap() {
        assert_eq!(dashboard[field], *value);
    }
    for key in ["watched", "thresholds", "mode"] {
        assert!(json.get(key).is_none());
    }
    filter.offset = Some(2);
    let last = list.page(&filter, 1).unwrap();
    assert!(last.changes.is_empty());
    assert_eq!(last.summary.total, 2);
    filter.min_cents = Some(MAX_WATCH_CENTS + 1);
    assert!(list.page(&filter, 1).is_err());
}
