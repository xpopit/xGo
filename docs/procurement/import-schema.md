# สรุปโครงสร้างไฟล์จัดซื้อ (BU: KPAC, JAC)

> วิเคราะห์เมื่อ: 2025-11-03  
> เครื่องมือ: pandas/openpyxl (`.venv-import`)

## 1. `komatu Kpac PO 2-11-2025.xlsx`

- Sheet: `Sheet1`
- Header row ที่แท้จริง: แถวที่ 5 (index เริ่ม 0)
- ระดับข้อมูล: **PO Line Detail** (1 แถว = 1 SKU ต่อใบสั่งซื้อ)
- คอลัมน์หลัก (ตัวอย่าง):
  | Column | ความหมาย (ตีความ) | กลุ่มข้อมูล |
  | --- | --- | --- |
  | `订单编码` | PO Number (ex. `CD850125010005`) | Document |
  | `ItemNo` | Running number ในใบ PO | Detail |
  | `Part No.` | SKU code | SKU |
  | `Part Name` | รายการสินค้า | SKU |
  | `Pur. Qty` | จำนวนสั่งซื้อ | Detail |
  | `POC Rec'd` | สถานะยืนยัน (ex. `POC Verified`) | Detail Info |
  | `Confirmed Qty` | จำนวนที่ซัพพลายเออร์ยืนยัน | Detail |
  | `Inv. Qty` / `入库数量` | จำนวนรับเข้า | Detail |
  | `单价` | ราคาต่อหน่วย (THB) | Detail |
  | `价税合计` | มูลค่ารวม | Detail |
  | `收货状态` | สถานะรับสินค้า (ex. `收货完成`) | Detail Info |
  | `供应商` | Supplier code (`KPAC`) | Document |
  | `订单日期` | วันที่ออก PO | Document |
  | `PO Summary` | หมายเหตุสรุป/สถานะ | Document |
  | `POC No` | หมายเลขเอกสารยืนยัน | Document/SKU link |
  | `Source Entry` | External reference (`LY850125010007`, ฯลฯ) | Integration |
  | `Cust.Ref No` | รหัสลูกค้า (ถ้ามี) | Document |

- ข้อมูลส่วนหัวก่อนหน้าแถว 5: ใช้สำหรับเงื่อนไขรายงาน (ควรข้าม)
- Key หลักที่ใช้จับคู่: `订单编码` + `ItemNo`

### การแยกชั้นข้อมูลที่เสนอ
1. **Document (PO Header)**: `订单编码`, `供应商`, `订单日期`, `Cust.Ref No`, `PO Summary`, metadata จากส่วนบน (ช่วงวันที่/ผู้เตรียมรายงาน)
2. **SKU/Information**: `Part No.`, `Part Name`
3. **Detail Line**: ปริมาณ, ราคา, สถานะ (`Pur. Qty`, `Confirmed Qty`, `Inv. Qty`, `单价`, `价税合计`, `收货状态`, `POC Rec'd`, `类型`)

---

## 2. `komatu Kpac POC 2-11-2025.xlsx`

- Sheet: `Sheet1`
- Header row: แถว 4
- ระดับข้อมูล: **PO Confirmation Detail** (เชื่อมกับ PO เดียวกัน)
- คอลัมน์หลัก:
  | Column | ความหมาย | กลุ่ม |
  | --- | --- | --- |
  | `P/O Confirm. No.` | หมายเลข POC (`CC850125010005`) | Document |
  | `Sup DO#` | หมายเลขใบส่งของซัพพลายเออร์ | Document |
  | `Item No.` | Line running | Detail |
  | `P/Order No.` | PO อ้างอิง (`CD850125010005`) | Relation |
  | `PO date` | วันที่ PO | Document |
  | `Accepted PN` | Part No. ที่ซัพพลายเออร์รับ | SKU |
  | `Requested PN` | Part No. ที่ขอ | SKU |
  | `Name` | รายการสินค้า | SKU |
  | `POC Qty` | จำนวนยืนยัน | Detail |
  | `Invoiced Qty` | จำนวนออก invoice | Detail |
  | `Bin Qty` | ปริมาณเข้าคลัง | Detail |
  | `Price`, `Total Amount` | ราคาและมูลค่ารวม (THB) | Detail |
  | `Currency` | สกุลเงิน | Document |
  | `ETA` | วันที่คาดว่าจะได้รับ | Detail Info |

