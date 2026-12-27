//! Contas integradas das empresas. O INE já publica os totais por nível hierárquico.
//! Somar subclasses duplicaria observações e poderia contornar o segredo estatístico.
use std::{collections::BTreeMap, fs, path::Path, time::Duration};

use reqwest::{blocking::Client, tls::Version};
use rusqlite::{Connection, params};
use serde::Deserialize;

use super::{
    BuildOptions, IngestStats, PlannedFile, ResolvedResource, SourceJob, cache_validator_path,
    is_cache_valid, write_cache_validator,
};
use crate::{
    error::{NifrsError, Result},
    http::{download_with_client, sha256_file},
};

const INDICADORES: [(&str, &str, &str); 4] = [
    ("0013838", "empresas-n-o-4", "Empresas"),
    (
        "0013839",
        "pessoal-ao-servico-n-o-das-empresas-11",
        "Pessoal ao serviço",
    ),
    (
        "0013856",
        "volume-de-negocios-eur-das-empresas-5",
        "Volume de negócios (€)",
    ),
    (
        "0013857",
        "valor-acrescentado-bruto-eur-das-empresas-4",
        "Valor acrescentado bruto (€)",
    ),
];

#[derive(Deserialize, PartialEq)]
pub(super) struct Serie {
    #[serde(rename = "IndicadorCod")]
    codigo: String,
    #[serde(rename = "IndicadorDsg")]
    designacao: String,
    #[serde(rename = "DataUltimoAtualizacao")]
    atualizacao: String,
    #[serde(rename = "Dados")]
    anos: BTreeMap<String, Vec<Observacao>>,
}

#[derive(Deserialize, PartialEq)]
struct Observacao {
    geocod: String,
    dim_3: String,
    dim_3_t: String,
    valor: Option<String>,
    sinal_conv: Option<String>,
    sinal_conv_desc: Option<String>,
}

fn read(path: &Path, code: &str) -> Result<Serie> {
    let [serie]: [Serie; 1] = serde_json::from_slice(&fs::read(path)?)?;
    let invalid =
        || NifrsError::Other(format!("Série INE {code} inválida ou de outra revisão CAE"));
    if serie.codigo != code || !serie.designacao.contains("CAE Rev. 3") || serie.anos.is_empty() {
        return Err(invalid());
    }
    for (year, rows) in &serie.anos {
        let mut keys = std::collections::HashSet::new();
        if year.len() != 4 || year.parse::<u16>().is_err() || rows.is_empty() {
            return Err(invalid());
        }
        for row in rows {
            if row.geocod != "PT"
                || !keys.insert(&row.dim_3)
                || row
                    .valor
                    .as_ref()
                    .is_some_and(|s| s.parse::<i64>().is_err())
                || (row.valor.is_none() && row.sinal_conv.is_none())
            {
                return Err(invalid());
            }
        }
        if !keys
            .iter()
            .any(|k| k.len() == 5 && k.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err(invalid());
        }
    }
    Ok(serie)
}

pub(super) fn plan(opts: &BuildOptions, out: &mut Vec<PlannedFile>) -> Result<()> {
    let client = opts
        .from_source
        .then(|| {
            Client::builder()
                .max_tls_version(Version::TLS_1_2)
                .user_agent(concat!("nifrs/", env!("CARGO_PKG_VERSION")))
                .timeout(Duration::from_secs(20))
                .build()
        })
        .transpose()?;
    for (idx, (code, slug, label)) in INDICADORES.iter().copied().enumerate() {
        let file = format!("ine_setor_{code}.json");
        let path = opts.cache_dir.join(&file);
        let url = format!(
            "https://www.ine.pt/ine/json_indicador/pindica.jsp?op=2&varcd={code}&Dim1=T&Dim2=PT&lang=PT"
        );
        let mut serie = if path.is_file() {
            read(&path, code)
                .map_err(|e| eprintln!("==> Aviso [INE {code}] {e}"))
                .ok()
        } else {
            None
        };
        if let Some(client) = &client {
            if idx > 0 {
                std::thread::sleep(Duration::from_secs(1));
            }
            // O JSON do INE contém uma data de extração que muda a cada pedido.
            // Reutilizar apenas séries válidas com a mesma edição no catálogo.
            let modified = client
                .get(format!("{}/{slug}/", crate::catalog::DADOS_GOV_API_BASE))
                .send()
                .and_then(|r| r.error_for_status())
                .and_then(|r| r.json::<crate::catalog::ApiDataset>())
                .ok()
                .and_then(|d| d.last_modified);
            let validator = cache_validator_path(&path);
            if serie.is_none()
                || !is_cache_valid(&path, &validator, None, modified.as_deref(), None)
            {
                let pending = path.with_extension("pending");
                match download_with_client(client, &url, &pending)
                    .and_then(|_| read(&pending, code))
                {
                    Ok(next) => {
                        if serie.as_ref() != Some(&next) {
                            fs::rename(&pending, &path)?;
                            serie = Some(next);
                        } else {
                            let _ = fs::remove_file(pending);
                        }
                        write_cache_validator(&validator, modified.as_deref(), None);
                    }
                    Err(e) => {
                        let _ = fs::remove_file(pending);
                        eprintln!("==> Aviso [INE {code}] {e}. A usar a cache se disponível.");
                    }
                }
            }
        }
        let Some(serie) = serie else { continue };
        out.push(PlannedFile {
            meta: ResolvedResource {
                fonte_key: format!("ine_setor_{code}"),
                entidade_oficial: "Instituto Nacional de Estatística".into(),
                dataset_slug: slug.into(),
                resource_title: format!("{label} por CAE Rev. 3 · Portugal"),
                resource_url: url,
                license: "cc-by".into(),
                local_filename: file,
                last_modified: Some(serie.atualizacao.clone()),
                etag: None,
                filesize: None,
            },
            job: SourceJob::IneSetor(serie),
            sha256: sha256_file(&path)?,
            path,
        });
    }
    Ok(())
}

