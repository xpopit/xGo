use std::sync::Arc;

use foundationdb::Database;
use procurement::model::{DocumentHeader, LineKey, ProcurementLine};
use procurement::ports::{ProcurementRepo, ProcurementRepoError};
use shared::TenantId;

use crate::codec::{decode_val, encode_val};
use crate::procurement_keyspace;
use crate::with_tx;

#[derive(Clone)]
pub struct FdbProcurementRepo {
    db: Arc<Database>,
}

impl FdbProcurementRepo {
    pub fn new(db: Arc<Database>) -> Self {
        Self { db }
    }
}

#[derive(Debug, thiserror::Error)]
enum RepoInnerError {
    #[error(transparent)]
    Fdb(#[from] foundationdb::FdbError),
    #[error(transparent)]
    Codec(#[from] crate::codec::CodecError),
}

impl ProcurementRepo for FdbProcurementRepo {
    async fn upsert_line(&self, line: ProcurementLine) -> Result<(), ProcurementRepoError> {
        let header_bytes = encode_val(&line.header)
            .map_err(ProcurementRepoError::storage)?;
        let line_bytes =
            encode_val(&line).map_err(ProcurementRepoError::storage)?;

        let header_key = procurement_keyspace::document_root(line.header.key());
        let line_key = procurement_keyspace::line_key(&line.line_key());

        with_tx(&self.db, move |trx, _| {
            let header_payload = header_bytes.clone();
            let line_payload = line_bytes.clone();
            let header_key = header_key.clone();
            let line_key = line_key.clone();
            async move {
                trx.set(&header_key, &header_payload);
                trx.set(&line_key, &line_payload);
                Ok::<_, RepoInnerError>(())
            }
        })
        .await
        .map_err(ProcurementRepoError::storage)
    }

    async fn get_line(
        &self,
        key: &LineKey,
    ) -> Result<Option<ProcurementLine>, ProcurementRepoError> {
        let _tenant: &TenantId = &key.document.tenant_id;
        let trx = self
            .db
            .create_trx()
            .map_err(ProcurementRepoError::storage)?;
        let key_bytes = procurement_keyspace::line_key(key);
        let raw = trx
            .get(&key_bytes, false)
            .await
            .map_err(ProcurementRepoError::storage)?;
        if let Some(value) = raw.value() {
            let line: ProcurementLine =
                decode_val(value).map_err(ProcurementRepoError::storage)?;
            Ok(Some(line))
        } else {
            Ok(None)
        }
    }

    async fn upsert_document_header(
        &self,
        header: DocumentHeader,
    ) -> Result<(), ProcurementRepoError> {
        let key = procurement_keyspace::document_root(header.key());
        let payload =
            encode_val(&header).map_err(ProcurementRepoError::storage)?;
        with_tx(&self.db, move |trx, _| {
            let payload = payload.clone();
            let key = key.clone();
            async move {
                trx.set(&key, &payload);
                Ok::<_, RepoInnerError>(())
            }
        })
        .await
        .map_err(ProcurementRepoError::storage)
    }
}

