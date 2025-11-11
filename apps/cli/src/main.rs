use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{anyhow, Result};
use calamine::{open_workbook_auto, DataType, Reader};
use chrono::{Duration, NaiveDate, NaiveDateTime};
use clap::{Parser, Subcommand, ValueEnum};
use fdb::init_fdb;
use fdb::procurement_repo::FdbProcurementRepo;
use obs::init_tracing;
use procurement::mapper::{JacPiContext, JacPiRow, KpacContext, KpacPoRow, KpacPocRow};
use procurement::ports::ProcurementRepo;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use shared::TenantId;
use tracing::{info, warn};

#[derive(Parser, Debug)]
#[command(author, version, about = "ERP utility CLI")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// นำเข้าข้อมูลจัดซื้อจากไฟล์ Excel
    ProcurementImport(ProcurementImportArgs),
}

#[derive(Clone, Debug, ValueEnum)]
enum ImportKind {
    KpacPo,
    KpacPoc,
    JacPi,
}

#[derive(Parser, Debug)]
struct ProcurementImportArgs {
    /// Tenant ID (domain/BU code)
    #[arg(long)]
    tenant: String,
    /// Excel file path
    #[arg(long)]
    file: PathBuf,
    /// ประเภทไฟล์
    #[arg(long, value_enum)]
    kind: ImportKind,
    /// รหัสซัพพลายเออร์ (default: KPAC/JAC ตามประเภท)
    #[arg(long)]
    supplier: Option<String>,
    /// บันทึกจริง (ค่า default เป็น false → dry-run)
    #[arg(long)]
    commit: bool,
}

#[derive(Default, Debug)]
struct ImportStats {
    processed: usize,
    written: usize,
    skipped: usize,
}

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();
    let cli = Cli::parse();

    match cli.command {
        Command::ProcurementImport(args) => run_procurement_import(args).await?,
    }

    Ok(())
}

async fn run_procurement_import(args: ProcurementImportArgs) -> Result<()> {
    let tenant = TenantId::new(&args.tenant).map_err(|err| anyhow!(err.to_string()))?;
    let default_supplier = match args.kind {
        ImportKind::KpacPo | ImportKind::KpacPoc => "KPAC",
        ImportKind::JacPi => "JAC",
    };
    let supplier_code = args
        .supplier
        .clone()
        .unwrap_or_else(|| default_supplier.to_string());

    let db = init_fdb(None)?;
    let repo = FdbProcurementRepo::new(db);

    let stats = match args.kind {
        ImportKind::KpacPo => {
            import_kpac_po(&args.file, tenant, supplier_code, args.commit, &repo).await?
        }
        ImportKind::KpacPoc => {
            import_kpac_poc(&args.file, tenant, supplier_code, args.commit, &repo).await?
        }
        ImportKind::JacPi => {
            import_jac_pi(&args.file, tenant, supplier_code, args.commit, &repo).await?
        }
    };

    info!(
        processed = stats.processed,
        written = stats.written,
        skipped = stats.skipped,
        committed = args.commit,
        "procurement import summary"
    );

    Ok(())
}

