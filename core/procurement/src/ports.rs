use crate::model::{DocumentHeader, LineKey, ProcurementLine};
use async_trait::async_trait;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ProcurementRepoError {
    #[error("storage error: {0}")]
    Storage(String),
}

impl ProcurementRepoError {
    pub fn storage<E: std::fmt::Display>(err: E) -> Self {
        Self::Storage(err.to_string())
    }
}

#[async_trait]
pub trait ProcurementRepo: Send + Sync {
    async fn upsert_line(&self, line: ProcurementLine) -> Result<(), ProcurementRepoError>;

    async fn get_line(
        &self,
        key: &LineKey,
    ) -> Result<Option<ProcurementLine>, ProcurementRepoError>;

    async fn upsert_document_header(
        &self,
        header: DocumentHeader,
    ) -> Result<(), ProcurementRepoError>;
}
