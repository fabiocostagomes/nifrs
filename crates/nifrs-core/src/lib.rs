//! Núcleo do `nifrs` para ingestão, cruzamento relacional e consulta
//! de dados abertos oficiais de Portugal (`dados.gov.pt`).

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
