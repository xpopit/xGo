use std::collections::BTreeMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared::{EmployeeId, Money, PayrollPeriod, TenantId};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PayrollLine {
    pub code: String,
    pub kind: PayrollLineKind,
    pub amount: Money,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PayrollLineKind {
    Earning,
    Deduction,
    EmployerContribution,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PayrollTransaction {
    pub tenant_id: TenantId,
    pub employee_id: EmployeeId,
    pub period: PayrollPeriod,
    pub transaction_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub lines: Vec<PayrollLine>,
    pub net_pay: Money,
    pub metadata: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmployeeSnapshot {
    pub tenant_id: TenantId,
    pub employee_id: EmployeeId,
    pub hire_date: NaiveDate,
    pub termination_date: Option<NaiveDate>,
    pub base_salary: Money,
    pub currency: String,
    pub cost_center: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PayrollJournal {
    pub tenant_id: TenantId,
    pub period: PayrollPeriod,
    pub employee_id: EmployeeId,
    pub transaction_id: Uuid,
    pub debit_accounts: Vec<JournalEntry>,
    pub credit_accounts: Vec<JournalEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalEntry {
    pub account_code: String,
    pub amount: Money,
    pub memo: Option<String>,
}

#[async_trait]
pub trait PayrollRepo: Send + Sync {
    async fn append_transaction(&self, txn: PayrollTransaction) -> Result<(), PayrollPortError>;

    async fn list_transactions(
        &self,
        tenant_id: &TenantId,
        period: PayrollPeriod,
        employee_id: &EmployeeId,
    ) -> Result<Vec<PayrollTransaction>, PayrollPortError>;
}

#[async_trait]
pub trait HrmPort: Send + Sync {
    async fn load_employee(
        &self,
        tenant_id: &TenantId,
        employee_id: &EmployeeId,
        as_of: NaiveDate,
    ) -> Result<EmployeeSnapshot, PayrollPortError>;
}

#[async_trait]
pub trait AccountingPort: Send + Sync {
    async fn publish_payroll_journal(
        &self,
        journal: PayrollJournal,
    ) -> Result<(), PayrollPortError>;
}

#[derive(Debug, Error)]
pub enum PayrollPortError {
    #[error("repository error: {0}")]
    Repository(String),
    #[error("HRM error: {0}")]
    Hrm(String),
    #[error("accounting error: {0}")]
    Accounting(String),
    #[error("unknown port error: {0}")]
    Unknown(String),
}

impl PayrollPortError {
    pub fn repository<E: std::fmt::Display>(err: E) -> Self {
        PayrollPortError::Repository(err.to_string())
    }

    pub fn hrm<E: std::fmt::Display>(err: E) -> Self {
        PayrollPortError::Hrm(err.to_string())
    }

    pub fn accounting<E: std::fmt::Display>(err: E) -> Self {
        PayrollPortError::Accounting(err.to_string())
    }
}
