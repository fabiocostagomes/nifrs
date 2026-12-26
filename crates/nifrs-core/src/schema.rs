use rusqlite::Connection;

use crate::error::Result;

pub const SCHEMA_VERSION: u32 = 9;

/// Inicializa o esquema SQLite em 3 camadas (canónica + fontes relacionais + proveniência).
pub fn init_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        PRAGMA foreign_keys = OFF;
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA temp_store = MEMORY;
        PRAGMA cache_size = -64000;

        -- =====================================================
        -- CAMADA 1: ENTIDADES CANÓNICAS + PESQUISA FTS5
        -- =====================================================
        CREATE TABLE IF NOT EXISTS entidades (
            nif             TEXT PRIMARY KEY,
            kind            TEXT NOT NULL,
            nome_principal  TEXT NOT NULL,
            cae             TEXT,
            sede            TEXT,
            pme             INTEGER,
            pais            TEXT,
            sede_fold       TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_entidades_cae_nif
            ON entidades(cae, nif) WHERE cae IS NOT NULL;
        CREATE INDEX IF NOT EXISTS idx_entidades_sede_fold_nif
            ON entidades(sede_fold, nif) WHERE sede_fold IS NOT NULL;

        CREATE TABLE IF NOT EXISTS entidade_nomes (
            nif             TEXT NOT NULL,
            nome            TEXT NOT NULL,
            fonte           TEXT NOT NULL,
            prioridade      INTEGER NOT NULL DEFAULT 50,
            PRIMARY KEY (nif, nome, fonte)
        );
        CREATE INDEX IF NOT EXISTS idx_entidade_nomes_nif ON entidade_nomes(nif);

        CREATE VIRTUAL TABLE IF NOT EXISTS entidades_fts USING fts5(
            nif UNINDEXED,
            nome_principal,
            nomes_alt,
            tokenize='unicode61 remove_diacritics 2'
        );

        -- =====================================================
        -- CAMADA 2: TABELAS RELACIONAIS POR FONTE OFICIAL
        -- =====================================================

        -- 2.1 Estatuto Startup Portugal
        CREATE TABLE IF NOT EXISTS startups (
            nif             TEXT PRIMARY KEY,
            firma           TEXT NOT NULL,
            estatuto        TEXT NOT NULL,
            file_date       TEXT
        );

        -- 2.2 PT2030 (AD&C)
        CREATE TABLE IF NOT EXISTS pt2030_operacoes (
            codigo_operacao         TEXT PRIMARY KEY,
            nome                    TEXT,
            programa                TEXT,
            fundo_sigla             TEXT,
            area_tematica           TEXT,
            modalidade              TEXT,
            cae_codigo              TEXT,
            cae_designacao          TEXT,
            estado                  TEXT,
            aviso_codigo            TEXT,
            data_inicio             TEXT,
            data_inicio_prevista    TEXT,
            data_conclusao_prevista TEXT,
            data_conclusao_efetiva  TEXT,
            custo_elegivel_aprovado REAL,
            custo_elegivel_executado REAL,
            cofinanciamento_pct     REAL,
            objetivo_estrategico    TEXT,
            objetivo_especifico     TEXT,
            aviso_designacao        TEXT,
            nota_candidatura        REAL,
            fundo_aprovado          REAL,
            fundo_executado         REAL,
            fundo_pago              REAL
        );

        CREATE TABLE IF NOT EXISTS pt2030_entidades (
            id                      INTEGER PRIMARY KEY AUTOINCREMENT,
            codigo_operacao         TEXT NOT NULL,
            nif                     TEXT NOT NULL,
            designacao              TEXT,
            papel                   TEXT,
            percentagem             REAL,
            valor_contratualizado   REAL,
            fundo_aprovado          REAL,
            fundo_executado         REAL,
            fundo_pago              REAL
        );
        CREATE INDEX IF NOT EXISTS idx_pt2030_ent_nif ON pt2030_entidades(nif, fundo_aprovado, fundo_pago);
        CREATE INDEX IF NOT EXISTS idx_pt2030_ent_op  ON pt2030_entidades(codigo_operacao);

        -- 2.3 PT2020 + MAR2020 (AD&C)
        CREATE TABLE IF NOT EXISTS pt2020_operacoes (
            codigo_operacao         TEXT PRIMARY KEY,
            programa_fonte          TEXT NOT NULL,
            designacao              TEXT,
            programa_operacional    TEXT,
            fundo_sigla             TEXT,
            dominio_tematico        TEXT,
            area_tematica           TEXT,
            natureza_investimento   TEXT,
            estado                  TEXT,
            nif_principal           TEXT,
            apoio_aprovado          REAL,
            apoio_executado         REAL,
            data_conclusao_prevista TEXT,
            data_conclusao_efetiva  TEXT,
            nuts2                   TEXT,
            distrito                TEXT,
            concelho                TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_pt2020_op_nif ON pt2020_operacoes(nif_principal);

        CREATE TABLE IF NOT EXISTS pt2020_beneficiarios (
            id                      INTEGER PRIMARY KEY AUTOINCREMENT,
            codigo_operacao         TEXT NOT NULL,
            nif                     TEXT NOT NULL,
            designacao              TEXT,
            percentagem             REAL,
            principal               INTEGER
        );
        CREATE INDEX IF NOT EXISTS idx_pt2020_ben_nif ON pt2020_beneficiarios(nif);
        CREATE INDEX IF NOT EXISTS idx_pt2020_ben_op  ON pt2020_beneficiarios(codigo_operacao);

        -- 2.4 PRR (Recuperar Portugal)
        CREATE TABLE IF NOT EXISTS prr_projetos (
            cd_projeto              TEXT PRIMARY KEY,
            ds_projeto              TEXT,
            cd_investimento         TEXT,
            valor_aprovado          REAL,
            valor_pago              REAL,
            subvencoes              REAL,
            emprestimos             REAL,
            nota_final_candidatura  REAL,
            dt_inicio               TEXT,
            dt_prevista_conclusao   TEXT,
            dt_efetiva_conclusao    TEXT
        );

        CREATE TABLE IF NOT EXISTS prr_entidades (
            id                      INTEGER PRIMARY KEY AUTOINCREMENT,
            cd_projeto              TEXT NOT NULL,
            nif                     TEXT NOT NULL,
            ds_entidade             TEXT,
            papel_entidade          TEXT,
            cae                     TEXT,
            localizacao_sede        TEXT,
            valor_contratado        REAL,
            valor_pago              REAL
        );
        CREATE INDEX IF NOT EXISTS idx_prr_ent_nif  ON prr_entidades(nif, papel_entidade, valor_contratado, valor_pago);
        CREATE INDEX IF NOT EXISTS idx_prr_ent_proj ON prr_entidades(cd_projeto);

        CREATE TABLE IF NOT EXISTS prr_contratualizacao (
            id                      INTEGER PRIMARY KEY AUTOINCREMENT,
            cd_contrato             TEXT,
            ds_contrato             TEXT,
            cd_investimento         TEXT,
            nif                     TEXT NOT NULL,
            ds_entidade             TEXT,
            dt_assinatura           TEXT,
            montante_contratualizado REAL,
            montante_subvencao      REAL,
            montante_emprestimos    REAL,
            valor_transferido       REAL,
            valor_pago              REAL,
            estado                  TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_prr_contr_nif ON prr_contratualizacao(nif);

        CREATE TABLE IF NOT EXISTS prr_contratos_publicos (
            id                      INTEGER PRIMARY KEY AUTOINCREMENT,
            cd_contrato             TEXT,
            ds_contrato             TEXT,
            cd_base_gov             TEXT,
            dt_assinatura           TEXT,
            montante_contratualizado REAL,
            cd_projeto              TEXT,
            ds_projeto              TEXT,
            perc_contrato_projeto   REAL
        );
        CREATE INDEX IF NOT EXISTS idx_prr_cp_base ON prr_contratos_publicos(cd_base_gov);

        -- 2.5 Portal BASE (IMPIC)
        CREATE TABLE IF NOT EXISTS base_entidades_resumo (
            nif                     TEXT PRIMARY KEY,
            designacao              TEXT,
            num_contratos           INTEGER,
            tot_adjudicatario       INTEGER,
            tot_valor_adjudicatario REAL,
            tot_adjudicante         INTEGER,
            tot_valor_adjudicante   REAL,
            pais                    TEXT
        );

        CREATE TABLE IF NOT EXISTS base_contratos (
            id_contrato             TEXT PRIMARY KEY,
            ano                     INTEGER,
            tipo_procedimento       TEXT,
            tipo_contrato           TEXT,
            objeto                  TEXT,
            data_celebracao         TEXT,
            data_publicacao         TEXT,
            data_decisao_adjudicacao TEXT,
            data_fecho              TEXT,
            tipo_fim_contrato       TEXT,
            preco_base              REAL,
            preco_estimado          REAL,
            preco_contratual        REAL,
            preco_total_efetivo     REAL,
            estado                  TEXT,
            cpv                     TEXT,
            local_execucao          TEXT,
            prazo_execucao          INTEGER,
            fundamentacao           TEXT,
            fundamento_ajuste_direto TEXT,
            criterios_materiais     INTEGER,
            regime                  TEXT,
            tipo_mec                TEXT,
            id_anuncio              TEXT,
            n_anuncio               TEXT,
            acordo_quadro           TEXT,
            centralizado            INTEGER,
            compra_conjunta         INTEGER,
            ecologico               INTEGER,
            num_concorrentes        INTEGER,
            num_convidados          INTEGER,
            causas_altera_preco     TEXT,
            causas_altera_prazo     TEXT,
            link_pecas              TEXT,
            prr_linked              INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_base_contratos_ano_id_preco
            ON base_contratos(ano, id_contrato, preco_contratual);

        CREATE TABLE IF NOT EXISTS base_contrato_partes (
            id                      INTEGER PRIMARY KEY AUTOINCREMENT,
            id_contrato             TEXT NOT NULL,
            nif                     TEXT NOT NULL,
            papel                   TEXT NOT NULL,
            designacao              TEXT,
            pme                     INTEGER,
            nuts_desc               TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_base_partes_nif_papel ON base_contrato_partes(nif, papel, id_contrato);
        CREATE INDEX IF NOT EXISTS idx_base_partes_contrato  ON base_contrato_partes(id_contrato, papel, nif);

        CREATE TABLE IF NOT EXISTS base_modificacoes (
            id                      INTEGER PRIMARY KEY AUTOINCREMENT,
            id_contrato             TEXT NOT NULL,
            ano                     INTEGER,
            data_modificacao        TEXT,
            data_publicacao         TEXT,
            tipo_ato                TEXT,
            fundamento              TEXT,
            preco_alterado          REAL,
            prazo_alterado          INTEGER,
            subcontratados          TEXT,
            justif_nao_escrito      TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_base_mod_contrato ON base_modificacoes(id_contrato);

        CREATE TABLE IF NOT EXISTS base_anuncios (
            id_anuncio              TEXT PRIMARY KEY,
            n_anuncio               TEXT,
            ano                     INTEGER,
            nif_entidade            TEXT NOT NULL,
            designacao_entidade     TEXT,
            modelo_anuncio          TEXT,
            tipo_ato                TEXT,
            tipos_contrato          TEXT,
            descricao               TEXT,
            data_publicacao         TEXT,
            data_limite_propostas   TEXT,
            prazo_propostas         INTEGER,
            preco_base              REAL,
            cpv                     TEXT,
            acordo_quadro           INTEGER,
            criterio_ambiental      INTEGER,
            sistema_dinamico        INTEGER,
            url_dr                  TEXT,
            link_pecas              TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_base_anuncios_nif ON base_anuncios(nif_entidade);
        CREATE INDEX IF NOT EXISTS idx_base_anuncios_ano ON base_anuncios(ano);

        -- 2.6 Subvenções & Doações (IGF)
        CREATE TABLE IF NOT EXISTS subvencoes (
            id                      INTEGER PRIMARY KEY AUTOINCREMENT,
            ano                     INTEGER NOT NULL,
            tipo                    TEXT NOT NULL,
            nif_concedente          TEXT,
            nome_concedente         TEXT,
            nif_beneficiario        TEXT,
            nome_beneficiario       TEXT,
            valor                   REAL,
            data_decisao            TEXT,
            finalidade              TEXT,
            fundamento_legal        TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_subv_ben ON subvencoes(nif_beneficiario, ano, valor);
        CREATE INDEX IF NOT EXISTS idx_subv_con ON subvencoes(nif_concedente, ano, valor);

        -- 2.7 Benefícios Fiscais (Autoridade Tributária e Aduaneira — Art.º 15.º-A do EBF)
        CREATE TABLE IF NOT EXISTS beneficios_fiscais_tipos (
            id                      INTEGER PRIMARY KEY AUTOINCREMENT,
            imposto                 TEXT NOT NULL,
            sub_imposto             TEXT,
            categoria               TEXT,
            beneficio               TEXT NOT NULL,
            UNIQUE (imposto, sub_imposto, categoria, beneficio)
        );

        CREATE TABLE IF NOT EXISTS beneficios_fiscais (
            id                      INTEGER PRIMARY KEY AUTOINCREMENT,
            ano                     INTEGER NOT NULL,
            nif                     TEXT NOT NULL,
            tipo_id                 INTEGER NOT NULL,
            valor                   REAL NOT NULL,
            retgs                   INTEGER
        );
        CREATE INDEX IF NOT EXISTS idx_bf_nif_ano ON beneficios_fiscais(nif, ano, tipo_id, valor);
        CREATE INDEX IF NOT EXISTS idx_bf_ano_nif_val ON beneficios_fiscais(ano, nif, tipo_id, valor);
        CREATE INDEX IF NOT EXISTS idx_bf_tipo    ON beneficios_fiscais(tipo_id);

        -- 2.8 EU Financial Transparency System (Comissão Europeia — beneficiários em Portugal)
        CREATE TABLE IF NOT EXISTS eu_fts_grants (
            id                      INTEGER PRIMARY KEY AUTOINCREMENT,
            ano                     INTEGER NOT NULL,
            nif                     TEXT NOT NULL,
            nome_beneficiario       TEXT,
            ref_compromisso_legal   TEXT,
            ref_orcamento           TEXT,
            orcamento               TEXT,
            programa                TEXT,
            departamento            TEXT,
            linha_orcamental        TEXT,
            tipo_despesa            TEXT,
            tipo_contrato           TEXT,
            tipo_gestao             TEXT,
            tipo_beneficiario       TEXT,
            nfpo                    INTEGER,
            ngo                     INTEGER,
            coordenador             INTEGER,
            call_id                 TEXT,
            project_id              TEXT,
            acronimo                TEXT,
            assunto                 TEXT,
            data_inicio             TEXT,
            data_fim                TEXT,
            montante_contratado     REAL,
            montante_estimado       REAL,
            montante_consumido      REAL,
            compromisso_total       REAL,
            morada                  TEXT,
            cidade                  TEXT,
            codigo_postal           TEXT,
            nuts2                   TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_eu_fts_nif_ano ON eu_fts_grants(nif, ano);
        CREATE INDEX IF NOT EXISTS idx_eu_fts_ano     ON eu_fts_grants(ano);
        CREATE INDEX IF NOT EXISTS idx_eu_fts_prog    ON eu_fts_grants(programa);
        CREATE INDEX IF NOT EXISTS idx_eu_fts_lc      ON eu_fts_grants(ref_compromisso_legal);

        -- 2.9 AT — Entidades Autorizadas à Consignação de IRS/IVA
        CREATE TABLE IF NOT EXISTS at_consignacao (
            nif                     TEXT NOT NULL,
            ano                     INTEGER NOT NULL,
            designacao              TEXT NOT NULL,
            localidade              TEXT,
            data_lista              TEXT,
            PRIMARY KEY (nif, ano)
        );
        CREATE INDEX IF NOT EXISTS idx_at_consig_ano ON at_consignacao(ano);

        -- 2.10 GLEIF — Global Legal Entity Identifier (Level 1 + Level 2)
        CREATE TABLE IF NOT EXISTS gleif_entidades (
            lei                     TEXT PRIMARY KEY,
            nif                     TEXT,
            legal_name              TEXT NOT NULL,
            country                 TEXT NOT NULL,
            entity_status           TEXT,
            registration_status     TEXT,
            entity_category         TEXT,
            legal_form_elf          TEXT,
            legal_address           TEXT,
            legal_city              TEXT,
            legal_region            TEXT,
            legal_postal_code       TEXT,
            hq_address              TEXT,
            hq_city                 TEXT,
            hq_postal_code          TEXT,
            hq_country              TEXT,
            creation_date           TEXT,
            initial_reg_date        TEXT,
            last_update_date        TEXT,
            bic                     TEXT,
            is_pt                   INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_gleif_nif ON gleif_entidades(nif);

        CREATE TABLE IF NOT EXISTS gleif_relacoes (
            id                      INTEGER PRIMARY KEY AUTOINCREMENT,
            child_lei               TEXT NOT NULL,
            parent_lei              TEXT NOT NULL,
            rel_type                TEXT NOT NULL,
            rel_status              TEXT NOT NULL,
            reg_status              TEXT,
            start_date              TEXT,
            end_date                TEXT,
            ownership_pct           REAL,
            UNIQUE(child_lei, parent_lei, rel_type)
        );
        CREATE INDEX IF NOT EXISTS idx_gleif_rel_child  ON gleif_relacoes(child_lei);
        CREATE INDEX IF NOT EXISTS idx_gleif_rel_parent ON gleif_relacoes(parent_lei);

        -- 2.11 Banco de Portugal — BPstat Central de Balanços (Domain 169 — Benchmarks por CAE)
        CREATE TABLE IF NOT EXISTS bpstat_setor_benchmarks (
            cae_cat_id                  TEXT NOT NULL,
            setor_nome                  TEXT NOT NULL,
            ano                         INTEGER NOT NULL,
            num_empresas                INTEGER,
            num_pessoas                 INTEGER,
            autonomia_financeira_pct    REAL,
            rendibilidade_ativo_pct     REAL,
            rendibilidade_cp_pct        REAL,
            cobertura_gastos_fin        REAL,
            financiamentos_ativo_pct    REAL,
            financiamentos_passivo_pct  REAL,
            prazo_medio_receb_dias      REAL,
            prazo_medio_pag_dias        REAL,
            pct_cp_negativo             REAL,
            pct_rl_negativo             REAL,
            pct_gastos_fin_gt_ebitda    REAL,
            margem_ebitda_pct           REAL,
            margem_liquida_pct          REAL,
            peso_gastos_pessoal_pct     REAL,
            endividamento_pct           REAL,
            custo_financiamento_pct     REAL,
            volume_negocios_medio_eur   REAL,
            PRIMARY KEY (cae_cat_id, ano)
        );
        CREATE INDEX IF NOT EXISTS idx_bpstat_ano ON bpstat_setor_benchmarks(ano);

        -- 2.12 INE — Finanças Municipais (308 câmaras municipais, NUTS 2024, cc-by)
        CREATE TABLE IF NOT EXISTS ine_financas_municipais (
            nif                          TEXT NOT NULL,
            dico                         TEXT NOT NULL,
            municipio_nome               TEXT NOT NULL,
            ano                          INTEGER NOT NULL,
            receitas_total_eur           REAL,
            receitas_correntes_eur       REAL,
            receitas_capital_eur         REAL,
            imi_eur                      REAL,
            imt_eur                      REAL,
            iuc_eur                      REAL,
            derrama_eur                  REAL,
            despesas_total_eur           REAL,
            despesas_correntes_eur       REAL,
            despesas_pessoal_eur         REAL,
            despesas_capital_eur         REAL,
            investimento_bens_cap_eur    REAL,
            receitas_proprias_pct        REAL,
            despesas_pessoal_pct         REAL,
            racio_rec_desp_nf_pct        REAL,
            peso_impostos_pct            REAL,
            receita_nf_por_habitante_eur REAL,
            PRIMARY KEY (nif, ano)
        );
        CREATE INDEX IF NOT EXISTS idx_ine_mun_ano ON ine_financas_municipais(ano);

        -- =====================================================
        -- CAMADA 3: PROVENIÊNCIA, LICENÇAS E INTEGRIDADE
        -- =====================================================
        CREATE TABLE IF NOT EXISTS meta (
            key   TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS fontes_sync (
            fonte               TEXT PRIMARY KEY,
            entidade_oficial    TEXT NOT NULL,
            dataset_slug        TEXT NOT NULL,
            resource_title      TEXT NOT NULL,
            resource_url        TEXT NOT NULL,
            license             TEXT NOT NULL,
            last_modified       TEXT,
            sha256              TEXT,
            rows_total          INTEGER NOT NULL,
            rows_kept           INTEGER NOT NULL,
            rows_filtered_rgpd  INTEGER NOT NULL,
            orphans             INTEGER NOT NULL DEFAULT 0,
            synced_at           TEXT NOT NULL
        );
        "#,
    )?;

    conn.execute(
        "INSERT OR REPLACE INTO meta (key, value) VALUES ('schema_version', ?1)",
        [SCHEMA_VERSION.to_string()],
    )?;

    Ok(())
}

/// Reconstrói a tabela canónica `entidades` e o índice `entidades_fts` a partir de todas as fontes ingeridas,
/// preenche `entidades.sede_fold` para filtragem/agregação indexada e marca os contratos BASE ligados ao PRR.
pub fn finalize_canonical_and_fts(conn: &Connection) -> Result<usize> {
    crate::query::register_sql_helpers(conn)?;
    conn.execute_batch(
        r#"
        -- Marca contratos BASE referenciados nos contratos públicos do PRR
        UPDATE base_contratos
        SET prr_linked = 1
        WHERE id_contrato IN (
            SELECT DISTINCT cd_base_gov
            FROM prr_contratos_publicos
            WHERE cd_base_gov IS NOT NULL AND cd_base_gov != ''
        );

        -- Enriquece entidades com CAE, sede, PME e país a partir das fontes mais ricas
        UPDATE entidades
        SET cae = COALESCE(
            cae,
            (SELECT p.cae FROM prr_entidades p WHERE p.nif = entidades.nif AND p.cae IS NOT NULL AND p.cae != '' AND p.cae != '0' LIMIT 1),
            (SELECT o.cae_codigo FROM pt2030_entidades e
             JOIN pt2030_operacoes o ON o.codigo_operacao = e.codigo_operacao
             WHERE e.nif = entidades.nif AND o.cae_codigo IS NOT NULL AND o.cae_codigo != '' AND o.cae_codigo != '0' LIMIT 1)
        ),
        sede = COALESCE(
            sede,
            (SELECT p.localizacao_sede FROM prr_entidades p WHERE p.nif = entidades.nif AND p.localizacao_sede IS NOT NULL AND p.localizacao_sede != '' LIMIT 1),
            (SELECT bp.nuts_desc FROM base_contrato_partes bp
             WHERE bp.nif = entidades.nif AND bp.nuts_desc IS NOT NULL AND bp.nuts_desc != ''
             LIMIT 1),
            (SELECT ac.localidade FROM at_consignacao ac
             WHERE ac.nif = entidades.nif AND ac.localidade IS NOT NULL AND ac.localidade != ''
             ORDER BY ac.ano DESC LIMIT 1),
            (SELECT g.legal_city FROM gleif_entidades g
             WHERE g.nif = entidades.nif AND g.is_pt = 1 AND g.legal_city IS NOT NULL AND g.legal_city != ''
             ORDER BY
                CASE g.registration_status
                    WHEN 'ISSUED' THEN 0
                    WHEN 'PENDING_TRANSFER' THEN 1
                    WHEN 'LAPSED' THEN 2
                    WHEN 'PENDING_ARCHIVAL' THEN 3
                    WHEN 'RETIRED' THEN 4
                    WHEN 'DUPLICATE' THEN 5
                    WHEN 'ANNULLED' THEN 6
                    ELSE 7
                END,
                CASE g.entity_status WHEN 'ACTIVE' THEN 0 ELSE 1 END,
                COALESCE(g.last_update_date, '') DESC
             LIMIT 1),
            (SELECT f.cidade FROM eu_fts_grants f
             WHERE f.nif = entidades.nif AND f.cidade IS NOT NULL AND f.cidade != ''
             ORDER BY f.ano DESC LIMIT 1),
            (SELECT f.nuts2 FROM eu_fts_grants f
             WHERE f.nif = entidades.nif AND f.nuts2 IS NOT NULL AND f.nuts2 != ''
             ORDER BY f.ano DESC LIMIT 1)
        ),
        pme = COALESCE(
            pme,
            (SELECT CASE
                WHEN COUNT(*) = 0 THEN NULL
                WHEN SUM(CASE WHEN bp.pme = 1 THEN 1 ELSE 0 END) * 2 >= COUNT(*) THEN 1
                ELSE 0
             END
             FROM base_contrato_partes bp
             WHERE bp.nif = entidades.nif AND bp.papel = 'adjudicatario')
        ),
        pais = COALESCE(
            pais,
            (SELECT b.pais FROM base_entidades_resumo b WHERE b.nif = entidades.nif AND b.pais IS NOT NULL AND b.pais != '' LIMIT 1),
            'Portugal'
        );

        -- Normaliza códigos CAE de 4 dígitos que perderam o zero à esquerda no Excel do PRR (ex.: '1111' -> '01111')
        UPDATE entidades
        SET cae = '0' || cae
        WHERE cae IS NOT NULL AND length(cae) = 4 AND cae GLOB '[0-9][0-9][0-9][0-9]';

        -- Preenche `sede_fold` (minúsculas sem diacríticos) para pesquisas/agregações indexadas sem UDF em tempo de consulta
        UPDATE entidades
        SET sede_fold = CASE
            WHEN sede IS NOT NULL AND trim(sede) != '' THEN nifrs_fold(trim(sede))
            ELSE NULL
        END;

        INSERT OR REPLACE INTO meta (key, value) VALUES ('sede_fold_ready', '1');

        -- Escolhe nome_principal segundo prioridade da fonte (menor número = mais prioritário)
        UPDATE entidades
        SET nome_principal = COALESCE(
            (SELECT nome FROM entidade_nomes
             WHERE entidade_nomes.nif = entidades.nif
             ORDER BY prioridade ASC, length(nome) DESC
             LIMIT 1),
            nome_principal
        );

        -- Reconstrói índice FTS5 de pesquisa por nome
        DELETE FROM entidades_fts;
        INSERT INTO entidades_fts (nif, nome_principal, nomes_alt)
        SELECT
            e.nif,
            e.nome_principal,
            COALESCE(
                (SELECT group_concat(nome, ' | ')
                 FROM (
                     SELECT DISTINCT n.nome AS nome
                     FROM entidade_nomes n
                     WHERE n.nif = e.nif AND n.nome != e.nome_principal
                 )),
                ''
            )
        FROM entidades e;
        "#,
    )?;

    let count: i64 = conn.query_row("SELECT COUNT(*) FROM entidades", [], |r| r.get(0))?;
    Ok(count as usize)
}

/// Compacta e otimiza o ficheiro SQLite antes de distribuição (VACUUM + modo DELETE).
pub fn compact_database(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        ANALYZE;
        PRAGMA optimize;
        PRAGMA wal_checkpoint(TRUNCATE);
        PRAGMA journal_mode = DELETE;
        VACUUM;
        "#,
    )?;
    Ok(())
}
