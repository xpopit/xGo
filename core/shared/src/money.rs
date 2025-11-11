use std::fmt::{Display, Formatter};
use std::ops::Neg;
use std::str::FromStr;

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use thiserror::Error;

const MAX_SCALE: u32 = 4;

/// เงินตราที่ใช้ Decimal เท่านั้น และคุม scale ไม่เกิน 4 ตำแหน่ง
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Money(Decimal);

impl Money {
    pub const ZERO: Money = Money(Decimal::ZERO);

    pub fn new(amount: Decimal) -> Result<Self, MoneyError> {
        if amount.scale() > MAX_SCALE {
            return Err(MoneyError::ScaleTooLarge {
                scale: amount.scale(),
                max: MAX_SCALE,
            });
        }
        Ok(Money(amount.normalize()))
    }

    pub fn from_minor_units(units: i64, scale: u32) -> Result<Self, MoneyError> {
        let amount = Decimal::from_i128_with_scale(units as i128, scale);
        Money::new(amount)
    }

    pub fn amount(&self) -> Decimal {
        self.0
    }

    pub fn checked_add(self, rhs: Money) -> Result<Self, MoneyError> {
        let sum = self
            .0
            .checked_add(rhs.0)
            .ok_or(MoneyError::Overflow { op: "add" })?;
        Money::new(sum)
    }

    pub fn checked_sub(self, rhs: Money) -> Result<Self, MoneyError> {
        let diff = self
            .0
            .checked_sub(rhs.0)
            .ok_or(MoneyError::Overflow { op: "sub" })?;
        Money::new(diff)
    }

    pub fn checked_mul(self, rhs: Decimal) -> Result<Self, MoneyError> {
        let product = self
            .0
            .checked_mul(rhs)
            .ok_or(MoneyError::Overflow { op: "mul" })?;
        Money::new(product)
    }

    pub fn abs(self) -> Money {
        Money(self.0.abs())
    }
}

impl Display for Money {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Display::fmt(&self.0, f)
    }
}

impl FromStr for Money {
    type Err = MoneyError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let parsed = Decimal::from_str(s).map_err(|_| MoneyError::InvalidFormat)?;
        Money::new(parsed)
    }
}

impl Neg for Money {
    type Output = Money;

    fn neg(self) -> Self::Output {
        Money(self.0.neg())
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum MoneyError {
    #[error("money scale {scale} เกิน {max}")]
    ScaleTooLarge { scale: u32, max: u32 },
    #[error("money overflow: {op}")]
    Overflow { op: &'static str },
    #[error("money format ไม่ถูกต้อง")]
    InvalidFormat,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_guard() {
        let high = Decimal::from_str("12.12345").unwrap();
        let err = Money::new(high).unwrap_err();
        assert!(matches!(err, MoneyError::ScaleTooLarge { .. }));
    }

    #[test]
    fn checked_add_normalizes_scale() {
        let a = Money::new(Decimal::from_str("1.2000").unwrap()).unwrap();
        let b = Money::new(Decimal::from_str("0.3000").unwrap()).unwrap();
        let sum = a.checked_add(b).unwrap();
        assert_eq!(sum.amount(), Decimal::from_str("1.5").unwrap());
    }
}
