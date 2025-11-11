use std::collections::BTreeMap;
use std::sync::Arc;

use anyhow::{Context as AnyhowContext, Result};
use async_graphql::http::{playground_source, GraphQLPlaygroundConfig};
use async_graphql::{Context, EmptySubscription, Enum, InputObject, Object, Schema, SimpleObject};
use async_graphql_axum::{GraphQLRequest, GraphQLResponse};
use async_trait::async_trait;
use axum::response::{Html, IntoResponse};
use axum::routing::get;
use axum::{Extension, Router};
use chrono::NaiveDate;
use fdb::init_fdb;
use fdb::payroll_repo::FdbPayrollRepo;
use obs::init_tracing;
use payroll::ports::PayrollRepo;
use payroll::ports::{
    AccountingPort, EmployeeSnapshot, HrmPort, PayrollJournal, PayrollLine, PayrollLineKind,
    PayrollPortError, PayrollTransaction,
};
use payroll::service::{PayrollCommand, PayrollComponent, PayrollServiceImpl, SystemClock};
use rust_decimal::Decimal;
use shared::{EmployeeId, Money, PayrollPeriod, TenantId};
use std::str::FromStr;
use tokio::net::TcpListener;
use tokio::signal;
use tracing::{error, info};

type AppSchema = Schema<QueryRoot, MutationRoot, EmptySubscription>;
type PayrollService = PayrollServiceImpl<FdbPayrollRepo, StaticHrm, LoggingAccounting, SystemClock>;

#[derive(Clone)]
struct AppState {
    repo: Arc<FdbPayrollRepo>,
    service: Arc<PayrollService>,
}

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();
    info!("bootstrapping api service");

    let db = init_fdb(None)?;
    let repo = Arc::new(FdbPayrollRepo::new(db));
    let hrm = Arc::new(StaticHrm::default());
    let accounting = Arc::new(LoggingAccounting::default());
    let clock = Arc::new(SystemClock);
    let service = Arc::new(PayrollServiceImpl::new(
        repo.clone(),
        hrm,
        accounting,
        clock,
    ));

    let schema = Schema::build(QueryRoot, MutationRoot, EmptySubscription)
        .data(AppState {
            repo: repo.clone(),
            service: service.clone(),
        })
        .finish();

    let app = Router::new()
        .route("/graphql", get(graphql_playground).post(graphql_handler))
        .layer(Extension(schema));

    let addr: std::net::SocketAddr = "0.0.0.0:8080".parse()?;
    let listener = TcpListener::bind(addr).await?;
    info!("GraphQL server listening on {}", listener.local_addr()?);

    axum::serve(listener, app.into_make_service())
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("server shutdown")?;

    Ok(())
}

async fn graphql_handler(
    Extension(schema): Extension<AppSchema>,
    req: GraphQLRequest,
) -> GraphQLResponse {
    schema.execute(req.into_inner()).await.into()
}

async fn graphql_playground() -> impl IntoResponse {
    Html(playground_source(
        GraphQLPlaygroundConfig::new("/graphql").subscription_endpoint("/graphql"),
    ))
}

