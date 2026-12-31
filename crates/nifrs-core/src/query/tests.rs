mod base_resumo;
mod procurement;

use rusqlite::Connection;

use super::{
    BatchStatus, Database, RankingFilter, RankingSource, SearchFilter, SearchSourceFilter,
    ascii_prefix_upper_bound, dedup_alt_names, register_sql_helpers,
};
use crate::schema::init_schema;

#[test]
fn igf_top_matches_direct_query_and_invalidates_after_edits() {
    let conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    conn.execute_batch(
        "
            INSERT INTO entidades(nif,kind,nome_principal) VALUES
              ('500391670','pessoa_coletiva','A'),('501373357','pessoa_coletiva','B');
            INSERT INTO subvencoes(ano,tipo,nif_concedente,nif_beneficiario,valor) VALUES
              (2024,'s','500391670','501373357',1.25),(2025,'s','500391670','501373357',8.75),
              (2025,'s','501373357','500391670',10.0),(2025,'s',NULL,NULL,50.0);
        ",
    )
    .unwrap();
    let db = Database::from_connection(conn, ":memory:".into()).unwrap();
    let mut filter = RankingFilter {
        source: RankingSource::Igf,
        ano: None,
        imposto: None,
        papel: None,
        sede: None,
        cae: None,
        pme: None,
        only_startup: false,
        limit: 200,
    };
    let direct = db.top_entities(&filter).unwrap();
    db.conn
        .execute_batch(include_str!("../igf_ranking.sql"))
        .unwrap();
    let db = Database::from_connection(db.conn, ":memory:".into()).unwrap();
    assert_eq!(
        serde_json::to_value(&direct).unwrap(),
        serde_json::to_value(db.top_entities(&filter).unwrap()).unwrap()
    );
    assert_eq!(direct.entries[0].nif, "500391670");
    filter.papel = Some("concedente".into());
    assert_eq!(db.top_entities(&filter).unwrap().entries[0].registos, 2);
    filter.ano = Some(2024);
    assert_eq!(
        db.top_entities(&filter).unwrap().entries[0].valor_principal,
        1.25
    );
    filter.ano = None;
    db.conn
        .execute_batch("UPDATE subvencoes SET valor=99.0 WHERE ano=2024;")
        .unwrap();
    assert_eq!(
        db.top_entities(&filter).unwrap().entries[0].valor_principal,
        107.75
    );
}

#[test]
fn deduplicates_alt_names_case_and_punctuation_insensitively() {
    let main = "MEO - SERVIÇOS DE COMUNICAÇÕES E MULTIMÉDIA, S.A.";
    let candidates = vec![
        "Meo-Serviços de Comunicações e Multimédia, S.A".into(),
        "MEO – Serviços de Comunicações e Multimédia, S.A.".into(),
        "Meo - Comunicações e Multimédia, SA".into(),
        "MEO - COMUNICAÇÕES E MULTIMÉDIA, S.A.".into(),
        "Meo".into(),
    ];
    let deduped = dedup_alt_names(main, candidates, 8);
    assert_eq!(deduped, vec!["Meo - Comunicações e Multimédia, SA", "Meo"]);
}

