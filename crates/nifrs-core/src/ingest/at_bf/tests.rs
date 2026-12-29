use std::io::Write;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::*;
use crate::schema::init_schema;

fn build_synthetic_bf_xlsx(path: &Path) {
    let file = File::create(path).unwrap();
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let workbook_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"
          xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets>
    <sheet name="Indice" sheetId="1" r:id="rId1"/>
    <sheet name="IEC" sheetId="2" r:id="rId2"/>
    <sheet name="IRC" sheetId="3" r:id="rId3"/>
    <sheet name="IUC" sheetId="4" r:id="rId4"/>
  </sheets>
</workbook>"#;

    let rels_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet3.xml"/>
  <Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet4.xml"/>
</Relationships>"#;

    // Shared strings
    let strings = [
        "NIF",
        "DESIGNAÇÃO SOCIAL",
        "Isenção Tributária",
        "ISP",
        "Gasóleo profissional - Art. 93-A CIEC",
        "TOTAL DE BENEFÍCIOS",
        "RETGS",
        "DEDUÇÕES À COLETA",
        "SIFIDE II",
        "RESULTADO DA LIQUIDAÇÃO (ART.º 92.º CIRC)",
        "TOTAL DE BENEFÍCIOS CORRIGIDO",
        "EMPRESA EXEMPLO SA",
        "HERANÇA INDIVISA TESTE",
        "Sim",
        "Não",
        "Total Geral",
        "501373357",
    ];
    let mut ss_xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    );
    for s in strings {
        ss_xml.push_str("<si><t>");
        ss_xml.push_str(s);
        ss_xml.push_str("</t></si>");
    }
    ss_xml.push_str("</sst>");

    // Sheet 1: Indice
    let sheet1_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>
  <row r="1"><c r="A1" t="inlineStr"><is><t>Indice</t></is></c></row>
</sheetData></worksheet>"#;

    // Sheet 2: IEC (estilo 2019: coluna A vazia, 3 níveis de cabeçalho, NIF como string)
    let sheet2_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>
  <row r="4"><c r="B4" t="s"><v>0</v></c><c r="C4" t="s"><v>1</v></c><c r="D4" t="s"><v>2</v></c><c r="E4" t="s"><v>5</v></c></row>
  <row r="5"><c r="D5" t="s"><v>3</v></c></row>
  <row r="6"><c r="D6" t="s"><v>4</v></c></row>
  <row r="7"><c r="B7" t="s"><v>16</v></c><c r="C7" t="s"><v>11</v></c><c r="D7"><v>1234.567</v></c><c r="E7"><v>1234.567</v></c></row>
  <row r="8"><c r="B8"><v>746153406</v></c><c r="C8" t="s"><v>12</v></c><c r="D8"><v>500</v></c><c r="E8"><v>500</v></c></row>
  <row r="9"><c r="B9" t="s"><v>15</v></c><c r="D9"><v>1734.567</v></c><c r="E9"><v>1734.567</v></c></row>
</sheetData></worksheet>"#;

    // Sheet 3: IRC (estilo 2025: NIF na col A, RETGS + Art 92) + Sheet 4: IUC (estilo 2024: categorias acima da linha NIF)
    let sheet3_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>
  <row r="3">
    <c r="A3" t="s"><v>0</v></c>
    <c r="B3" t="s"><v>1</v></c>
    <c r="C3" t="s"><v>6</v></c>
    <c r="D3" t="s"><v>7</v></c>
    <c r="E3" t="s"><v>5</v></c>
    <c r="F3" t="s"><v>9</v></c>
    <c r="G3" t="s"><v>10</v></c>
  </row>
  <row r="4"><c r="D4" t="s"><v>8</v></c></row>
  <row r="5">
    <c r="A5"><v>501373357</v></c>
    <c r="B5" t="s"><v>11</v></c>
    <c r="C5" t="s"><v>13</v></c>
    <c r="D5"><v>10000.00</v></c>
    <c r="E5"><v>10000.00</v></c>
    <c r="F5"><v>1500.25</v></c>
    <c r="G5"><v>8499.75</v></c>
  </row>
  <row r="6"><c r="E6"><v>10000.00</v></c><c r="G6"><v>8499.75</v></c></row>
