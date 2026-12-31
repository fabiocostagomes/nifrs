use thiserror::Error;

#[derive(Debug, Error)]
pub enum NifrsError {
    #[error(
        "NIF inválido ou excluído pela política RGPD (apenas pessoas coletivas e entidades públicas): {0}"
    )]
    InvalidOrFilteredNif(String),

    #[error("NIF ausente da base atual")]
    EntityNotFound,

    #[error(
        "Base de dados não encontrada em {0}. Executa `nifrs update` ou `nifrs build --from-source`."
    )]
    DatabaseNotFound(String),

    #[error(
        "A base instalada não inclui o Plano Anual de Avisos do Portugal 2030. Corre `nifrs update` para obter uma edição com o plano."
    )]
    PlanoIndisponivel,

    #[error("Erro SQLite: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("Erro HTTP: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Erro de I/O: {0}")]
    Io(#[from] std::io::Error),

    #[error("Erro JSON: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Erro ZIP: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("Erro CSV: {0}")]
    Csv(#[from] csv::Error),

    #[error("Erro ao ler ficheiro Excel: {0}")]
    Excel(String),

    #[error("Erro ao ler ficheiro ODS/XML: {0}")]
    Ods(String),

    #[error("Verificação de integridade SHA-256 falhou: esperado {expected}, obtido {actual}")]
    ChecksumMismatch { expected: String, actual: String },

    #[error("Recurso não encontrado na API dados.gov.pt: {0}")]
    ResourceNotFound(String),

    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, NifrsError>;
