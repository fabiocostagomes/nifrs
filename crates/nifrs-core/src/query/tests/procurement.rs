use rusqlite::Connection;

use crate::query::{Database, RankingFilter, RankingSource, register_sql_helpers};
use crate::schema::init_schema;

#[test]
fn computes_modifications_and_rankings_without_double_counting() {
    let conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    register_sql_helpers(&conn).unwrap();

    conn.execute_batch(
        r#"
            INSERT INTO entidades (nif, kind, nome_principal, cae, sede, pme, pais)
            VALUES
                ('501373357', 'pessoa_coletiva', 'EMPRESA ALFA SA', '62010', 'Évora', 1, 'Portugal'),
                ('504615947', 'pessoa_coletiva', 'EMPRESA BETA SA', '61100', 'Porto', 0, 'Portugal');
            INSERT INTO startups (nif, firma, estatuto, file_date)
            VALUES ('501373357', 'EMPRESA ALFA SA', 'StartUp', '2025-01-01');
            INSERT INTO base_contratos (id_contrato, ano, objeto, preco_contratual, prazo_execucao)
            VALUES ('100', 2026, 'Obra A', 100000.0, 100);
            INSERT INTO base_contrato_partes (id_contrato, nif, papel, designacao, pme)
            VALUES
                ('100', '501373357', 'adjudicatario', 'EMPRESA ALFA SA', 1),
                ('100', '501373357', 'adjudicatario', 'EMPRESA ALFA SA', 1);
            INSERT INTO base_modificacoes (id_contrato, ano, data_modificacao, tipo_ato, fundamento, preco_alterado, prazo_alterado)
            VALUES
                ('100', 2026, '2026-03-01', 'Acordo', 'Adenda 1', 120000.0, 130),
                ('100', 2026, '2026-06-01', 'Acordo', 'Adenda 2', 150000.0, 180);
            INSERT INTO beneficios_fiscais_tipos (id, imposto, sub_imposto, categoria, beneficio)
            VALUES (1, 'IRC', NULL, 'Deduções à Coleta', 'SIFIDE II');
            INSERT INTO beneficios_fiscais (ano, nif, tipo_id, valor, retgs)
            VALUES (2025, '501373357', 1, 50000.0, 0), (2025, '504615947', 1, 200000.0, 1);
            "#,
    )
    .unwrap();

    let db = Database::from_connection(conn, ":memory:".into()).unwrap();

    let prof = db.lookup_nif("501373357", 10).unwrap().unwrap();
    assert_eq!(prof.portal_base.modificacoes.total_modificacoes, 2);
    assert_eq!(prof.portal_base.modificacoes.total_contratos_modificados, 1);
    // Usa a última modificação (150k - 100k = 50k, 180 - 100 = 80 dias), não soma 20k+50k
    assert!((prof.portal_base.modificacoes.delta_preco_total - 50000.0).abs() < 1e-6);
    assert_eq!(prof.portal_base.modificacoes.delta_prazo_dias_total, 80);
    let c0 = &prof.portal_base.como_adjudicatario.contratos[0];
    assert_eq!(c0.num_modificacoes, 2);
    assert_eq!(c0.delta_preco, Some(50000.0));
    assert_eq!(c0.delta_preco_pct, Some(50.0));
    assert_eq!(c0.delta_prazo_dias, Some(80));

    // Ranking BF 2025 IRC sem filtro PME
    let r_all = db
        .top_entities(&RankingFilter {
            source: RankingSource::Bf,
            ano: Some(2025),
            imposto: Some("IRC".into()),
            papel: None,
            sede: None,
            cae: None,
            pme: None,
            only_startup: false,
            limit: 10,
        })
        .unwrap();
    assert_eq!(r_all.entries.len(), 2);
    assert_eq!(r_all.entries[0].nif, "504615947");

    // Ranking BF 2025 apenas Startups + PME + Évora (testa normalização Unicode/acentos)
    let r_filtered = db
        .top_entities(&RankingFilter {
            source: RankingSource::Bf,
            ano: Some(2025),
            imposto: Some("IRC".into()),
            papel: None,
            sede: Some("evora".into()),
            cae: Some("620".into()),
            pme: Some(true),
            only_startup: true,
            limit: 10,
        })
        .unwrap();
    assert_eq!(r_filtered.entries.len(), 1);
    assert_eq!(r_filtered.entries[0].nif, "501373357");

    // Ranking BASE deduplica contratos repetidos em base_contrato_partes (100k, não 200k)
    let r_base = db
        .top_entities(&RankingFilter {
            source: RankingSource::Base,
            ano: Some(2026),
            imposto: None,
            papel: Some("adjudicatario".into()),
            sede: None,
            cae: None,
            pme: None,
            only_startup: false,
            limit: 10,
        })
        .unwrap();
    assert_eq!(r_base.entries.len(), 1);
    assert!((r_base.entries[0].valor_principal - 100000.0).abs() < 1e-6);

    // Ranking derrapagens BASE
    let r_mod = db
        .top_entities(&RankingFilter {
            source: RankingSource::BaseModificacoes,
            ano: Some(2026),
            imposto: None,
            papel: Some("adjudicatario".into()),
            sede: None,
            cae: None,
            pme: None,
            only_startup: false,
            limit: 10,
        })
        .unwrap();
    assert_eq!(r_mod.entries.len(), 1);
    assert!((r_mod.entries[0].valor_principal - 50000.0).abs() < 1e-6);
}

