use super::*;

#[test]
fn new_year_only_changes_the_snapshot_when_a_resource_arrives() {
    let dir = std::env::temp_dir().join(format!("nifrs-turn-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let families = [
        "base_contratos2026.zip",
        "base_modificacoes2026.json",
        "base_anuncios2026.json",
        "subv_2026.ods",
        "doacoes_2026.ods",
        "at_bf_2026.xlsx",
        "eu_fts_2026.csv",
        "at_consignacao_2026.xlsx",
    ];
    for name in families
        .into_iter()
        .chain(["base_contratos2012.zip", "base_contratos2028.zip"])
    {
        fs::write(dir.join(name), b"2026").unwrap();
    }
    for full in [false, true] {
        let plan = |year| {
            let mut opts = BuildOptions::through_year(full, year);
            opts.cache_dir = dir.clone();
            opts.from_source = false;
            resolve_from_local_cache(&opts).unwrap()
        };
        let previous = plan(2026);
        assert_eq!(previous.len(), families.len() + usize::from(full));
        let hash = inputs_sha256(&previous).unwrap();
        assert_eq!(inputs_sha256(&plan(2027)).unwrap(), hash);
        for name in families {
            let path = dir.join(name.replace("2026", "2027"));
            fs::write(&path, b"2027").unwrap();
            let current = plan(2027);
            assert_eq!(current.len(), previous.len() + 1);
            assert!(
                previous
                    .iter()
                    .all(|p| current.iter().any(|c| c.meta.fonte_key == p.meta.fonte_key))
            );
            assert_ne!(inputs_sha256(&current).unwrap(), hash);
            assert_eq!(inputs_sha256(&plan(2026)).unwrap(), hash);
            fs::remove_file(path).unwrap();
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn rollover_keeps_published_years_and_only_imports_available_files() {
    let dir = std::env::temp_dir().join(format!("nifrs-years-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let mut opts = BuildOptions::through_year(false, 2027);
    opts.from_source = false;
    opts.cache_dir = dir.clone();
    assert_eq!(opts.base_years, [2024, 2025, 2026, 2027]);
    let full = BuildOptions::through_year(true, 2027);
    assert_eq!(full.base_years, (2012..=2027).collect::<Vec<_>>());
    assert_eq!(full.eu_fts_years[0], 2007);
    assert_eq!(full.bf_years[0], 2015);
    for file in [
        "base_contratos2012.zip",
        "base_contratos2026.zip",
        "base_contratos2027.zip",
        "base_contratos2028.zip",
        "subv_2027.ods",
        "at_bf_2027.xlsx",
        "eu_fts_2027.csv",
        "at_consignacao_2027.xlsx",
    ] {
        fs::write(dir.join(file), b"test").unwrap();
    }
    let files = resolve_from_local_cache(&opts).unwrap();
    assert_eq!(files.len(), 6);
    assert_eq!(files[0].meta.fonte_key, "base_contratos_2026");
    assert_eq!(files[1].meta.fonte_key, "base_contratos_2027");
    opts.base_years = vec![2012];
    let files = resolve_from_local_cache(&opts).unwrap();
    assert_eq!(files[0].meta.fonte_key, "base_contratos_2012");
    assert_eq!(files.len(), 5);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn failed_build_preserves_previous_database_and_unrelated_files() {
    let root = std::env::temp_dir().join(format!("nifrs-recovery-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let opts = BuildOptions {
        cache_dir: root.clone(),
        output_db: root.join("db.sqlite"),
        from_source: false,
        ..Default::default()
    };
    let legacy = root.join("db.sqlite.build.tmp");
    fs::write(&legacy, "outra construção").unwrap();
    fs::write(
        root.join("startup.json"),
        br#"[{"titularNipc":"516010085","titularFirma":"A"}]"#,
    )
    .unwrap();
    build_database(&opts).unwrap();
    let previous = sha256_file(&opts.output_db).unwrap();

    // O erro acontece após a importação da primeira fonte.
    let broken = root.join("prr_entidades.xlsx");
    fs::write(&broken, b"zip truncado").unwrap();
    assert!(build_database(&opts).is_err());
    assert_eq!(sha256_file(&opts.output_db).unwrap(), previous);
    fs::remove_file(broken).unwrap();

    // A promoção também pode falhar após a compactação.
    let bad_dest = root.join("dir");
    fs::create_dir(&bad_dest).unwrap();
    assert!(
        build_database(&BuildOptions {
            output_db: bad_dest.clone(),
            ..opts.clone()
        })
        .is_err()
    );
    assert!(bad_dest.is_dir());
    for entry in fs::read_dir(&root).unwrap() {
        let path = entry.unwrap().path();
        assert!(path == legacy || path.extension().is_none_or(|ext| ext != "tmp"));
    }
    assert_eq!(fs::read_to_string(&legacy).unwrap(), "outra construção");
    build_database(&opts).unwrap();
    crate::query::Database::open_readonly(&opts.output_db)
        .unwrap()
        .diagnose(true)
        .unwrap();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn unchanged_manifest_skips_database_and_detects_revisions() {
    let root = std::env::temp_dir().join(format!("nifrs-inputs-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let opts = BuildOptions {
        cache_dir: root.clone(),
        output_db: root.join("db.sqlite"),
        from_source: false,
        ..Default::default()
    };
    let path = root.join("startup.json");
    fs::write(
        &path,
        br#"[{"titularNipc":"516010085","titularFirma":"A"}]"#,
    )
    .unwrap();
    build_database(&opts).unwrap();
    let (_, _, mut manifest) =
        crate::bundle::create_bundle(&opts.output_db, &root.join("bundle")).unwrap();
    assert!(manifest.inputs_sha256.is_some());
    // No destino do publicador ainda não há nenhum SQLite.
    fs::remove_file(&opts.output_db).unwrap();
    assert!(build_if_changed(&opts, &manifest).unwrap().is_none());
    assert!(!opts.output_db.exists());
    manifest.schema_version -= 1;
    assert!(build_if_changed(&opts, &manifest).unwrap().is_some());
    manifest.schema_version += 1;
    fs::write(
        &path,
        br#"[{"titularNipc":"516010085","titularFirma":"B"}]"#,
    )
    .unwrap();
    assert!(build_if_changed(&opts, &manifest).unwrap().is_some());
    manifest.inputs_sha256 = None;
    assert!(build_if_changed(&opts, &manifest).unwrap().is_some());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn fingerprint_includes_auxiliary_inputs_and_license() {
    let dir = std::env::temp_dir().join(format!("nifrs-aux-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let opts = BuildOptions {
        cache_dir: dir.clone(),
        from_source: false,
        ..Default::default()
    };
    for file in [
        "gleif_lei2.csv.zip",
        "gleif_rr.csv.zip",
        "gleif_bic_lei.csv.zip",
        "bpstat_d169_indicators.json",
        "bpstat_d169_rubricas.json",
        "ine_financas_0013908.json",
        "ine_financas_0013909.json",
    ] {
        fs::write(dir.join(file), b"A").unwrap();
    }
    let mut files = resolve_from_local_cache(&opts).unwrap();
    let mut before = inputs_sha256(&files).unwrap();
    for file in [
        "gleif_rr.csv.zip",
        "gleif_bic_lei.csv.zip",
        "bpstat_d169_rubricas.json",
        "ine_financas_0013909.json",
    ] {
        fs::write(dir.join(file), b"B").unwrap();
        let after = inputs_sha256(&files).unwrap();
        assert_ne!(before, after, "{file}");
        before = after;
    }
    files[0].meta.license = "test".into();
    assert_ne!(before, inputs_sha256(&files).unwrap());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn dedup_years_preserves_order_and_removes_duplicates() {
    assert_eq!(
        dedup_years(&[2025, 2024, 2025, 2023, 2024]),
        vec![2025, 2024, 2023]
    );
}

#[test]
fn cache_validator_supports_etag_last_modified_and_legacy_plaintext() {
    let dir = std::env::temp_dir().join(format!("nifrs_meta_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("sample.csv");
    let meta = cache_validator_path(&file);
    fs::write(&file, b"1234567890").unwrap();

    // Legado texto simples (apenas Last-Modified)
    fs::write(&meta, "Fri, 18 Dec 2026 14:08:05 GMT").unwrap();
    assert!(is_cache_valid(
        &file,
        &meta,
        Some(10),
        Some("Fri, 18 Dec 2026 14:08:05 GMT"),
        None
    ));
    assert!(!is_cache_valid(
        &file,
        &meta,
        Some(11),
        Some("Fri, 18 Dec 2026 14:08:05 GMT"),
        None
    ));

    // JSON com ETag + Last-Modified
    write_cache_validator(
        &meta,
        Some("Fri, 18 Dec 2026 14:08:05 GMT"),
        Some("\"abc-123\""),
    );
    assert!(is_cache_valid(
        &file,
        &meta,
        Some(10),
        None,
        Some("\"abc-123\"")
    ));
    assert!(!is_cache_valid(
        &file,
        &meta,
        Some(10),
        Some("Sat, 19 Dec 2026 00:00:00 GMT"),
        Some("\"def-456\"")
    ));
    // ETag divergente invalida mesmo quando Last-Modified e tamanho coincidem
    assert!(!is_cache_valid(
        &file,
        &meta,
        Some(10),
        Some("Fri, 18 Dec 2026 14:08:05 GMT"),
        Some("\"def-456\"")
    ));

    let _ = fs::remove_dir_all(&dir);
}
