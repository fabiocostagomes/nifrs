use rusqlite::Connection;

use crate::error::Result;

pub const SCHEMA_VERSION: u32 = 11;

/// Configura PRAGMAs agressivos de bulk-load para construção de raiz em ficheiro temporário
/// descartável. Usa `journal_mode = MEMORY` para manter o rollback em RAM
/// (preservando a atomicidade de transações e `SAVEPOINT`s sem I/O adicional de journal em disco).
/// No fim, compactar para um ficheiro novo ou usar [`compact_database`] antes da distribuição.
pub fn configure_bulk_load_pragmas(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        PRAGMA foreign_keys = OFF;
        PRAGMA locking_mode = EXCLUSIVE;
        PRAGMA journal_mode = MEMORY;
        PRAGMA synchronous = OFF;
        PRAGMA temp_store = MEMORY;
        PRAGMA cache_size = -256000;
        "#,
    )?;
    Ok(())
}

/// Inicializa o esquema SQLite v11 completo (tabelas + índices secundários) em 3 camadas.
///
/// Destina-se à criação de bases novas (e não a migrações in-place de versões anteriores);
/// a leitura retrocompatível de snapshots `v1`–`v10` é assegurada automaticamente por `SchemaCaps`.
pub fn init_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        PRAGMA foreign_keys = OFF;
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA temp_store = MEMORY;
        PRAGMA cache_size = -64000;
        "#,
    )?;
    init_tables(conn)?;
    create_indexes(conn)?;
    Ok(())
}