#[test]
fn loads_nivel1_fields_without_treating_execution_or_nuts_as_seat() {
    let conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    register_sql_helpers(&conn).unwrap();

    conn.execute_batch(
        r#"
            INSERT INTO entidades (nif, kind, nome_principal)
            VALUES
                ('501373357', 'pessoa_coletiva', 'EMPRESA ALFA SA'),
                ('504615947', 'pessoa_coletiva', 'EMPRESA BETA SA');
            INSERT INTO entidade_nomes (nif, nome, fonte, prioridade)
            VALUES
                ('501373357', 'EMPRESA ALFA SA', 'base', 15),
                ('504615947', 'EMPRESA BETA SA', 'pt2020', 30);
            INSERT INTO prr_projetos (cd_projeto, ds_projeto, valor_aprovado, nota_final_candidatura)
            VALUES ('PRR-1', 'Projeto Verde', 100000.0, 4.65);
            INSERT INTO prr_entidades (cd_projeto, nif, ds_entidade, papel_entidade, valor_contratado)
            VALUES ('PRR-1', '501373357', 'EMPRESA ALFA SA', 'Beneficiário Final', 100000.0);
            INSERT INTO pt2030_operacoes (
                codigo_operacao, nome, cofinanciamento_pct, custo_elegivel_executado,
                objetivo_estrategico, objetivo_especifico, aviso_designacao, nota_candidatura,
                data_inicio, data_inicio_prevista, fundo_aprovado
            ) VALUES (
                'PT2030-1', 'Inovação', 60.0, 45000.0, 'Europa mais competitiva',
                'PMEs inovadoras', 'Aviso SI Inovação', 4.8, '2025-02-01', '2025-01-15', 60000.0
            );
            INSERT INTO pt2030_entidades (codigo_operacao, nif, designacao, papel, percentagem, fundo_aprovado)
            VALUES ('PT2030-1', '501373357', 'EMPRESA ALFA SA', 'Beneficiário Principal', 100.0, 60000.0);
            INSERT INTO pt2020_operacoes (
                codigo_operacao, programa_fonte, designacao, natureza_investimento,
                nif_principal, apoio_aprovado, nuts2, distrito, concelho
            ) VALUES (
                'PT2020-1', 'PT2020', 'Qualificação', 'Investimento produtivo',
                '504615947', 50000.0, 'Norte', 'Braga', 'Guimarães'
            );
            INSERT INTO pt2020_beneficiarios (codigo_operacao, nif, designacao, percentagem, principal)
            VALUES ('PT2020-1', '504615947', 'EMPRESA BETA SA', 100.0, 1);
            INSERT INTO base_contratos (
                id_contrato, ano, objeto, preco_base, preco_contratual,
                data_decisao_adjudicacao, data_fecho, tipo_fim_contrato,
                fundamentacao, fundamento_ajuste_direto, criterios_materiais,
                regime, tipo_mec, id_anuncio, n_anuncio, acordo_quadro,
                centralizado, compra_conjunta, ecologico, num_concorrentes, num_convidados,
                causas_altera_preco, causas_altera_prazo, link_pecas
            ) VALUES (
                '200', 2025, 'Serviços Cloud', 100000.0, 80000.0,
                '2025-01-10', '2025-12-31', 'Cumprimento integral',
                'Art. 20.º CCP', 'Ausência recursos', 0,
                'Regime geral', 'PRR Lei 30/2021', '999', '123/2025', 'AQ-1 - TI',
                1, 0, 1, 4, 5, 'Revisão', 'Prorrogação', 'https://base.gov.pt/pecas'
            );
            INSERT INTO base_contrato_partes (id_contrato, nif, papel, designacao, pme, nuts_desc)
            VALUES ('200', '501373357', 'adjudicatario', 'EMPRESA ALFA SA', 1, 'Grande Lisboa');
            INSERT INTO base_modificacoes (
                id_contrato, ano, data_modificacao, tipo_ato, fundamento,
                preco_alterado, prazo_alterado, subcontratados, justif_nao_escrito
            ) VALUES (
                '200', 2025, '2025-06-01', 'Acordo', 'Adenda',
                88000.0, 400, '509257585 - Subcontratada SA', 'Art. 95.º'
            );
            "#,
    )
    .unwrap();

    crate::schema::finalize_canonical_and_fts(&conn).unwrap();

    let db = Database::from_connection(conn, ":memory:".into()).unwrap();

    // A região NUTS do BASE é contexto territorial, não uma sede.
    let p1 = db.lookup_nif("501373357", 10).unwrap().unwrap();
    assert_eq!(p1.sede, None);
    assert_eq!(
        p1.contexto.as_ref().unwrap().regioes_base,
        ["Grande Lisboa"]
    );
    assert_eq!(p1.prr.projetos[0].nota_final_candidatura, Some(4.65));
    let op30 = &p1.pt2030.operacoes[0];
    assert_eq!(op30.cofinanciamento_pct, Some(60.0));
    assert_eq!(op30.custo_elegivel_executado, Some(45000.0));
    assert_eq!(op30.nota_candidatura, Some(4.8));
    assert_eq!(op30.aviso_designacao.as_deref(), Some("Aviso SI Inovação"));
    let c = &p1.portal_base.como_adjudicatario.contratos[0];
    assert_eq!(c.preco_base, Some(100000.0));
    assert_eq!(c.variacao_vs_base_pct, Some(-20.0));
    assert_eq!(c.num_concorrentes, Some(4));
    assert_eq!(c.num_convidados, Some(5));
    assert_eq!(c.ecologico, Some(true));
    assert_eq!(c.centralizado, Some(true));
    assert_eq!(c.n_anuncio.as_deref(), Some("123/2025"));
    let m = &p1.portal_base.modificacoes.registos[0];
    assert_eq!(
        m.subcontratados.as_deref(),
        Some("509257585 - Subcontratada SA")
    );
    assert_eq!(m.justif_nao_escrito.as_deref(), Some("Art. 95.º"));

    // 504615947 mantém a localização na operação PT2020 sem a confundir com a sede canónica
    let p2 = db.lookup_nif("504615947", 10).unwrap().unwrap();
    assert_eq!(p2.sede, None);
    assert_eq!(
        p2.pt2020.operacoes[0].concelho.as_deref(),
        Some("Guimarães")
    );
    assert_eq!(p2.pt2020.operacoes[0].distrito.as_deref(), Some("Braga"));
    assert_eq!(
        p2.pt2020.operacoes[0].natureza_investimento.as_deref(),
        Some("Investimento produtivo")
    );
}

