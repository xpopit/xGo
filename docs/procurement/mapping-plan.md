# Procurement Import Mapping & Keyspace Plan

## 1. Domain DTO

คอมโพเนนต์หลักที่สร้างใน `core/procurement`:

| Entity | รายละเอียด |
| --- | --- |
| `DocumentType` | Enum: `purchase_order`, `purchase_order_confirmation`, `proforma_invoice` |
| `DocumentHeader` | ข้อมูลหัวเอกสาร (tenant, supplier, เลขที่เอกสาร, วันที่, currency, metadata) |
| `SkuInfo` | ข้อมูล SKU (part no, ชื่ออังกฤษ/ท้องถิ่น, requested part) |
| `DetailInfo` | ปริมาณ/ราคา/สถานะของแต่ละบรรทัด พร้อม `attributes` สำหรับข้อมูลเฉพาะเช่น `poc_status`, `source_entry` |
| `PackagingInfo` | น้ำหนัก/ขนาด/ปริมาตร (ใช้กับ JAC PI) |
| `ProcurementLine` | โครงรวม header + sku + detail (+ packaging) เพื่อแยกใช้งาน OLTP/OLAP |

## 2. Mapper ต่อ BU

### KPAC (Komatsu)

- `KpacPoRow::into_line()` → แปลงข้อมูลจาก PO (ไฟล์ `komatu Kpac PO ...`) เป็น `ProcurementLine`
  - DocumentType: `purchase_order`
  - แยกข้อมูลระดับ Document: supplier (`KPAC`), `po_number`, วันที่ (`订单日期`), currency (`THB`)
  - SKU: `Part No.`, `Part Name`
  - Detail: จำนวน (`Pur. Qty`, `Confirmed Qty`, `Inv. Qty`), ราคา (`单价`, `价税合计`), สถานะ (`POC Rec'd`, `收货状态`)
  - Attributes: `order_type`, `poc_status`, `source_entry`, `poc_no`

- `KpacPocRow::into_line()` → แปลงไฟล์ `POC` เป็น DocumentType `purchase_order_confirmation`
  - เชื่อม PO ผ่าน metadata (`po_number`)
  - Detail: `POC Qty`, `Invoiced Qty`, `Bin Qty`, `ETA`, Currency

### JAC

- `JacPiRow::into_line()` → แปลงข้อมูลจาก PI (sheet `ของที่ส่ง 2024.25`)
  - DocumentType: `proforma_invoice`
  - Document metadata: `contract_no`, `demand_no`, `trade_term`, `payment_terms`, `delivery_method`, currency (`USD`)
  - SKU: รหัสสินค้า + ชื่อจีน/อังกฤษ
  - Detail: ปริมาณ/ราคา (`Qty (packed)`, `Unit Price`, `Total`)
  - Packaging: น้ำหนัก, ปริมาตร, กล่อง, ประเภทแพ็กกิ้ง

## 3. Keyspace Design (FoundationDB)

ประกาศใน `infra/fdb::procurement_keyspace`:

| Path | คำอธิบาย |
| --- | --- |
| `/t/{tenant}/procurement/oltp/po/{supplier}/{po_no}/{line_no}` | PO line detail |
| `/t/{tenant}/procurement/oltp/poc/{supplier}/{poc_no}/{line_no}` | POC line detail |
| `/t/{tenant}/procurement/oltp/pi/{supplier}/{order_no}/{line_no}` | PI line detail |
| `/t/{tenant}/procurement/olap/{doc_type}/{supplier}/{period}/{bucket}` | สรุปข้อมูลเพื่อ query OLAP (เช่น aggregate per month/bu) |

- `document_root()` คืน path ระดับ document header เพื่อเก็บ snapshot
- `line_key()` ใช้ `LineKey` (DocumentKey + line_no) แปลงเป็น key bytes (big-endian u64 สำหรับลำดับบรรทัด)
- `olap_summary_key()` สร้าง path สำหรับ pre-aggregation (เช่น period = `2025-10`, bucket = `sku-summary`)

## 4. การแบ่งชั้นข้อมูล

| Layer | ตัวอย่างข้อมูล | ใช้ใน |
| --- | --- | --- |
| Document | supplier, document_no, currency, trade/payment terms | Header store, joins |
| SKU | part_no, part_name_en/local | SKU master cache |
| Detail | qty, price, status, ETA | Transactional OLTP |
| Packaging | น้ำหนัก, ปริมาตร, case/pallet | Logistics analytics (OLAP) |

- Mapper แยกข้อมูลแต่ละ layer ออกมาใน `ProcurementLine`
- Repository ในขั้นต่อไปจะบันทึก header/line/packaging เป็น record แยก (OLTP) และ aggregate (OLAP)

## 5. TODO สำหรับขั้นถัดไป
- Implement `FdbProcurementRepo` ใช้ `line_key`/`document_root` บันทึกข้อมูล
- สร้าง CLI importer ที่อ่าน Excel → `KpacPoRow` / `KpacPocRow` / `JacPiRow` → `ProcurementLine`
- Pre-aggregation: นับจำนวนบรรทัด/ยอดรวมต่อ supplier & period ลง `olap_summary_key`

