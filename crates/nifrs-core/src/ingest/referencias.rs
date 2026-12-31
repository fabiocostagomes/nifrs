//! Ficheiros oficiais pequenos com URL variável. Validar o conteúdo antes de renovar a cache.
use std::{fs, path::Path, time::Duration};

use reqwest::{Url, blocking::Client};
use rusqlite::{Connection, params};
use scraper::{Element, Html, Selector};

use super::{
    BuildOptions, PlannedFile, SourceJob, common::*, municipios_pt::lookup_municipio_by_dico,
};
use crate::{
    catalog::ResolvedResource,
    error::{NifrsError, Result},
    http::{download_to_unique_temp, sha256_file},
    nif::{NifParseOutcome, parse_collective_nif, redact_personal_nifs_in_text},
};

#[derive(Clone, Copy)]
pub(super) enum Referencia {
    Formas,
    Freguesias,
    PlanoAvisos,
}

// Endereço, SHA-256, data da edição e data mais recente já vista. Os
// ficheiros anteriores não têm o último campo.
#[derive(serde::Serialize, serde::Deserialize)]
struct Proveniencia(
    String,
    String,
    Option<String>,
    #[serde(default)] Option<String>,
);

impl Referencia {
    fn page(self) -> &'static str {
        match self {
            Self::Formas => {
                "https://www.gleif.org/en/lei-data/code-lists/iso-20275-entity-legal-forms-code-list"
            }
            Self::Freguesias => "https://portalautarquico.dgal.gov.pt/pt-PT/freguesias/",
            Self::PlanoAvisos => "https://portugal2030.pt/plano-anual-de-avisos/",
        }
    }

    fn discover(self, html: &str) -> Result<Url> {
        let page = Url::parse(self.page()).unwrap();
        let doc = Html::parse_document(html);
        let links = Selector::parse("a[href]").unwrap();
        let mut official = doc.select(&links).filter_map(|a| {
            let url = page.join(a.attr("href")?).ok()?;
            (url.origin() == page.origin()).then_some((a, url))
        });
        let found = match self {
            Self::PlanoAvisos => {
                // Preferir o parágrafo de transferência a ligações para edições antigas.
                return official
                    .filter_map(|(a, mut url)| {
                        url.set_fragment(None);
                        let file = url.path_segments()?.next_back()?.to_ascii_lowercase();
                        if !file.ends_with(".xlsx") {
                            return None;
                        }
                        let principal = a.parent_element().is_some_and(|p| {
                            p.value().name() == "p"
                                && crate::texto::words(&p.text().collect::<String>())
                                    .contains("plano anual de avisos")
                        });
                        (principal
                            || (file.contains("plano") && file.contains("aviso"))
                            || file.starts_with("paa"))
                        .then_some((principal, url))
                    })
                    .max_by_key(|(principal, url)| (*principal, self.edition_date(url)))
                    .map(|(_, url)| url)
                    .ok_or_else(|| {
                        NifrsError::Other(
                            "Falta a ligação ao Excel do Plano Anual de Avisos".into(),
                        )
                    });
            }
            Self::Formas => official.find(|(_, url)| {
                url.path().contains("-elf-code-list-v") && url.path().ends_with(".csv")
            }),
            Self::Freguesias => official.find(|(a, url)| {
                url.query_pairs()
                    .any(|(k, v)| k == "filetype" && v == "xlsx")
                    && a.text()
                        .collect::<String>()
                        .to_lowercase()
                        .contains("freguesias")
            }),
        };
        found
            .map(|(_, url)| url)
            .ok_or_else(|| NifrsError::ResourceNotFound(self.page().into()))
    }

    fn edition_date(self, url: &Url) -> Option<String> {
        let stamp = match self {
            Self::PlanoAvisos => {
                // A data no nome é DDMMAA, por vezes seguida de um sufixo do WordPress.
                return url
                    .path_segments()?
                    .next_back()?
                    .split(|c: char| !c.is_ascii_digit())
                    .find_map(|s| match s.len() {
                        6 => chrono::NaiveDate::parse_from_str(s, "%d%m%y").ok(),
                        8 => chrono::NaiveDate::parse_from_str(s, "%Y%m%d")
                            .ok()
                            .or_else(|| chrono::NaiveDate::parse_from_str(s, "%d%m%Y").ok()),
                        _ => None,
                    })
                    .map(|d| d.to_string());
            }
            Self::Formas => url.path_segments()?.next_back()?.to_owned(),
            Self::Freguesias => url
                .query_pairs()
                .find(|(k, _)| k == "dtestate")?
                .1
                .into_owned(),
        };
        let date = if stamp.as_bytes().get(4) == Some(&b'-') {
            chrono::NaiveDate::parse_from_str(stamp.get(..10)?, "%Y-%m-%d")
        } else {
            chrono::NaiveDate::parse_from_str(stamp.get(..8)?, "%Y%m%d")
        };
        date.ok().map(|d| d.to_string())
    }

    fn plan(self, opts: &BuildOptions) -> Result<Option<PlannedFile>> {
        let (key, org, file) = match self {
            Self::PlanoAvisos => ("pt2030_plano", "Portugal 2030", "pt2030_plano.xlsx"),
            Self::Formas => ("gleif_elf", "GLEIF (ISO 20275)", "gleif_elf.csv"),
            Self::Freguesias => (
                "dgal_freguesias",
                "Direção-Geral das Autarquias Locais",
                "dgal_freguesias.xlsx",
            ),
        };
        let path = opts.cache_dir.join(file);
        let sidecar = path.with_extension("source.json");
        let mut meta = ResolvedResource {
            fonte_key: key.into(),
            entidade_oficial: org.into(),
            dataset_slug: key.into(),
            resource_title: file.into(),
            resource_url: self.page().into(),
            license: "notspecified".into(),
            local_filename: file.into(),
            last_modified: None,
            etag: None,
            filesize: None,
        };
        // A proveniência só vale para o ficheiro cujo conteúdo foi validado.
        let cached = fs::read(&sidecar)
            .ok()
            .and_then(|b| serde_json::from_slice::<Proveniencia>(&b).ok());
        // Uma edição sem data no nome não apaga a data mais recente já vista.
        let mut latest = None;
        if let Some(Proveniencia(url, hash, date, seen)) = cached
            && path.is_file()
            && sha256_file(&path)? == hash
        {
            meta.last_modified = date.or_else(|| self.edition_date(&Url::parse(&url).ok()?));
            meta.resource_url = url;
            latest = seen.max(meta.last_modified.clone());
        }
        let refresh = |meta: &mut ResolvedResource| -> Result<()> {
            let client = Client::builder()
                .user_agent(concat!("nifrs/", env!("CARGO_PKG_VERSION")))
                .timeout(Duration::from_secs(30))
                .build()?;
            let html = client.get(self.page()).send()?.error_for_status()?.text()?;
            let url = self.discover(&html)?;
            let date = self.edition_date(&url);
            let is_plan = matches!(self, Self::PlanoAvisos);
            if is_plan && date.is_some() && date < latest {
                return Err(NifrsError::Other(
                    "O plano encontrado é anterior ao da cache".into(),
                ));
            }
            // O plano pode ser corrigido sem mudar de endereço.
            if !is_plan && meta.resource_url == url.as_str() {
                return Ok(());
            }
            let (pending, hash, _) =
                download_to_unique_temp(&client, url.as_str(), &opts.cache_dir, key, None)?;
            let next = self.ingest(&mut validation_db()?, pending.path())?;
            // O plano é uma janela móvel. Uma nova edição pode ter menos avisos.
            let renewed_plan = is_plan && latest.is_some() && date > latest;
            if !renewed_plan
                && path.is_file()
                && let Ok(old) = self.ingest(&mut validation_db()?, &path)
                && next.rows_kept * 10 < old.rows_kept * 9
            {
                return Err(NifrsError::Other(format!(
                    "Queda de cobertura em {key} de {} para {} registos",
                    old.rows_kept, next.rows_kept
                )));
            }
            pending.persist_to(&path)?;
            meta.resource_url = url.to_string();
            meta.last_modified = date;
            fs::write(
                &sidecar,
                serde_json::to_vec(&Proveniencia(
                    meta.resource_url.clone(),
                    hash,
                    meta.last_modified.clone(),
                    latest.clone().max(meta.last_modified.clone()),
                ))?,
            )?;
            Ok(())
        };
        if opts.from_source
            && let Err(e) = refresh(&mut meta)
        {
            eprintln!("==> Aviso [{key}] {e}. A procurar a última cópia local.");
        }
        if !path.is_file() {
            return Ok(None);
        }
        // Uma cópia manual ou com sidecar desatualizado precisa da mesma validação
        // que um download. Um ficheiro danificado não deve impedir as outras fontes.
        if meta.resource_url == self.page()
            && let Err(e) = self.ingest(&mut validation_db()?, &path)
        {
            eprintln!("==> Aviso [{key}] Cópia local inválida, fonte omitida. {e}");
            return Ok(None);
        }
        let sha256 = sha256_file(&path)?;
        Ok(Some(PlannedFile {
            job: SourceJob::Referencia(self),
            meta,
            path,
            sha256,
        }))
    }

    pub(super) fn ingest(self, conn: &mut Connection, path: &Path) -> Result<IngestStats> {
        let tx = conn.transaction()?;
        let stats = match self {
            Self::PlanoAvisos => super::pt2030::plano(&tx, path)?,
            Self::Freguesias => freguesias(&tx, path)?,
            Self::Formas => formas(&tx, path)?,
        };
        if stats.rows_kept == 0
            || matches!(self, Self::Freguesias) && stats.rows_kept * 10 < stats.rows_total * 9
        {
            return Err(NifrsError::Other(format!(
                "Lista vazia ou incompleta em {}",
                path.display()
            )));
        }
        tx.commit()?;
        Ok(stats)
    }
}