#[test]
fn reads_legacy_v3_database_without_nivel1_columns() {
    let conn = Connection::open_in_memory().unwrap();
    register_sql_helpers(&conn).unwrap();
    conn.execute_batch(
        r#"
            CREATE TABLE entidades (nif TEXT PRIMARY KEY, kind TEXT NOT NULL, nome_principal TEXT NOT NULL, cae TEXT, sede TEXT, pme INTEGER, pais TEXT);
            CREATE TABLE entidade_nomes (nif TEXT NOT NULL, nome TEXT NOT NULL, fonte TEXT NOT NULL, prioridade INTEGER NOT NULL DEFAULT 50);
            CREATE TABLE startups (nif TEXT PRIMARY KEY, firma TEXT NOT NULL, estatuto TEXT NOT NULL, file_date TEXT);
            CREATE TABLE pt2030_operacoes (codigo_operacao TEXT PRIMARY KEY, nome TEXT, programa TEXT, fundo_sigla TEXT, estado TEXT, data_inicio TEXT, data_conclusao_prevista TEXT, fundo_aprovado REAL);
            CREATE TABLE pt2030_entidades (id INTEGER PRIMARY KEY, codigo_operacao TEXT NOT NULL, nif TEXT NOT NULL, papel TEXT, percentagem REAL, valor_contratualizado REAL, fundo_aprovado REAL, fundo_executado REAL, fundo_pago REAL);
            CREATE TABLE pt2020_operacoes (codigo_operacao TEXT PRIMARY KEY, programa_fonte TEXT NOT NULL, designacao TEXT, programa_operacional TEXT, fundo_sigla TEXT, estado TEXT, apoio_aprovado REAL, apoio_executado REAL, data_conclusao_efetiva TEXT);
            CREATE TABLE pt2020_beneficiarios (id INTEGER PRIMARY KEY, codigo_operacao TEXT NOT NULL, nif TEXT NOT NULL, percentagem REAL, principal INTEGER);
            CREATE TABLE prr_projetos (cd_projeto TEXT PRIMARY KEY, ds_projeto TEXT, cd_investimento TEXT, valor_aprovado REAL, valor_pago REAL, dt_inicio TEXT, dt_efetiva_conclusao TEXT);
            CREATE TABLE prr_entidades (id INTEGER PRIMARY KEY, cd_projeto TEXT NOT NULL, nif TEXT NOT NULL, papel_entidade TEXT, valor_contratado REAL, valor_pago REAL);
            CREATE TABLE prr_contratualizacao (id INTEGER PRIMARY KEY, cd_contrato TEXT, ds_contrato TEXT, cd_investimento TEXT, nif TEXT NOT NULL, dt_assinatura TEXT, montante_contratualizado REAL, valor_transferido REAL, valor_pago REAL, estado TEXT);
            CREATE TABLE base_entidades_resumo (nif TEXT PRIMARY KEY, num_contratos INTEGER, tot_adjudicatario INTEGER, tot_valor_adjudicatario REAL, tot_adjudicante INTEGER, tot_valor_adjudicante REAL);
            CREATE TABLE base_contratos (id_contrato TEXT PRIMARY KEY, ano INTEGER, tipo_procedimento TEXT, objeto TEXT, data_celebracao TEXT, data_publicacao TEXT, preco_contratual REAL, preco_total_efetivo REAL, estado TEXT, cpv TEXT, prazo_execucao INTEGER, prr_linked INTEGER NOT NULL DEFAULT 0);
            CREATE TABLE base_contrato_partes (id INTEGER PRIMARY KEY, id_contrato TEXT NOT NULL, nif TEXT NOT NULL, papel TEXT NOT NULL);
            CREATE TABLE base_modificacoes (id INTEGER PRIMARY KEY, id_contrato TEXT NOT NULL, ano INTEGER, data_modificacao TEXT, data_publicacao TEXT, tipo_ato TEXT, fundamento TEXT, preco_alterado REAL, prazo_alterado INTEGER);
            CREATE TABLE subvencoes (id INTEGER PRIMARY KEY, ano INTEGER NOT NULL, tipo TEXT NOT NULL, nif_concedente TEXT, nome_concedente TEXT, nif_beneficiario TEXT, valor REAL, data_decisao TEXT, finalidade TEXT);
            CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            INSERT INTO entidades VALUES ('501373357', 'pessoa_coletiva', 'EMPRESA LEGACY', NULL, NULL, NULL, 'Portugal');
            INSERT INTO base_contratos VALUES ('1', 2025, 'Ajuste direto', 'Serviço', '2025-01-01', '2025-01-02', 5000.0, NULL, NULL, NULL, 30, 0);
            INSERT INTO base_contrato_partes VALUES (1, '1', '501373357', 'adjudicatario');
            "#,
    )
    .unwrap();

    let db = Database::from_connection(conn, ":memory:".into()).unwrap();
    let prof = db.lookup_nif("501373357", 10).unwrap().unwrap();
    assert_eq!(prof.portal_base.como_adjudicatario.contratos.len(), 1);
    assert_eq!(
        prof.portal_base.como_adjudicatario.contratos[0].preco_base,
        None
    );
}