/// Cria apenas as tabelas (com as respetivas PKs / `UNIQUE` / `WITHOUT ROWID`) sem os índices
/// secundários, permitindo à pipeline `nifrs build` ingerir milhões de linhas antes de construir
/// todos os índices em massa via [`create_indexes`].
pub fn init_tables(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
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
            sede_fold       TEXT,
            sede_fonte      TEXT,
            concelho        TEXT,
            concelho_fold   TEXT,
            pme_ano         INTEGER
        );

        CREATE TABLE IF NOT EXISTS ine_setor_cae (
            cae TEXT NOT NULL, ano INTEGER NOT NULL, indicador TEXT NOT NULL,
            designacao TEXT NOT NULL, valor INTEGER, nota TEXT,
            PRIMARY KEY(cae, ano, indicador)
        ) WITHOUT ROWID;
        CREATE TABLE IF NOT EXISTS dgal_freguesias (
            nif TEXT PRIMARY KEY, codigo_ine TEXT NOT NULL UNIQUE,
            freguesia TEXT NOT NULL, municipio_nif TEXT NOT NULL, municipio TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS gleif_formas (
            codigo TEXT PRIMARY KEY, designacao TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS base_cpv (
            codigo TEXT PRIMARY KEY, descricao TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS base_contrato_cpv (
            id_contrato TEXT NOT NULL, codigo TEXT NOT NULL,
            PRIMARY KEY(id_contrato, codigo)
        ) WITHOUT ROWID;
        -- Um procedimento pode ter vários contratos, lotes e compradores.
        CREATE TABLE IF NOT EXISTS base_convites (
            nif TEXT NOT NULL, id_procedimento TEXT NOT NULL,
            PRIMARY KEY(nif, id_procedimento)
        ) WITHOUT ROWID;
        CREATE TABLE IF NOT EXISTS base_compradores_procedimento (
            id_procedimento TEXT NOT NULL, nif TEXT NOT NULL,
            PRIMARY KEY(id_procedimento, nif)
        ) WITHOUT ROWID;

        CREATE TABLE IF NOT EXISTS entidade_nomes (
            nif             TEXT NOT NULL,
            nome            TEXT NOT NULL,
            fonte           TEXT NOT NULL,
            prioridade      INTEGER NOT NULL DEFAULT 50,
            PRIMARY KEY (nif, nome, fonte)
        ) WITHOUT ROWID;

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

        CREATE TABLE IF NOT EXISTS pt2020_beneficiarios (
            id                      INTEGER PRIMARY KEY AUTOINCREMENT,
            codigo_operacao         TEXT NOT NULL,
            nif                     TEXT NOT NULL,
            designacao              TEXT,
            percentagem             REAL,
            principal               INTEGER
        );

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

        CREATE TABLE IF NOT EXISTS base_contrato_partes (
            id                      INTEGER PRIMARY KEY AUTOINCREMENT,
            id_contrato             TEXT NOT NULL,
            nif                     TEXT NOT NULL,
            papel                   TEXT NOT NULL,
            designacao              TEXT,
            pme                     INTEGER,
            nuts_desc               TEXT
        );

        -- Resumo materializado (por papel, ano > 0 e rollup total ano = 0) para rankings `top base` em < 1 ms
        CREATE TABLE IF NOT EXISTS base_nif_papel_ano_resumo (
            papel         TEXT NOT NULL,
            ano           INTEGER NOT NULL,
            nif           TEXT NOT NULL,
            num_contratos INTEGER NOT NULL,
            valor_total   REAL NOT NULL,
            PRIMARY KEY (papel, ano, nif)
        ) WITHOUT ROWID;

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

        -- 2.9 AT — Entidades Autorizadas à Consignação de IRS/IVA
        CREATE TABLE IF NOT EXISTS at_consignacao (
            nif                     TEXT NOT NULL,
            ano                     INTEGER NOT NULL,
            designacao              TEXT NOT NULL,
            localidade              TEXT,
            data_lista              TEXT,
            PRIMARY KEY (nif, ano)
        );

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

/// Cria todos os índices secundários do esquema v11 em lote (bottom-up sort no SQLite).
pub fn create_indexes(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        CREATE INDEX IF NOT EXISTS idx_entidades_cae_nif
            ON entidades(cae, nif) WHERE cae IS NOT NULL;
        CREATE INDEX IF NOT EXISTS idx_entidades_sede_fold_nif
            ON entidades(sede_fold, nif) WHERE sede_fold IS NOT NULL;
        CREATE INDEX IF NOT EXISTS idx_concelho
            ON entidades(concelho_fold, nif) WHERE concelho_fold IS NOT NULL;

        CREATE INDEX IF NOT EXISTS idx_freg_mun ON dgal_freguesias(municipio_nif);
        CREATE INDEX IF NOT EXISTS idx_cpv_contrato ON base_contrato_cpv(codigo, id_contrato);
        CREATE INDEX IF NOT EXISTS idx_conv_comprador ON base_compradores_procedimento(nif);

        CREATE INDEX IF NOT EXISTS idx_pt2030_ent_nif ON pt2030_entidades(nif, fundo_aprovado, fundo_pago);
        CREATE INDEX IF NOT EXISTS idx_pt2030_ent_op  ON pt2030_entidades(codigo_operacao);

        CREATE INDEX IF NOT EXISTS idx_pt2020_op_nif  ON pt2020_operacoes(nif_principal);
        CREATE INDEX IF NOT EXISTS idx_pt2020_ben_nif ON pt2020_beneficiarios(nif, codigo_operacao, percentagem);
        CREATE INDEX IF NOT EXISTS idx_pt2020_ben_op  ON pt2020_beneficiarios(codigo_operacao);

        CREATE INDEX IF NOT EXISTS idx_prr_ent_nif   ON prr_entidades(nif, papel_entidade, valor_contratado, valor_pago);
        CREATE INDEX IF NOT EXISTS idx_prr_ent_proj  ON prr_entidades(cd_projeto);
        CREATE INDEX IF NOT EXISTS idx_prr_contr_nif ON prr_contratualizacao(nif);
        CREATE INDEX IF NOT EXISTS idx_prr_cp_base   ON prr_contratos_publicos(cd_base_gov);

        CREATE INDEX IF NOT EXISTS idx_base_contratos_ano_id_preco
            ON base_contratos(ano, id_contrato, preco_contratual);
        -- `market` lê só estes campos. Sem o índice, cada contrato obriga a ler uma linha larga.
        CREATE INDEX IF NOT EXISTS idx_base_contratos_resumo
            ON base_contratos(id_contrato, ano, preco_contratual, tipo_procedimento);
        CREATE INDEX IF NOT EXISTS idx_base_partes_nif_papel ON base_contrato_partes(nif, papel, id_contrato);
        CREATE INDEX IF NOT EXISTS idx_base_partes_contrato  ON base_contrato_partes(id_contrato, papel, nif);
        CREATE INDEX IF NOT EXISTS idx_base_resumo_rank
            ON base_nif_papel_ano_resumo(papel, ano, valor_total DESC, num_contratos DESC, nif ASC);
        CREATE INDEX IF NOT EXISTS idx_base_mod_contrato ON base_modificacoes(id_contrato);
        CREATE INDEX IF NOT EXISTS idx_base_anuncios_nif ON base_anuncios(nif_entidade, preco_base);
        CREATE INDEX IF NOT EXISTS idx_base_anuncios_ano ON base_anuncios(ano, nif_entidade, preco_base);

        CREATE INDEX IF NOT EXISTS idx_subv_ben ON subvencoes(nif_beneficiario, ano, valor);
        CREATE INDEX IF NOT EXISTS idx_subv_con ON subvencoes(nif_concedente, ano, valor);

        CREATE INDEX IF NOT EXISTS idx_bf_nif_ano     ON beneficios_fiscais(nif, ano, tipo_id, valor);
        CREATE INDEX IF NOT EXISTS idx_bf_ano_nif_val ON beneficios_fiscais(ano, nif, tipo_id, valor);

        CREATE INDEX IF NOT EXISTS idx_eu_fts_nif_ano ON eu_fts_grants(nif, ano);
        CREATE INDEX IF NOT EXISTS idx_eu_fts_ano     ON eu_fts_grants(ano);
        CREATE INDEX IF NOT EXISTS idx_eu_fts_prog    ON eu_fts_grants(programa);
        CREATE INDEX IF NOT EXISTS idx_eu_fts_lc      ON eu_fts_grants(ref_compromisso_legal);

        CREATE INDEX IF NOT EXISTS idx_at_consig_ano ON at_consignacao(ano);

        CREATE INDEX IF NOT EXISTS idx_gleif_nif        ON gleif_entidades(nif);
        CREATE INDEX IF NOT EXISTS idx_gleif_rel_child  ON gleif_relacoes(child_lei);
        CREATE INDEX IF NOT EXISTS idx_gleif_rel_parent ON gleif_relacoes(parent_lei);

        CREATE INDEX IF NOT EXISTS idx_bpstat_ano  ON bpstat_setor_benchmarks(ano);
        CREATE INDEX IF NOT EXISTS idx_ine_mun_ano ON ine_financas_municipais(ano);
        "#,
    )?;
    Ok(())
}

/// Guarda RAII que repõe `PRAGMA journal_mode = OFF` ao sair de `finalize_canonical_and_fts`
/// quando este elevou temporariamente o modo para `MEMORY` para garantir atomicidade de `SAVEPOINT`.
struct RestoreJournalOff<'a>(&'a Connection);

impl Drop for RestoreJournalOff<'_> {
    fn drop(&mut self) {
        let _ = self.0.execute_batch("PRAGMA journal_mode = OFF;");
    }
}