fn validation_db() -> Result<Connection> {
    let db = Connection::open_in_memory()?;
    crate::schema::init_schema(&db)?;
    Ok(db)
}

pub(super) fn plan(opts: &BuildOptions, out: &mut Vec<PlannedFile>) -> Result<()> {
    // Os ficheiros não especificam uma licença própria.
    if opts.only_explicit_licenses {
        return Ok(());
    }
    for r in [
        Referencia::Formas,
        Referencia::Freguesias,
        Referencia::PlanoAvisos,
    ] {
        if matches!(r, Referencia::Formas) && !opts.include_gleif {
            continue;
        }
        if let Some(file) = r.plan(opts)? {
            out.push(file)
        }
    }
    Ok(())
}

fn formas(db: &Connection, path: &Path) -> Result<IngestStats> {
    let mut csv = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_path(path)?;
    let h = csv.headers()?;
    let col = |name: &str| {
        h.iter()
            .position(|v| v == name)
            .ok_or_else(|| NifrsError::Other(format!("Falta a coluna ELF {name}")))
    };
    let key = col("ELF Code")?;
    let country = col("Country Code (ISO 3166-1)")?;
    let name = col("Entity Legal Form name Local name")?;
    let status = col("ELF Status ACTV/INAC")?;
    let mut stats = IngestStats::default();
    for row in csv.records() {
        let row = row?;
        stats.rows_total += 1;
        if &row[country] == "PT"
            && &row[status] == "ACTV"
            && !row[name].is_empty()
            && !matches!(&row[key], "8888" | "9999")
        {
            stats.rows_kept += db.execute(
                "INSERT OR IGNORE INTO gleif_formas VALUES (?1,?2)",
                [&row[key], &row[name]],
            )? as u64;
        }
    }
    Ok(stats)
}