#[test]
fn computes_procurement_signals_and_partner_network_accurately() {
    let conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    register_sql_helpers(&conn).unwrap();

    conn.execute_batch(
        r#"
            INSERT INTO entidades (nif, kind, nome_principal, cae, sede, pme, pais)
            VALUES
                ('501373357', 'pessoa_coletiva', 'FORNECEDOR ALFA SA', '62010', 'Lisboa', 1, 'Portugal'),
                ('500051054', 'administracao_publica', 'MUNICIPIO COMPRADOR A', NULL, 'Almada', 0, 'Portugal'),
                ('504615947', 'pessoa_coletiva', 'PARCEIRO CONSORCIO B', '61100', 'Porto', 0, 'Portugal'),
                ('600052737', 'administracao_publica', 'INTERMEDIARIO PRR', NULL, 'Lisboa', 0, 'Portugal');
            -- 2 contratos BASE como adjudicatário: 1 Ajuste Direto (100k, base 100k, modificado) + 1 Concurso Público (100k, base 125k -> -20%, 5 conc., ecológico)
            INSERT INTO base_contratos (
                id_contrato, ano, tipo_procedimento, objeto, preco_base, preco_contratual,
                num_concorrentes, num_convidados, ecologico, tipo_mec
            ) VALUES
                ('C1', 2026, 'Ajuste Direto Regime Geral', 'Serviço A', 100000.0, 100000.0, NULL, 1, 0, NULL),
                ('C2', 2026, 'Concurso público', 'Serviço B', 125000.0, 100000.0, 5, NULL, 1, 'PRR Lei 30/2021');
            -- Duplicação propositada em C1 para verificar deduplicação
            INSERT INTO base_contrato_partes (id_contrato, nif, papel, designacao)
            VALUES
                ('C1', '501373357', 'adjudicatario', 'FORNECEDOR ALFA SA'),
                ('C1', '501373357', 'adjudicatario', 'FORNECEDOR ALFA SA'),
                ('C1', '500051054', 'adjudicante', 'MUNICIPIO COMPRADOR A'),
                ('C2', '501373357', 'adjudicatario', 'FORNECEDOR ALFA SA'),
                ('C2', '500051054', 'adjudicante', 'MUNICIPIO COMPRADOR A');
            INSERT INTO base_modificacoes (id_contrato, ano, data_modificacao, preco_alterado)
            VALUES ('C1', 2026, '2026-06-01', 110000.0);
            -- PRR consórcio: 501373357 e 504615947 são Beneficiário Final; 600052737 é Beneficiário Intermediário (deve ser excluído!)
            INSERT INTO prr_projetos (cd_projeto, ds_projeto, valor_aprovado)
            VALUES ('PRR-X', 'Agenda Conjunta', 500000.0);
            INSERT INTO prr_entidades (cd_projeto, nif, ds_entidade, papel_entidade, valor_contratado)
            VALUES
                ('PRR-X', '501373357', 'FORNECEDOR ALFA SA', 'Beneficiário Final', 200000.0),
                ('PRR-X', '504615947', 'PARCEIRO CONSORCIO B', 'Beneficiário Final', 300000.0),
                ('PRR-X', '600052737', 'INTERMEDIARIO PRR', 'Beneficiário Intermediário', 500000.0);
            -- PT2030 consórcio partilhado com o mesmo parceiro B
            INSERT INTO pt2030_operacoes (codigo_operacao, nome, fundo_aprovado)
            VALUES ('PT30-X', 'Op Conjunta', 300000.0);
            INSERT INTO pt2030_entidades (codigo_operacao, nif, designacao, fundo_aprovado)
            VALUES
                ('PT30-X', '501373357', 'FORNECEDOR ALFA SA', 150000.0),
                ('PT30-X', '504615947', 'PARCEIRO CONSORCIO B', 150000.0);
            -- Subvenção IGF concedida pelo Município A
            INSERT INTO subvencoes (ano, tipo, nif_concedente, nome_concedente, nif_beneficiario, nome_beneficiario, valor)
            VALUES (2025, 'subvencao', '500051054', 'MUNICIPIO COMPRADOR A', '501373357', 'FORNECEDOR ALFA SA', 25000.0);
            "#,
    )
    .unwrap();

    let db = Database::from_connection(conn, ":memory:".into()).unwrap();

    let report = db.entity_analytics("501373357", 10).unwrap().unwrap();
    let sig = report.analise.base_como_adjudicatario.as_ref().unwrap();
    assert_eq!(sig.total_contratos, 2);
    assert!((sig.valor_total - 200000.0).abs() < 1e-6);
    assert_eq!(sig.ajustes_diretos_count, 1);
    assert_eq!(sig.ajustes_diretos_pct, 50.0);
    assert_eq!(sig.concursos_count, 1);
    assert_eq!(sig.concursos_pct, 50.0);
    // Média entre 0% (C1) e -20% (C2) = -10.0%
    assert_eq!(sig.variacao_media_vs_base_pct, Some(-10.0));
    assert_eq!(sig.media_concorrentes, Some(5.0));
    assert_eq!(sig.media_convidados, Some(1.0));
    assert_eq!(sig.contratos_modificados_count, 1);
    assert_eq!(sig.contratos_modificados_pct, 50.0);
    assert_eq!(sig.contratos_ecologicos_count, 1);
    assert_eq!(sig.contratos_regime_especial_count, 1);
    assert_eq!(sig.concentracao_top1_pct, Some(100.0));
    assert_eq!(sig.concentracao_top3_pct, Some(100.0));

    // Top comprador BASE = 500051054 (2 contratos, 200k, 100%)
    assert_eq!(report.analise.top_compradores_base.len(), 1);
    assert_eq!(report.analise.top_compradores_base[0].nif, "500051054");
    assert_eq!(report.analise.top_compradores_base[0].contagem, 2);

    // Parceiros consórcio: apenas 504615947 (PRR + PT2030 = 2 projetos), nunca o intermediário 600052737!
    assert_eq!(report.analise.top_parceiros_consorcio.len(), 1);
    let cp = &report.analise.top_parceiros_consorcio[0];
    assert_eq!(cp.nif, "504615947");
    assert_eq!(cp.contagem, 2);
    assert_eq!(cp.fontes, vec!["PRR", "PT2030"]);

    // Concedentes IGF
    assert_eq!(report.analise.top_concedentes_igf.len(), 1);
    assert_eq!(report.analise.top_concedentes_igf[0].nif, "500051054");
    assert_eq!(
        report.analise.top_concedentes_igf[0].quota_valor_pct,
        Some(100.0)
    );
}