/// Reconstrói a tabela canónica `entidades` e o índice `entidades_fts` a partir de todas as fontes ingeridas,
/// preenche `entidades.sede_fold` para filtragem/agregação indexada e marca os contratos BASE ligados ao PRR.
pub fn finalize_canonical_and_fts(conn: &Connection) -> Result<usize> {
    // `PRAGMA journal_mode = OFF` desativa rollback/SAVEPOINT no SQLite. Se o chamador estiver
    // dentro de uma transação externa com `journal_mode = OFF`, não é possível alternar o modo nem
    // garantir atomicidade: rejeita explicitamente antes de modificar dados.
    let journal_mode: String = conn.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
    let _restore_journal_off = if journal_mode.eq_ignore_ascii_case("off") {
        if !conn.is_autocommit() {
            return Err(crate::error::NifrsError::Other(
                "finalize_canonical_and_fts não suporta execução dentro de transação externa com PRAGMA journal_mode = OFF (sem garantia de rollback atómico); usa journal_mode = MEMORY/WAL/DELETE ou executa fora de transação".into(),
            ));
        }
        conn.execute_batch("PRAGMA journal_mode = MEMORY;")?;
        Some(RestoreJournalOff(conn))
    } else {
        None
    };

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

        -- O CAE de uma operação PT2030 não identifica a atividade da entidade.
        -- Conservar apenas valores unívocos, após normalizar o zero à esquerda.
        CREATE TEMP TABLE prr_identidade AS
        WITH origem AS (
            SELECT nif,
              CASE WHEN length(trim(cae)) IN (4,5) AND trim(cae) NOT GLOB '*[^0-9]*'
                        AND CAST(cae AS INTEGER)>0 THEN printf('%05d', CAST(cae AS INTEGER)) END AS codigo,
              CASE WHEN lower(trim(localizacao_sede)) NOT IN ('','-','nacional')
                        THEN trim(localizacao_sede) END AS local
            FROM prr_entidades
        )
        SELECT nif, CASE WHEN MIN(codigo)=MAX(codigo) THEN MIN(codigo) END AS cae,
               CASE WHEN COUNT(DISTINCT nifrs_fold(COALESCE(local,''))) FILTER (WHERE local IS NOT NULL)=1
                    THEN MIN(local) END AS sede
        FROM origem GROUP BY nif;
        CREATE UNIQUE INDEX idx_prr_identidade ON prr_identidade(nif);

        -- Só o último ano com indicação explícita conta. Conflitos nesse ano ficam desconhecidos.
        CREATE TEMP TABLE base_pme AS
        WITH declaracoes AS (
            SELECT p.nif, c.ano, p.pme, MAX(c.ano) OVER (PARTITION BY p.nif) AS ultimo
            FROM base_contrato_partes p JOIN base_contratos c USING(id_contrato)
            WHERE p.papel='adjudicatario' AND p.pme IN (0,1)
        )
        SELECT nif, ano, CASE WHEN MIN(pme)=MAX(pme) THEN MIN(pme) END AS pme
        FROM declaracoes WHERE ano IS ultimo GROUP BY nif, ano;
        CREATE UNIQUE INDEX idx_base_pme ON base_pme(nif);

        CREATE TEMP TABLE locais(nif TEXT PRIMARY KEY, nome TEXT, fonte TEXT);
        UPDATE entidades SET sede=NULL, sede_fonte=NULL WHERE sede_fonte IS NOT NULL AND sede_fonte!='local';
        UPDATE entidades SET concelho=NULL, concelho_fold=NULL WHERE concelho IS NOT NULL;
        INSERT OR IGNORE INTO locais SELECT nif, trim(sede), 'local' FROM entidades WHERE trim(sede)!='';
        INSERT OR IGNORE INTO locais SELECT nif, sede, 'PRR' FROM prr_identidade WHERE sede IS NOT NULL;
        INSERT OR IGNORE INTO locais SELECT nif, trim(legal_city), 'GLEIF' FROM gleif_entidades
          WHERE is_pt=1 AND nif IS NOT NULL AND trim(legal_city)!=''
          ORDER BY registration_status='ISSUED' DESC, entity_status='ACTIVE' DESC, last_update_date DESC, lei;
        -- Localidades da AT, cidades do EU FTS, regiões NUTS e locais de execução
        -- continuam nos registos de origem. Nenhum destes campos identifica a sede.
        UPDATE entidades SET sede=l.nome, sede_fonte=l.fonte FROM locais l WHERE l.nif=entidades.nif;
        UPDATE entidades SET pme=p.pme, pme_ano=p.ano FROM base_pme p WHERE p.nif=entidades.nif;
        DROP TABLE base_pme;
        DROP TABLE locais;

        UPDATE entidades
        SET cae = COALESCE(cae, (SELECT p.cae FROM prr_identidade p WHERE p.nif=entidades.nif)),
        pais = COALESCE(
            pais,
            (SELECT b.pais FROM base_entidades_resumo b WHERE b.nif = entidades.nif AND b.pais IS NOT NULL AND b.pais != '' LIMIT 1),
            'Portugal'
        );

        DROP TABLE prr_identidade;

        -- Normaliza códigos CAE de 4 dígitos que perderam o zero à esquerda no Excel do PRR (ex.: '1111' -> '01111')
        UPDATE entidades
        SET cae = '0' || cae
        WHERE cae IS NOT NULL AND length(cae) = 4 AND cae GLOB '[0-9][0-9][0-9][0-9]';

        "#,
    )?;
    // O universo fechado do INE permite distinguir concelho de mera localidade.
    // As freguesias e câmaras têm NIF e código territorial inequívocos.
    conn.execute_batch(
        "CREATE TEMP TABLE municipios(nif TEXT PRIMARY KEY, nome TEXT, chave TEXT UNIQUE);",
    )?;
    {
        let mut stmt = conn.prepare("INSERT INTO municipios VALUES (?1,?2,nifrs_fold(?2))")?;
        for &(.., nif, nome) in crate::ingest::municipios_pt::MUNICIPIOS_PT {
            stmt.execute([nif, nome])?;
        }
    }
    conn.execute_batch(
        r#"
        UPDATE entidades SET sede=m.nome, sede_fonte='INE', concelho=m.nome
        FROM municipios m WHERE m.nif=entidades.nif;
        UPDATE entidades SET concelho=m.nome FROM municipios m
          WHERE entidades.sede_fonte IN ('PRR','local') AND m.chave=nifrs_fold(COALESCE(entidades.sede,''))
            AND m.chave NOT IN ('lagoa','calheta');
        -- O concelho da junta não descreve a localidade da sua sede.
        UPDATE entidades SET concelho=f.municipio FROM dgal_freguesias f WHERE entidades.nif=f.nif;
        DROP TABLE municipios;
        UPDATE entidades SET concelho_fold=nifrs_fold(concelho) WHERE concelho IS NOT NULL;
        INSERT OR REPLACE INTO meta (key,value) VALUES ('concelho_ready','1');

        -- Preenche `sede_fold` (minúsculas sem diacríticos) para pesquisas/agregações indexadas sem UDF em tempo de consulta
        UPDATE entidades
        SET sede_fold = CASE
            WHEN sede IS NOT NULL AND trim(sede) != '' THEN nifrs_fold(trim(sede))
            ELSE NULL
        END;

        INSERT OR REPLACE INTO meta (key, value) VALUES ('sede_fold_ready', '1');

        -- Escolhe nome_principal segundo prioridade da fonte (menor número = mais prioritário),
        -- com desempate determinístico por `nome ASC`, em passagem agrupada única (sem subconsulta
        -- correlacionada por entidade).
        DROP TABLE IF EXISTS temp.tmp_best_name;
        CREATE TEMP TABLE tmp_best_name AS
        WITH ranked AS (
            SELECT nif,
                   nome,
                   ROW_NUMBER() OVER (
                       PARTITION BY nif
                       ORDER BY prioridade ASC, length(nome) DESC, nome ASC
                   ) AS rn
            FROM entidade_nomes
        )
        SELECT nif, nome FROM ranked WHERE rn = 1;
        CREATE UNIQUE INDEX idx_tmp_best_name ON tmp_best_name(nif);
        UPDATE entidades SET nome_principal = b.nome FROM tmp_best_name b WHERE b.nif = entidades.nif;
        DROP TABLE temp.tmp_best_name;
        "#,
    )?;
    replace_cut_names(conn)?;
    conn.execute_batch(
        r#"
        -- Reconstrói índice FTS5 de pesquisa por nome em passagem agrupada única
        DELETE FROM entidades_fts;
        WITH distinct_alts AS (
            SELECT DISTINCT n.nif, n.nome
            FROM entidade_nomes n
            JOIN entidades e ON e.nif = n.nif
            WHERE n.nome != e.nome_principal
        ),
        alts_by_nif AS (
            SELECT nif, group_concat(nome, ' | ') AS nomes_alt
            FROM distinct_alts
            GROUP BY nif
        )
        INSERT INTO entidades_fts (nif, nome_principal, nomes_alt)
        SELECT e.nif, e.nome_principal, COALESCE(a.nomes_alt, '')
        FROM entidades e
        LEFT JOIN alts_by_nif a ON a.nif = e.nif;
        "#,
    )?;

    // Materializa resumo deduplicado por (papel, ano, nif) + rollup total (ano = 0) de forma
    // atómica (via SAVEPOINT) e somando diretamente os contratos deduplicados (sem arredondamento
    // intermédio por ano) para paridade numérica exata com a consulta direta sobre `base_contratos`.
    conn.execute_batch("SAVEPOINT nifrs_finalize_base_resumo;")?;
    let resumo_res = conn.execute_batch(
        r#"
        DELETE FROM meta WHERE key = 'base_resumo_ready';
        CREATE TABLE IF NOT EXISTS base_nif_papel_ano_resumo (
            papel         TEXT NOT NULL,
            ano           INTEGER NOT NULL,
            nif           TEXT NOT NULL,
            num_contratos INTEGER NOT NULL,
            valor_total   REAL NOT NULL,
            PRIMARY KEY (papel, ano, nif)
        ) WITHOUT ROWID;

        DELETE FROM base_nif_papel_ano_resumo;
        DROP TABLE IF EXISTS temp.tmp_base_distinct_contracts;
        CREATE TEMP TABLE tmp_base_distinct_contracts AS
        WITH distinct_contracts AS (
            SELECT DISTINCT p.papel, p.nif, p.id_contrato
            FROM base_contrato_partes p
        )
        SELECT dc.papel,
               dc.nif,
               c.ano,
               c.preco_contratual
        FROM distinct_contracts dc
        JOIN base_contratos c ON c.id_contrato = dc.id_contrato;

        INSERT INTO base_nif_papel_ano_resumo (papel, ano, nif, num_contratos, valor_total)
        SELECT papel, ano, nif, COUNT(*), COALESCE(SUM(preco_contratual), 0.0)
        FROM tmp_base_distinct_contracts
        WHERE ano IS NOT NULL AND ano > 0
        GROUP BY papel, ano, nif;

        INSERT INTO base_nif_papel_ano_resumo (papel, ano, nif, num_contratos, valor_total)
        SELECT papel, 0, nif, COUNT(*), COALESCE(SUM(preco_contratual), 0.0)
        FROM tmp_base_distinct_contracts
        GROUP BY papel, nif;

        DROP TABLE temp.tmp_base_distinct_contracts;
        CREATE INDEX IF NOT EXISTS idx_base_resumo_rank
            ON base_nif_papel_ano_resumo(papel, ano, valor_total DESC, num_contratos DESC, nif ASC);
        INSERT OR REPLACE INTO meta (key, value) VALUES ('base_resumo_ready', '1');
        "#,
    );
    if let Err(err) = resumo_res {
        let _ = conn.execute_batch(
            "ROLLBACK TO SAVEPOINT nifrs_finalize_base_resumo; RELEASE SAVEPOINT nifrs_finalize_base_resumo; DROP TABLE IF EXISTS temp.tmp_base_distinct_contracts;",
        );
        return Err(err.into());
    }
    conn.execute_batch("RELEASE SAVEPOINT nifrs_finalize_base_resumo;")?;

    let count: i64 = conn.query_row("SELECT COUNT(*) FROM entidades", [], |r| r.get(0))?;
    Ok(count as usize)
}

