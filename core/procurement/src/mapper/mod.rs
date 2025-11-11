mod kpac;
pub use kpac::*;

mod jac;
pub use jac::*;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum MapperError {
    #[error("missing required field: {0}")]
    MissingField(&'static str),
    #[error("invalid number in field {field}: {source}")]
    InvalidNumber {
        field: &'static str,
        #[source]
        source: rust_decimal::Error,
    },
    #[error("money error in field {field}: {source}")]
    MoneyError {
        field: &'static str,
        #[source]
        source: shared::MoneyError,
    },
}

fn decimal_to_money(
    field: &'static str,
    value: Option<rust_decimal::Decimal>,
) -> Result<Option<shared::Money>, MapperError> {
    match value {
        Some(v) => shared::Money::new(v)
            .map(Some)
            .map_err(|source| MapperError::MoneyError { field, source }),
        None => Ok(None),
    }
}