#[test]
fn computes_top3_concentration_union_independently_of_top_limit() {
    let conn = Connection::open_in_memory().unwrap();
    register_sql_helpers(&conn).unwrap();
    crate::schema::init_schema(&conn).unwrap();

    conn.execute_batch(
        r#"
            INSERT INTO entidades (nif, kind, nome_principal) VALUES
                ('501373357', 'pessoa_coletiva', 'FORNECEDOR ALFA SA'),
                ('500051054', 'entidade_publica', 'COMPRADOR A'),
                ('504615947', 'pessoa_coletiva', 'COMPRADOR B'),
                ('500391670', 'pessoa_coletiva', 'COMPRADOR C'),
                ('516010085', 'pessoa_coletiva', 'COMPRADOR D');

            -- C1 (60€) tem dois compradores em conjunto (A + B), C2 (30€) tem C, C3 (10€) tem D. Total = 100€.
            INSERT INTO base_contratos (id_contrato, ano, tipo_procedimento, preco_contratual)
            VALUES
                ('C1', 2026, 'Concurso público', 60.0),
                ('C2', 2026, 'Concurso limitado por prévia qualificação', 30.0),
                ('C3', 2026, 'Ajuste Direto', 10.0);

            INSERT INTO base_contrato_partes (id_contrato, nif, papel) VALUES
                ('C1', '501373357', 'adjudicatario'),
                ('C1', '500051054', 'adjudicante'),
                ('C1', '504615947', 'adjudicante'),
                ('C2', '501373357', 'adjudicatario'),
                ('C2', '500391670', 'adjudicante'),
                ('C3', '501373357', 'adjudicatario'),
                ('C3', '516010085', 'adjudicante');
            "#,
    )
    .unwrap();

    let db = Database::from_connection(conn, ":memory:".into()).unwrap();

    // Com top = 1, a lista visível devolve apenas 1 comprador, mas Top-3 deve continuar a ser
    // a união exata de {A, B, C} sobre C1 + C2 = 90% (nunca 100% por dupla contagem nem 60% por truncar a top=1).
    let report = db.entity_analytics("501373357", 1).unwrap().unwrap();
    assert_eq!(report.analise.top_compradores_base.len(), 1);
    let sig = report.analise.base_como_adjudicatario.as_ref().unwrap();
    assert_eq!(sig.concursos_count, 2);
    assert_eq!(sig.concentracao_top1_pct, Some(60.0));
    assert_eq!(sig.concentracao_top3_pct, Some(90.0));
}

