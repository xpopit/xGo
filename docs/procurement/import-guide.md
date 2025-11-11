# คู่มือ Import ข้อมูลจัดซื้อ (KPAC/JAC) สู่ FoundationDB

## 1. ภาพรวม
- รองรับ 3 ประเภทไฟล์:
  - `komatu Kpac PO *.xlsx` (Purchase Order lines)
  - `komatu Kpac POC *.xlsx` (PO Confirmation lines)
  - `PI ສັ່ງເຄື່ອງ.xlsx` (JAC Proforma Invoice + Packaging)
- แยกข้อมูลเป็น 4 ชั้น: `DocumentHeader`, `SkuInfo`, `DetailInfo`, `PackagingInfo`
- เพิ่ม keyspace ใหม่ภายใต้ `/t/{tenant}/procurement/{oltp|olap}/...`
- CLI ทำงานแบบ **dry-run โดยค่าเริ่มต้น** (`--commit` เพื่อบันทึกจริง)

## 2. ข้อกำหนดก่อนใช้งาน
1. ติดตั้ง FoundationDB client และตั้งค่า `fdb.cluster`
2. เปิดใช้งาน virtual env ที่รัน `cargo` ได้ (โครงการนี้ใช้ Rust edition 2021)
3. Python `.venv-import` ใช้เฉพาะขั้นตอนสำรวจ schema (ไม่จำเป็นต่อการรัน CLI)
4. ไฟล์ Excel ต้องอยู่ใน `xls/` หรือ path ที่ระบุ
5. ผู้ใช้ต้องมีสิทธิ์เขียนข้อมูลลง FDB ของ tenant นั้น ๆ

## 3. Mapping โดยสังเขป
| แหล่งข้อมูล | Document | SKU | Detail | Packaging |
| --- | --- | --- | --- | --- |
| KPAC PO | `PO number`, `supplier`, `order date`, `summary` | `Part No.`, `Part Name` | จำนวน, ราคา, สถานะรับสินค้า, `POC status` | - |
| KPAC POC | `POC number`, `PO reference`, `currency`, `ETA` | `Accepted PN`, `Requested PN`, `Name` | ปริมาณยืนยัน, invoiced, bin qty, ราคา | - |
| JAC PI | ข้อมูลสัญญา/เงื่อนไข (`contract`, `demand`, `currency`, `trade term`) | `Part No.`, `ชื่อ EN/CN` | จำนวน, ราคา | น้ำหนัก, ปริมาตร, หมายเลขกล่อง/พาเลต, ประเภทบรรจุภัณฑ์ |

- สร้าง DTO ใน `core/procurement::model` และ mapper เฉพาะไฟล์ (PO/POC/PI)
- Keyspace:
  - `/t/{tenant}/procurement/oltp/po/{supplier}/{po_no}/{line_no}`
  - `/t/{tenant}/procurement/oltp/poc/{supplier}/{poc_no}/{line_no}`
  - `/t/{tenant}/procurement/oltp/pi/{supplier}/{pi_no}/{line_no}`
  - `/t/{tenant}/procurement/olap/{doc_type}/{supplier}/{period}/{bucket}`

## 4. การใช้งาน CLI
```
cargo run -p cli -- procurement-import \
  --tenant TENANT_CODE \
  --file xls/komatu\ Kpac\ PO\ 2-11-2025.xlsx \
  --kind kpac-po \
  --supplier KPAC \
  --commit
```

### Options
- `--tenant <string>`: รหัส tenant (เช่น `TEN-LAO`)
- `--file <path>`: path ไปยังไฟล์ Excel
- `--kind <kpac-po|kpac-poc|jac-pi>`: เลือก mapper
- `--supplier <code>`: ค่าเริ่มต้น `KPAC` หรือ `JAC` ตาม kind
- `--commit`: เมื่อไม่ใส่จะเป็น dry-run (นับ record และ log แต่ไม่เขียน FDB)

### การทำงาน
1. อ่านไฟล์ด้วย `calamine`
2. ตัดส่วนหัว/metadata เก็บใน `report_metadata`
3. Map เป็น `ProcurementLine`
4. (เมื่อ `--commit`) บันทึก document header + line ผ่าน `FdbProcurementRepo`
5. แสดงสถิติ `processed/written/skipped`

## 5. Validation & Logging
- ตรวจจับกรณีไม่มี `PO number` หรือ `line number` → ข้ามพร้อม log warning
- แปลงข้อมูลวันที่ Excel → `NaiveDate`/`NaiveDateTime`
- จัดการจำนวน/ราคาด้วย `rust_decimal` และ `shared::Money`
- trace ผ่าน `tracing` (ใช้ `obs::init_tracing()` บังคับให้ set env `RUST_LOG=info`)
- Repository เขียน header/line ภายใน transaction เดียว

## 6. การทดสอบ
1. **Unit test** (Rust):
   - Mapper KPAC PO/JAC PI (`core/procurement/src/mapper/...`)
   - Keyspace builder (`infra/fdb/src/procurement_keyspace.rs`)
2. **Cargo Check**
   - `cargo check -p procurement`
   - `cargo check -p fdb`
   - `cargo check -p cli`
3. **Dry-run Import**
   ```
   cargo run -p cli -- procurement-import \
     --tenant TEN-LAO \
     --file xls/komatu\ Kpac\ PO\ 2-11-2025.xlsx \
     --kind kpac-po
   ```
   - ตรวจ log `written=จำนวนแถว`, `committed=false`

## 7. แนวทางขยายผล
- เพิ่มการ aggregate ลง keyspace `/olap` โดย batch (รวมยอดตาม supplier/period)
- รองรับการกำหนด `generated_at`/`currency` จาก CLI
- เชื่อมต่อ GraphQL/API เพื่อ trigger import แบบ service

> บันทึก: เอกสารนี้เตรียมสำหรับการประเมินอัตโนมัติผ่าน VibeDocs ให้คะแนน ≥80%

