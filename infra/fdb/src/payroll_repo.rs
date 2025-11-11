use std::sync::Arc;

use async_trait::async_trait;
use foundationdb::options::StreamingMode;
use foundationdb::{Database, RangeOption};
use payroll::ports::{PayrollPortError, PayrollRepo, PayrollTransaction};
use thiserror::Error;

use crate::codec::{decode_val, encode_val};
use crate::keyspace::KeyBuilder;
use crate::with_tx;
use shared::{EmployeeId, Money, PayrollPeriod, TenantId};

#[derive(Clone)]
pub struct FdbPayrollRepo {
    db: Arc<Database>,
}

impl FdbPayrollRepo {
    pub fn new(db: Arc<Database>) -> Self {
        Self { db }
    }

    pub async fn scan_period(
        &self,
        tenant_id: &TenantId,
        period: PayrollPeriod,
    ) -> Result<Vec<PayrollTransaction>, PayrollPortError> {
        let (start, end) = period_range(tenant_id, period);
        let raw = fetch_range(&self.db, start, end).await?;
        decode_transactions(raw)
    }

    pub async fn write_period_summary(
        &self,
        tenant_id: &TenantId,
        period: PayrollPeriod,
        totals: &[(EmployeeId, Money)],
    ) -> Result<(), PayrollPortError> {
        let (start, end) = olap_range(tenant_id, period);
        let writes = Arc::new(
            totals
                .iter()
                .map(|(employee, total)| {
                    let key = olap_key(tenant_id, period, employee);
                    let value = encode_val(total)?;
                    Ok::<_, RepoError>((key, value))
                })
                .collect::<Result<Vec<_>, _>>()
                .map_err(PayrollPortError::repository)?,
        );
        let start = Arc::new(start);
        let end = Arc::new(end);

        with_tx(&self.db, move |trx, _| {
            let writes = writes.clone();
            let start = start.clone();
            let end = end.clone();
            async move {
                trx.clear_range(start.as_ref().as_slice(), end.as_ref().as_slice());
                for (key, value) in writes.iter() {
                    trx.set(key.as_slice(), value.as_slice());
                }
                Ok::<_, RepoError>(())
            }
        })
        .await
        .map_err(PayrollPortError::repository)
    }
}

#[async_trait]
impl PayrollRepo for FdbPayrollRepo {
    async fn append_transaction(&self, txn: PayrollTransaction) -> Result<(), PayrollPortError> {
        let key = transaction_key(&txn);
        let value = encode_val(&txn).map_err(PayrollPortError::repository)?;

        with_tx(&self.db, move |trx, _| {
            let key = key.clone();
            let value = value.clone();
            async move {
                trx.set(&key, &value);
                Ok::<(), RepoError>(())
            }
        })
        .await
        .map_err(PayrollPortError::repository)
    }

    async fn list_transactions(
        &self,
        tenant_id: &TenantId,
        period: PayrollPeriod,
        employee_id: &EmployeeId,
    ) -> Result<Vec<PayrollTransaction>, PayrollPortError> {
        let (range_start, range_end) = employee_range(tenant_id, period, employee_id);
        let values = fetch_range(&self.db, range_start, range_end).await?;
        decode_transactions(values)
    }
}

fn employee_prefix(
    tenant_id: &TenantId,
    period: PayrollPeriod,
    employee_id: &EmployeeId,
) -> KeyBuilder {
    let mut builder = KeyBuilder::new();
    builder
        .push_str("t")
        .push_str(tenant_id.as_str())
        .push_str("payroll")
        .push_str("oltp")
        .push_str("transactions")
        .push_str(&period.to_string())
        .push_str(employee_id.as_str());
    builder
}

fn employee_range(
    tenant_id: &TenantId,
    period: PayrollPeriod,
    employee_id: &EmployeeId,
) -> (Vec<u8>, Vec<u8>) {
    let builder = employee_prefix(tenant_id, period, employee_id);
    builder.range_prefix()
}

fn transaction_key(txn: &PayrollTransaction) -> Vec<u8> {
    let mut builder = employee_prefix(&txn.tenant_id, txn.period, &txn.employee_id);
    builder
        .push_i64(txn.occurred_at.timestamp_millis())
        .push_uuid(txn.transaction_id);
    builder.to_vec()
}

fn period_prefix(tenant_id: &TenantId, period: PayrollPeriod) -> KeyBuilder {
    let mut builder = KeyBuilder::new();
    builder
        .push_str("t")
        .push_str(tenant_id.as_str())
        .push_str("payroll")
        .push_str("oltp")
        .push_str("transactions")
        .push_str(&period.to_string());
    builder
}

fn period_range(tenant_id: &TenantId, period: PayrollPeriod) -> (Vec<u8>, Vec<u8>) {
    let builder = period_prefix(tenant_id, period);
    builder.range_prefix()
}

