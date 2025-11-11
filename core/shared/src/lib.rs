pub fn add(left: u64, right: u64) -> u64 {
    left + right
}

pub mod ids;
pub mod money;
pub mod period;

pub use ids::{EmployeeId, TenantId};
pub use money::{Money, MoneyError};
pub use period::{PayrollPeriod, PayrollPeriodError};
