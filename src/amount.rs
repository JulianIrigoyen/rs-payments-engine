//! Fixed-point money amount with four decimal places.

use std::fmt;

const DECIMAL_PLACES: usize = 4;
const SCALE: u64 = 10_000;

fn is_ascii_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// A money amount as a count of ten-thousandths (`1.5` is `15000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Amount(i64);

/// The reason a text is not a valid amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseAmountError {
    /// The text is empty.
    Empty,
    /// The text is not digits with an optional fraction.
    InvalidFormat,
    /// The fraction has more than 4 digits.
    TooManyDecimalPlaces,
    /// The value does not fit in an `i64` of ten-thousandths.
    TooLarge,
}

impl fmt::Display for ParseAmountError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::Empty => "amount is empty",
            Self::InvalidFormat => "amount has an invalid format",
            Self::TooManyDecimalPlaces => "amount has more than 4 decimal places",
            Self::TooLarge => "amount is too large",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for ParseAmountError {}

impl Amount {
    /// The amount zero.
    pub const ZERO: Amount = Amount(0);

    /// Parses decimal text such as `1`, `1.5` or `0.0001`.
    pub fn parse(text: &str) -> Result<Amount, ParseAmountError> {
        let trimmed_text = text.trim();
        if trimmed_text.is_empty() {
            return Err(ParseAmountError::Empty);
        }
        let (whole_digits, fraction_digits) = match trimmed_text.split_once('.') {
            Some((whole_digits, fraction_digits)) => (whole_digits, fraction_digits),
            None => (trimmed_text, ""),
        };
        let has_fraction = trimmed_text.contains('.');
        let whole_is_valid = is_ascii_digits(whole_digits);
        let fraction_is_valid = !has_fraction || is_ascii_digits(fraction_digits);
        if !whole_is_valid || !fraction_is_valid {
            return Err(ParseAmountError::InvalidFormat);
        }
        // A considered nice-to-have: trailing-zero over-precision is harmless, real extra precision is not.
        let (kept_fraction_digits, extra_fraction_digits) =
            fraction_digits.split_at(fraction_digits.len().min(DECIMAL_PLACES));
        if extra_fraction_digits.bytes().any(|digit| digit != b'0') {
            return Err(ParseAmountError::TooManyDecimalPlaces);
        }
        let fraction_digits = kept_fraction_digits;

        let missing_places = DECIMAL_PLACES - fraction_digits.len();
        let mut ten_thousandths: i64 = 0;
        for digit_char in whole_digits.chars().chain(fraction_digits.chars()) {
            let digit = i64::from(
                digit_char
                    .to_digit(10)
                    .ok_or(ParseAmountError::InvalidFormat)?,
            );
            ten_thousandths = ten_thousandths
                .checked_mul(10)
                .and_then(|shifted| shifted.checked_add(digit))
                .ok_or(ParseAmountError::TooLarge)?;
        }
        for _ in 0..missing_places {
            ten_thousandths = ten_thousandths
                .checked_mul(10)
                .ok_or(ParseAmountError::TooLarge)?;
        }
        Ok(Amount(ten_thousandths))
    }

    /// Adds two amounts. Returns `None` on overflow.
    pub fn checked_add(self, other: Amount) -> Option<Amount> {
        self.0.checked_add(other.0).map(Amount)
    }

    /// Subtracts `other` from this amount. Returns `None` on overflow.
    pub fn checked_sub(self, other: Amount) -> Option<Amount> {
        self.0.checked_sub(other.0).map(Amount)
    }
}

impl fmt::Display for Amount {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // `unsigned_abs` keeps `i64::MIN` from overflowing.
        let magnitude = self.0.unsigned_abs();
        let sign = if self.0 < 0 { "-" } else { "" };
        let whole_part = magnitude / SCALE;
        let fraction_part = magnitude % SCALE;
        write!(formatter, "{sign}{whole_part}.{fraction_part:04}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(text: &str) -> Result<i64, ParseAmountError> {
        Amount::parse(text).map(|amount| amount.0)
    }

