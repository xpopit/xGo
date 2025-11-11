use std::fmt::{Display, Formatter};
use std::str::FromStr;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PayrollPeriod {
    pub year: i32,
    pub month: u32,
}

impl PayrollPeriod {
    pub fn new(year: i32, month: u32) -> Result<Self, PayrollPeriodError> {
        if !(1..=12).contains(&month) {
            return Err(PayrollPeriodError::InvalidMonth(month));
        }
        Ok(PayrollPeriod { year, month })
    }

    pub fn parse(input: &str) -> Result<Self, PayrollPeriodError> {
        let (y, m) = input
            .split_once('-')
            .ok_or_else(|| PayrollPeriodError::InvalidFormat(input.to_string()))?;
        let year: i32 = y
            .parse()
            .map_err(|_| PayrollPeriodError::InvalidFormat(input.to_string()))?;
        let month: u32 = m
            .parse()
            .map_err(|_| PayrollPeriodError::InvalidFormat(input.to_string()))?;
        PayrollPeriod::new(year, month)
    }

    pub fn start_date(&self) -> NaiveDate {
        NaiveDate::from_ymd_opt(self.year, self.month, 1)
            .expect("validated year/month should produce a date")
    }

    pub fn end_date(&self) -> NaiveDate {
        let next_month = if self.month == 12 {
            NaiveDate::from_ymd_opt(self.year + 1, 1, 1).unwrap()
        } else {
            NaiveDate::from_ymd_opt(self.year, self.month + 1, 1).unwrap()
        };
        next_month.pred_opt().unwrap()
    }

    pub fn next(&self) -> PayrollPeriod {
        if self.month == 12 {
            PayrollPeriod {
                year: self.year + 1,
                month: 1,
            }
        } else {
            PayrollPeriod {
                year: self.year,
                month: self.month + 1,
            }
        }
    }
}

impl Display for PayrollPeriod {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}", self.year, self.month)
    }
}

impl FromStr for PayrollPeriod {
    type Err = PayrollPeriodError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        PayrollPeriod::parse(s)
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PayrollPeriodError {
    #[error("รูปแบบงวดเงินเดือนไม่ถูกต้อง: {0}")]
    InvalidFormat(String),
    #[error("เดือน {0} อยู่นอกช่วง 1-12")]
    InvalidMonth(u32),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ok() {
        let p = PayrollPeriod::parse("2025-10").unwrap();
        assert_eq!(p.year, 2025);
        assert_eq!(p.month, 10);
        assert_eq!(p.start_date().day(), 1);
    }

    #[test]
    fn format_round_trip() {
        let p = PayrollPeriod::new(2024, 3).unwrap();
        assert_eq!(p.to_string(), "2024-03");
        assert_eq!(PayrollPeriod::from_str(&p.to_string()).unwrap(), p);
    }
}