</sheetData></worksheet>"#;

    let sheet4_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>
  <row r="3"><c r="C3" t="s"><v>2</v></c><c r="D3" t="s"><v>5</v></c><c r="E3" t="inlineStr"><is><t>TOTAL</t></is></c></row>
  <row r="4"><c r="A4" t="s"><v>0</v></c><c r="B4" t="inlineStr"><is><t>NOME</t></is></c><c r="C4" t="inlineStr"><is><t>Veículos elétricos - Art. 5 CIUC</t></is></c><c r="E4" t="s"><v>2</v></c></row>
  <row r="5"><c r="A5"><v>501373357</v></c><c r="B5" t="s"><v>11</v></c><c r="C5"><v>250.00</v></c><c r="D5"><v>250.00</v></c><c r="E5"><v>250.00</v></c></row>
</sheetData></worksheet>"#;

    for (name, content) in [
        ("xl/workbook.xml", workbook_xml),
        ("xl/_rels/workbook.xml.rels", rels_xml),
        ("xl/sharedStrings.xml", ss_xml.as_str()),
        ("xl/worksheets/sheet1.xml", sheet1_xml),
        ("xl/worksheets/sheet2.xml", sheet2_xml),
        ("xl/worksheets/sheet3.xml", sheet3_xml),
        ("xl/worksheets/sheet4.xml", sheet4_xml),
    ] {
        zip.start_file(name, opts).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn parses_col_indices() {
    assert_eq!(parse_col_index("A1"), Some(0));
    assert_eq!(parse_col_index("B4"), Some(1));
    assert_eq!(parse_col_index("Z10"), Some(25));
    assert_eq!(parse_col_index("AA5"), Some(26));
    assert_eq!(parse_col_index("DD3"), Some(107));
}

#[test]
fn ingests_multi_sheet_at_xlsx_with_rgpd_and_art92() {
    let tmp = std::env::temp_dir().join("nifrs_test_at_bf.xlsx");
    build_synthetic_bf_xlsx(&tmp);

    let mut conn = Connection::open_in_memory().unwrap();
    init_schema(&conn).unwrap();

    let stats = ingest_at_beneficios_xlsx(&mut conn, &tmp, 2025).unwrap();
    let _ = std::fs::remove_file(&tmp);

    // 4 linhas de NIF no total: 3 válidas (501373357 em IEC, IRC e IUC) + 1 filtrada RGPD (746153406)
    assert_eq!(stats.rows_total, 4);
    assert_eq!(stats.rows_filtered_rgpd, 1);
    // 4 registos de benefício mantidos: IEC (1234.57), IRC SIFIDE II (10000.00), IRC Art. 92 (-1500.25), IUC (250.00, ignorando subtotais!)
    assert_eq!(stats.rows_kept, 4);

    let (iuc_cat, iuc_val): (Option<String>, f64) = conn
        .query_row(
            r#"
                SELECT t.categoria, b.valor
                FROM beneficios_fiscais b
                JOIN beneficios_fiscais_tipos t ON t.id = b.tipo_id
                WHERE b.nif = '501373357' AND t.imposto = 'IUC'
                "#,
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(iuc_cat.as_deref(), Some("Isenção Tributária"));
    assert!((iuc_val - 250.0).abs() < 1e-6);

    let total_irc: f64 = conn
        .query_row(
            r#"
                SELECT SUM(b.valor)
                FROM beneficios_fiscais b
                JOIN beneficios_fiscais_tipos t ON t.id = b.tipo_id
                WHERE b.nif = '501373357' AND t.imposto = 'IRC'
                "#,
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!((total_irc - 8499.75).abs() < 1e-6);

    let (sub_imp, val_iec): (Option<String>, f64) = conn
        .query_row(
            r#"
                SELECT t.sub_imposto, b.valor
                FROM beneficios_fiscais b
                JOIN beneficios_fiscais_tipos t ON t.id = b.tipo_id
                WHERE b.nif = '501373357' AND t.imposto = 'IEC'
                "#,
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(sub_imp.as_deref(), Some("ISP"));
    assert!((val_iec - 1234.57).abs() < 1e-6);

    let retgs: Option<i64> = conn
        .query_row(
            r#"
                SELECT MAX(b.retgs)
                FROM beneficios_fiscais b
                JOIN beneficios_fiscais_tipos t ON t.id = b.tipo_id
                WHERE b.nif = '501373357' AND t.imposto = 'IRC'
                "#,
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(retgs, Some(1));
}
