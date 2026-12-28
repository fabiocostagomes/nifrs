//! Núcleo do `nifrs` para ingestão, cruzamento relacional e consulta
//! de dados abertos oficiais de Portugal (`dados.gov.pt`).

pub mod bundle;
pub mod catalog;
#[cfg(test)]
mod contrato;
pub mod error;
pub mod http;
pub mod ine_cae;
pub mod ingest;
pub mod nif;
pub mod paths;
pub mod query;
pub mod report;
pub mod schema;
mod texto;
pub mod vies;

/// Versão atual da crate `nifrs-core`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_non_empty() {
        assert!(!VERSION.is_empty());
    }
}
