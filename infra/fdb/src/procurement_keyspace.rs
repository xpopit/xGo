use crate::keyspace::KeyBuilder;
use procurement::model::{DocumentKey, DocumentType, LineKey};
use shared::TenantId;

fn doc_type_segment(doc_type: DocumentType) -> &'static str {
    match doc_type {
        DocumentType::PurchaseOrder => "po",
        DocumentType::PurchaseOrderConfirmation => "poc",
        DocumentType::ProformaInvoice => "pi",
    }
}

pub fn document_root(key: &DocumentKey) -> Vec<u8> {
    let mut builder = KeyBuilder::new();
    builder
        .push_str("t")
        .push_str(key.tenant_id.as_str())
        .push_str("procurement")
        .push_str("oltp")
        .push_str(doc_type_segment(key.document_type))
        .push_str(key.supplier_code.as_str())
        .push_str(key.document_no.as_str());
    builder.to_vec()
}

pub fn line_key(line: &LineKey) -> Vec<u8> {
    let mut builder = KeyBuilder::new();
    builder
        .push_str("t")
        .push_str(line.document.tenant_id.as_str())
        .push_str("procurement")
        .push_str("oltp")
        .push_str(doc_type_segment(line.document.document_type))
        .push_str(line.document.supplier_code.as_str())
        .push_str(line.document.document_no.as_str())
        .push_u64(line.line_no as u64);
    builder.to_vec()
}

pub fn olap_summary_key(
    tenant: &TenantId,
    supplier_code: &str,
    doc_type: DocumentType,
    period: &str,
    bucket: &str,
) -> Vec<u8> {
    let mut builder = KeyBuilder::new();
    builder
        .push_str("t")
        .push_str(tenant.as_str())
        .push_str("procurement")
        .push_str("olap")
        .push_str(doc_type_segment(doc_type))
        .push_str(supplier_code)
        .push_str(period)
        .push_str(bucket);
    builder.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use procurement::model::{DocumentKey, DocumentType, LineKey};
    use shared::TenantId;

    #[test]
    fn build_line_key_path() {
        let key = DocumentKey {
            tenant_id: TenantId::new("TEN").unwrap(),
            document_type: DocumentType::PurchaseOrder,
            supplier_code: "KPAC".into(),
            document_no: "CD850125010012".into(),
        };
        let line_key = LineKey {
            document: key,
            line_no: 3,
        };
        let bytes = super::line_key(&line_key);
        let text = String::from_utf8_lossy(&bytes);
        assert_eq!(
            text,
            "/t/TEN/procurement/oltp/po/KPAC/CD850125010012/\0\0\0\0\0\0\0\u{3}"
        );
    }
}