- กลุ่มข้อมูล: Document (POC header), SKU (part info), Detail (quantities & amount)
- Mapping เชื่อม `P/Order No.` กับ PO และ `P/O Confirm. No.` สำหรับ OLTP key

---

## 3. `PI ສັ່ງເຄື່ອງ.xlsx`

- Sheet น่าสนใจ: `Oder       ` (ข้อมูลหัวเอกสาร) และ `ของที่ส่ง 2024.25` (ตารางรายการ)
- Header row (sheet `ของที่ส่ง 2024.25`): แถว 5-6 (สองภาษา)
- คอลัมน์หลัก (แถวข้อมูลเริ่มที่ index 8):
  | Column (EN) | ความหมาย | กลุ่ม |
  | --- | --- | --- |
  | `JAC Order No.` | หมายเลขคำสั่งซื้อ JAC | Document |
  | `Part No.` / `Part Name` | SKU | SKU |
  | `Qty (packed)` | จำนวน | Detail |
  | `Unit Price`, `Total` | ราคา | Detail |
  | `Case` / `Pallet serial No.` | หมายเลขลัง/พาเลต | Detail |
  | `Gross weight/KG`, `Net weight/KG` | น้ำหนัก | Detail |
  | `dimension/m`, `volume/㎥` | ขนาด / ปริมาตร | Detail |
  | `Package Type` | ประเภทบรรจุภัณฑ์ | Detail |
  | `Operator` | ผู้บันทึก | Document |
  | แถวก่อน header มีข้อมูลภาษาอังกฤษ/จีน/ลาว ใช้เก็บ metadata (`Demand No.`, `Currency`, etc.)

- หมายเหตุ: มีหลายบล็อก (สินค้าชุดที่ 1, 2 …) โดยคอลัมน์แรกบางแถวเป็นวันที่รับ/ส่ง

### การแยกชั้นข้อมูล
1. **Document**: ข้อมูลจาก sheet `Oder       ` (เช่น `PI Contract No.`, currency, trade term, payment term)
2. **Detail/SKU**: ตาราง `ของที่ส่ง 2024.25` – ใช้ `JAC Order No.` + running (column index 1) เป็น key
3. **Packaging Info**: น้ำหนัก/ขนาด/ปริมาตร/ประเภท packaging – เก็บในโครงสร้าง info แยกจาก detail หลักสำหรับ OLAP

---

## สรุป Mapping & ประเด็น

| ฝ่าย | ไฟล์ | ระดับข้อมูล | Key หลัก | หมายเหตุ |
| --- | --- | --- | --- | --- |
| KPAC | PO | Header + Line | (`订单编码`, `ItemNo`) | มีสถานะรับสินค้าและ External Reference |
| KPAC | POC | Confirmation Line | (`P/O Confirm. No.`, `Item No.`) | เชื่อม PO ผ่าน `P/Order No.` |
| JAC | PI | Header (`Oder`) + Detail (`ของที่ส่ง 2024.25`) | (`JAC Order No.`, running no.) | มีข้อมูล logistics/packaging |

### Validation/Encoding
- ไฟล์ใช้ภาษาจีน/ไทย/ลาวผสม → บันทึกด้วย UTF-8 (MessagePack) ต้อง normalize ช่องว่าง/ชื่อคอลัมน์
- ต้องแยกข้อมูลระดับ Document/SKU/Detail ตาม requirement “แยกรายการกับ SKU, information, detail”
- ต้องจัดการค่าที่เป็น `nan` จาก pandas ก่อนบันทึก

---

## ขั้นถัดไป
1. กำหนด DTO/Mapper ต่อไฟล์ โดย normalize header → field name อังกฤษสั้นๆ
2. ออกแบบ keyspace FDB:
   - `procurement/po/{supplier}/{po_no}/lines/{line_no}`
   - `procurement/poc/{supplier}/{poc_no}/lines/{line_no}`
   - `procurement/pi/{order_no}/lines/{line_index}`
   - OLAP summary แยก path เช่น `procurement/olap/{supplier}/{period}/...`
3. พัฒนา CLI import พร้อม validation ตาม schema ข้างต้น

