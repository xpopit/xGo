use std::collections::BTreeMap;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use shared::{EmployeeId, Money, MoneyError, PayrollPeriod, TenantId};
use thiserror::Error;
use uuid::Uuid;

use crate::ports::{
    AccountingPort, EmployeeSnapshot, HrmPort, JournalEntry, PayrollJournal, PayrollLine,
    PayrollLineKind, PayrollPortError, PayrollRepo, PayrollTransaction,
};

pub trait PayrollClock: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
}

#[derive(Debug, Clone)]
pub struct SystemClock;

impl PayrollClock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

#[derive(Debug, Clone)]
pub struct PayrollComponent {
    pub code: String,
    pub amount: Money,
    pub description: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PayrollCommand {
    pub tenant_id: TenantId,
    pub period: PayrollPeriod,
    pub employee_id: EmployeeId,
    pub earnings: Vec<PayrollComponent>,
    pub deductions: Vec<PayrollComponent>,
    pub employer_contributions: Vec<PayrollComponent>,
    pub metadata: BTreeMap<String, String>,
    pub transaction_id: Option<Uuid>,
    pub occurred_at: Option<DateTime<Utc>>,
    pub expense_account: String,
    pub payable_account: String,
}

pub struct PayrollServiceImpl<R, H, A, C>
where
    R: PayrollRepo + 'static,
    H: HrmPort + 'static,
    A: AccountingPort + 'static,
    C: PayrollClock + 'static,
{
    repo: Arc<R>,
    hrm: Arc<H>,
    accounting: Arc<A>,
    clock: Arc<C>,
}

impl<R, H, A, C> PayrollServiceImpl<R, H, A, C>
where
    R: PayrollRepo + 'static,
    H: HrmPort + 'static,
    A: AccountingPort + 'static,
    C: PayrollClock + 'static,
{
    pub fn new(repo: Arc<R>, hrm: Arc<H>, accounting: Arc<A>, clock: Arc<C>) -> Self {
        Self {
            repo,
            hrm,
            accounting,
            clock,
        }
    }

    pub async fn record_transaction(
        &self,
        command: PayrollCommand,
    ) -> Result<PayrollTransaction, PayrollServiceError> {
        let PayrollCommand {
            tenant_id,
            period,
            employee_id,
            earnings,
            deductions,
            employer_contributions,
            metadata,
            transaction_id,
            occurred_at,
            expense_account,
            payable_account,
        } = command;

        if earnings.is_empty() {
            return Err(PayrollServiceError::Validation(
                "ต้องมี earnings อย่างน้อย 1 รายการ".into(),
            ));
        }

        validate_components(&earnings)?;
        validate_components(&deductions)?;
        validate_components(&employer_contributions)?;

        let period_end = period.end_date();
        let employee = self
            .hrm
            .load_employee(&tenant_id, &employee_id, period_end)
            .await
            .map_err(PayrollServiceError::from)?;
        ensure_employee_active(&employee, period)?;

        let earnings_total = sum_components(&earnings)?;
        let deduction_total = sum_components(&deductions)?;
        let employer_total = sum_components(&employer_contributions)?;

        let net_pay = earnings_total
            .checked_sub(deduction_total)
            .map_err(PayrollServiceError::from)?;

        if net_pay.amount() < Decimal::ZERO {
            return Err(PayrollServiceError::Validation(
                "ผลรวม deduction มากกว่า earnings".into(),
            ));
        }

        let occurred_at = occurred_at.unwrap_or_else(|| self.clock.now());
        let transaction_id = transaction_id.unwrap_or_else(Uuid::new_v4);
        let mut metadata = metadata;
        metadata.insert("net_pay".into(), net_pay.to_string());
        metadata.insert("gross_pay".into(), earnings_total.to_string());
        metadata.insert("deductions".into(), deduction_total.to_string());
        if employer_total != Money::ZERO {
            metadata.insert("employer_contrib".into(), employer_total.to_string());
        }

        let mut lines =
            Vec::with_capacity(earnings.len() + deductions.len() + employer_contributions.len());
        lines.extend(earnings.into_iter().map(|component| PayrollLine {
            code: component.code,
            kind: PayrollLineKind::Earning,
            amount: component.amount,
            description: component.description,
        }));
        lines.extend(deductions.into_iter().map(|component| PayrollLine {
            code: component.code,
            kind: PayrollLineKind::Deduction,
            amount: component.amount,
            description: component.description,
        }));
        lines.extend(
            employer_contributions
                .into_iter()
                .map(|component| PayrollLine {
                    code: component.code,
                    kind: PayrollLineKind::EmployerContribution,
                    amount: component.amount,
                    description: component.description,
                }),
        );

        let transaction = PayrollTransaction {
            tenant_id: tenant_id.clone(),
            employee_id: employee_id.clone(),
            period,
            transaction_id,
            occurred_at,
            lines,
            net_pay,
            metadata: metadata.clone(),
        };

        self.repo
            .append_transaction(transaction.clone())
            .await
            .map_err(PayrollServiceError::from)?;

        let journal = build_journal(
            &tenant_id,
            period,
            &employee_id,
            &expense_account,
            &payable_account,
            transaction_id,
            net_pay,
            earnings_total,
            deduction_total,
            employer_total,
        )?;
        self.accounting
            .publish_payroll_journal(journal)
            .await
            .map_err(PayrollServiceError::from)?;

        Ok(transaction)
    }
}

fn validate_components(components: &[PayrollComponent]) -> Result<(), PayrollServiceError> {
    for component in components {
        if component.amount.amount() <= Decimal::ZERO {
            return Err(PayrollServiceError::Validation(format!(
                "amount ของ {} ต้องเป็นบวก",
                component.code
            )));
        }
    }
    Ok(())
}

fn sum_components(components: &[PayrollComponent]) -> Result<Money, PayrollServiceError> {
    let mut total = Money::ZERO;
    for component in components {
        total = total
            .checked_add(component.amount)
            .map_err(PayrollServiceError::from)?;
    }
    Ok(total)
}

fn ensure_employee_active(
    employee: &EmployeeSnapshot,
    period: PayrollPeriod,
) -> Result<(), PayrollServiceError> {
    let period_end = period.end_date();
    if employee.hire_date > period_end {
        return Err(PayrollServiceError::EmployeeNotActive(
            employee.employee_id.clone(),
        ));
    }
    if let Some(terminated) = employee.termination_date {
        if terminated < period.start_date() {
            return Err(PayrollServiceError::EmployeeNotActive(
                employee.employee_id.clone(),
            ));
        }
    }
    Ok(())
}

fn build_journal(
    tenant_id: &TenantId,
    period: PayrollPeriod,
    employee_id: &EmployeeId,
    expense_account: &str,
    payable_account: &str,
    transaction_id: Uuid,
    net_pay: Money,
    earnings_total: Money,
    deduction_total: Money,
    employer_total: Money,
) -> Result<PayrollJournal, PayrollServiceError> {
    let debit_total = earnings_total
        .checked_add(employer_total)
        .map_err(PayrollServiceError::from)?;
    let credit_payable = net_pay
        .checked_add(deduction_total)
        .map_err(PayrollServiceError::from)?
        .checked_add(employer_total)
        .map_err(PayrollServiceError::from)?;

    let debit = JournalEntry {
        account_code: expense_account.to_string(),
        amount: debit_total,
        memo: Some("Payroll expense".into()),
    };
    let credit = JournalEntry {
        account_code: payable_account.to_string(),
        amount: credit_payable,
        memo: Some("Payroll payable".into()),
    };

    Ok(PayrollJournal {
        tenant_id: tenant_id.clone(),
        period,
        employee_id: employee_id.clone(),
        transaction_id,
        debit_accounts: vec![debit],
        credit_accounts: vec![credit],
    })
}

#[derive(Debug, Error)]
pub enum PayrollServiceError {
    #[error("validation ล้มเหลว: {0}")]
    Validation(String),
    #[error("พนักงาน {0} ไม่อยู่ในสถานะ active")]
    EmployeeNotActive(EmployeeId),
    #[error(transparent)]
    Money(#[from] MoneyError),
    #[error(transparent)]
    Port(#[from] PayrollPortError),
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use chrono::NaiveDate;
    use std::sync::Mutex;

    struct TestClock {
        now: DateTime<Utc>,
    }

    impl PayrollClock for TestClock {
        fn now(&self) -> DateTime<Utc> {
            self.now
        }
    }

    struct InMemoryRepo {
        pub stored: Mutex<Vec<PayrollTransaction>>,
    }

    #[async_trait]
    impl PayrollRepo for InMemoryRepo {
        async fn append_transaction(
            &self,
            txn: PayrollTransaction,
        ) -> Result<(), PayrollPortError> {
            self.stored.lock().unwrap().push(txn);
            Ok(())
        }

        async fn list_transactions(
            &self,
            tenant_id: &TenantId,
            period: PayrollPeriod,
            employee_id: &EmployeeId,
        ) -> Result<Vec<PayrollTransaction>, PayrollPortError> {
            let data = self.stored.lock().unwrap();
            Ok(data
                .iter()
                .filter(|txn| {
                    &txn.tenant_id == tenant_id
                        && txn.period == period
                        && &txn.employee_id == employee_id
                })
                .cloned()
                .collect())
        }
    }

    struct StubHrm {
        pub snapshot: EmployeeSnapshot,
    }

    #[async_trait]
    impl HrmPort for StubHrm {
        async fn load_employee(
            &self,
            _tenant_id: &TenantId,
            _employee_id: &EmployeeId,
            _as_of: NaiveDate,
        ) -> Result<EmployeeSnapshot, PayrollPortError> {
            Ok(self.snapshot.clone())
        }
    }

    struct StubAccounting {
        pub journals: Mutex<Vec<PayrollJournal>>,
    }

    #[async_trait]
    impl AccountingPort for StubAccounting {
        async fn publish_payroll_journal(
            &self,
            journal: PayrollJournal,
        ) -> Result<(), PayrollPortError> {
            self.journals.lock().unwrap().push(journal);
            Ok(())
        }
    }

    fn tenant() -> TenantId {
        TenantId::new("TEN").unwrap()
    }

    fn employee() -> EmployeeId {
        EmployeeId::new("EMP001").unwrap()
    }

    fn money(value: &str) -> Money {
        Money::new(Decimal::from_str_exact(value).unwrap()).unwrap()
    }

    #[tokio::test]
    async fn record_transaction_happy_path() {
        let repo = Arc::new(InMemoryRepo {
            stored: Mutex::new(Vec::new()),
        });
        let clock = Arc::new(TestClock { now: Utc::now() });
        let hrm = Arc::new(StubHrm {
            snapshot: EmployeeSnapshot {
                tenant_id: tenant(),
                employee_id: employee(),
                hire_date: NaiveDate::from_ymd_opt(2020, 1, 1).unwrap(),
                termination_date: None,
                base_salary: money("1000"),
                currency: "THB".into(),
                cost_center: None,
            },
        });
        let accounting = Arc::new(StubAccounting {
            journals: Mutex::new(Vec::new()),
        });

        let service = PayrollServiceImpl::new(repo.clone(), hrm, accounting.clone(), clock);
        let command = PayrollCommand {
            tenant_id: tenant(),
            period: PayrollPeriod::new(2025, 10).unwrap(),
            employee_id: employee(),
            earnings: vec![
                PayrollComponent {
                    code: "BASE".into(),
                    amount: money("50000.00"),
                    description: Some("Base salary".into()),
                },
                PayrollComponent {
                    code: "ALLOW".into(),
                    amount: money("5000.00"),
                    description: Some("Allowance".into()),
                },
            ],
            deductions: vec![PayrollComponent {
                code: "TAX".into(),
                amount: money("6000"),
                description: Some("Withholding tax".into()),
            }],
            employer_contributions: vec![PayrollComponent {
                code: "SOCIAL".into(),
                amount: money("1000"),
                description: Some("Employer social security".into()),
            }],
            metadata: BTreeMap::new(),
            transaction_id: None,
            occurred_at: None,
            expense_account: "5000".into(),
            payable_account: "2100".into(),
        };

        let txn = service.record_transaction(command).await.unwrap();
        assert_eq!(txn.net_pay, money("49000"));
        assert_eq!(repo.stored.lock().unwrap().len(), 1);
        let journal = accounting.journals.lock().unwrap();
        assert_eq!(journal.len(), 1);
        assert_eq!(journal[0].debit_accounts[0].amount, money("56000"));
        assert_eq!(journal[0].credit_accounts[0].amount, money("56000"));
    }

    #[tokio::test]
    async fn reject_negative_net_pay() {
        let repo = Arc::new(InMemoryRepo {
            stored: Mutex::new(Vec::new()),
        });
        let clock = Arc::new(TestClock { now: Utc::now() });
        let hrm = Arc::new(StubHrm {
            snapshot: EmployeeSnapshot {
                tenant_id: tenant(),
                employee_id: employee(),
                hire_date: NaiveDate::from_ymd_opt(2020, 1, 1).unwrap(),
                termination_date: None,
                base_salary: money("1000"),
                currency: "THB".into(),
                cost_center: None,
            },
        });
        let accounting = Arc::new(StubAccounting {
            journals: Mutex::new(Vec::new()),
        });

        let service = PayrollServiceImpl::new(repo, hrm, accounting, clock);

        let command = PayrollCommand {
            tenant_id: tenant(),
            period: PayrollPeriod::new(2025, 10).unwrap(),
            employee_id: employee(),
            earnings: vec![PayrollComponent {
                code: "BASE".into(),
                amount: money("1000"),
                description: None,
            }],
            deductions: vec![PayrollComponent {
                code: "DEDUCTION".into(),
                amount: money("1200"),
                description: None,
            }],
            employer_contributions: vec![],
            metadata: BTreeMap::new(),
            transaction_id: None,
            occurred_at: None,
            expense_account: "5000".into(),
            payable_account: "2100".into(),
        };

        let err = service.record_transaction(command).await.unwrap_err();
        assert!(matches!(err, PayrollServiceError::Validation(_)));
    }

    #[tokio::test]
    async fn reject_inactive_employee() {
        let repo = Arc::new(InMemoryRepo {
            stored: Mutex::new(Vec::new()),
        });
        let clock = Arc::new(TestClock { now: Utc::now() });
        let hrm = Arc::new(StubHrm {
            snapshot: EmployeeSnapshot {
                tenant_id: tenant(),
                employee_id: employee(),
                hire_date: NaiveDate::from_ymd_opt(2020, 1, 1).unwrap(),
                termination_date: Some(NaiveDate::from_ymd_opt(2024, 12, 31).unwrap()),
                base_salary: money("1000"),
                currency: "THB".into(),
                cost_center: None,
            },
        });
        let accounting = Arc::new(StubAccounting {
            journals: Mutex::new(Vec::new()),
        });

        let service = PayrollServiceImpl::new(repo, hrm, accounting, clock);

        let command = PayrollCommand {
            tenant_id: tenant(),
            period: PayrollPeriod::new(2025, 1).unwrap(),
            employee_id: employee(),
            earnings: vec![PayrollComponent {
                code: "BASE".into(),
                amount: money("1000"),
                description: None,
            }],
            deductions: vec![],
            employer_contributions: vec![],
            metadata: BTreeMap::new(),
            transaction_id: None,
            occurred_at: None,
            expense_account: "5000".into(),
            payable_account: "2100".into(),
        };

        let err = service.record_transaction(command).await.unwrap_err();
        assert!(matches!(err, PayrollServiceError::EmployeeNotActive(_)));
    }
}