#[test]
fn computes_procurement_indicators_for_split_direct_awards_modifications_single_bidder_and_concentration()
 {
    let conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();
    register_sql_helpers(&conn).unwrap();

    conn.execute_batch(
        r#"
            INSERT INTO entidades (nif, kind, nome_principal, cae, sede, pais)
            VALUES
                ('500051070', 'pessoa_coletiva', 'MUNICÍPIO TESTE', '84113', 'Lisboa', 'Portugal'),
                ('500391670', 'pessoa_coletiva', 'FORNECEDOR SERVIÇOS LDA', '62010', 'Lisboa', 'Portugal'),
                ('504615947', 'pessoa_coletiva', 'CONSTRUTORA OBRAS SA', '41200', 'Porto', 'Portugal');

            -- 3 ajustes diretos de serviços abaixo de 20k€ no mesmo ano com o mesmo fornecedor (soma 46k€ > 20k€)
            -- + 1 ajuste direto com criterios_materiais = 1 (deve ser excluído do cluster)
            -- + 2 empreitadas abaixo de 30k€ no mesmo ano com outro fornecedor (soma 46k€ > 30k€)
            -- + 2 concursos públicos (1 com concorrente único, 1 com 3 concorrentes)
            INSERT INTO base_contratos (
                id_contrato, ano, tipo_procedimento, tipo_contrato, objeto,
                preco_contratual, prazo_execucao, criterios_materiais, num_concorrentes
            ) VALUES
                ('AD1', 2025, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 'Consultoria A', 18000.0, 90, 0, 1),
                ('AD2', 2025, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 'Consultoria B', 15000.0, 90, 0, 1),
                ('AD3', 2025, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 'Consultoria C', 13000.0, 90, 0, 1),
                ('AD_MAT', 2025, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 'Exclusivo', 19000.0, 90, 1, 1),
                ('EMP1', 2025, 'Ajuste Direto Regime Geral', 'Empreitadas de obras públicas', 'Obra 1', 24000.0, 60, 0, 1),
                ('EMP2', 2025, 'Ajuste Direto Regime Geral', 'Empreitadas de obras públicas', 'Obra 2', 22000.0, 60, 0, 1),
                ('CP1', 2025, 'Concurso público', 'Aquisição de serviços', 'Concurso Único', 200000.0, 365, 0, 1),
                ('CP2', 2025, 'Concurso público', 'Aquisição de serviços', 'Concurso Normal', 100000.0, 100, 0, 3);

            INSERT INTO base_contrato_partes (id_contrato, nif, papel, designacao) VALUES
                ('AD1', '500051070', 'adjudicante', 'MUNICÍPIO TESTE'),
                ('AD1', '500391670', 'adjudicatario', 'FORNECEDOR SERVIÇOS LDA'),
                ('AD2', '500051070', 'adjudicante', 'MUNICÍPIO TESTE'),
                ('AD2', '500391670', 'adjudicatario', 'FORNECEDOR SERVIÇOS LDA'),
                ('AD3', '500051070', 'adjudicante', 'MUNICÍPIO TESTE'),
                ('AD3', '500391670', 'adjudicatario', 'FORNECEDOR SERVIÇOS LDA'),
                ('AD_MAT', '500051070', 'adjudicante', 'MUNICÍPIO TESTE'),
                ('AD_MAT', '500391670', 'adjudicatario', 'FORNECEDOR SERVIÇOS LDA'),
                ('EMP1', '500051070', 'adjudicante', 'MUNICÍPIO TESTE'),
                ('EMP1', '504615947', 'adjudicatario', 'CONSTRUTORA OBRAS SA'),
                ('EMP2', '500051070', 'adjudicante', 'MUNICÍPIO TESTE'),
                ('EMP2', '504615947', 'adjudicatario', 'CONSTRUTORA OBRAS SA'),
                ('CP1', '500051070', 'adjudicante', 'MUNICÍPIO TESTE'),
                ('CP1', '500391670', 'adjudicatario', 'FORNECEDOR SERVIÇOS LDA'),
                ('CP2', '500051070', 'adjudicante', 'MUNICÍPIO TESTE'),
                ('CP2', '500391670', 'adjudicatario', 'FORNECEDOR SERVIÇOS LDA');

            -- Modificações: CP1 sobe +30% (último preço = 260k); CP2 estende prazo em +200d
            INSERT INTO base_modificacoes (id_contrato, ano, data_modificacao, preco_alterado, prazo_alterado) VALUES
                ('CP1', 2025, '2025-05-01', 220000.0, 365),
                ('CP1', 2025, '2025-09-01', 260000.0, 365),
                ('CP2', 2025, '2025-08-01', 100000.0, 300);
            "#,
    )
    .unwrap();

    let db = Database::from_connection(conn, ":memory:".into()).unwrap();

    let report = db.entity_analytics("500051070", 10).unwrap().unwrap();
    let ind = report.analise.indicadores_contratacao.as_ref().unwrap();

    // 2 clusters de ajustes diretos acima do limiar: 3 serviços (46k, excluindo AD_MAT) + 2 empreitadas (46k)
    assert_eq!(ind.ajustes_diretos_acima_limiar.len(), 2);
    let serv = ind
        .ajustes_diretos_acima_limiar
        .iter()
        .find(|c| c.categoria == "bens_servicos")
        .unwrap();
    assert_eq!(serv.num_contratos, 3);
    assert!((serv.valor_total - 46_000.0).abs() < 1e-6);
    assert_eq!(serv.limiar_ccp_eur, 20_000.0);

    let emp = ind
        .ajustes_diretos_acima_limiar
        .iter()
        .find(|c| c.categoria == "empreitada")
        .unwrap();
    assert_eq!(emp.num_contratos, 2);
    assert!((emp.valor_total - 46_000.0).abs() < 1e-6);
    assert_eq!(emp.limiar_ccp_eur, 30_000.0);

    // 2 derrapagens relevantes (CP1 +30% preço, CP2 +200d prazo)
    assert_eq!(ind.derrapagens_relevantes.len(), 2);
    let d_cp1 = ind
        .derrapagens_relevantes
        .iter()
        .find(|d| d.id_contrato == "CP1")
        .unwrap();
    assert_eq!(d_cp1.delta_preco_pct, Some(30.0));
    assert_eq!(d_cp1.num_modificacoes, 2);
    let d_cp2 = ind
        .derrapagens_relevantes
        .iter()
        .find(|d| d.id_contrato == "CP2")
        .unwrap();
    assert_eq!(d_cp2.delta_prazo_dias, Some(200));

    // Concursos com concorrente único: 1 de 2 (50.0%, 200k€)
    let sb = ind
        .concursos_concorrente_unico_adjudicante
        .as_ref()
        .unwrap();
    assert_eq!(sb.total_concursos_com_dados, 2);
    assert_eq!(sb.concursos_1_concorrente, 1);
    assert_eq!(sb.pct_1_concorrente, 50.0);
    assert!((sb.valor_1_concorrente - 200_000.0).abs() < 1e-6);

    // Concentração elevada no fornecedor 500391670 (> 80% do valor total)
    assert_eq!(ind.concentracoes_elevadas.len(), 1);
    assert_eq!(ind.concentracoes_elevadas[0].contraparte_nif, "500391670");
    assert!(ind.concentracoes_elevadas[0].quota_valor_pct >= 70.0);

    // Testa que 69,96% (que arredonda para 70,0%) NÃO dispara alerta de concentração (>= 70% bruto)
    let conn2 = Connection::open_in_memory().unwrap();
    init_schema(&conn2).unwrap();
    register_sql_helpers(&conn2).unwrap();
    conn2
        .execute_batch(
            r#"
                INSERT INTO entidades (nif, kind, nome_principal, pais) VALUES
                    ('500051070', 'pessoa_coletiva', 'COMPRADOR', 'Portugal'),
                    ('500391670', 'pessoa_coletiva', 'PARCEIRO A', 'Portugal'),
                    ('504615947', 'pessoa_coletiva', 'PARCEIRO B', 'Portugal');
                INSERT INTO base_contratos (id_contrato, ano, tipo_procedimento, preco_contratual) VALUES
                    ('C1', 2025, 'Consulta Prévia', 23320.0),
                    ('C2', 2025, 'Consulta Prévia', 23320.0),
                    ('C3', 2025, 'Consulta Prévia', 23320.0),
                    ('C4', 2025, 'Consulta Prévia', 15020.0),
                    ('C5', 2025, 'Consulta Prévia', 15020.0);
                INSERT INTO base_contrato_partes (id_contrato, nif, papel) VALUES
                    ('C1', '500051070', 'adjudicante'), ('C1', '500391670', 'adjudicatario'),
                    ('C2', '500051070', 'adjudicante'), ('C2', '500391670', 'adjudicatario'),
                    ('C3', '500051070', 'adjudicante'), ('C3', '500391670', 'adjudicatario'),
                    ('C4', '500051070', 'adjudicante'), ('C4', '504615947', 'adjudicatario'),
                    ('C5', '500051070', 'adjudicante'), ('C5', '504615947', 'adjudicatario');
                "#,
        )
        .unwrap();
    let db2 = Database::from_connection(conn2, ":memory:".into()).unwrap();
    let rep2 = db2.entity_analytics("500051070", 5).unwrap().unwrap();
    assert!(
        rep2.analise
            .indicadores_contratacao
            .as_ref()
            .is_none_or(|i| i.concentracoes_elevadas.is_empty()),
        "69.96% bruto não deve disparar alerta de concentração >= 70%"
    );
}