fn freguesias(db: &Connection, path: &Path) -> Result<IngestStats> {
    let sheet = read_first_xlsx_sheet(path)?;
    let mut rows = sheet.rows();
    let h = rows
        .by_ref()
        .map(build_header_map)
        .find(|h| h.contains_key("nif"))
        .ok_or_else(|| NifrsError::Excel("Cabeçalho DGAL em falta".into()))?;
    let (Some(nif_col), Some(code_col), Some(name_col)) = (
        col_idx(&h, &["NIF"]),
        col_idx(&h, &["Cod.INE", "Cód. INE", "Código INE"]),
        col_idx(&h, &["Nome", "Freguesia"]),
    ) else {
        return Err(NifrsError::Excel("Faltam colunas na lista DGAL".into()));
    };
    let (mut ent, mut names) = prepare_entity_stmts(db)?;
    let mut stats = IngestStats::default();
    for row in rows {
        let Some(raw) = cell_to_opt_string(row, Some(nif_col)) else {
            continue;
        };
        stats.rows_total += 1;
        let (nif, kind) = match parse_collective_nif(&raw) {
            NifParseOutcome::Accepted { nif, kind } => (nif, kind),
            NifParseOutcome::FilteredPersonal => {
                stats.rows_filtered_rgpd += 1;
                continue;
            }
            _ => continue,
        };
        let Some(code) = cell_to_opt_string(row, Some(code_col)) else {
            continue;
        };
        let Some(name) = cell_to_opt_string(row, Some(name_col)) else {
            continue;
        };
        // Em Barcelos e Guimarães há sufixos alfabéticos, por exemplo 0302FI.
        if !(5..=6).contains(&code.len()) || !code.bytes().all(|c| c.is_ascii_alphanumeric()) {
            continue;
        }
        let code = format!("{code:0>6}");
        let Some((mun, municipio)) = lookup_municipio_by_dico(&code[..4]) else {
            stats.orphans += 1;
            continue;
        };
        let suffix = format!(" ({})", municipio.to_uppercase());
        let name = redact_personal_nifs_in_text(name.strip_suffix(&suffix).unwrap_or(&name));
        db.execute(
            "INSERT INTO dgal_freguesias VALUES (?1,?2,?3,?4,?5)",
            params![nif, code, name, mun, municipio],
        )?;
        upsert_entity(
            &mut ent,
            &mut names,
            &nif,
            kind,
            &format!("Freguesia de {name} ({municipio})"),
            "dgal_freguesias",
            18,
        )?;
        stats.rows_kept += 1;
    }
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_official_links() {
        let html = r#"<a href="https://other.invalid/filetype=xlsx">Freguesias</a><a href="/ficheiros/?filetype=xlsx&amp;dtestate=20261217">Lista das freguesias</a>"#;
        assert_eq!(
            Referencia::Freguesias.discover(html).unwrap().query(),
            Some("filetype=xlsx&dtestate=20261217")
        );
        assert!(Referencia::Formas.discover(html).is_err());
        for stamp in ["20261217", "2026-12-17093754"] {
            let url = Url::parse(&format!(
                "https://portalautarquico.dgal.gov.pt/?dtestate={stamp}"
            ))
            .unwrap();
            assert_eq!(
                Referencia::Freguesias.edition_date(&url).as_deref(),
                Some("2026-12-17")
            );
        }
    }
    #[test]
    fn offline_rebuild_filters_and_preserves_known_provenance_by_hash() {
        let dir = std::env::temp_dir().join(format!("nifrs-elf-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut opts = BuildOptions {
            cache_dir: dir.clone(),
            output_db: dir.join("test.sqlite"),
            from_source: false,
            ..Default::default()
        };
        let csv = dir.join("gleif_elf.csv");
        let text = concat!(
            "ELF Code,Country Code (ISO 3166-1),Entity Legal Form name Local name,ELF Status ACTV/INAC\n",
            "USOG,PT,Sociedade por Quotas,ACTV\n",
            "8888,PT,Desconhecido,ACTV\n",
            "XXXX,PT,Inativo,INAC\n",
            "YYYY,ES,Outro,ACTV\n",
        );
        fs::write(&csv, text).unwrap();
        fs::write(dir.join("dgal_freguesias.xlsx"), "falha").unwrap();
        opts.only_explicit_licenses = true;
        let mut files = vec![];
        plan(&opts, &mut files).unwrap();
        assert!(files.is_empty());
        opts.only_explicit_licenses = false;
        opts.include_gleif = false;
        plan(&opts, &mut files).unwrap();
        assert!(files.is_empty());
        opts.include_gleif = true;
        super::super::build_database(&opts).unwrap();
        let read = || {
            let conn = Connection::open(&opts.output_db).unwrap();
            conn.query_row(
                "SELECT rows_kept,last_modified FROM fontes_sync WHERE fonte='gleif_elf'",
                [],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?)),
            )
            .unwrap()
        };
        assert_eq!(read(), (1, None));
        Connection::open(&opts.output_db)
            .unwrap()
            .execute(
                "UPDATE fontes_sync SET last_modified='2026-02-19' WHERE fonte='gleif_elf'",
                [],
            )
            .unwrap();
        super::super::build_database(&opts).unwrap();
        assert_eq!(read(), (1, Some("2026-02-19".into())));
        fs::write(&csv, format!("{text}DFE5,PT,Sociedade Anónima,ACTV\n")).unwrap();
        super::super::build_database(&opts).unwrap();
        assert_eq!(read(), (2, None));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    #[ignore = "contacta os portais oficiais e valida as listas"]
    fn listas_oficiais() {
        let opts = BuildOptions {
            cache_dir: std::env::var_os("NIFRS_TEST_CACHE")
                .unwrap_or_else(|| std::env::temp_dir().into_os_string())
                .into(),
            ..Default::default()
        };
        let mut files = vec![];
        plan(&opts, &mut files).unwrap();
        assert_eq!(files.len(), 3);
        for f in files {
            if let SourceJob::Referencia(r) = f.job {
                let stats = r.ingest(&mut validation_db().unwrap(), &f.path).unwrap();
                eprintln!("{} {:?}", f.meta.resource_url, stats);
                assert!(stats.rows_kept > 10);
            }
        }
    }
}

#[cfg(test)]
mod plano_tests;
