//! Utilities สำหรับเชื่อมต่อ FoundationDB และจัดการ keyspace/codec

use std::error::Error as StdError;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Error, Result};
use foundationdb::api::{FdbApiBuilder, NetworkAutoStop};
use foundationdb::{Database, FdbBindingError, RetryableTransaction};
use once_cell::sync::OnceCell;
use tracing::info;

pub mod codec;
pub mod keyspace;
pub mod payroll_repo;
pub mod procurement_keyspace;
pub mod procurement_repo;

static NETWORK: OnceCell<NetworkAutoStop> = OnceCell::new();

/// เลือก API 740 และสตาร์ท network thread เพียงครั้งเดียวทั้งโปรเซส
fn ensure_network() -> Result<()> {
    NETWORK
        .get_or_try_init(|| {
            info!("foundationdb: selecting API version 740");
            let builder = FdbApiBuilder::default().set_runtime_version(740);
            let network = unsafe {
                builder
                    .build()
                    .context("เลือก FoundationDB API version 740")?
                    .boot()
                    .context("สตาร์ท FoundationDB network thread")?
            };
            Ok(network)
        })
        .map(|_| ())
}

/// เตรียม FoundationDB Database object
///
/// หาก `cluster_file` เป็น `None` จะใช้ค่าเริ่มต้น (`fdb.cluster` จาก `/usr/local/etc/` หรือค่า env)
pub fn init_fdb(cluster_file: Option<&Path>) -> Result<Arc<Database>> {
    ensure_network()?;

    let database = match cluster_file {
        Some(path) => {
            let as_str = path
                .to_str()
                .context("cluster file path ไม่สามารถแปลงเป็น UTF-8 ได้")?;
            Database::from_path(as_str)
        }
        None => Database::default(),
    }
    .map_err(Error::from)
    .context("สร้าง FoundationDB database ไม่สำเร็จ")?;

    Ok(Arc::new(database))
}

/// รัน transactional closure พร้อม retry อัตโนมัติ
pub async fn with_tx<F, Fut, T, E>(db: &Database, operation: F) -> Result<T>
where
    F: Fn(RetryableTransaction, bool) -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = Result<T, E>> + Send + 'static,
    T: Send + 'static,
    E: StdError + Send + Sync + 'static,
{
    db.run(move |trx, maybe_committed| {
        let fut = operation(trx, bool::from(maybe_committed));
        async move {
            fut.await.map_err(|err| {
                let boxed: Box<dyn StdError + Send + Sync> = Box::new(err);
                FdbBindingError::new_custom_error(boxed)
            })
        }
    })
    .await
    .map_err(convert_binding_error)
}

fn convert_binding_error(err: FdbBindingError) -> Error {
    match err {
        FdbBindingError::NonRetryableFdbError(inner) => Error::new(inner),
        FdbBindingError::HcaError(inner) => Error::msg(format!("{inner:?}")),
        FdbBindingError::DirectoryError(inner) => Error::msg(format!("{inner:?}")),
        FdbBindingError::PackError(inner) => Error::msg(format!("{inner:?}")),
        FdbBindingError::ReferenceToTransactionKept => Error::msg(
            "foundationdb: reference to transaction kept ระหว่าง retry (ตรวจสอบให้ไม่มี Rc/Arc อ้างถึง RetryableTransaction)",
        ),
        FdbBindingError::CustomError(inner) => {
            let message = inner.to_string();
            Error::msg(message)
        }
        FdbBindingError::TransactionMetricsNotFound => {
            Error::msg("foundationdb: transaction metrics ไม่พร้อมใช้งาน")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::{decode_val, encode_val};
    use crate::keyspace::KeyBuilder;
    use serde::{Deserialize, Serialize};
    use uuid::Uuid;

    #[derive(Debug, Deserialize, Serialize, PartialEq, Eq)]
    struct Sample {
        tenant: String,
        amount: i64,
    }

    #[test]
    fn codec_round_trip() {
        let sample = Sample {
            tenant: "TENANT-01".to_string(),
            amount: 42,
        };

        let encoded = encode_val(&sample).expect("encode");
        let decoded: Sample = decode_val(&encoded).expect("decode");

        assert_eq!(decoded, sample);
    }

    #[test]
    fn key_builder_handles_segments() {
        let mut builder = KeyBuilder::new();
        builder.push_str("t");
        builder.push_str("TEN");
        builder.push_str("payroll");
        builder.push_str("oltp");
        builder.push_uuid(Uuid::nil());

        let key = builder.to_vec();
        assert!(key.starts_with(b"/t/TEN/payroll/oltp/"));
        let (start, end) = builder.range_prefix();
        assert!(start < end);
        assert_eq!(start, key);
        assert_eq!(end, {
            let mut tmp = key.clone();
            tmp.push(0xFF);
            tmp
        });
    }
}