/// A origem é descartável. Evita reescrevê-la e manter uma segunda cópia no journal
/// durante o VACUUM. O destino vazio só é promovido quando a escrita terminar.
pub(crate) fn compact_database_into(conn: &Connection, dest: &std::path::Path) -> Result<()> {
    let path = dest.to_str().ok_or_else(|| {
        crate::error::NifrsError::Other("Caminho SQLite inválido para VACUUM INTO".into())
    })?;
    conn.execute_batch("PRAGMA synchronous = NORMAL; ANALYZE; PRAGMA optimize;")?;
    conn.execute("VACUUM INTO ?1", [path])?;
    Ok(())
}

/// Compacta e otimiza o ficheiro SQLite antes de distribuição (VACUUM + modo DELETE).
pub fn compact_database(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        PRAGMA locking_mode = NORMAL;
        PRAGMA synchronous = NORMAL;
        ANALYZE;
        PRAGMA optimize;
        PRAGMA wal_checkpoint(TRUNCATE);
        PRAGMA journal_mode = DELETE;
        VACUUM;
        "#,
    )?;
    Ok(())
}

/// Troca um nome principal cortado na origem por outro registo do mesmo NIF.
fn replace_cut_names(conn: &Connection) -> Result<()> {
    let mut entities = conn.prepare("SELECT nif, nome_principal FROM entidades")?;
    let mut names = conn.prepare(
        "SELECT nome FROM entidade_nomes WHERE nif=?1 GROUP BY nome
         ORDER BY MIN(prioridade), length(nome) DESC, nome",
    )?;
    let mut replacements = Vec::new();
    let mut rows = entities.query([])?;
    while let Some(row) = rows.next()? {
        if !crate::texto::may_be_cut(row.get_ref(1)?.as_str().unwrap_or("")) {
            continue;
        }
        let nif: String = row.get(0)?;
        let list = names
            .query_map([&nif], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        if let Some(name) = crate::texto::uncut_name(&list) {
            replacements.push((nif, name.to_owned()));
        }
    }
    drop(rows);
    let mut update = conn.prepare("UPDATE entidades SET nome_principal=?2 WHERE nif=?1")?;
    for (nif, name) in replacements {
        update.execute([nif, name])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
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
}