impl Serie {
    pub(super) fn ingest(&self, conn: &mut Connection) -> Result<IngestStats> {
        let tx = conn.transaction()?;
        let mut stats = IngestStats::default();
        {
            let mut insert=tx.prepare("INSERT INTO ine_setor_cae(cae,ano,indicador,designacao,valor,nota) VALUES (?1,?2,?3,?4,?5,?6)")?;
            for (year, rows) in &self.anos {
                for r in rows {
                    stats.rows_total += 1;
                    // As secções por letra e o total nacional não são prefixos numéricos.
                    if !(2..=5).contains(&r.dim_3.len())
                        || !r.dim_3.bytes().all(|b| b.is_ascii_digit())
                    {
                        continue;
                    }
                    let nota = r.sinal_conv_desc.as_ref().or(r.sinal_conv.as_ref());
                    insert.execute(params![
                        r.dim_3,
                        year,
                        self.codigo,
                        r.dim_3_t,
                        r.valor,
                        nota
                    ])?;
                    stats.rows_kept += 1;
                }
            }
        }
        tx.commit()?;
        Ok(stats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ingest::build_database, query::Database};

    #[test]
    fn exact_national_series_keep_disclosure_flags_and_separate_years() {
        let dir = std::env::temp_dir().join(format!("nifrs-ine-cae-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let opts = BuildOptions {
            cache_dir: dir.clone(),
            output_db: dir.join("setores.sqlite"),
            from_source: false,
            only_explicit_licenses: true,
            ..Default::default()
        };
        let path = dir.join("ine_setor_0013838.json");
        let text = r#"[{"IndicadorCod":"0013838","IndicadorDsg":"Empresas por CAE Rev. 3","DataUltimoAtualizacao":"2025-12-11","Dados":{
            "2024":[{"geocod":"PT","dim_3":"62","dim_3_t":"Informática","valor":"17"},
                    {"geocod":"PT","dim_3":"62010","dim_3_t":"Programação","valor":"10"}],
            "2023":[{"geocod":"PT","dim_3":"62010","dim_3_t":"Programação","valor":"0"}]}}]"#;
        for bad in [
            text.replace("Rev. 3", "Rev. 4"),
            text.replace("PT", "ES"),
            text.replace("0013838", "0013839"),
        ] {
            fs::write(&path, bad).unwrap();
            assert!(read(&path, "0013838").is_err());
        }
        fs::write(&path, text).unwrap();
        fs::write(
            dir.join("ine_setor_0013839.json"),
            text.replace("0013838", "0013839").replace(
                r#""valor":"10""#,
                r#""sinal_conv":"…","sinal_conv_desc":"Dado confidencial""#,
            ),
        )
        .unwrap();
        let report = build_database(&opts).unwrap();
        assert_eq!(report.sources_ingested, 2);
        let db = Database::open_readonly(&opts.output_db).unwrap();
        let div = db.sector_summary("62", 10).unwrap();
        assert_eq!(div.totais.total_entidades, 0);
        assert_eq!(div.ine_portugal[0].empresas, Some(17));
        let reg = db.sector_summary("62010", 10).unwrap().ine_portugal;
        assert_eq!(reg.len(), 2);
        assert_eq!(reg[0].ano, 2024);
        assert_eq!(reg[0].empresas, Some(10));
        assert_eq!(reg[0].pessoal_ao_servico, None);
        assert_eq!(reg[0].notas, ["Dado confidencial"]);
        assert_eq!(reg[1].empresas, Some(0));
        drop(db);
        fs::remove_dir_all(dir).unwrap();
    }
}