async fn import_kpac_po(
    path: &PathBuf,
    tenant: TenantId,
    supplier_code: String,
    commit: bool,
    repo: &FdbProcurementRepo,
) -> Result<ImportStats> {
    let mut workbook = open_workbook_auto(path)?;
    let sheet_name = workbook
        .sheet_names()
        .first()
        .cloned()
        .unwrap_or_else(|| "Sheet1".into());
    let range = workbook
        .worksheet_range(&sheet_name)
        .ok_or_else(|| anyhow!("sheet {} not found", sheet_name))??;

    let generated_at = extract_generated_at(&range, 6);
    let metadata = collect_metadata(&range, 6);

    let context = KpacContext {
        tenant_id: tenant,
        supplier_code,
        generated_at,
        report_metadata: metadata,
    };

    let mut stats = ImportStats::default();
    for (idx, row) in range.rows().enumerate() {
        if idx <= 5 {
            continue;
        }
        let Some(po_number) = cell_string(row, 1) else {
            continue;
        };
        if po_number.is_empty() {
            continue;
        }
        let Some(line_no) = cell_decimal(row, 3).and_then(|d| d.to_i32()) else {
            stats.skipped += 1;
            warn!(row = idx, "missing line number");
            continue;
        };

        let record = KpacPoRow {
            context: context.clone(),
            po_number,
            line_no,
            part_no: cell_string(row, 4).unwrap_or_default(),
            part_name: cell_string(row, 5),
            requested_part_no: None,
            document_date: cell_date(row, 19),
            order_type: cell_string(row, 17),
            poc_status: cell_string(row, 7),
            receipt_status: cell_string(row, 16),
            purchase_qty: cell_decimal(row, 6),
            confirmed_qty: cell_decimal(row, 8),
            invoiced_qty: cell_decimal(row, 11),
            received_qty: cell_decimal(row, 12),
            bin_qty: cell_decimal(row, 11),
            unit_price: cell_decimal(row, 13),
            total_amount: cell_decimal(row, 14),
            poc_no: cell_string(row, 21),
            source_entry: cell_string(row, 24),
            customer_reference: cell_string(row, 25),
            summary: cell_string(row, 20),
        };

        stats.processed += 1;
        match record.into_line() {
            Ok(line) => {
                if commit {
                    repo.upsert_line(line)
                        .await
                        .map_err(|err| anyhow!(err.to_string()))?;
                }
                stats.written += 1;
            }
            Err(err) => {
                stats.skipped += 1;
                warn!(row = idx, ?err, "skip row due to mapper error");
            }
        }
    }

    Ok(stats)
}

async fn import_kpac_poc(
    path: &PathBuf,
    tenant: TenantId,
    supplier_code: String,
    commit: bool,
    repo: &FdbProcurementRepo,
) -> Result<ImportStats> {
    let mut workbook = open_workbook_auto(path)?;
    let sheet_name = workbook
        .sheet_names()
        .first()
        .cloned()
        .unwrap_or_else(|| "Sheet1".into());
    let range = workbook
        .worksheet_range(&sheet_name)
        .ok_or_else(|| anyhow!("sheet {} not found", sheet_name))??;

    let generated_at = extract_generated_at(&range, 5);
    let metadata = collect_metadata(&range, 5);

    let context = KpacContext {
        tenant_id: tenant,
        supplier_code,
        generated_at,
        report_metadata: metadata,
    };

    let mut stats = ImportStats::default();
    for (idx, row) in range.rows().enumerate() {
        if idx <= 4 {
            continue;
        }
        let Some(poc_number) = cell_string(row, 1) else {
            continue;
        };
        if poc_number.is_empty() {
            continue;
        }
        let Some(line_no) = cell_decimal(row, 3).and_then(|d| d.to_i32()) else {
            stats.skipped += 1;
            warn!(row = idx, "missing line number");
            continue;
        };

        let record = KpacPocRow {
            context: context.clone(),
            poc_number,
            po_number: cell_string(row, 5).unwrap_or_default(),
            line_no,
            po_date: cell_date(row, 6),
            supplier_do: cell_string(row, 2),
            accepted_part_no: cell_string(row, 7),
            requested_part_no: cell_string(row, 8),
            part_name: cell_string(row, 9),
            poc_qty: cell_decimal(row, 11),
            invoiced_qty: cell_decimal(row, 12),
            bin_qty: cell_decimal(row, 14),
            unit_price: cell_decimal(row, 15),
            total_amount: cell_decimal(row, 16),
            currency: cell_string(row, 18),
            eta: cell_date(row, 20),
        };

        stats.processed += 1;
        match record.into_line() {
            Ok(line) => {
                if commit {
                    repo.upsert_line(line)
                        .await
                        .map_err(|err| anyhow!(err.to_string()))?;
                }
                stats.written += 1;
            }
            Err(err) => {
                stats.skipped += 1;
                warn!(row = idx, ?err, "skip row due to mapper error");
            }
        }
    }

    Ok(stats)
}

