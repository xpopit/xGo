use crate::mapper::{decimal_to_money, MapperError};
use crate::model::{
    DetailInfo, DocumentHeader, DocumentKey, DocumentType, ProcurementLine, SkuInfo,
};
use chrono::{NaiveDate, NaiveDateTime};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use shared::TenantId;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KpacContext {
    pub tenant_id: TenantId,
    pub supplier_code: String,
    #[serde(default)]
    pub generated_at: Option<NaiveDateTime>,
    #[serde(default)]
    pub report_metadata: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KpacPoRow {
    pub context: KpacContext,
    pub po_number: String,
    pub line_no: i32,
    pub part_no: String,
    #[serde(default)]
    pub part_name: Option<String>,
    #[serde(default)]
    pub requested_part_no: Option<String>,
    #[serde(default)]
    pub document_date: Option<NaiveDate>,
    #[serde(default)]
    pub order_type: Option<String>,
    #[serde(default)]
    pub poc_status: Option<String>,
    #[serde(default)]
    pub receipt_status: Option<String>,
    #[serde(default)]
    pub purchase_qty: Option<Decimal>,
    #[serde(default)]
    pub confirmed_qty: Option<Decimal>,
    #[serde(default)]
    pub invoiced_qty: Option<Decimal>,
    #[serde(default)]
    pub received_qty: Option<Decimal>,
    #[serde(default)]
    pub bin_qty: Option<Decimal>,
    #[serde(default)]
    pub unit_price: Option<Decimal>,
    #[serde(default)]
    pub total_amount: Option<Decimal>,
    #[serde(default)]
    pub poc_no: Option<String>,
    #[serde(default)]
    pub source_entry: Option<String>,
    #[serde(default)]
    pub customer_reference: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
}

impl KpacPoRow {
    pub fn into_line(self) -> Result<ProcurementLine, MapperError> {
        let context = self.context;
        let header = DocumentHeader {
            key: DocumentKey {
                tenant_id: context.tenant_id,
                document_type: DocumentType::PurchaseOrder,
                supplier_code: context.supplier_code,
                document_no: self.po_number.clone(),
            },
            document_date: self.document_date,
            currency: Some("THB".to_string()),
            metadata: {
                let mut meta = context.report_metadata.clone();
                if let Some(summary) = self.summary {
                    meta.insert("summary".into(), summary);
                }
                if let Some(ref poc_no) = self.poc_no {
                    meta.entry("poc_no".into()).or_insert_with(|| poc_no.clone());
                }
                if let Some(ref cust_ref) = self.customer_reference {
                    meta.insert("customer_reference".into(), cust_ref.clone());
                }
                meta
            },
            generated_at: context.generated_at,
        };

        let sku = SkuInfo {
            part_no: self.part_no,
            part_no_requested: self.requested_part_no,
            part_name_en: self.part_name.clone(),
            part_name_local: None,
        };

        let mut attributes = BTreeMap::new();
        if let Some(order_type) = self.order_type {
            attributes.insert("order_type".into(), order_type);
        }
        if let Some(status) = self.poc_status {
            attributes.insert("poc_status".into(), status);
        }
        if let Some(source) = self.source_entry {
            attributes.insert("source_entry".into(), source);
        }
        if let Some(poc_no) = self.poc_no {
            attributes.insert("poc_no".into(), poc_no);
        }

        let detail = DetailInfo {
            line_no: self.line_no,
            ordered_qty: self.purchase_qty,
            confirmed_qty: self.confirmed_qty,
            received_qty: self.received_qty.or(self.bin_qty),
            invoiced_qty: self.invoiced_qty,
            bin_qty: self.bin_qty,
            unit_price: decimal_to_money("unit_price", self.unit_price)?,
            total_amount: decimal_to_money("total_amount", self.total_amount)?,
            eta: None,
            status: self.receipt_status,
            attributes,
        };

        Ok(ProcurementLine {
            header,
            sku,
            detail,
            packaging: None,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KpacPocRow {
    pub context: KpacContext,
    pub poc_number: String,
    pub po_number: String,
    pub line_no: i32,
    #[serde(default)]
    pub po_date: Option<NaiveDate>,
    #[serde(default)]
    pub supplier_do: Option<String>,
    #[serde(default)]
    pub accepted_part_no: Option<String>,
    #[serde(default)]
    pub requested_part_no: Option<String>,
    #[serde(default)]
    pub part_name: Option<String>,
    #[serde(default)]
    pub poc_qty: Option<Decimal>,
    #[serde(default)]
    pub invoiced_qty: Option<Decimal>,
    #[serde(default)]
    pub bin_qty: Option<Decimal>,
    #[serde(default)]
    pub unit_price: Option<Decimal>,
    #[serde(default)]
    pub total_amount: Option<Decimal>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub eta: Option<NaiveDate>,
}

impl KpacPocRow {
    pub fn into_line(self) -> Result<ProcurementLine, MapperError> {
        let context = self.context;
        let mut metadata = context.report_metadata.clone();
        metadata.insert("po_number".into(), self.po_number.clone());
        if let Some(ref sup_do) = self.supplier_do {
            metadata.insert("supplier_do".into(), sup_do.clone());
        }

        let header = DocumentHeader {
            key: DocumentKey {
                tenant_id: context.tenant_id,
                document_type: DocumentType::PurchaseOrderConfirmation,
                supplier_code: context.supplier_code,
                document_no: self.poc_number.clone(),
            },
            document_date: self.po_date,
            currency: self.currency.clone(),
            metadata,
            generated_at: context.generated_at,
        };

        let sku = SkuInfo {
            part_no: self
                .accepted_part_no
                .clone()
                .or_else(|| self.requested_part_no.clone())
                .unwrap_or_else(|| "UNKNOWN".into()),
            part_no_requested: self.requested_part_no.clone(),
            part_name_en: self.part_name.clone(),
            part_name_local: None,
        };

        let mut attributes = BTreeMap::new();
        attributes.insert("po_number".into(), self.po_number.clone());
        if let Some(do_no) = self.supplier_do {
            attributes.insert("supplier_do".into(), do_no);
        }

        let detail = DetailInfo {
            line_no: self.line_no,
            ordered_qty: self.poc_qty,
            confirmed_qty: self.poc_qty,
            received_qty: self.bin_qty,
            invoiced_qty: self.invoiced_qty,
            bin_qty: self.bin_qty,
            unit_price: decimal_to_money("unit_price", self.unit_price)?,
            total_amount: decimal_to_money("total_amount", self.total_amount)?,
            eta: self.eta,
            status: None,
            attributes,
        };

        Ok(ProcurementLine {
            header,
            sku,
            detail,
            packaging: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;
    use shared::TenantId;

    #[test]
    fn map_kpac_po_row_to_segments() {
        let row = KpacPoRow {
            context: KpacContext {
                tenant_id: TenantId::new("TEN").unwrap(),
                supplier_code: "KPAC".into(),
                generated_at: None,
                report_metadata: BTreeMap::new(),
            },
            po_number: "CD850125010012".into(),
            line_no: 1,
            part_no: "234-71-13443".into(),
            part_name: Some("PIN".into()),
            requested_part_no: None,
            document_date: Some(NaiveDate::from_ymd_opt(2025, 1, 10).unwrap()),
            order_type: Some("SO".into()),
            poc_status: Some("POC Verified".into()),
            receipt_status: Some("收货完成".into()),
            purchase_qty: Some(Decimal::from(10)),
            confirmed_qty: Some(Decimal::from(10)),
            invoiced_qty: Some(Decimal::from(10)),
            received_qty: Some(Decimal::from(10)),
            bin_qty: Some(Decimal::from(10)),
            unit_price: Some(Decimal::new(554910, 2)),
            total_amount: Some(Decimal::new(554910, 2)),
            poc_no: Some("CC850125010012".into()),
            source_entry: Some("LY850125010012".into()),
            customer_reference: None,
            summary: None,
        };

        let line = row.into_line().expect("map");
        assert_eq!(line.header.key.document_no, "CD850125010012");
        assert_eq!(line.detail.line_no, 1);
        assert_eq!(line.sku.part_no, "234-71-13443");
        assert_eq!(line.detail.confirmed_qty.unwrap(), Decimal::from(10));
        assert_eq!(
            line.detail.unit_price.unwrap().amount(),
            Decimal::new(554910, 2)
        );
        assert_eq!(
            line.detail
                .attributes
                .get("source_entry")
                .cloned()
                .unwrap(),
            "LY850125010012"
        );
    }
}

