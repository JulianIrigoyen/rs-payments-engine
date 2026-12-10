//! The input row of the CSV file and its conversion to a transaction.

use std::fmt;

use crate::amount::{Amount, ParseAmountError};
use crate::engine::Transaction;

/// One CSV row as read from the file. The amount is text until the type is known.
#[derive(Debug, serde::Deserialize)]
pub struct InputRow {
    #[serde(rename = "type")]
    pub kind: String,
    pub client: u16,
    #[serde(rename = "tx")]
    pub transaction_id: u32,
    pub amount: Option<String>,
}

/// The reason a row is not a transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowError {
    /// The type is not one of the five known names.
    UnknownType(String),
    /// A deposit or withdrawal has no amount.
    MissingAmount,
    /// The amount text is not a valid amount.
    InvalidAmount(ParseAmountError),
}

impl fmt::Display for RowError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownType(kind) => write!(formatter, "unknown transaction type `{kind}`"),
            Self::MissingAmount => formatter.write_str("amount is missing"),
            Self::InvalidAmount(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for RowError {}

impl InputRow {
    /// Converts the row to a transaction.
    pub fn into_transaction(self) -> Result<Transaction, RowError> {
        let client = self.client;
        let transaction_id = self.transaction_id;
        match self.kind.as_str() {
            "deposit" => Ok(Transaction::Deposit {
                client,
                transaction_id,
                amount: Self::required_amount(self.amount.as_deref())?,
            }),
            "withdrawal" => Ok(Transaction::Withdrawal {
                client,
                transaction_id,
                amount: Self::required_amount(self.amount.as_deref())?,
            }),
            "dispute" => Ok(Transaction::Dispute {
                client,
                transaction_id,
            }),
            "resolve" => Ok(Transaction::Resolve {
                client,
                transaction_id,
            }),
            "chargeback" => Ok(Transaction::Chargeback {
                client,
                transaction_id,
            }),
            _ => Err(RowError::UnknownType(self.kind)),
        }
    }

    fn required_amount(amount_text: Option<&str>) -> Result<Amount, RowError> {
        match amount_text {
            Some(text) if !text.is_empty() => Amount::parse(text).map_err(RowError::InvalidAmount),
            _ => Err(RowError::MissingAmount),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: &str, amount: Option<&str>) -> InputRow {
        InputRow {
            kind: kind.to_string(),
            client: 3,
            transaction_id: 9,
            amount: amount.map(str::to_string),
        }
    }

    fn amount(text: &str) -> Amount {
        Amount::parse(text).unwrap()
    }

    #[test]
    fn deposit_converts() {
        assert_eq!(
            row("deposit", Some("1.5")).into_transaction(),
            Ok(Transaction::Deposit {
                client: 3,
                transaction_id: 9,
                amount: amount("1.5"),
            })
        );
    }

    #[test]
    fn withdrawal_converts() {
        assert_eq!(
            row("withdrawal", Some("2")).into_transaction(),
            Ok(Transaction::Withdrawal {
                client: 3,
                transaction_id: 9,
                amount: amount("2"),
            })
        );
    }

    #[test]
    fn dispute_resolve_and_chargeback_convert() {
        assert_eq!(
            row("dispute", None).into_transaction(),
            Ok(Transaction::Dispute {
                client: 3,
                transaction_id: 9,
            })
        );
        assert_eq!(
            row("resolve", None).into_transaction(),
            Ok(Transaction::Resolve {
                client: 3,
                transaction_id: 9,
            })
        );
        assert_eq!(
            row("chargeback", None).into_transaction(),
            Ok(Transaction::Chargeback {
                client: 3,
                transaction_id: 9,
            })
        );
    }

    #[test]
    fn dispute_with_amount_ignores_the_amount() {
        assert_eq!(
            row("dispute", Some("not a number")).into_transaction(),
            Ok(Transaction::Dispute {
                client: 3,
                transaction_id: 9,
            })
        );
    }

    #[test]
    fn unknown_type_is_rejected() {
        let error = row("Deposit", Some("1")).into_transaction().unwrap_err();
        assert_eq!(error, RowError::UnknownType("Deposit".to_string()));
        assert!(error.to_string().contains("Deposit"));
    }

    #[test]
    fn missing_or_empty_amount_is_rejected() {
        assert_eq!(
            row("deposit", None).into_transaction(),
            Err(RowError::MissingAmount)
        );
        assert_eq!(
            row("withdrawal", Some("")).into_transaction(),
            Err(RowError::MissingAmount)
        );
        assert!(!RowError::MissingAmount.to_string().is_empty());
    }

    #[test]
    fn bad_amount_is_rejected() {
        let error = row("deposit", Some("1.23456"))
            .into_transaction()
            .unwrap_err();
        assert_eq!(
            error,
            RowError::InvalidAmount(ParseAmountError::TooManyDecimalPlaces)
        );
        assert!(!error.to_string().is_empty());
    }
}