async fn import_jac_pi(
    path: &PathBuf,
    tenant: TenantId,
    supplier_code: String,
    commit: bool,
    repo: &FdbProcurementRepo,
) -> Result<ImportStats> {
    let mut workbook = open_workbook_auto(path)?;
    let header_sheet = workbook
        .worksheet_range("Oder       ")
        .ok_or_else(|| anyhow!("sheet 'Oder       ' not found"))??;
    let detail_sheet = workbook
        .worksheet_range("ของที่ส่ง 2024.25")
        .ok_or_else(|| anyhow!("sheet 'ของที่ส่ง 2024.25' not found"))??;

    let context = build_jac_context(tenant, supplier_code, header_sheet);

    let mut stats = ImportStats::default();
    for (idx, row) in detail_sheet.rows().enumerate() {
        if idx <= 7 {
            continue;
        }
        let part_no = cell_string(row, 3);
        let part_name_en = cell_string(row, 4);
        if part_no.is_none() && part_name_en.is_none() {
            continue;
        }

        let line_no = match cell_decimal(row, 1)
            .or_else(|| cell_string(row, 1).and_then(|s| s.parse::<i32>().ok().map(Decimal::from)))
            .and_then(|d| d.to_i32())
        {
            Some(no) => no,
            None => {
                stats.skipped += 1;
                warn!(row = idx, "missing line number");
                continue;
            }
        };

        let record = JacPiRow {
            context: context.clone(),
            jac_order_no: cell_string(row, 2).unwrap_or_default(),
            line_no,
            part_no,
            part_name_en,
            part_name_local: cell_string(row, 5),
            quantity: cell_decimal(row, 6),
            unit_price: cell_decimal(row, 7),
            total_amount: cell_decimal(row, 8),
            case_code: cell_string(row, 9),
            pallet_serial_no: cell_string(row, 12),
            unit_volume_mm: cell_string(row, 10),
            unit_weight_kg: cell_string(row, 11),
            gross_weight_kg: cell_decimal(row, 13),
            net_weight_kg: cell_decimal(row, 14),
            dimensions_m: cell_string(row, 15),
            volume_cbm: cell_decimal(row, 16),
            package_type: cell_string(row, 17),
            operator: cell_string(row, 18).or(context.metadata.get("operator").cloned()),
            line_date: cell_date(row, 0),
        };

        stats.processed += 1;
        match record.into_line() {
            Ok(line) => {
                if commit {
                    repo.upsert_line(line)
                        .await
                        .map_err(|err| anyhow!(err.to_string()))?;
                }
                stats.written += 1;
            }
            Err(err) => {
                stats.skipped += 1;
                warn!(row = idx, ?err, "skip row due to mapper error");
            }
        }
    }

    Ok(stats)
}

fn build_jac_context(
    tenant: TenantId,
    supplier_code: String,
    header_range: calamine::Range<DataType>,
) -> JacPiContext {
    let mut ctx = JacPiContext {
        tenant_id: tenant,
        supplier_code: Some(supplier_code),
        contract_no: None,
        demand_no: None,
        customer_order_no: None,
        currency: None,
        trade_term: None,
        payment_terms: None,
        delivery_method: None,
        generated_at: None,
        metadata: BTreeMap::new(),
    };

    for row in header_range.rows().take(16) {
        for pair in [(1usize, 2usize), (3usize, 4usize)] {
            if let Some(key) = cell_string(row, pair.0) {
                if let Some(value) = cell_string(row, pair.1) {
                    match key.trim() {
                        "PI Contract No.：" => ctx.contract_no = Some(value),
                        "Demand No.：" => ctx.demand_no = Some(value),
                        "Customer Order No.：" => ctx.customer_order_no = Some(value),
                        "Currency：" => ctx.currency = Some(value),
                        "Trade Term：" => ctx.trade_term = Some(value),
                        "Payment Terms：" => ctx.payment_terms = Some(value),
                        "Means Of Delivery：" => ctx.delivery_method = Some(value),
                        _ => {
                            ctx.metadata.insert(key.trim().into(), value);
                        }
                    }
                }
            }
        }
    }

    ctx
}