#[test]
fn phase1_kahan_ccp_threshold_dedup_adjudicatarios_and_orphan_rankings() {
    let dir = std::env::temp_dir().join(format!(
        "nifrs-phase1-edge-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let db_path = dir.join("edge.sqlite");
    {
        let conn = Connection::open(&db_path).unwrap();
        crate::schema::init_schema(&conn).unwrap();
        conn.execute_batch(
            r#"
                INSERT INTO entidades (nif, kind, nome_principal) VALUES
                    ('500391670', 'pessoa_coletiva', 'FORNECEDOR EXATO SA'),
                    ('501373357', 'pessoa_coletiva', 'CO-ADJUDICATARIO SA'),
                    ('600000001', 'administracao_publica', 'ENTIDADE PUBLICA');

                -- 1) Contraexemplos exatos de soma f64 (ambos somam exatamente 20000.00 EUR):
                --    2025: 16358.37 + 2857.25 + 784.38 == 20000.00
                --    2024: 2364.78 + 16652.33 + 982.89 == 20000.00 (em f64 compensado dá 20000.000000000004!)
                -- Nenhum dos dois deve disparar alerta CCP (limiar é estritamente > 20000.00).
                INSERT INTO base_contratos (id_contrato, ano, tipo_procedimento, tipo_contrato, preco_contratual, criterios_materiais) VALUES
                    ('EX1', 2025, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 16358.37, 0),
                    ('EX2', 2025, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 2857.25, 0),
                    ('EX3', 2025, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 784.38, 0),
                    ('EX4', 2024, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 2364.78, 0),
                    ('EX5', 2024, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 16652.33, 0),
                    ('EX6', 2024, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 982.89, 0),
                    -- 2) Contrato com adjudicatário duplicado em base_contrato_partes + co-adjudicatário
                    ('DUP1', 2025, 'Concurso público', 'Aquisição de serviços', 10000.0, 0),
                    -- 3) Frações de cêntimo e sub-micro-euro:
                    --    2023: 10000.004 + 10000.004 = 20000.008 > 20000.0 (deve disparar alerta CCP)
                    --    2022: 19999.996 (< 20000.0, elegível) + 1.0 = 20000.996 > 20000.0 (deve disparar alerta CCP)
                    --    2021: 10000.0000004 + 10000.0000004 = 20000.0000008 > 20000.0 (deve disparar alerta CCP)
                    --    2020: 10000.0 + 10000.0 + 1e-25 > 20000.0 (resíduo sub-10^-18 deve disparar alerta CCP)
                    ('FR1', 2023, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 10000.004, 0),
                    ('FR2', 2023, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 10000.004, 0),
                    ('FR3', 2022, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 19999.996, 0),
                    ('FR4', 2022, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 1.0, 0),
                    ('FR5', 2021, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 10000.0000004, 0),
                    ('FR6', 2021, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 10000.0000004, 0),
                    ('FR7', 2020, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 10000.0, 0),
                    ('FR8', 2020, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 10000.0, 0),
                    ('FR9', 2020, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 1e-25, 0);

                INSERT INTO base_contrato_partes (id_contrato, nif, papel) VALUES
                    ('EX1', '500391670', 'adjudicatario'), ('EX1', '600000001', 'adjudicante'),
                    ('EX2', '500391670', 'adjudicatario'), ('EX2', '600000001', 'adjudicante'),
                    ('EX3', '500391670', 'adjudicatario'), ('EX3', '600000001', 'adjudicante'),
                    ('EX4', '500391670', 'adjudicatario'), ('EX4', '600000001', 'adjudicante'),
                    ('EX5', '500391670', 'adjudicatario'), ('EX5', '600000001', 'adjudicante'),
                    ('EX6', '500391670', 'adjudicatario'), ('EX6', '600000001', 'adjudicante'),
                    -- DUP1 repete 500391670 duas vezes + 501373357 uma vez -> 2 adjudicatários distintos
                    ('DUP1', '500391670', 'adjudicatario'),
                    ('DUP1', '500391670', 'adjudicatario'),
                    ('DUP1', '501373357', 'adjudicatario'),
                    ('DUP1', '600000001', 'adjudicante'),
                    ('DUP1', '600000001', 'adjudicante'),
                    ('FR1', '501373357', 'adjudicatario'), ('FR1', '600000001', 'adjudicante'),
                    ('FR2', '501373357', 'adjudicatario'), ('FR2', '600000001', 'adjudicante'),
                    ('FR3', '501373357', 'adjudicatario'), ('FR3', '600000001', 'adjudicante'),
                    ('FR4', '501373357', 'adjudicatario'), ('FR4', '600000001', 'adjudicante'),
                    ('FR5', '501373357', 'adjudicatario'), ('FR5', '600000001', 'adjudicante'),
                    ('FR6', '501373357', 'adjudicatario'), ('FR6', '600000001', 'adjudicante'),
                    ('FR7', '501373357', 'adjudicatario'), ('FR7', '600000001', 'adjudicante'),
                    ('FR8', '501373357', 'adjudicatario'), ('FR8', '600000001', 'adjudicante'),
                    ('FR9', '501373357', 'adjudicatario'), ('FR9', '600000001', 'adjudicante');

                -- 3) NIF órfão em subvencoes (valor 100 > entidade válida 50) + papel com espaços
                INSERT INTO subvencoes (ano, tipo, nif_concedente, nif_beneficiario, valor) VALUES
                    (2025, 'subvencao', '999999990', '999999990', 100.0),
                    (2025, 'subvencao', '600000001', '500391670', 50.0);

                -- 4) tipo_id órfão em beneficios_fiscais + NIF órfão
                INSERT INTO beneficios_fiscais_tipos (id, imposto, beneficio) VALUES (1, 'IRC', 'SIFIDE');
                INSERT INTO beneficios_fiscais (ano, nif, tipo_id, valor) VALUES
                    (2025, '999999990', 1, 500.0),
                    (2025, '500391670', 999, 1000.0),
                    (2025, '500391670', 1, 200.0);
                "#,
        )
        .unwrap();
    }

    let db = Database::open_readonly(&db_path).unwrap();
    let prof = db.lookup_nif("500391670", 10).unwrap().unwrap();
    // Total deduplicado: 20000 (2025) + 20000 (2024) + 10000 (DUP1) = 50000 (não 60000)
    assert_eq!(prof.portal_base.como_adjudicatario.total_no_periodo, 7);
    assert!(
        (prof
            .portal_base
            .como_adjudicatario
            .valor_total_contratos_no_periodo
            - 50_000.0)
            .abs()
            < 1e-9
    );
    // DUP1 tem 2 adjudicatários distintos (não 3 linhas brutas)
    let dup1 = prof
        .portal_base
        .como_adjudicatario
        .contratos
        .iter()
        .find(|c| c.id_contrato == "DUP1")
        .unwrap();
    assert_eq!(dup1.num_adjudicatarios, 2);
    // A repetição do comprador volta a produzir o par de fornecedores,
    // mesmo quando as duas ocorrências de um NIF não são adjacentes.
    let buyer = db
        .load_base_and_analytics_unified("600000001", 0, 0, 5, 5, false)
        .unwrap();
    let vendor = buyer
        .top_fornecedores_base
        .iter()
        .find(|p| p.nif == "500391670")
        .unwrap();
    assert_eq!(vendor.contagem, 7);
    assert_eq!(vendor.valor_total, 50_000.0);
    // 16358.37 + 2857.25 + 784.38 == 20000.00 e 2364.78 + 16652.33 + 982.89 == 20000.00 -> zero alertas CCP
    let ad_alerts = prof
        .analise
        .indicadores_contratacao
        .as_ref()
        .map(|i| i.ajustes_diretos_acima_limiar.len())
        .unwrap_or(0);
    assert_eq!(ad_alerts, 0);

    // Frações de cêntimo e sub-micro-euro preservadas:
    // 2023: 10000.004 + 10000.004 = 20000.008 (apresentado 20000.01)
    // 2022: 19999.996 (< 20000.0, elegível) + 1.0 = 20000.996 (apresentado 20001.00)
    // 2021: 10000.0000004 + 10000.0000004 = 20000.0000008 (alerta mesmo abaixo do micro-euro)
    // 2020: 10000.0 + 10000.0 + 1e-25 > 20000.0 (alerta preservando resíduo sub-10^-18)
    let prof_frac = db.lookup_nif("501373357", 10).unwrap().unwrap();
    let frac_alerts = &prof_frac
        .analise
        .indicadores_contratacao
        .as_ref()
        .expect("esperava indicadores de contratação")
        .ajustes_diretos_acima_limiar;
    assert_eq!(
        frac_alerts.len(),
        4,
        "todos os 4 clusters com frações decimais acima do limiar devem alertar"
    );
    assert!(
        frac_alerts
            .iter()
            .any(|c| c.ano == 2023 && (c.valor_total - 20000.01).abs() < 1e-6)
    );
    assert!(
        frac_alerts
            .iter()
            .any(|c| c.ano == 2022 && (c.valor_total - 20001.00).abs() < 1e-6)
    );
    assert!(frac_alerts.iter().any(|c| c.ano == 2021));
    assert!(frac_alerts.iter().any(|c| c.ano == 2020));

    // Ranking IGF com limit=1 e NIF órfão de maior valor deve devolver a entidade válida
    let rk_igf = db
        .top_entities(&RankingFilter {
            source: RankingSource::Igf,
            ano: Some(2025),
            imposto: None,
            papel: Some("concedente ".into()),
            sede: None,
            cae: None,
            pme: None,
            only_startup: false,
            limit: 1,
        })
        .unwrap();
    assert_eq!(rk_igf.entries.len(), 1);
    assert_eq!(rk_igf.entries[0].nif, "600000001");
    assert!((rk_igf.entries[0].valor_principal - 50.0).abs() < 1e-6);

    // Ranking BF com limit=1 exclui tanto o NIF órfão (500) como o tipo_id órfão (1000)
    let rk_bf = db
        .top_entities(&RankingFilter {
            source: RankingSource::Bf,
            ano: Some(2025),
            imposto: None,
            papel: None,
            sede: None,
            cae: None,
            pme: None,
            only_startup: false,
            limit: 1,
        })
        .unwrap();
    assert_eq!(rk_bf.entries.len(), 1);
    assert_eq!(rk_bf.entries[0].nif, "500391670");
    assert!((rk_bf.entries[0].valor_principal - 200.0).abs() < 1e-6);

    let _ = std::fs::remove_dir_all(&dir);
}
