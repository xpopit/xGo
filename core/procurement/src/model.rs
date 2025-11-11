use chrono::{NaiveDate, NaiveDateTime};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use shared::{Money, TenantId};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DocumentType {
    PurchaseOrder,
    PurchaseOrderConfirmation,
    ProformaInvoice,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DocumentKey {
    pub tenant_id: TenantId,
    pub document_type: DocumentType,
    pub supplier_code: String,
    pub document_no: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DocumentHeader {
    #[serde(flatten)]
    pub key: DocumentKey,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_date: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated_at: Option<NaiveDateTime>,
}

impl DocumentHeader {
    pub fn key(&self) -> &DocumentKey {
        &self.key
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LineKey {
    #[serde(flatten)]
    pub document: DocumentKey,
    pub line_no: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkuInfo {
    pub part_no: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_no_requested: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_name_en: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_name_local: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DetailInfo {
    pub line_no: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ordered_qty: Option<Decimal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmed_qty: Option<Decimal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub received_qty: Option<Decimal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invoiced_qty: Option<Decimal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bin_qty: Option<Decimal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_price: Option<Money>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_amount: Option<Money>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eta: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PackagingInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pallet_serial_no: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_volume: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_weight: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gross_weight_kg: Option<Decimal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net_weight_kg: Option<Decimal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dimensions_m: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_cbm: Option<Decimal>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProcurementLine {
    pub header: DocumentHeader,
    pub sku: SkuInfo,
    pub detail: DetailInfo,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub packaging: Option<PackagingInfo>,
}

impl ProcurementLine {
    pub fn line_key(&self) -> LineKey {
        LineKey {
            document: self.header.key.clone(),
            line_no: self.detail.line_no,
        }
    }
}