fn extract_generated_at(
    range: &calamine::Range<DataType>,
    header_rows: usize,
) -> Option<NaiveDateTime> {
    range
        .rows()
        .take(header_rows)
        .flat_map(|row| row.iter())
        .filter_map(|cell| match cell {
            DataType::DateTime(dt) => excel_serial_to_datetime(*dt),
            DataType::Float(f) => excel_serial_to_datetime(*f),
            DataType::String(s) => {
                NaiveDateTime::parse_from_str(s.trim(), "%d-%b-%y %H:%M:%S").ok()
            }
            _ => None,
        })
        .next()
}

fn excel_serial_to_datetime(value: f64) -> Option<NaiveDateTime> {
    if !value.is_finite() {
        return None;
    }
    let days = value.trunc() as i64;
    let fraction = value - value.trunc();
    let seconds = (fraction * 86_400.0).round() as i64;
    let base = NaiveDate::from_ymd_opt(1899, 12, 30)?;
    let date = base.checked_add_signed(Duration::days(days))?;
    let midnight = date.and_hms_opt(0, 0, 0)?;
    midnight.checked_add_signed(Duration::seconds(seconds))
}

fn collect_metadata(
    range: &calamine::Range<DataType>,
    header_rows: usize,
) -> BTreeMap<String, String> {
    let mut meta = BTreeMap::new();
    for (idx, row) in range.rows().take(header_rows).enumerate() {
        let text = row
            .iter()
            .filter_map(|cell| cell_string_from_any(cell))
            .collect::<Vec<_>>()
            .join(" | ");
        if !text.trim().is_empty() {
            meta.insert(format!("header_row_{idx}"), text);
        }
    }
    meta
}

fn cell_string(row: &[DataType], idx: usize) -> Option<String> {
    row.get(idx).and_then(cell_string_from_any)
}

fn cell_string_from_any(cell: &DataType) -> Option<String> {
    match cell {
        DataType::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        DataType::Float(f) => Decimal::from_f64_retain(*f)
            .map(|d| d.normalize().to_string())
            .filter(|s| !s.is_empty()),
        DataType::Int(i) => Some(i.to_string()),
        DataType::DateTime(f) => excel_serial_to_datetime(*f).map(|dt| dt.to_string()),
        _ => None,
    }
}

fn cell_decimal(row: &[DataType], idx: usize) -> Option<Decimal> {
    row.get(idx).and_then(|cell| match cell {
        DataType::Float(f) => Decimal::from_f64_retain(*f),
        DataType::Int(i) => Some(Decimal::from(*i)),
        DataType::String(s) => Decimal::from_str_exact(s.trim()).ok(),
        _ => None,
    })
}

fn cell_date(row: &[DataType], idx: usize) -> Option<NaiveDate> {
    row.get(idx).and_then(|cell| match cell {
        DataType::DateTime(f) => excel_serial_to_datetime(*f).map(|dt| dt.date()),
        DataType::Float(f) => excel_serial_to_datetime(*f).map(|dt| dt.date()),
        DataType::String(s) => {
            if s.trim().is_empty() {
                None
            } else {
                NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
                    .or_else(|_| NaiveDate::parse_from_str(s.trim(), "%Y/%m/%d"))
                    .or_else(|_| NaiveDate::parse_from_str(s.trim(), "%d-%m-%Y"))
                    .ok()
            }
        }
        _ => None,
    })
}
