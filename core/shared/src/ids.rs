use std::fmt::{Display, Formatter};
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TenantId(String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EmployeeId(String);

impl TenantId {
    pub fn new<S: Into<String>>(value: S) -> Result<Self, IdError> {
        let owned = normalize(value.into())?;
        Ok(TenantId(owned))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl EmployeeId {
    pub fn new<S: Into<String>>(value: S) -> Result<Self, IdError> {
        let owned = normalize(value.into())?;
        Ok(EmployeeId(owned))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn normalize(value: String) -> Result<String, IdError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(IdError::Empty);
    }
    if trimmed.len() > 128 {
        return Err(IdError::TooLong {
            length: trimmed.len(),
        });
    }
    Ok(trimmed.to_string())
}

impl Display for TenantId {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl Display for EmployeeId {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for TenantId {
    type Err = IdError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        TenantId::new(s)
    }
}

impl FromStr for EmployeeId {
    type Err = IdError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        EmployeeId::new(s)
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum IdError {
    #[error("ID ว่างเปล่า")]
    Empty,
    #[error("ID ยาวเกิน {length} ตัวอักษร (สูงสุด 128)")]
    TooLong { length: usize },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_empty() {
        assert!(matches!(TenantId::new("  "), Err(IdError::Empty)));
    }

    #[test]
    fn trim_and_ok() {
        let id = EmployeeId::new("  EMP-01 ").unwrap();
        assert_eq!(id.as_str(), "EMP-01");
    }
}