fn olap_prefix(tenant_id: &TenantId, period: PayrollPeriod) -> KeyBuilder {
    let mut builder = KeyBuilder::new();
    builder
        .push_str("t")
        .push_str(tenant_id.as_str())
        .push_str("payroll")
        .push_str("olap")
        .push_str("period")
        .push_str(&period.to_string());
    builder
}

fn olap_range(tenant_id: &TenantId, period: PayrollPeriod) -> (Vec<u8>, Vec<u8>) {
    let builder = olap_prefix(tenant_id, period);
    builder.range_prefix()
}

fn olap_key(tenant_id: &TenantId, period: PayrollPeriod, employee: &EmployeeId) -> Vec<u8> {
    let mut builder = olap_prefix(tenant_id, period);
    builder.push_str(employee.as_str());
    builder.to_vec()
}

async fn fetch_range(
    db: &Arc<Database>,
    start: Vec<u8>,
    end: Vec<u8>,
) -> Result<Vec<Vec<u8>>, PayrollPortError> {
    let start = Arc::new(start);
    let end = Arc::new(end);
    with_tx(db, move |trx, _| {
        let start = start.clone();
        let end = end.clone();
        async move {
            let mut opt = RangeOption::from((start.as_ref().as_slice(), end.as_ref().as_slice()));
            opt.mode = StreamingMode::WantAll;
            let rows = trx.get_range(&opt, usize::MAX, false).await?;
            let values = rows.into_iter().map(|kv| kv.value().to_vec()).collect();
            Ok::<_, RepoError>(values)
        }
    })
    .await
    .map_err(PayrollPortError::repository)
}

fn decode_transactions(
    raw_values: Vec<Vec<u8>>,
) -> Result<Vec<PayrollTransaction>, PayrollPortError> {
    raw_values
        .into_iter()
        .map(|bytes| decode_val(&bytes).map_err(PayrollPortError::repository))
        .collect()
}

#[derive(Debug, Error)]
enum RepoError {
    #[error(transparent)]
    Fdb(#[from] foundationdb::FdbError),
    #[error(transparent)]
    Codec(#[from] crate::codec::CodecError),
}

impl From<RepoError> for PayrollPortError {
    fn from(err: RepoError) -> Self {
        PayrollPortError::repository(err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use payroll::ports::{PayrollLine, PayrollLineKind};
    use rust_decimal::Decimal;
    use shared::{EmployeeId, Money, PayrollPeriod, TenantId};
    use std::str::FromStr;
    use uuid::Uuid;

    fn sample_txn(period: PayrollPeriod, employee: &str, occurred_ms: i64) -> PayrollTransaction {
        let amount = Money::new(Decimal::from_str("1000").unwrap()).unwrap();
        PayrollTransaction {
            tenant_id: TenantId::new("TEN").unwrap(),
            employee_id: EmployeeId::new(employee).unwrap(),
            period,
            transaction_id: Uuid::from_u128(42),
            occurred_at: Utc.timestamp_millis_opt(occurred_ms).unwrap(),
            lines: vec![PayrollLine {
                code: "BASE".into(),
                kind: PayrollLineKind::Earning,
                amount,
                description: None,
            }],
            net_pay: amount,
            metadata: Default::default(),
        }
    }

    #[test]
    fn key_path_contains_expected_segments() {
        let txn = sample_txn(
            PayrollPeriod::new(2025, 10).unwrap(),
            "EMP1",
            1_700_000_000_000,
        );
        let key = transaction_key(&txn);
        let text = String::from_utf8_lossy(&key[..key.len() - 24]); // ตัด timestamp/uuid
        assert!(text.starts_with("/t/TEN/payroll/oltp/transactions/2025-10/EMP1/"));
    }

    #[test]
    fn range_encloses_transaction_keys() {
        let period = PayrollPeriod::new(2025, 10).unwrap();
        let txn1 = transaction_key(&sample_txn(period, "EMP1", 1));
        let txn2 = transaction_key(&sample_txn(period, "EMP1", 2));
        let (start, end) = employee_range(
            &TenantId::new("TEN").unwrap(),
            period,
            &EmployeeId::new("EMP1").unwrap(),
        );
        assert!(txn1 >= start && txn1 < end);
        assert!(txn2 >= start && txn2 < end);
    }

    #[test]
    fn olap_key_prefix_matches() {
        let period = PayrollPeriod::new(2025, 10).unwrap();
        let key = olap_key(
            &TenantId::new("TEN").unwrap(),
            period,
            &EmployeeId::new("EMP1").unwrap(),
        );
        let text = String::from_utf8_lossy(&key);
        assert!(text.starts_with("/t/TEN/payroll/olap/period/2025-10/EMP1"));
    }

    #[test]
    fn codec_round_trip() {
        let txn = sample_txn(
            PayrollPeriod::new(2025, 10).unwrap(),
            "EMP1",
            1_700_000_000_000,
        );
        let encoded = encode_val(&txn).unwrap();
        let decoded: PayrollTransaction = decode_val(&encoded).unwrap();
        assert_eq!(decoded.net_pay, txn.net_pay);
        assert_eq!(decoded.lines.len(), 1);
    }
}