    #[test]
    fn parses_accepted_forms() {
        assert_eq!(parsed("1"), Ok(10_000));
        assert_eq!(parsed("1.5"), Ok(15_000));
        assert_eq!(parsed("0.0001"), Ok(1));
        assert_eq!(parsed("12.3400"), Ok(123_400));
        assert_eq!(parsed("  2.5  "), Ok(25_000));
        assert_eq!(parsed("0"), Ok(0));
        assert_eq!(parsed("0.0000"), Ok(0));
        assert_eq!(Amount::parse("0"), Ok(Amount::ZERO));
    }

    #[test]
    fn parses_largest_value() {
        assert_eq!(parsed("922337203685477.5807"), Ok(i64::MAX));
    }

    #[test]
    fn rejects_empty() {
        assert_eq!(parsed(""), Err(ParseAmountError::Empty));
        assert_eq!(parsed("   "), Err(ParseAmountError::Empty));
    }

    #[test]
    fn rejects_bad_format() {
        for text in ["-1", "+1", ".5", "5.", "1.2.3", "abc", "1a", "1.a", "."] {
            assert_eq!(parsed(text), Err(ParseAmountError::InvalidFormat), "{text}");
        }
    }

    #[test]
    fn rejects_too_many_decimal_places() {
        assert_eq!(
            parsed("1.23456"),
            Err(ParseAmountError::TooManyDecimalPlaces)
        );
    }

    #[test]
    fn accepts_trailing_zeros_past_four_places() {
        assert_eq!(parsed("1.00000"), Ok(10_000));
        assert_eq!(parsed("0.00000000"), Ok(0));
        assert_eq!(parsed("1.23450"), Ok(12_345));
        assert_eq!(parsed("922337203685477.580700"), Ok(i64::MAX));
        assert_eq!(
            parsed("922337203685477.580800"),
            Err(ParseAmountError::TooLarge)
        );
    }

    #[test]
    fn rejects_non_zero_digit_past_four_places() {
        assert_eq!(
            parsed("1.23456"),
            Err(ParseAmountError::TooManyDecimalPlaces)
        );
        assert_eq!(
            parsed("1.00001"),
            Err(ParseAmountError::TooManyDecimalPlaces)
        );
    }

    #[test]
    fn rejects_too_large() {
        assert_eq!(
            parsed("922337203685477.5808"),
            Err(ParseAmountError::TooLarge)
        );
        assert_eq!(
            parsed("99999999999999999999"),
            Err(ParseAmountError::TooLarge)
        );
        assert_eq!(parsed("922337203685478"), Err(ParseAmountError::TooLarge));
    }

    #[test]
    fn checked_add_and_sub_work() {
        let one = Amount(10_000);
        let two = Amount(20_000);
        assert_eq!(one.checked_add(two), Some(Amount(30_000)));
        assert_eq!(one.checked_sub(two), Some(Amount(-10_000)));
    }

    #[test]
    fn checked_add_and_sub_detect_overflow() {
        assert_eq!(Amount(i64::MAX).checked_add(Amount(1)), None);
        assert_eq!(Amount(i64::MIN).checked_sub(Amount(1)), None);
    }

    #[test]
    fn displays_four_decimal_places() {
        assert_eq!(Amount(15_000).to_string(), "1.5000");
        assert_eq!(Amount::ZERO.to_string(), "0.0000");
        assert_eq!(Amount(-5_000).to_string(), "-0.5000");
        assert_eq!(Amount(i64::MIN).to_string(), "-922337203685477.5808");
    }

    #[test]
    fn error_messages_are_lowercase() {
        assert_eq!(ParseAmountError::Empty.to_string(), "amount is empty");
        assert_eq!(
            ParseAmountError::InvalidFormat.to_string(),
            "amount has an invalid format"
        );
        assert_eq!(
            ParseAmountError::TooManyDecimalPlaces.to_string(),
            "amount has more than 4 decimal places"
        );
        assert_eq!(
            ParseAmountError::TooLarge.to_string(),
            "amount is too large"
        );
    }
}
