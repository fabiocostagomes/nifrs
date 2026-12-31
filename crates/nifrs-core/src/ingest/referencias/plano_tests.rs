use super::*;
use std::io::Write;
use zip::{ZipWriter, write::SimpleFileOptions};

const PLAN: Referencia = Referencia::PlanoAvisos;

#[test]
fn plano_descobre_edicao_e_aceita_apenas_excel_oficial() {
    let bad = r#"<a href="https://outro.invalid/PlanoAnualAvisos.xlsx">Plano</a>
        <a href="/avisos.pdf">Avisos</a><a href="/outros.xlsx">Dados</a>"#;
    assert!(PLAN.discover(bad).is_err());
    let html = format!(
        r#"{bad}
        <a href="/PlanoAnualAvisos_120526.xlsx">Arquivo</a>
        <p>Descarregue <a href="/docs/PlanoAnualAvisos_download_140926-1.xlsx?download=1#x">aqui</a>
        o ficheiro com todos os Avisos previstos no Plano Anual de Avisos.</p>"#
    );
    let url = PLAN.discover(&html).unwrap();
    assert_eq!(
        url.as_str(),
        "https://portugal2030.pt/docs/PlanoAnualAvisos_download_140926-1.xlsx?download=1"
    );
    assert_eq!(PLAN.edition_date(&url).as_deref(), Some("2026-09-14"));
    let revised = PLAN
        .discover(r#"<p>Plano Anual de Avisos <a href="nova-edicao.XLSX">Excel</a></p>"#)
        .unwrap();
    assert_eq!(PLAN.edition_date(&revised), None);
    assert_eq!(
        PLAN.edition_date(
            &PLAN
                .discover(r#"<a href="/PAA-20270105.xlsx">Excel</a>"#)
                .unwrap()
        )
        .as_deref(),
        Some("2027-01-05")
    );
}

// Modelo sintético do Excel oficial, com a coluna Programa deslocada,
// datas em número de série e texto e uma linha de título.
fn workbook(path: &Path, end: &str, second_id: &str) {
    let mut sheet = String::from("<worksheet><sheetData>");
    let lines: &[&[&str]] = &[
        &["Plano Anual de Avisos"],
        &[
            "ID",
            "Programa",
            "Tipo Ent. Beneficiária",
            "Natureza Aviso",
            "Designacao do Aviso",
            "Objetivo Especifico",
            "Fundo",
            "Dotação Fundo",
            "Data Inicio Prevista",
            "Data Fim Prevista",
            "Quadrimestre",
            "NUTS II",
            "Modalidade Apresentação Candidatura",
        ],
        &[
            "17",
            "NORTE2030",
            "Pública | Privada",
            "Concurso",
            " Formação   em rede ",
            "ESO4.8",
            "FSE+",
            "1.200,50",
            "46388",
            end,
            "Q2",
            "Norte",
            "Individual",
        ],
        &[],
        &[
            second_id,
            "CENTRO2030",
            "Privada",
            "Convite",
            "Formação em rede",
        ],
    ];
    for (i, fields) in lines.iter().enumerate() {
        let n = i + 1;
        sheet.push_str(&format!("<row r=\"{n}\">"));
        for (j, v) in fields.iter().enumerate() {
            let col = char::from(b'A' + j as u8);
            // «@» marca um número de série com formato de data.
            sheet.push_str(&if let Some(serial) = v.strip_prefix('@') {
                format!(r#"<c r="{col}{n}" s="1"><v>{serial}</v></c>"#)
            } else if v.parse::<u32>().is_ok() {
                format!(r#"<c r="{col}{n}"><v>{v}</v></c>"#)
            } else {
                format!(r#"<c r="{col}{n}" t="inlineStr"><is><t>{v}</t></is></c>"#)
            });
        }
        sheet.push_str("</row>");
    }
    sheet.push_str("</sheetData></worksheet>");
    let mut zip = ZipWriter::new(fs::File::create(path).unwrap());
    for (name, xml) in [
        (
            "_rels/.rels",
            r#"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
        ),
        (
            "xl/workbook.xml",
            r#"<workbook xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Plano" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        ),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#,
        ),
        (
            "xl/styles.xml",
            r#"<styleSheet><cellXfs count="2"><xf numFmtId="0"/><xf numFmtId="14"/></cellXfs></styleSheet>"#,
        ),
        ("xl/worksheets/sheet1.xml", &sheet),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn plano_offline_valida_cache_datas_ids_e_proveniencia() {
    let dir = crate::http::next_unique_temp_path(&std::env::temp_dir(), "nifrs-plano");
    fs::create_dir(&dir).unwrap();
    let mut opts = BuildOptions {
        from_source: false,
        cache_dir: dir.clone(),
        output_db: dir.join("test.sqlite"),
        ..Default::default()
    };
    let path = dir.join("pt2030_plano.xlsx");
    workbook(&path, "04/05/2027", "18");
    let source = "https://portugal2030.pt/PAA_140926.xlsx";
    let hash = sha256_file(&path).unwrap();
    fs::write(
        path.with_extension("source.json"),
        serde_json::to_vec(&(source, &hash, "2026-09-14")).unwrap(),
    )
    .unwrap();
    let report = crate::ingest::build_database(&opts).unwrap();
    assert_eq!((report.sources_ingested, report.total_rows_kept), (1, 2));
    let db = crate::query::Database::open_readonly(&opts.output_db).unwrap();
    let plan = db.avisos_previstos(None, None, 10).unwrap();
    assert_eq!(plan.edicao.as_deref(), Some("2026-09-14"));
    assert_eq!(plan.fonte, source);
    let item = &plan.avisos[0];
    assert_eq!(item.designacao, "Formação em rede");
    assert_eq!(item.inicio_previsto.as_deref(), Some("2027-01-01"));
    assert_eq!(item.fim_previsto.as_deref(), Some("2027-05-04"));
    assert_eq!(item.tipo_beneficiario.as_deref(), Some("Pública | Privada"));
    assert_eq!(item.dotacao_fundo, Some(1200.50));
    assert_eq!(plan.avisos[1].inicio_previsto, None);
    assert_eq!(plan.avisos[1].dotacao_fundo, None);
    drop(db);
    opts.only_explicit_licenses = true;
    let mut files = vec![];
    super::plan(&opts, &mut files).unwrap();
    assert!(files.is_empty());
    opts.only_explicit_licenses = false;
    workbook(&path, "04/05/2027", "19");
    let file = PLAN.plan(&opts).unwrap().unwrap();
    assert_eq!(file.meta.last_modified, None);
    assert_ne!(file.sha256, hash);
    workbook(&path, "@46511", "18");
    assert!(PLAN.plan(&opts).unwrap().is_some());
    for (date, id) in [
        ("@0", "18"),
        ("@100000", "18"),
        ("31/02/2027", "18"),
        ("2027-dataà", "18"),
        ("2026-11-28", "18"),
        ("2027-04-04", "17"),
    ] {
        workbook(&path, date, id);
        assert!(PLAN.plan(&opts).unwrap().is_none());
    }
    fs::write(path, "<html>erro</html>").unwrap();
    assert!(PLAN.plan(&opts).unwrap().is_none());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn proveniencia_conserva_a_data_mais_recente_e_le_o_formato_anterior() {
    let old: Proveniencia = serde_json::from_str(r#"["u","h","2026-09-14"]"#).unwrap();
    assert_eq!((old.2.as_deref(), old.3), (Some("2026-09-14"), None));
    let undated: Proveniencia = serde_json::from_str(r#"["u","h",null,"2026-09-14"]"#).unwrap();
    assert_eq!(undated.2, None);
    let latest = undated.3.max(undated.2);
    // Uma edição de maio continua a ser anterior depois de uma edição sem data.
    assert!(Some("2026-05-12".to_owned()) < latest);
}
