use nifrs_core::nif::EntityKind;
use nifrs_core::query::{CompareEntityItem, EntityCompactSummary};

use super::comparison::format_comparison;
use super::*;

#[test]
fn formats_pt_pt_numbers_and_normalizes_negative_zero() {
    assert_eq!(fmt_int(347_966), "347 966");
    assert_eq!(fmt_eur(1_261_654_000.0), "1 261 654 000,00 €");
    assert_eq!(fmt_eur(-0.001), "0,00 €");
    assert_eq!(fmt_eur_signed(125.5), "+125,50 €");
    assert_eq!(fmt_pct(74.9), "74,9%");
    assert_eq!(fmt_pct(-0.01), "0,0%");
    assert_eq!(fmt_pct_signed(-0.01), "0,0%");
    assert_eq!(fmt_pct_signed(12.34), "+12,3%");
    assert_eq!(fmt_compact_eur(1_261_654_000.0), "1,26 mil M€");
    assert_eq!(fmt_compact_eur(466_032_622.92), "466,0 M€");
    assert_eq!(fmt_compact_eur(74_500.0), "74,5 k€");
    assert_eq!(fmt_bar(50.0, 10), "█████░░░░░");
    assert_eq!(truncate("A \u{0093}B\u{0094}", 10), "A “B”");
    assert_eq!(truncate("abcdefgh", 5), "abcd…");
    assert_eq!(display_width(&truncate("abcdefgh", 5)), 5);
    // Acento decomposto (e + U+0301) mede 1 célula e não é partido a meio do grafema
    assert_eq!(display_width("e\u{0301}x"), 2);
    assert_eq!(truncate("e\u{0301}bcdef", 3), "e\u{0301}b…");
    assert_eq!(fmt_opt_eur(None), "s/ preço");
    assert_eq!(fmt_opt_eur(Some(0.0)), "0,00 €");
    assert_eq!(
        fmt_snapshot_ts(Some("2026-12-26T14:35:00Z")),
        "2026-12-26 14:35 UTC"
    );
    assert_eq!(
        fmt_snapshot_ts(Some("Não aplicável — T123")),
        "Não aplicável — T123"
    );
}

#[test]
fn renders_side_by_side_comparison_without_ansi_when_plain() {
    let make = |nif: &str, nome: &str, base: f64| CompareEntityItem {
        cobertura: None,
        nif: nif.into(),
        found: true,
        summary: Some(EntityCompactSummary {
            nif: nif.into(),
            kind: EntityKind::PessoaColetiva,
            nome_principal: nome.into(),
            sede: Some("Lisboa".into()),
            cae: Some("62010".into()),
            pme: Some(true),
            is_startup: false,
            is_consignacao_irs: false,
            lei: None,
            prr_projetos_count: 0,
            prr_beneficiario_final_eur: 0.0,
            pt2030_operacoes_count: 0,
            pt2030_fundo_aprovado_eur: 0.0,
            pt2020_sem_estimativa_count: 0,
            pt2020_operacoes_count: 0,
            pt2020_quota_estimada_eur: 0.0,
            eu_fts_registos_count: 0,
            eu_fts_contratado_eur: 0.0,
            eu_fts_consumido_eur: 0.0,
            base_hist_adjudicatario_count: 10,
            base_hist_adjudicatario_eur: base,
            base_hist_adjudicante_count: 0,
            base_hist_adjudicante_eur: 0.0,
            base_mod_count: 0,
            base_mod_delta_preco_eur: 0.0,
            base_anuncios_count: 0,
            base_anuncios_preco_base_eur: 0.0,
            igf_recebido_count: 0,
            igf_recebido_eur: 0.0,
            bf_registos_count: 0,
            bf_total_eur: 0.0,
        }),
    };
    let items = vec![
        make("500391670", "Empresa A", 1_500_000.0),
        make("504615947", "Empresa B", 2_500_000_000.0),
    ];
    let plain = format_comparison(&items, &Palette::plain());
    assert!(!plain.contains('\x1b'));
    assert!(plain.contains("INDICADOR"));
    assert!(plain.contains("GLEIF (LEI)"));
    assert!(plain.contains("EU FTS (Consumido)"));
    assert!(plain.contains("Empresa A"));
    assert!(plain.contains("Empresa B"));
    assert!(plain.contains("2 500 000 000,00 € (10)"));

    // 5 entidades usa o layout empilhado
    let five = vec![
        make("500391670", "A", 1.0),
        make("504615947", "B", 2.0),
        make("500051070", "C", 3.0),
        make("501373357", "D", 4.0),
        make("516010085", "E", 5.0),
    ];
    let stacked = format_comparison(&five, &Palette::plain());
    assert!(!stacked.contains("INDICADOR"));
    assert!(stacked.contains("PRR Benef. Final:"));
}
