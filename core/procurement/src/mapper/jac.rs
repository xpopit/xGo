use crate::mapper::{decimal_to_money, MapperError};
use crate::model::{
    DetailInfo, DocumentHeader, DocumentKey, DocumentType, PackagingInfo, ProcurementLine, SkuInfo,
};
use chrono::{NaiveDate, NaiveDateTime};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use shared::TenantId;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JacPiContext {
    pub tenant_id: TenantId,
    #[serde(default)]
    pub supplier_code: Option<String>,
    #[serde(default)]
    pub contract_no: Option<String>,
    #[serde(default)]
    pub demand_no: Option<String>,
    #[serde(default)]
    pub customer_order_no: Option<String>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub trade_term: Option<String>,
    #[serde(default)]
    pub payment_terms: Option<String>,
    #[serde(default)]
    pub delivery_method: Option<String>,
    #[serde(default)]
    pub generated_at: Option<NaiveDateTime>,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JacPiRow {
    pub context: JacPiContext,
    pub jac_order_no: String,
    pub line_no: i32,
    #[serde(default)]
    pub part_no: Option<String>,
    #[serde(default)]
    pub part_name_en: Option<String>,
    #[serde(default)]
    pub part_name_local: Option<String>,
    #[serde(default)]
    pub quantity: Option<Decimal>,
    #[serde(default)]
    pub unit_price: Option<Decimal>,
    #[serde(default)]
    pub total_amount: Option<Decimal>,
    #[serde(default)]
    pub case_code: Option<String>,
    #[serde(default)]
    pub pallet_serial_no: Option<String>,
    #[serde(default)]
    pub unit_volume_mm: Option<String>,
    #[serde(default)]
    pub unit_weight_kg: Option<String>,
    #[serde(default)]
    pub gross_weight_kg: Option<Decimal>,
    #[serde(default)]
    pub net_weight_kg: Option<Decimal>,
    #[serde(default)]
    pub dimensions_m: Option<String>,
    #[serde(default)]
    pub volume_cbm: Option<Decimal>,
    #[serde(default)]
    pub package_type: Option<String>,
    #[serde(default)]
    pub operator: Option<String>,
    #[serde(default)]
    pub line_date: Option<NaiveDate>,
}

impl JacPiRow {
    pub fn into_line(self) -> Result<ProcurementLine, MapperError> {
        let context = self.context;
        let supplier_code = context
            .supplier_code
            .clone()
            .unwrap_or_else(|| "JAC".to_string());

        let mut metadata = context.metadata.clone();
        if let Some(contract) = context.contract_no.as_ref() {
            metadata.insert("contract_no".into(), contract.clone());
        }
        if let Some(demand) = context.demand_no.as_ref() {
            metadata.insert("demand_no".into(), demand.clone());
        }
        if let Some(order) = context.customer_order_no.as_ref() {
            metadata.insert("customer_order_no".into(), order.clone());
        }
        if let Some(trade) = context.trade_term.as_ref() {
            metadata.insert("trade_term".into(), trade.clone());
        }
        if let Some(payment) = context.payment_terms.as_ref() {
            metadata.insert("payment_terms".into(), payment.clone());
        }
        if let Some(delivery) = context.delivery_method.as_ref() {
            metadata.insert("delivery_method".into(), delivery.clone());
        }
        if let Some(operator) = self.operator.as_ref() {
            metadata.insert("operator".into(), operator.clone());
        }

        let header = DocumentHeader {
            key: DocumentKey {
                tenant_id: context.tenant_id,
                document_type: DocumentType::ProformaInvoice,
                supplier_code,
                document_no: self.jac_order_no.clone(),
            },
            document_date: self.line_date.or(context.generated_at.map(|dt| dt.date())),
            currency: context.currency.clone(),
            metadata,
            generated_at: context.generated_at,
        };

        let sku = SkuInfo {
            part_no: self
                .part_no
                .clone()
                .unwrap_or_else(|| "UNKNOWN".to_string()),
            part_no_requested: None,
            part_name_en: self.part_name_en.clone(),
            part_name_local: self.part_name_local.clone(),
        };

        let mut attributes = BTreeMap::new();
        if let Some(case_code) = self.case_code.as_ref() {
            attributes.insert("case_code".into(), case_code.clone());
        }
        if let Some(pallet_no) = self.pallet_serial_no.as_ref() {
            attributes.insert("pallet_serial_no".into(), pallet_no.clone());
        }

        let detail = DetailInfo {
            line_no: self.line_no,
            ordered_qty: self.quantity,
            confirmed_qty: self.quantity,
            received_qty: None,
            invoiced_qty: None,
            bin_qty: None,
            unit_price: decimal_to_money("unit_price", self.unit_price)?,
            total_amount: decimal_to_money("total_amount", self.total_amount)?,
            eta: None,
            status: None,
            attributes,
        };

        let packaging = Some(PackagingInfo {
            case_code: self.case_code,
            pallet_serial_no: self.pallet_serial_no,
            package_type: self.package_type,
            unit_volume: self.unit_volume_mm,
            unit_weight: self.unit_weight_kg,
            gross_weight_kg: self.gross_weight_kg,
            net_weight_kg: self.net_weight_kg,
            dimensions_m: self.dimensions_m,
            volume_cbm: self.volume_cbm,
        });

        Ok(ProcurementLine {
            header,
            sku,
            detail,
            packaging,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;
    use shared::TenantId;

    #[test]
    fn map_jac_pi_row_with_packaging() {
        let row = JacPiRow {
            context: JacPiContext {
                tenant_id: TenantId::new("TEN").unwrap(),
                supplier_code: Some("JAC".into()),
                contract_no: Some("laothani 682025".into()),
                demand_no: Some("GJLA12SD250800019".into()),
                customer_order_no: Some("laothani 682025.1".into()),
                currency: Some("USD".into()),
                trade_term: Some("FOB".into()),
                payment_terms: Some("100%TT".into()),
                delivery_method: Some("By sea".into()),
                generated_at: None,
                metadata: BTreeMap::new(),
            },
            jac_order_no: "GJG065563".into(),
            line_no: 8,
            part_no: Some("97C0054".into()),
            part_name_en: Some("EXTINGUISHER".into()),
            part_name_local: Some("灭火器支架".into()),
            quantity: Some(Decimal::ONE),
            unit_price: Some(Decimal::new(2170, 2)),
            total_amount: Some(Decimal::new(2170, 2)),
            case_code: Some("GJLA12000008".into()),
            pallet_serial_no: None,
            unit_volume_mm: None,
            unit_weight_kg: None,
            gross_weight_kg: Some(Decimal::new(84, 1)),
            net_weight_kg: Some(Decimal::new(79, 1)),
            dimensions_m: Some("0.22*0.22*0.59".into()),
            volume_cbm: Some(Decimal::new(29, 3)),
            package_type: Some("纸箱".into()),
            operator: Some("kt010".into()),
            line_date: Some(NaiveDate::from_ymd_opt(2024, 4, 12).unwrap()),
        };

        let line = row.into_line().expect("map");
        assert_eq!(line.header.key.document_no, "GJG065563");
        assert_eq!(line.detail.line_no, 8);
        assert_eq!(line.sku.part_no, "97C0054");
        assert_eq!(
            line.detail
                .unit_price
                .expect("price")
                .amount(),
            Decimal::new(2170, 2)
        );
        let packaging = line.packaging.expect("packaging");
        assert_eq!(packaging.case_code.as_deref(), Some("GJLA12000008"));
        assert_eq!(packaging.volume_cbm, Some(Decimal::new(29, 3)));
    }
}