async fn shutdown_signal() {
    let ctrl_c = async {
        signal::ctrl_c()
            .await
            .expect("failed to install CTRL+C handler");
    };
    #[cfg(unix)]
    let terminate = async {
        signal::unix::signal(signal::unix::SignalKind::terminate())
            .expect("failed to install signal handler")
            .recv()
            .await;
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    info!("shutdown signal received");
}

struct QueryRoot;

#[Object]
impl QueryRoot {
    async fn health(&self) -> &str {
        "ok"
    }

    async fn payroll_transactions(
        &self,
        ctx: &Context<'_>,
        tenant_id: String,
        period: String,
        employee_id: String,
    ) -> async_graphql::Result<Vec<PayrollTransactionNode>> {
        let state = ctx.data::<AppState>()?;
        let tenant = TenantId::new(tenant_id).map_err(gql_err)?;
        let period = PayrollPeriod::parse(&period).map_err(gql_err)?;
        let employee = EmployeeId::new(employee_id).map_err(gql_err)?;
        let txns = state
            .repo
            .list_transactions(&tenant, period, &employee)
            .await
            .map_err(gql_err)?;
        Ok(txns.into_iter().map(PayrollTransactionNode::from).collect())
    }
}

struct MutationRoot;

#[Object]
impl MutationRoot {
    async fn record_payroll(
        &self,
        ctx: &Context<'_>,
        input: RecordPayrollInput,
    ) -> async_graphql::Result<PayrollTransactionNode> {
        let state = ctx.data::<AppState>()?;
        let command = input.into_command().map_err(gql_err)?;
        let txn = state
            .service
            .record_transaction(command)
            .await
            .map_err(gql_err)?;
        info!(
            tenant = %txn.tenant_id,
            employee = %txn.employee_id,
            period = %txn.period,
            "recorded payroll transaction"
        );
        Ok(PayrollTransactionNode::from(txn))
    }
}

#[derive(InputObject)]
struct PayrollComponentInput {
    code: String,
    amount: String,
    description: Option<String>,
}

#[derive(InputObject)]
struct RecordPayrollInput {
    tenant_id: String,
    employee_id: String,
    period: String,
    earnings: Vec<PayrollComponentInput>,
    #[graphql(default)]
    deductions: Option<Vec<PayrollComponentInput>>,
    #[graphql(default)]
    employer_contributions: Option<Vec<PayrollComponentInput>>,
    expense_account: String,
    payable_account: String,
    #[graphql(default)]
    metadata: Option<Vec<MetadataInput>>,
}

#[derive(InputObject)]
struct MetadataInput {
    key: String,
    value: String,
}

impl RecordPayrollInput {
    fn into_command(self) -> Result<PayrollCommand, String> {
        let tenant_id = TenantId::new(self.tenant_id).map_err(|e| e.to_string())?;
        let employee_id = EmployeeId::new(self.employee_id).map_err(|e| e.to_string())?;
        let period = PayrollPeriod::parse(&self.period).map_err(|e| e.to_string())?;

        let earnings = components_to_domain(self.earnings)?;
        let deductions = components_to_domain(self.deductions.unwrap_or_default())?;
        let employer = components_to_domain(self.employer_contributions.unwrap_or_default())?;

        let metadata = self
            .metadata
            .unwrap_or_default()
            .into_iter()
            .map(|entry| (entry.key, entry.value))
            .collect::<BTreeMap<_, _>>();

        Ok(PayrollCommand {
            tenant_id,
            period,
            employee_id,
            earnings,
            deductions,
            employer_contributions: employer,
            metadata,
            transaction_id: None,
            occurred_at: None,
            expense_account: self.expense_account,
            payable_account: self.payable_account,
        })
    }
}

fn components_to_domain(
    items: Vec<PayrollComponentInput>,
) -> Result<Vec<PayrollComponent>, String> {
    items
        .into_iter()
        .map(|item| {
            let decimal = Decimal::from_str(&item.amount)
                .map_err(|_| format!("จำนวนเงินไม่ถูกต้อง: {}", item.amount))?;
            let amount = Money::new(decimal).map_err(|e| e.to_string())?;
            Ok(PayrollComponent {
                code: item.code,
                amount,
                description: item.description,
            })
        })
        .collect()
}

#[derive(SimpleObject, Clone)]
struct PayrollLineNode {
    code: String,
    kind: PayrollLineKindNode,
    amount: String,
    description: Option<String>,
}

impl From<PayrollLine> for PayrollLineNode {
    fn from(line: PayrollLine) -> Self {
        Self {
            code: line.code,
            kind: PayrollLineKindNode::from(line.kind),
            amount: line.amount.to_string(),
            description: line.description,
        }
    }
}

#[derive(Enum, Copy, Clone, Eq, PartialEq)]
enum PayrollLineKindNode {
    Earning,
    Deduction,
    EmployerContribution,
}

impl From<PayrollLineKind> for PayrollLineKindNode {
    fn from(kind: PayrollLineKind) -> Self {
        match kind {
            PayrollLineKind::Earning => PayrollLineKindNode::Earning,
            PayrollLineKind::Deduction => PayrollLineKindNode::Deduction,
            PayrollLineKind::EmployerContribution => PayrollLineKindNode::EmployerContribution,
        }
    }
}

#[derive(SimpleObject)]
struct MetadataEntry {
    key: String,
    value: String,
}

struct PayrollTransactionNode(PayrollTransaction);

impl From<PayrollTransaction> for PayrollTransactionNode {
    fn from(txn: PayrollTransaction) -> Self {
        Self(txn)
    }
}

#[Object]
impl PayrollTransactionNode {
    async fn tenant_id(&self) -> &str {
        self.0.tenant_id.as_str()
    }

    async fn employee_id(&self) -> &str {
        self.0.employee_id.as_str()
    }

    async fn period(&self) -> String {
        self.0.period.to_string()
    }

    async fn transaction_id(&self) -> String {
        self.0.transaction_id.to_string()
    }

    async fn occurred_at(&self) -> String {
        self.0.occurred_at.to_rfc3339()
    }

    async fn net_pay(&self) -> String {
        self.0.net_pay.to_string()
    }

    async fn lines(&self) -> Vec<PayrollLineNode> {
        self.0
            .lines
            .clone()
            .into_iter()
            .map(PayrollLineNode::from)
            .collect()
    }

    async fn metadata(&self) -> Vec<MetadataEntry> {
        self.0
            .metadata
            .iter()
            .map(|(k, v)| MetadataEntry {
                key: k.clone(),
                value: v.clone(),
            })
            .collect()
    }
}

fn gql_err<E: std::fmt::Display>(err: E) -> async_graphql::Error {
    error!("graphql error: {}", err);
    async_graphql::Error::new(err.to_string())
}

#[derive(Default)]
struct StaticHrm;

#[async_trait]
impl HrmPort for StaticHrm {
    async fn load_employee(
        &self,
        tenant_id: &TenantId,
        employee_id: &EmployeeId,
        _as_of: NaiveDate,
    ) -> Result<EmployeeSnapshot, PayrollPortError> {
        Ok(EmployeeSnapshot {
            tenant_id: tenant_id.clone(),
            employee_id: employee_id.clone(),
            hire_date: NaiveDate::from_ymd_opt(1970, 1, 1).unwrap(),
            termination_date: None,
            base_salary: Money::ZERO,
            currency: "THB".into(),
            cost_center: None,
        })
    }
}

#[derive(Default)]
struct LoggingAccounting;

#[async_trait]
impl AccountingPort for LoggingAccounting {
    async fn publish_payroll_journal(
        &self,
        journal: PayrollJournal,
    ) -> Result<(), PayrollPortError> {
        info!(
            tenant = %journal.tenant_id,
            employee = %journal.employee_id,
            period = %journal.period,
            "publishing payroll journal"
        );
        Ok(())
    }
}
