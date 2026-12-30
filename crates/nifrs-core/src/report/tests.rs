use super::formatting::{fmt_eur, fmt_pct, fmt_pct_signed, format_year_range};
use super::html::{execution_bar_html, write_html_blocks};
use super::markdown::write_md_blocks;
use super::{ReportFormat, market_blocks, render_entity_report, render_report};
use crate::nif::EntityKind;
use crate::query::{
    BaseAnuncioItem, BaseAnunciosSummary, BaseProcurementSignals, BeneficiosFiscaisSummary,
    BpstatBenchmarkInfo, BpstatSectorMetrics, DirectAwardThresholdCluster, EntityAnalytics,
    EntityProfile, EuFtsSummary, Indicadores, IneFinancasMunicipaisAno,
    IneFinancasMunicipaisSummary, Mercado, PortalBaseSummary, ProcurementIndicators,
    PrrContratualizacaoItem, PrrSummary, Pt2020Summary, Pt2030Summary, SingleBidderStats,
    SubvencoesSummary,
};

#[test]
fn market_blocks_are_escaped_and_keep_their_columns() {
    use crate::query::{
        Comparacao, Concentracao, ConcentracaoPapel, EntidadeSemelhante, Metrica, ParceiroPrincipal,
    };
    let name = "A <b>|</b> B".to_string();
    let year = |ano, parcial| Concentracao {
        ano,
        parcial,
        contratos: 1200,
        valor_total: 5000.0,
        contrapartes: 2,
        contratos_sem_contraparte: 1,
        top1_pct: Some(60.0),
        top3_pct: None,
        principal: Some(ParceiroPrincipal {
            nif: "500100144".into(),
            nome: name.clone(),
            quota_valor_pct: 60.0,
        }),
    };
    let blocks = market_blocks(&Mercado {
        nif: "506811913".into(),
        nome: name.clone(),
        ano_inicio: Some(2025),
        ano_fim: Some(2026),
        concentracao: vec![ConcentracaoPapel {
            papel: "adjudicante",
            periodo: year(None, false),
            anos: vec![year(Some(2025), false), year(Some(2026), true)],
        }],
        comparacao: vec![Comparacao {
            papel: "adjudicante",
            cpv: "452".into(),
            descricao: name.clone(),
            contratos: 3,
            valor_total: 300.0,
            quota_valor_pct: Some(1.0),
            posicao: 2,
            entidades: 9,
            contratos_sem_contraparte: 0,
            metricas: vec![Metrica {
                nome: "valor_medio",
                valor: Some(100.0),
                q1: Some(50.0),
                mediana: Some(75.0),
                q3: Some(90.0),
            }],
            semelhantes: vec![EntidadeSemelhante {
                nif: "500391670".into(),
                nome: name,
                contratos: 3,
                valor_total: 290.0,
                valor_medio: 96.67,
                contrapartes: 1,
                contratos_sem_contraparte: 0,
                top1_pct: Some(100.0),
                ajustes_diretos_pct: 0.0,
            }],
            categorias: vec![],
        }],
    });
    assert_eq!(blocks.len(), 3);
    assert!(
        blocks
            .iter()
            .all(|b| b.rows.iter().all(|r| r.len() == b.headers.len()))
    );
    let (mut md, mut html) = (String::new(), String::new());
    write_md_blocks(&mut md, &blocks);
    write_html_blocks(&mut html, &blocks);
    assert!(
        md.contains("| 2026* | 1 200 | 5 000,00 € | 60,0% | — |"),
        "{md}"
    );
    assert!(md.contains("| Total | 1 200 |"));
    assert!(md.contains("Valor médio por contrato | 100,00 € | 75,00 € | 50,00 € a 90,00 €"));
    assert!(html.contains(r#"<th class="num">Peso do principal fornecedor</th>"#));
    assert!(!html.contains("<b>") && html.contains("A &lt;b&gt;"));
    assert!(!md.contains("<b>|"));
}

#[test]
fn renders_markdown_and_xss_safe_html_with_procurement_indicators_and_charts() {
    let profile = EntityProfile {
        contexto: None,
        nif: "504615947".into(),
        kind: EntityKind::PessoaColetiva,
        nome_principal: "Empresa <script>alert(1)</script> | \u{0093}Teste\u{0094}".into(),
        nomes_alternativos: vec![],
        cae: Some("62010".into()),
        sede: Some("Lisboa".into()),
        pme: Some(true),
        pais: Some("Portugal".into()),
        startup: None,
        consignacao_irs: None,
        gleif: None,
        financas_municipais: Some(IneFinancasMunicipaisSummary {
            dico: "1106".into(),
            municipio_nome: "Lisboa".into(),
            ultimo_ano: 2025,
            ultimo: IneFinancasMunicipaisAno {
                ano: 2025,
                receitas_total_eur: Some(1_261_654_000.0),
                receitas_correntes_eur: Some(1_073_898_000.0),
                receitas_capital_eur: Some(176_975_000.0),
                imi_eur: Some(143_134_000.0),
                imt_eur: Some(313_345_000.0),
                iuc_eur: Some(18_527_000.0),
                derrama_eur: Some(138_062_000.0),
                despesas_total_eur: Some(1_143_894_000.0),
                despesas_correntes_eur: Some(861_634_000.0),
                despesas_pessoal_eur: Some(350_829_000.0),
                despesas_capital_eur: Some(282_260_000.0),
                investimento_bens_cap_eur: Some(231_479_000.0),
                receitas_proprias_pct: Some(74.9),
                despesas_pessoal_pct: Some(30.7),
                racio_rec_desp_nf_pct: Some(103.0),
                peso_impostos_pct: Some(53.0),
                receita_nf_por_habitante_eur: Some(1758.0),
            },
            evolucao_anual: vec![
                IneFinancasMunicipaisAno {
                    ano: 2025,
                    receitas_total_eur: Some(1_261_654_000.0),
                    receitas_correntes_eur: None,
                    receitas_capital_eur: None,
                    imi_eur: Some(143_134_000.0),
                    imt_eur: Some(313_345_000.0),
                    iuc_eur: Some(18_527_000.0),
                    derrama_eur: Some(138_062_000.0),
                    despesas_total_eur: Some(1_143_894_000.0),
                    despesas_correntes_eur: None,
                    despesas_pessoal_eur: None,
                    despesas_capital_eur: None,
                    investimento_bens_cap_eur: None,
                    receitas_proprias_pct: Some(74.9),
                    despesas_pessoal_pct: Some(30.7),
                    racio_rec_desp_nf_pct: Some(103.0),
                    peso_impostos_pct: Some(53.0),
                    receita_nf_por_habitante_eur: Some(1758.0),
                },
                IneFinancasMunicipaisAno {
                    ano: 2024,
                    receitas_total_eur: Some(1_064_186_000.0),
                    receitas_correntes_eur: None,
                    receitas_capital_eur: None,
                    imi_eur: None,
                    imt_eur: None,
                    iuc_eur: None,
                    derrama_eur: None,
                    despesas_total_eur: Some(1_069_688_000.0),
                    despesas_correntes_eur: None,
                    despesas_pessoal_eur: None,
                    despesas_capital_eur: None,
                    investimento_bens_cap_eur: None,
                    receitas_proprias_pct: Some(78.9),
                    despesas_pessoal_pct: Some(29.4),
                    racio_rec_desp_nf_pct: Some(93.6),
                    peso_impostos_pct: Some(56.7),
                    receita_nf_por_habitante_eur: Some(1469.0),
                },
            ],
        }),
        pt2030: Pt2030Summary::default(),
        pt2020: Pt2020Summary::default(),
        prr: PrrSummary {
            contratualizacao: vec![PrrContratualizacaoItem {
                cd_contrato: Some("C05-i01".into()),
                ds_contrato: Some("Agenda Verde PRR".into()),
                cd_investimento: Some("C05".into()),
                dt_assinatura: Some("2024-02-01".into()),
                montante_contratualizado: Some(500_000.0),
                valor_transferido: Some(300_000.0),
                valor_pago: Some(250_000.0),
                estado: Some("Em Execução".into()),
            }],
            ..Default::default()
        },
        eu_fts: EuFtsSummary::default(),
        portal_base: PortalBaseSummary {
            anuncios: BaseAnunciosSummary {
                sem_preco_base: 0,
                total_anuncios: 1,
                preco_base_total: 120_000.0,
                registos: vec![BaseAnuncioItem {
                    id_anuncio: "A1".into(),
                    n_anuncio: Some("1234/2026".into()),
                    ano: Some(2026),
                    modelo_anuncio: Some("Concurso público".into()),
                    tipo_ato: None,
                    tipos_contrato: None,
                    descricao: Some("Aquisição de servidores".into()),
                    data_publicacao: Some("2026-03-01".into()),
                    data_limite_propostas: Some("2026-03-31".into()),
                    prazo_propostas: Some(30),
                    preco_base: Some(120_000.0),
                    cpv: None,
                    acordo_quadro: None,
                    criterio_ambiental: None,
                    sistema_dinamico: None,
                    url_dr: None,
                    link_pecas: None,
                }],
            },
            ..Default::default()
        },
        subvencoes: SubvencoesSummary::default(),
        beneficios_fiscais: BeneficiosFiscaisSummary::default(),
        analise: EntityAnalytics {
            base_como_adjudicante: Some(BaseProcurementSignals {
                total_contratos: 100,
                valor_total: 2_500_000.0,
                ajustes_diretos_count: 55,
                ajustes_diretos_pct: 55.0,
                ajustes_diretos_valor_pct: 22.5,
                consultas_previas_count: 25,
                consultas_previas_pct: 25.0,
                consultas_previas_valor_pct: 30.0,
                concursos_count: 15,
                concursos_pct: 15.0,
                concursos_valor_pct: 42.5,
                variacao_media_vs_base_pct: Some(-4.2),
                media_concorrentes: Some(2.3),
                media_convidados: Some(3.1),
                contratos_modificados_count: 5,
                contratos_modificados_pct: 5.0,
                contratos_ecologicos_count: 12,
                contratos_ecologicos_pct: 12.0,
                contratos_regime_especial_count: 0,
                concentracao_top1_pct: Some(18.4),
                concentracao_top3_pct: Some(34.7),
            }),
            benchmark_setor: Some(BpstatBenchmarkInfo {
                cae_entidade: "62010".into(),
                cae_cat_id: "62".into(),
                setor_nome: "Consultoria informática".into(),
                ano: 2024,
                setor: BpstatSectorMetrics {
                    num_empresas: Some(12_400),
                    num_pessoas: None,
                    margem_ebitda_pct: Some(18.4),
                    margem_liquida_pct: Some(10.2),
                    autonomia_financeira_pct: Some(46.5),
                    endividamento_pct: Some(53.5),
                    rendibilidade_cp_pct: Some(24.1),
                    rendibilidade_ativo_pct: None,
                    peso_gastos_pessoal_pct: Some(42.0),
                    cobertura_gastos_fin: None,
                    custo_financiamento_pct: None,
                    financiamentos_ativo_pct: None,
                    prazo_medio_receb_dias: Some(58.0),
                    prazo_medio_pag_dias: Some(41.0),
                    pct_cp_negativo: None,
                    pct_rl_negativo: None,
                    pct_gastos_fin_gt_ebitda: None,
                    volume_negocios_medio_eur: Some(420_000.0),
                },
                media_nacional_snf: Some(BpstatSectorMetrics {
                    num_empresas: Some(450_000),
                    num_pessoas: None,
                    margem_ebitda_pct: Some(12.0),
                    margem_liquida_pct: Some(6.1),
                    autonomia_financeira_pct: Some(40.1),
                    endividamento_pct: Some(59.9),
                    rendibilidade_cp_pct: Some(14.5),
                    rendibilidade_ativo_pct: None,
                    peso_gastos_pessoal_pct: Some(21.4),
                    cobertura_gastos_fin: None,
                    custo_financiamento_pct: None,
                    financiamentos_ativo_pct: None,
                    prazo_medio_receb_dias: Some(65.0),
                    prazo_medio_pag_dias: Some(60.0),
                    pct_cp_negativo: None,
                    pct_rl_negativo: None,
                    pct_gastos_fin_gt_ebitda: None,
                    volume_negocios_medio_eur: Some(1_050_000.0),
                }),
                serie_historica: vec![],
            }),
            indicadores_contratacao: Some(ProcurementIndicators {
                ajustes_diretos_acima_limiar: vec![DirectAwardThresholdCluster {
                    papel_entidade: "adjudicante".into(),
                    contraparte_nif: "500391670".into(),
                    contraparte_nome: "Fornecedor X".into(),
                    ano: 2025,
                    categoria: "bens_servicos".into(),
                    limiar_ccp_eur: 20_000.0,
                    num_contratos: 3,
                    valor_total: 48_000.0,
                    valor_medio: 16_000.0,
                }],
                concursos_concorrente_unico_adjudicante: Some(SingleBidderStats {
                    total_concursos_com_dados: 10,
                    concursos_1_concorrente: 4,
                    pct_1_concorrente: 40.0,
                    valor_1_concorrente: 250_000.0,
                }),
                ..Default::default()
            }),
            ..Default::default()
        },
        built_at: Some("2026-12-26T12:00:00Z".into()),
    };

    let data = Indicadores {
        nif: profile.nif.clone(),
        anos: vec![crate::query::ContratosAno {
            ano: 2025,
            papel: "adjudicante".into(),
            contratos: 2,
            valor_total: 130.5,
        }],
        anuncios: 3,
        anuncios_excluidos: 1,
        prazos_assinatura: vec![crate::query::PrazoAssinatura {
            procedimento: "A | <B>".into(),
            anuncios: 2,
            mediana_dias: 12.5,
        }],
        fontes: vec![],
        antigos: Default::default(),
    };
    let expanded = render_report(&profile, ReportFormat::Markdown, Some(&data), None);
    assert!(expanded.contains(r"A \| <B> | 2 | 12,5"));
    assert!(expanded.contains("2025 | adjudicante | 2 | 130,50 €"));
    let expanded = render_report(&profile, ReportFormat::Html, Some(&data), None);
    assert!(expanded.contains("A | &lt;B&gt;"));
    assert!(expanded.contains("12,5</td>"));

    let md = render_entity_report(&profile, ReportFormat::Markdown);
    assert!(md.contains("# Empresa <script>alert(1)</script> | “Teste” (`NIF 504615947`)"));
    // Regressão: nunca emitir tags HTML <tr> dentro da tabela Markdown
    assert!(!md.contains("<tr>"), "Markdown não pode conter HTML <tr>");
    assert!(md.contains("Indicadores Objetivos de Contratação Pública"));
    assert!(md.contains("48 000,00 €"));
    assert!(md.contains("74,9%"));
    assert!(md.contains("Fornecedor X"));
    assert!(md.contains("PRR — Contratualização"));
    assert!(md.contains("Agenda Verde PRR"));
    assert!(md.contains("Anúncios Publicados"));
    assert!(md.contains("1234/2026"));

    let html = render_entity_report(&profile, ReportFormat::Html);
    assert!(!html.contains("<script>alert(1)</script>"));
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(html.contains("“Teste”"));
    assert!(!html.contains('\u{0093}'));
    assert!(html.contains("@page { size: A4;"));
    assert!(!html.contains("section { break-inside: avoid-page; }"));
    assert!(html.contains("tr { break-inside: avoid;"));
    assert!(html.contains("@media print"));
    assert!(html.contains("<svg"));
    // Paridade dos sinais Portal BASE + gráficos INE e BPstat no HTML
    assert!(html.contains("Portal BASE · Sinais como Adjudicante"));
    assert!(html.contains("Distribuição por tipo de procedimento"));
    assert!(html.contains("Evolução Orçamental · Receitas vs. Despesas Totais"));
    assert!(html.contains("Composição dos Impostos Municipais"));
    assert!(html.contains("Rácios Financeiros · Setor vs. Média Nacional SNF"));
    assert!(html.contains("Ajustes Diretos Sucessivos Acima do Limiar CCP"));
    assert!(html.contains("Concursos 1 concorrente · Adjudicante"));
    assert!(html.contains("PRR — Contratualização"));
    assert!(html.contains("Agenda Verde PRR"));
    assert!(html.contains("Anúncios Publicados"));
    assert!(html.contains("1234/2026"));
    // Garantir compatibilidade estrita com CSP img-src 'none'
    assert!(!html.contains("<img"));
    // Garantir normalização de zero negativo
    assert_eq!(fmt_pct(-0.01), "0,0%");
    assert_eq!(fmt_pct_signed(-0.01), "0,0%");
    assert_eq!(fmt_eur(-0.001), "0,00 €");
}

#[test]
fn separates_prr_roles_handles_zero_value_base_signals_and_missing_municipal_values() {
    use crate::query::PrrRoleTotal;

    let profile = EntityProfile {
        contexto: None,
        nif: "501373357".into(),
        kind: EntityKind::AdministracaoPublica,
        nome_principal: "Instituto Teste".into(),
        nomes_alternativos: vec![],
        cae: None,
        sede: Some("Lisboa".into()),
        pme: None,
        pais: Some("Portugal".into()),
        startup: None,
        consignacao_irs: None,
        gleif: None,
        financas_municipais: Some(IneFinancasMunicipaisSummary {
            dico: "1106".into(),
            municipio_nome: "Lisboa".into(),
            ultimo_ano: 2025,
            ultimo: IneFinancasMunicipaisAno {
                ano: 2025,
                receitas_total_eur: Some(1_000_000.0),
                receitas_correntes_eur: None,
                receitas_capital_eur: None,
                imi_eur: None,
                imt_eur: None,
                iuc_eur: None,
                derrama_eur: None,
                despesas_total_eur: None,
                despesas_correntes_eur: None,
                despesas_pessoal_eur: None,
                despesas_capital_eur: None,
                investimento_bens_cap_eur: None,
                receitas_proprias_pct: None,
                despesas_pessoal_pct: None,
                racio_rec_desp_nf_pct: None,
                peso_impostos_pct: None,
                receita_nf_por_habitante_eur: None,
            },
            evolucao_anual: vec![
                IneFinancasMunicipaisAno {
                    ano: 2025,
                    receitas_total_eur: Some(1_000_000.0),
                    receitas_correntes_eur: None,
                    receitas_capital_eur: None,
                    imi_eur: None,
                    imt_eur: None,
                    iuc_eur: None,
                    derrama_eur: None,
                    despesas_total_eur: None,
                    despesas_correntes_eur: None,
                    despesas_pessoal_eur: None,
                    despesas_capital_eur: None,
                    investimento_bens_cap_eur: None,
                    receitas_proprias_pct: None,
                    despesas_pessoal_pct: None,
                    racio_rec_desp_nf_pct: None,
                    peso_impostos_pct: None,
                    receita_nf_por_habitante_eur: None,
                },
                IneFinancasMunicipaisAno {
                    ano: 2024,
                    receitas_total_eur: Some(900_000.0),
                    receitas_correntes_eur: None,
                    receitas_capital_eur: None,
                    imi_eur: None,
                    imt_eur: None,
                    iuc_eur: None,
                    derrama_eur: None,
                    despesas_total_eur: Some(0.0),
                    despesas_correntes_eur: None,
                    despesas_pessoal_eur: None,
                    despesas_capital_eur: None,
                    investimento_bens_cap_eur: None,
                    receitas_proprias_pct: None,
                    despesas_pessoal_pct: None,
                    racio_rec_desp_nf_pct: None,
                    peso_impostos_pct: None,
                    receita_nf_por_habitante_eur: None,
                },
            ],
        }),
        pt2030: Pt2030Summary::default(),
        pt2020: Pt2020Summary::default(),
        prr: PrrSummary {
            totais_por_papel: vec![
                PrrRoleTotal {
                    papel: "Beneficiário Final".into(),
                    num_projetos: 2,
                    valor_contratado: 200_000.0,
                    valor_pago: 100_000.0,
                },
                PrrRoleTotal {
                    papel: "Beneficiário Intermediário".into(),
                    num_projetos: 500,
                    valor_contratado: 1_500_000_000.0,
                    valor_pago: 700_000_000.0,
                },
            ],
            projetos: vec![],
            contratualizacao: vec![PrrContratualizacaoItem {
                cd_contrato: Some("C01".into()),
                ds_contrato: Some("Amostra limitada".into()),
                cd_investimento: None,
                dt_assinatura: None,
                montante_contratualizado: Some(999_000_000.0),
                valor_transferido: None,
                valor_pago: None,
                estado: None,
            }],
        },
        eu_fts: EuFtsSummary::default(),
        portal_base: PortalBaseSummary::default(),
        subvencoes: SubvencoesSummary::default(),
        beneficios_fiscais: BeneficiosFiscaisSummary::default(),
        analise: EntityAnalytics {
            base_como_adjudicante: Some(BaseProcurementSignals {
                total_contratos: 5,
                valor_total: 0.0,
                ajustes_diretos_count: 5,
                ajustes_diretos_pct: 100.0,
                ajustes_diretos_valor_pct: 0.0,
                consultas_previas_count: 0,
                consultas_previas_pct: 0.0,
                consultas_previas_valor_pct: 0.0,
                concursos_count: 0,
                concursos_pct: 0.0,
                concursos_valor_pct: 0.0,
                variacao_media_vs_base_pct: None,
                media_concorrentes: None,
                media_convidados: None,
                contratos_modificados_count: 0,
                contratos_modificados_pct: 0.0,
                contratos_ecologicos_count: 0,
                contratos_ecologicos_pct: 0.0,
                contratos_regime_especial_count: 0,
                concentracao_top1_pct: None,
                concentracao_top3_pct: None,
            }),
            ..Default::default()
        },
        built_at: Some("2026-12-26T12:00:00Z".into()),
    };

    let html = render_entity_report(&profile, ReportFormat::Html);
    // Fundos Europeus & PRR soma apenas Beneficiário Final (200,0 k€), separando Intermediação (1,50 mil M€)
    assert!(html.contains("PRR (Benef. Final) 200,0 k€"));
    assert!(html.contains("PRR · Intermediação"));
    assert!(html.contains("1,50 mil M€"));
    // Valor total = 0 não atribui 100% a Outros
    assert!(html.contains("Distribuição monetária indisponível"));
    assert!(!html.contains("Outros: 0,0% (100,0% €)"));
    // Valor municipal None é assinalado como s/d (sem dados)
    assert!(html.contains(">s/d<"));
    assert!(html.contains("s/d = sem dados publicados"));

    // Perfil só com dados municipais não afirma ausência total de dados oficiais no resumo
    let mut only_muni = profile.clone();
    only_muni.prr = PrrSummary::default();
    let html_muni = render_entity_report(&only_muni, ReportFormat::Html);
    assert!(html_muni.contains("Sem registos nas fontes incluídas neste resumo."));
}

#[test]
fn preserves_unclamped_execution_percentages_and_discontinuous_year_ranges() {
    let over = execution_bar_html(130.4, 100.0, "Pago");
    assert!(over.contains("width:100.0%"));
    assert!(over.contains("Pago 130,4%"));

    let neg = execution_bar_html(-16.7, 100.0, "Pago");
    assert!(neg.contains("width:0.0%"));
    assert!(neg.contains("Pago -16,7%"));

    assert_eq!(execution_bar_html(f64::NAN, 100.0, "Pago"), "—");
    assert_eq!(format_year_range(&[2024, 2026]), "2024, 2026");
    assert_eq!(
        format_year_range(&[2022, 2023, 2024, 2026]),
        "2022–2024, 2026"
    );
}