#[test]
fn filtered_search_compare_batch_and_anuncios_work_together() {
    let conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    register_sql_helpers(&conn).unwrap();

    conn.execute_batch(
        r#"
            INSERT INTO entidades (nif, kind, nome_principal, cae, sede, pme, pais)
            VALUES
                ('501373357', 'pessoa_coletiva', 'EMPRESA ALFA SA', '62010', 'Évora', 1, 'Portugal'),
                ('504615947', 'pessoa_coletiva', 'MUNICÍPIO BETA', '84113', 'Porto', 0, 'Portugal');
            INSERT INTO entidade_nomes (nif, nome, fonte, prioridade)
            VALUES
                ('501373357', 'EMPRESA ALFA SA', 'startup', 10),
                ('504615947', 'MUNICÍPIO BETA', 'base', 15);
            INSERT INTO startups (nif, firma, estatuto, file_date)
            VALUES ('501373357', 'EMPRESA ALFA SA', 'StartUp', '2025-01-01');
            INSERT INTO base_anuncios (
                id_anuncio, n_anuncio, ano, nif_entidade, designacao_entidade,
                modelo_anuncio, descricao, data_publicacao, preco_base
            ) VALUES (
                '404565', '9969/2026', 2026, '504615947', 'MUNICÍPIO BETA',
                'Concurso público', 'Obra municipal', '2026-04-17', 250000.0
            );
            "#,
    )
    .unwrap();
    crate::schema::finalize_canonical_and_fts(&conn).unwrap();

    let db = Database::from_connection(conn, ":memory:".into()).unwrap();

    // Pesquisa só por filtros (sem query textual): startup em Évora
    let hits = db
        .search_entities_filtered(&SearchFilter {
            query: None,
            cpv: None,
            sede: Some("evora".into()),
            cae: Some("620".into()),
            pme: Some(true),
            only_startup: true,
            fonte: Some(SearchSourceFilter::Startup),
            limit: 10,
        })
        .unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].nif, "501373357");

    // Pesquisa filtrada por fonte base-anuncios
    let an_hits = db
        .search_entities_filtered(&SearchFilter {
            fonte: Some(SearchSourceFilter::BaseAnuncios),
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(an_hits.len(), 1);
    assert_eq!(an_hits[0].nif, "504615947");

    // Lookup inclui anúncios BASE
    let p_mun = db.lookup_nif("504615947", 10).unwrap().unwrap();
    assert_eq!(p_mun.portal_base.anuncios.total_anuncios, 1);
    assert!((p_mun.portal_base.anuncios.preco_base_total - 250000.0).abs() < 1e-6);

    // Ranking de anúncios BASE
    let rk = db
        .top_entities(&RankingFilter {
            source: RankingSource::BaseAnuncios,
            ano: Some(2026),
            imposto: None,
            papel: None,
            sede: None,
            cae: None,
            pme: None,
            only_startup: false,
            limit: 10,
        })
        .unwrap();
    assert_eq!(rk.entries.len(), 1);
    assert_eq!(rk.entries[0].nif, "504615947");

    // Comparação entre 2 NIFs
    let cmp = db
        .compare_nifs(&["501373357".into(), "504615947".into()])
        .unwrap();
    assert_eq!(cmp.len(), 2);
    assert!(cmp[0].found && cmp[1].found);
    assert_eq!(cmp[1].summary.as_ref().unwrap().base_anuncios_count, 1);

    // Batch com NIF válido, inexistente, singular (mascarado RGPD) e inválido com NIF pessoal em texto
    let batch = db
        .batch_summaries(&[
            "501373357".into(),
            "500391670".into(),
            "215123140".into(),
            "NIF 215 123 140".into(),
        ])
        .unwrap();
    assert_eq!(batch.len(), 4);
    assert_eq!(batch[0].status, BatchStatus::Ok);
    assert_eq!(batch[1].status, BatchStatus::NotFound);
    assert_eq!(batch[2].status, BatchStatus::FilteredRgpd);
    assert_eq!(batch[2].nif, "[NIF-RGPD]");
    assert_eq!(batch[3].status, BatchStatus::Invalid);
    assert_eq!(batch[3].nif, "NIF [NIF-RGPD]");
}

#[test]
fn loads_eu_fts_and_at_consignacao_across_lookup_search_rankings_and_compare() {
    let conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    register_sql_helpers(&conn).unwrap();

    conn.execute_batch(
        r#"
            INSERT INTO entidades (nif, kind, nome_principal, cae, sede, pme, pais)
            VALUES
                ('508633346', 'pessoa_coletiva', 'INL - LABORATORIO IBERICO', '72190', NULL, 0, 'Portugal'),
                ('501461108', 'administracao_publica', 'UNIVERSIDADE DE AVEIRO', '85420', 'Aveiro', 0, 'Portugal'),
                ('504152971', 'pessoa_coletiva', '31 DE MAIO ASSOC EDUCAÇÃO', NULL, NULL, NULL, 'Portugal');
            INSERT INTO entidade_nomes (nif, nome, fonte, prioridade)
            VALUES
                ('508633346', 'INL - LABORATORIO IBERICO', 'base', 15),
                ('501461108', 'UNIVERSIDADE DE AVEIRO', 'base', 15),
                ('504152971', '31 DE MAIO ASSOC EDUCAÇÃO', 'at_consignacao', 35);
            INSERT INTO eu_fts_grants (
                ano, nif, nome_beneficiario, ref_compromisso_legal, programa,
                coordenador, nfpo, ngo, project_id, acronimo, assunto,
                montante_contratado, montante_consumido, compromisso_total, cidade
            ) VALUES
                (2025, '508633346', 'INL', 'LC.100', 'Horizon Europe', 1, 1, 0, '101218811', 'DECIDE', 'Chip Innovation', 2000000.0, 800000.0, 5000000.0, 'Braga'),
                (2025, '501461108', 'UA',  'LC.100', 'Horizon Europe', 0, 1, 0, '101218811', 'DECIDE', 'Chip Innovation', 500000.0,  200000.0, 5000000.0, 'Aveiro');
            INSERT INTO at_consignacao (nif, ano, designacao, localidade, data_lista)
            VALUES
                ('504152971', 2024, '31 DE MAIO ASSOC', 'LISBOA', '2026-04-24'),
                ('504152971', 2025, '31 DE MAIO ASSOC', 'LISBOA', '2026-10-01'),
                ('501461108', 2023, 'UNIVERSIDADE DE AVEIRO', 'AVEIRO', '2026-04-24');
            "#,
    )
    .unwrap();
    crate::schema::finalize_canonical_and_fts(&conn).unwrap();

    let db = Database::from_connection(conn, ":memory:".into()).unwrap();

    // 508633346: EU FTS + parceiro de consórcio EU FTS (501461108)
    let p_inl = db.lookup_nif("508633346", 10).unwrap().unwrap();
    assert_eq!(p_inl.eu_fts.total_registos, 1);
    assert_eq!(p_inl.eu_fts.total_projetos_distintos, 1);
    assert!((p_inl.eu_fts.montante_contratado_total - 2_000_000.0).abs() < 1e-6);
    assert!((p_inl.eu_fts.montante_consumido_total - 800_000.0).abs() < 1e-6);
    assert!(p_inl.consignacao_irs.is_none());
    assert_eq!(p_inl.analise.top_parceiros_consorcio.len(), 1);
    assert_eq!(p_inl.analise.top_parceiros_consorcio[0].nif, "501461108");
    assert_eq!(
        p_inl.analise.top_parceiros_consorcio[0].fontes,
        vec!["EU FTS"]
    );

    // A localidade da lista de consignação não identifica uma sede.
    let p_assoc = db.lookup_nif("504152971", 10).unwrap().unwrap();
    assert_eq!(p_assoc.sede, None);
    assert_eq!(p_inl.sede, None);
    let cons = p_assoc.consignacao_irs.as_ref().unwrap();
    assert_eq!(cons.localidade.as_deref(), Some("LISBOA"));
    assert_eq!(cons.ultimo_ano, 2025);
    assert!(cons.ativo_ultimo_ano_disponivel);
    assert_eq!(cons.anos_autorizados, vec![2025, 2024]);

    // 501461108: Consignação só até 2023 (não ativo em 2025)
    let p_ua = db.lookup_nif("501461108", 10).unwrap().unwrap();
    let cons_ua = p_ua.consignacao_irs.as_ref().unwrap();
    assert_eq!(cons_ua.ultimo_ano, 2023);
    assert!(!cons_ua.ativo_ultimo_ano_disponivel);

    // Ranking EU FTS
    let rk = db
        .top_entities(&RankingFilter {
            source: RankingSource::EuFts,
            ano: Some(2025),
            imposto: None,
            papel: None,
            sede: None,
            cae: None,
            pme: None,
            only_startup: false,
            limit: 10,
        })
        .unwrap();
    assert_eq!(rk.entries.len(), 2);
    assert_eq!(rk.entries[0].nif, "508633346");
    assert!((rk.entries[0].valor_principal - 2_000_000.0).abs() < 1e-6);

    // Filtro de pesquisa por fonte eu-fts e consignacao
    let fts_hits = db
        .search_entities_filtered(&SearchFilter {
            fonte: Some(SearchSourceFilter::EuFts),
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(fts_hits.len(), 2);

    let cons_hits = db
        .search_entities_filtered(&SearchFilter {
            fonte: Some(SearchSourceFilter::Consignacao),
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(cons_hits.len(), 2);
    assert!(cons_hits.iter().all(|h| h.is_consignacao_irs));

    // Compare inclui eu_fts e is_consignacao_irs
    let cmp = db
        .compare_nifs(&["508633346".into(), "504152971".into()])
        .unwrap();
    assert_eq!(cmp[0].summary.as_ref().unwrap().eu_fts_registos_count, 1);
    assert!(cmp[1].summary.as_ref().unwrap().is_consignacao_irs);
}

#[test]
fn loads_gleif_level1_tiebreak_and_level2_corporate_group() {
    let conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    register_sql_helpers(&conn).unwrap();

    conn.execute_batch(
        r#"
            INSERT INTO entidades (nif, kind, nome_principal, pais)
            VALUES
                ('500100144', 'pessoa_coletiva', 'JERONIMO MARTINS SGPS SA', 'Portugal'),
                ('503215058', 'pessoa_coletiva', 'SUBSIDIARIA PT SA', 'Portugal');
            INSERT INTO gleif_entidades (
                lei, nif, legal_name, country, entity_status, registration_status,
                entity_category, legal_form_elf, legal_address, legal_city, legal_postal_code,
                last_update_date, bic, is_pt
            ) VALUES
                -- Duplicado mais antigo para testar desempate (deve escolher ISSUED em vez de DUPLICATE)
                ('213800DUPLICATE00001', '500100144', 'JM OLD DUP', 'PT', NULL, 'DUPLICATE', 'GENERAL', 'DFE5', NULL, 'LISBOA', NULL, '2026-12-01', NULL, 1),
                ('213800PARENTPT000001', '500100144', 'JERONIMO MARTINS SGPS SA', 'PT', 'ACTIVE', 'ISSUED', 'GENERAL', 'DFE5', 'RUA ACTOR ANTONIO SILVA 7', 'LISBOA', '1649-033', '2026-10-01', 'JMPTPTPLXXX', 1),
                ('213800CHILDPT0000002', '503215058', 'SUBSIDIARIA PT SA', 'PT', 'ACTIVE', 'ISSUED', 'GENERAL', 'DFE5', 'AV LIBERDADE 1', 'PORTO', '4000-001', '2026-09-01', NULL, 1),
                ('549300HOLDINGNL00003', NULL, 'HOLDING EUROPE B.V.', 'NL', 'ACTIVE', 'ISSUED', 'GENERAL', '54M6', NULL, 'AMSTERDAM', NULL, '2026-08-01', NULL, 0);
            INSERT INTO gleif_relacoes (child_lei, parent_lei, rel_type, rel_status, reg_status, start_date, ownership_pct)
            VALUES
                ('213800PARENTPT000001', '549300HOLDINGNL00003', 'IS_ULTIMATELY_CONSOLIDATED_BY', 'ACTIVE', 'PUBLISHED', '2019-01-01', 56.1),
                ('213800CHILDPT0000002', '213800PARENTPT000001', 'IS_DIRECTLY_CONSOLIDATED_BY', 'ACTIVE', 'PUBLISHED', '2020-01-01', 100.0);
            "#,
    )
    .unwrap();
    crate::schema::finalize_canonical_and_fts(&conn).unwrap();

    let db = Database::from_connection(conn, ":memory:".into()).unwrap();

    let p = db.lookup_nif("500100144", 10).unwrap().unwrap();
    let g = p.gleif.as_ref().unwrap();
    assert_eq!(g.lei, "213800PARENTPT000001");
    assert_eq!(g.bic.as_deref(), Some("JMPTPTPLXXX"));
    assert_eq!(p.sede.as_deref(), Some("LISBOA"));

    let grp = p.analise.grupo_economico.as_ref().unwrap();
    assert_eq!(grp.empresa_mae_ultima.len(), 1);
    assert_eq!(grp.empresa_mae_ultima[0].pais, "NL");
    assert_eq!(grp.empresa_mae_ultima[0].ownership_pct, Some(56.1));
    assert_eq!(grp.total_subsidiarias, 1);
    assert_eq!(grp.subsidiarias[0].nif.as_deref(), Some("503215058"));

    let gleif_hits = db
        .search_entities_filtered(&SearchFilter {
            fonte: Some(SearchSourceFilter::Gleif),
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(gleif_hits.len(), 2);
}

#[test]
fn loads_bpstat_sector_benchmark_and_ine_municipal_finances() {
    let conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    register_sql_helpers(&conn).unwrap();

    conn.execute_batch(
        r#"
            INSERT INTO entidades (nif, kind, nome_principal, cae, sede, pais)
            VALUES
                ('500391670', 'pessoa_coletiva', 'EMPRESA AGRO SA', '1111', 'Braga', 'Portugal'),
                ('506609553', 'pessoa_coletiva', 'MUNICÍPIO DE MONTEMOR-O-NOVO', '84113', 'Montemor-o-Novo', 'Portugal');
            INSERT INTO bpstat_setor_benchmarks (
                cae_cat_id, setor_nome, ano, num_empresas, margem_ebitda_pct,
                autonomia_financeira_pct, rendibilidade_cp_pct, endividamento_pct
            ) VALUES
                ('7638', 'Agricultura, floresta e pesca', 2025, 18000, 19.5, 44.2, 11.3, 55.8),
                ('7588', 'Total SNF', 2025, 490000, 13.8, 41.0, 10.5, 59.0);
            INSERT INTO ine_financas_municipais (
                nif, dico, municipio_nome, ano, receitas_total_eur, despesas_total_eur,
                receitas_proprias_pct, despesas_pessoal_pct, racio_rec_desp_nf_pct,
                peso_impostos_pct, receita_nf_por_habitante_eur
            ) VALUES
                ('506609553', '0706', 'Montemor-o-Novo', 2025, 25000000.0, 23500000.0, 38.4, 40.0, 106.4, 24.1, 1580.0);
            "#,
    )
    .unwrap();
    crate::schema::finalize_canonical_and_fts(&conn).unwrap();

    let db = Database::from_connection(conn, ":memory:".into()).unwrap();

    // Empresa com CAE '1111' -> normalizado para '01111' -> setor 7638 + sem finanças municipais
    let p_emp = db.lookup_nif("500391670", 10).unwrap().unwrap();
    assert_eq!(p_emp.cae.as_deref(), Some("01111"));
    assert!(p_emp.financas_municipais.is_none());
    let bm = p_emp.analise.benchmark_setor.as_ref().unwrap();
    assert_eq!(bm.cae_cat_id, "7638");
    assert_eq!(bm.setor.margem_ebitda_pct, Some(19.5));
    assert_eq!(
        bm.media_nacional_snf
            .as_ref()
            .and_then(|m| m.margem_ebitda_pct),
        Some(13.8)
    );

    // Município (CAE 84113 fora SNF -> sem benchmark BPstat, mas com Finanças Municipais INE)
    let p_mun = db.lookup_nif("506609553", 10).unwrap().unwrap();
    assert!(p_mun.analise.benchmark_setor.is_none());
    let fm = p_mun.financas_municipais.as_ref().unwrap();
    assert_eq!(fm.dico, "0706");
    assert_eq!(fm.ultimo_ano, 2025);
    assert_eq!(fm.ultimo.receitas_total_eur, Some(25_000_000.0));
    assert_eq!(fm.ultimo.receitas_proprias_pct, Some(38.4));

    // Filtro de pesquisa por fonte `municipios`
    let mun_hits = db
        .search_entities_filtered(&SearchFilter {
            fonte: Some(SearchSourceFilter::Municipios),
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(mun_hits.len(), 1);
    assert_eq!(mun_hits[0].nif, "506609553");
}

#[test]
fn aggregates_sector_and_region_summaries_with_bpstat_and_ine_finances() {
    let conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    register_sql_helpers(&conn).unwrap();

    conn.execute_batch(
        r#"
            INSERT INTO entidades (nif, kind, nome_principal, cae, sede, pme, pais)
            VALUES
                ('500391670', 'pessoa_coletiva', 'TECH ALPHA SA', '62010', 'Lisboa', 1, 'Portugal'),
                ('501373357', 'pessoa_coletiva', 'TECH BETA LDA', '62020', 'LISBOA', 1, 'Portugal'),
                ('504615947', 'pessoa_coletiva', 'METRO GRANDE SA', '62010', 'Grande Lisboa', 0, 'Portugal'),
                ('516010085', 'pessoa_coletiva', 'GAIA SOFT LDA', '62010', 'Vila Nova de Gaia', 1, 'Portugal');
            INSERT INTO startups (nif, firma, estatuto, file_date)
            VALUES ('500391670', 'TECH ALPHA SA', 'StartUp', '2025-01-01');
            INSERT INTO base_entidades_resumo (nif, designacao, num_contratos, tot_adjudicatario, tot_valor_adjudicatario, tot_adjudicante, tot_valor_adjudicante)
            VALUES
                ('500391670', 'TECH ALPHA SA', 5, 5, 500000.0, 0, 0.0),
                ('501373357', 'TECH BETA LDA', 2, 2, 120000.0, 0, 0.0);
            INSERT INTO pt2020_operacoes (codigo_operacao, programa_fonte, apoio_aprovado)
            VALUES ('POCI-01-TESTE', 'PT2020', 1000000.0);
            INSERT INTO pt2020_beneficiarios (codigo_operacao, nif, percentagem, principal)
            VALUES ('POCI-01-TESTE', '516010085', 80.0, 1);
            INSERT INTO bpstat_setor_benchmarks (
                cae_cat_id, setor_nome, ano, num_empresas, margem_ebitda_pct, autonomia_financeira_pct
            ) VALUES
                ('7584', 'Informação e comunicação (rev 4)', 2025, 21000, 19.6, 40.5);
            INSERT INTO ine_financas_municipais (
                nif, dico, municipio_nome, ano, receitas_total_eur, despesas_total_eur, receitas_proprias_pct
            ) VALUES
                ('500051070', '1106', 'Lisboa', 2025, 1261654000.0, 1143894000.0, 74.9);
            "#,
    )
    .unwrap();

    let db = Database::from_connection(conn, ":memory:".into()).unwrap();

    // Listagens globais
    let sectors = db.list_sectors(10).unwrap();
    assert_eq!(sectors.len(), 1);
    assert_eq!(sectors[0].cae_divisao, "62");
    assert_eq!(sectors[0].total_entidades, 4);

    let regions = db.list_regions(10).unwrap();
    assert_eq!(regions[0].total_entidades, 2); // Lisboa + LISBOA agrupados

    let members = db.cohort_members(Some("62"), Some("lísboa")).unwrap();
    assert_eq!(members.entidades.len(), 2);
    assert_eq!(members.entidades[0].nif, "500391670");
    assert!(members.entidades[0].is_startup);
    assert_eq!(
        members.entidades[0]
            .base_fornecedor
            .as_ref()
            .unwrap()
            .valor_eur,
        Some(500000.0)
    );
    assert!(members.entidades[0].base_comprador.is_none());
    assert_eq!(
        members.entidades[1]
            .base_fornecedor
            .as_ref()
            .unwrap()
            .registos,
        2
    );
    assert_eq!(
        db.cohort_members(Some("62010"), Some("Lisboa"))
            .unwrap()
            .entidades
            .len(),
        1
    );
    assert!(
        db.cohort_members(None, Some("Lis"))
            .unwrap()
            .entidades
            .is_empty()
    );
    assert_eq!(
        db.cohort_members(Some("62"), None).unwrap().entidades[3]
            .pt2020
            .as_ref()
            .unwrap()
            .valor_eur,
        Some(800000.0)
    );

    // Sector summary `62`
    let sec = db.sector_summary("62", 5).unwrap();
    assert_eq!(sec.cae_prefixo, "62");
    assert_eq!(sec.totais.total_entidades, 4);
    assert_eq!(sec.totais.entidades_pme, 3);
    assert_eq!(sec.totais.entidades_startup, 1);
    assert!((sec.totais.base_adjudicatario_eur - 620_000.0).abs() < 1e-6);
    assert_eq!(sec.totais.pt2020_entidades, 1);
    assert!((sec.totais.pt2020_quota_estimada_eur - 800_000.0).abs() < 1e-6);
    // 516010085 tem 800k€ de PT2020 > 500k€ BASE de 500391670 -> deve ser #1!
    assert_eq!(sec.top_entidades[0].nif, "516010085");
    assert_eq!(sec.top_entidades[1].nif, "500391670");
    assert_eq!(
        sec.benchmark_setor.as_ref().map(|b| b.cae_cat_id.as_str()),
        Some("7584")
    );

    // Region summary exata `Lisboa` (junta Lisboa + LISBOA, NÃO mistura Grande Lisboa, e carrega INE Lisboa)
    let reg = db.region_summary("Lisboa", 5).unwrap();
    assert_eq!(reg.correspondencia, "exata");
    assert_eq!(reg.totais.total_entidades, 2);
    assert_eq!(
        reg.financas_municipais.as_ref().map(|f| f.dico.as_str()),
        Some("1106")
    );

    // Region summary parcial `Gaia` -> Vila Nova de Gaia
    let reg_p = db.region_summary("Gaia", 5).unwrap();
    assert_eq!(reg_p.correspondencia, "parcial");
    assert_eq!(reg_p.totais.total_entidades, 1);
    assert_eq!(reg_p.sede_canonica, "Vila Nova de Gaia");

    // Garante ausência de panic quando `entidades.cae` contém texto UTF-8 multi-byte (ex.: "Não aplicável")
    db.conn
        .execute(
            "INSERT INTO entidades (nif, kind, nome_principal, cae, sede, pme, pais) VALUES ('500100144', 'pessoa_coletiva', 'UTF8 CAE SA', 'Não aplicável', 'Vila Nova de Gaia', 0, 'Portugal')",
            [],
        )
        .unwrap();
    let reg_utf8 = db.region_summary("Gaia", 5).unwrap();
    assert_eq!(reg_utf8.totais.total_entidades, 2);
    assert!(reg_utf8.top_caes.iter().any(|c| c.chave == "Nã"));
}

#[test]
fn schema_v9_populates_sede_fold_and_preserves_cp1252_sanitization_and_base_mod_parity() {
    assert_eq!(ascii_prefix_upper_bound("62").as_deref(), Some("63"));
    assert_eq!(ascii_prefix_upper_bound("69").as_deref(), Some("6:"));
    assert_eq!(ascii_prefix_upper_bound(""), None);
    assert_eq!(ascii_prefix_upper_bound("Évora"), None);

    let conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    conn.execute_batch(
        r#"
            INSERT INTO entidades (nif, kind, nome_principal, cae, sede, pme, pais)
            VALUES
                ('500391670', 'pessoa_coletiva', 'EMPRESA \u0093ALFA\u0094 SA', '62010', 'Évora', 1, 'Portugal'),
                ('501373357', 'pessoa_coletiva', 'BETA TECH LDA', '62020', 'EVORA', 1, 'Portugal');
            INSERT INTO base_contratos (id_contrato, ano, tipo_procedimento, objeto, preco_contratual, prazo_execucao)
            VALUES
                ('C1', 2025, 'Concurso público', 'Obra 1', 100000.0, 100),
                ('C2', 2025, 'Ajuste direto', 'Obra 2', 50000.0, 60);
            INSERT INTO base_contrato_partes (id_contrato, nif, papel)
            VALUES
                ('C1', '500391670', 'adjudicatario'),
                ('C2', '500391670', 'adjudicatario');
            INSERT INTO base_modificacoes (id_contrato, ano, data_modificacao, preco_alterado, prazo_alterado)
            VALUES
                ('C1', 2025, '2025-05-01', 130000.0, 150),
                ('C2', 2025, '2025-06-01', NULL, NULL);
            "#,
    )
    .unwrap();
    // Usa finalize_canonical_and_fts para preencher `sede_fold` + `meta.sede_fold_ready`
    crate::schema::finalize_canonical_and_fts(&conn).unwrap();

    let db = Database::from_connection(conn, ":memory:".into()).unwrap();
    assert!(
        db.caps.use_sede_fold,
        "v9 após finalize deve ativar o caminho indexado sede_fold"
    );

    let reg = db.region_summary("Evora", 10).unwrap();
    assert_eq!(reg.correspondencia, "exata");
    assert_eq!(reg.totais.total_entidades, 2);

    let regions = db.list_regions(10).unwrap();
    assert_eq!(regions.len(), 1);
    assert_eq!(regions[0].total_entidades, 2);

    // Ranking base-mod deve contar ambos os contratos modificados (incluindo C2 com delta 0)
    // e somar a derrapagem líquida de +30 000 € / +50 dias.
    let rk = db
        .top_entities(&RankingFilter {
            source: RankingSource::BaseModificacoes,
            ano: Some(2025),
            imposto: None,
            papel: Some("adjudicatario".into()),
            sede: Some("Evora".into()),
            cae: Some("62".into()),
            pme: Some(true),
            only_startup: false,
            limit: 10,
        })
        .unwrap();
    assert_eq!(rk.entries.len(), 1);
    assert_eq!(rk.entries[0].nif, "500391670");
    assert_eq!(rk.entries[0].registos, 2);
    assert!((rk.entries[0].valor_principal - 30000.0).abs() < 1e-6);
    assert_eq!(rk.entries[0].valor_secundario, Some(50.0));

    // Pesquisa filter-only por base-mod (caminho rápido a partir de base_modificacoes)
    let hits = db
        .search_entities_filtered(&SearchFilter {
            cpv: None,
            query: None,
            sede: Some("evora".into()),
            cae: Some("62".into()),
            pme: Some(true),
            only_startup: false,
            fonte: Some(SearchSourceFilter::BaseModificacoes),
            limit: 10,
        })
        .unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].nif, "500391670");
}

#[test]
fn prr_counts_projects_once_and_adds_all_instalments_per_role() {
    let conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    register_sql_helpers(&conn).unwrap();
    conn.execute_batch(
        r#"
        INSERT INTO entidades (nif,kind,nome_principal,cae) VALUES
          ('501373357','pessoa_coletiva','Alfa','62010'),
          ('504615947','pessoa_coletiva','Beta','61100');
        INSERT INTO prr_projetos (cd_projeto,ds_projeto,valor_aprovado,valor_pago) VALUES
          ('01/C15-i05/2021.P1','Alfa',180,55),
          ('01/C15-i05/2021.P2','Beta',100,25);
        INSERT INTO prr_entidades (cd_projeto,nif,papel_entidade,valor_contratado,valor_pago) VALUES
          ('01/C15-i05/2021.P1','501373357','Beneficiário Final',60,25),
          ('01/C15-i05/2021.P1','501373357','Beneficiário Final',60,25),
          ('01/C15-i05/2021.P1','504615947','Beneficiário Final',60,5),
          ('01/C15-i05/2021.P2','501373357','Beneficiário Final',100,25),
          ('01/C15-i05/2021.P2','501373357','Fornecedor',180,0),
          ('01/C15-i05/2021.P2','501373357','Fornecedor',10,NULL),
          ('SEM-FICHA','501373357','Parceiro',NULL,NULL);
        "#,
    )
    .unwrap();
    let db = Database::from_connection(conn, ":memory:".into()).unwrap();
    let ids = ["501373357".to_owned(), "504615947".to_owned()];
    let first = db.load_prr(&ids[0], 1).unwrap();
    assert_eq!(first.totais_por_papel.len(), 3);
    let total = &first.totais_por_papel[0];
    assert_eq!(total.papel, "Beneficiário Final");
    assert_eq!(total.num_projetos, 2);
    assert_eq!((total.valor_contratado, total.valor_pago), (220.0, 75.0));
    assert_eq!(first.projetos.len(), 1);
    let project = &first.projetos[0];
    assert_eq!(project.cd_projeto, "01/C15-i05/2021.P1");
    assert_eq!(project.aviso_codigo.as_deref(), Some("01/C15-i05/2021"));
    assert_eq!(project.entidade_valor_contratado, Some(120.0));
    assert_eq!(project.entidade_valor_pago, Some(50.0));
    assert_eq!(project.projeto_valor_aprovado_total, Some(180.0));
    let full = db.load_prr(&ids[0], 10).unwrap();
    assert_eq!(full.projetos.len(), 4);
    assert_eq!(full.projetos[2].entidade_valor_contratado, Some(190.0));
    assert_eq!(full.projetos[2].entidade_valor_pago, Some(0.0));
    assert_eq!(full.projetos[3].entidade_valor_contratado, None);
    assert_eq!(full.projetos[3].aviso_codigo, None);
    let compact = db.batch_summaries(&ids).unwrap();
    let comparison = db.compare_nifs(&ids).unwrap();
    for row in [&compact[0].summary, &comparison[0].summary] {
        let item = row.as_ref().unwrap();
        assert_eq!(item.prr_projetos_count, 2);
        assert_eq!(item.prr_beneficiario_final_eur, 220.0);
    }
    for cae in [None, Some("620".into())] {
        let filter = RankingFilter {
            source: RankingSource::Prr,
            ano: None,
            imposto: None,
            papel: None,
            sede: None,
            cae,
            pme: None,
            only_startup: false,
            limit: 10,
        };
        let ranks = db.top_entities(&filter).unwrap();
        let top = &ranks.entries[0];
        assert_eq!(top.nif, ids[0]);
        assert_eq!(top.registos, 2);
        assert_eq!(top.valor_principal, 220.0);
        assert_eq!(top.valor_secundario, Some(75.0));
        let suppliers = db
            .top_entities(&RankingFilter {
                papel: Some("Fornecedor".to_owned()),
                ..filter
            })
            .unwrap();
        assert_eq!(suppliers.entries[0].registos, 1);
        assert_eq!(suppliers.entries[0].valor_principal, 190.0);
    }
}

#[test]
fn incomplete_pt2020_shares_are_not_assigned_to_the_whole_consortium() {
    let c = Connection::open_in_memory().unwrap();
    init_schema(&c).unwrap();
    c.execute_batch("
      INSERT INTO entidades (nif,kind,nome_principal,cae) VALUES
        ('501373357','pessoa_coletiva','ALFA SA','62010'),
        ('504615947','pessoa_coletiva','BETA SA','62020');
      INSERT INTO pt2020_operacoes (codigo_operacao,programa_fonte,apoio_aprovado,apoio_executado) VALUES
        ('PT-1','PT2020',500,400),('PT-2','PT2020',10000,5000),('PT-3','PT2020',900,NULL);
      INSERT INTO pt2020_beneficiarios(codigo_operacao,nif,principal,percentagem) VALUES
        ('PT-1','501373357',1,10.25),('PT-1','501373357',1,9.75),
        ('PT-2','501373357',1,12),('PT-2','501373357',1,NULL),
        ('PT-2','504615947',0,NULL),('PT-3','501373357',0,0);
    ").unwrap();
    let db = Database::from_connection(c, ":memory:".into()).unwrap();
    let ids = ["501373357".to_owned(), "504615947".to_owned()];
    let first = db.load_pt2020(&ids[0], 1).unwrap();
    assert_eq!(
        (first.total_operacoes, first.operacoes_sem_percentagem),
        (3, 1)
    );
    assert_eq!(
        (first.aprovado_estimado(), first.executado_estimado()),
        (Some(100.), Some(80.))
    );
    assert_eq!(
        (
            first.operacoes_sem_aprovado_estimado,
            first.operacoes_sem_executado_estimado
        ),
        (1, 2)
    );
    assert!(!first.cobertura_completa());
    assert_eq!(first.operacoes.len(), 1);
    assert_eq!(first.operacoes[0].codigo_operacao, "PT-2");
    assert_eq!(first.operacoes[0].percentagem, None);
    let encoded = serde_json::to_value(&first).unwrap();
    assert_eq!(encoded["operacoes_sem_aprovado_estimado"], 1);
    assert_eq!(encoded["operacoes_sem_executado_estimado"], 2);
    let absent = db.load_pt2020("500051070", 1).unwrap();
    let encoded = serde_json::to_value(&absent).unwrap();
    assert!(encoded.get("operacoes_sem_percentagem").is_none());
    assert!(encoded.get("operacoes_sem_executado_estimado").is_none());
    assert!(encoded.get("operacoes_sem_aprovado_estimado").is_none());
    let restored: super::Pt2020Summary = serde_json::from_value(encoded).unwrap();
    assert!(restored.cobertura_completa());
    let alpha = db.lookup_nif(&ids[0], 10).unwrap().unwrap();
    let rows = &alpha.pt2020.operacoes;
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[1].aprovado_estimado(), Some(0.));
    assert_eq!(rows[2].aprovado_estimado(), Some(100.));
    let beta = db.load_pt2020(&ids[1], 0).unwrap();
    assert_eq!(
        (beta.aprovado_estimado(), beta.executado_estimado()),
        (None, None)
    );
    assert_eq!(beta.total_operacoes, 1);
    for f in [
        crate::report::ReportFormat::Html,
        crate::report::ReportFormat::Markdown,
    ] {
        let doc = crate::report::render_entity_report(&alpha, f);
        assert!(doc.contains("Sem percentagem em 1 de 3 operações"));
        assert!(doc.contains("Parte estimada"));
    }
    let batch = db.batch_summaries(&ids).unwrap();
    let comparison = db.compare_nifs(&ids).unwrap();
    for summary in [&batch[0].summary, &comparison[0].summary] {
        let row = summary.as_ref().unwrap();
        assert_eq!(
            (
                row.pt2020_operacoes_count,
                row.pt2020_quota_estimada_eur,
                row.pt2020_sem_estimativa_count
            ),
            (3, 100., 1)
        );
    }
    let sector = db.sector_summary("62", 10).unwrap();
    assert_eq!(sector.totais.pt2020_quota_estimada_eur, 100.);
    for cae in [None, Some("620".into())] {
        let ranks = db
            .top_entities(&RankingFilter {
                source: RankingSource::Pt2020,
                ano: None,
                imposto: None,
                papel: None,
                sede: None,
                cae,
                pme: None,
                only_startup: false,
                limit: 10,
            })
            .unwrap();
        let top = &ranks.entries[0];
        assert_eq!(top.nif, ids[0]);
        assert_eq!(
            (top.registos, top.valor_principal, top.valor_secundario),
            (3, 100., Some(80.))
        );
    }
}

#[test]
fn cohort_members_preserve_unknown_quotas_and_distinguish_zero_from_no_activity() {
    let conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    register_sql_helpers(&conn).unwrap();
    conn.execute_batch(r#"
        INSERT INTO entidades (nif,kind,nome_principal,cae,sede) VALUES
          ('500391670','pessoa_coletiva','ALFA','62010','Évora'),
          ('501373357','pessoa_coletiva','BETA','62020','EVORA'),
          ('504615947','pessoa_coletiva','OUTRA','62020',NULL),
          ('516010085','pessoa_coletiva','SEM CAE',NULL,'Setúbal');
        INSERT INTO pt2020_operacoes (codigo_operacao, programa_fonte, apoio_aprovado)
          VALUES ('A','PT2020',500.0), ('B','PT2020',900.0), ('C','PT2020',NULL), ('D','MAR2020',0.0);
        INSERT INTO pt2020_beneficiarios(codigo_operacao,nif,percentagem,principal)
          VALUES ('A','500391670',NULL,1),('B','501373357',10,1),('C','501373357',20,0),
                 ('D','504615947',100,1);
    "#).unwrap();
    let db = Database::from_connection(conn, ":memory:".into()).unwrap();
    assert!(db.cohort_members(None, None).is_err());
    assert!(db.cohort_members(Some("%"), None).is_err());
    assert!(db.cohort_members(Some("62"), Some("  ")).is_err());
    let group = db.cohort_members(Some("62"), None).unwrap();
    assert_eq!(
        (
            group.total_na_base,
            group.com_sede,
            group.com_cae,
            group.com_sede_e_cae
        ),
        (4, 3, 3, 2)
    );
    let rows = group.entidades;
    assert_eq!(rows.len(), 3);
    let unknown = rows[0].pt2020.as_ref().unwrap();
    assert_eq!(
        (unknown.registos, unknown.valor_eur, unknown.parcial),
        (1, None, true)
    );
    let partial = rows[1].pt2020.as_ref().unwrap();
    assert_eq!(
        (partial.registos, partial.valor_eur, partial.parcial),
        (2, Some(90.0), true)
    );
    let zero = rows[2].pt2020.as_ref().unwrap();
    assert_eq!(
        (zero.registos, zero.valor_eur, zero.parcial),
        (1, Some(0.0), false)
    );
    assert!(rows[2].prr_final.is_none());
    let evora = db.cohort_members(None, Some("evora")).unwrap();
    assert_eq!(evora.entidades.len(), 2);
}

#[test]
fn value_gaps_survive_detail_limits_and_leave_the_default_comparison_unchanged() {
    let conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    register_sql_helpers(&conn).unwrap();
    conn.execute_batch(r#"
        INSERT INTO entidades(nif,kind,nome_principal) VALUES
          ('508633346','pessoa_coletiva','ALFA'),('501461108','pessoa_coletiva','BETA');
        INSERT INTO base_anuncios(id_anuncio,nif_entidade,ano,preco_base) VALUES
          ('A1','508633346',2025,NULL),('A2','508633346',2025,0),('A3','501461108',2025,NULL);
        INSERT INTO eu_fts_grants(ano,nif,programa,nome_beneficiario,ref_compromisso_legal,montante_contratado,montante_estimado,montante_consumido)
        VALUES (2025,'508633346','A','ALFA','1',NULL,100,NULL),
          (2025,'508633346','A','ALFA','2',NULL,NULL,0),
          (2025,'508633346','B','ALFA','3',200,123,100);
    "#).unwrap();
    let db = Database::from_connection(conn, ":memory:".into()).unwrap();
    let ids = vec!["508633346".to_owned(), "501461108".to_owned()];
    let original = db.compare_nifs(&ids).unwrap();
    assert!(
        serde_json::to_value(&original).unwrap()[0]
            .get("cobertura")
            .is_none()
    );
    let detail = db.compare_with_coverage(&ids, true).unwrap();
    let c = detail[0].cobertura.as_ref().unwrap();
    assert_eq!(
        (
            c.anuncios_sem_preco_base,
            c.eu_fts_sem_contratado_ou_estimado,
            c.eu_fts_sem_consumido
        ),
        (1, 1, 1)
    );
    assert_eq!(
        serde_json::to_value(&original[0].summary).unwrap(),
        serde_json::to_value(&detail[0].summary).unwrap()
    );
    let all = db.lookup_nif(&ids[0], 3).unwrap().unwrap().eu_fts;
    let values: Vec<_> = all
        .registos
        .iter()
        .map(|g| {
            (
                g.format_contracted(|x| x.to_string()),
                g.format_consumed(|x| x.to_string()),
            )
        })
        .collect();
    assert_eq!(
        values,
        [
            ("200".into(), "100".into()),
            ("100 (est.)".into(), "—".into()),
            ("—".into(), "0".into())
        ]
    );
    let profile = db.lookup_nif(&ids[0], 1).unwrap().unwrap();
    let notices = profile.portal_base.anuncios;
    assert_eq!(notices.registos.len(), 1);
    assert_eq!(notices.format_prices(|x| x.to_string()), "0 (1 de 2)");
    let eu = profile.eu_fts;
    assert_eq!(eu.registos.len(), 1);
    assert_eq!(eu.format_contracted(|x| x.to_string()), "300 (2 de 3)");
    assert_eq!(eu.format_consumed(|x| x.to_string()), "100 (2 de 3)");
    assert!(!eu.comparable());
    let first = eu
        .totais_por_programa
        .iter()
        .find(|r| r.programa == "A")
        .unwrap();
    assert_eq!(
        (
            first.num_registos,
            first.sem_contratado_ou_estimado,
            first.sem_consumido
        ),
        (2, 1, 1)
    );
    let empty = db.lookup_nif(&ids[1], 1).unwrap().unwrap();
    assert_eq!(
        empty.portal_base.anuncios.format_prices(|x| x.to_string()),
        "Sem valor (0 de 1)"
    );
}
