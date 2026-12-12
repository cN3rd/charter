use std::fmt;

/// Why a floating-point number cannot be held as a six-place [`Decimal`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DecimalError {
    /// The number is `NaN` or infinite.
    #[error("decimal must be finite")]
    NotFinite,
    /// Magnitude exceeds `999_999_999.999999` (fifteen significant digits).
    #[error("decimal is out of range (at most fifteen significant digits)")]
    OutOfRange,
    /// The number has more than six decimal places.
    #[error("decimal has more than six decimal places")]
    TooPrecise,
}

/// Most millionths a decimal holds: fifteen significant digits, few enough to survive a trip
/// through a double.
const MAX_MILLIONTHS: i64 = 999_999_999_999_999;

/// The double nearest to `millionths` millionths.
const fn from_millionths(millionths: i64) -> f64 {
    let whole = i64_to_f64(millionths);
    whole / 1e6
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "millionths stay below 2^53"
)]
/// A millionths count as a double; callers keep it below the exact integer limit.
const fn i64_to_f64(value: i64) -> f64 {
    value as f64
}

/// A number of at most six decimal places and fifteen significant digits, held as whole
/// millionths so it is exact, and written as an ordinary JSON number.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(try_from = "f64", into = "f64")]
pub struct Decimal(i64);

impl Decimal {
    /// Most millionths a decimal holds.
    pub const MAX_MILLIONTHS: i64 = MAX_MILLIONTHS;

    /// The decimal of `millionths` whole millionths, if it is within range. For constants.
    #[must_use]
    pub const fn from_millionths(millionths: i64) -> Option<Self> {
        if -MAX_MILLIONTHS <= millionths && millionths <= MAX_MILLIONTHS {
            Some(Self(millionths))
        } else {
            None
        }
    }

    /// The whole millionths this decimal holds.
    #[must_use]
    pub const fn millionths(self) -> i64 {
        self.0
    }

    /// `value` exactly, if it has at most six places and fifteen significant digits.
    ///
    /// # Errors
    ///
    /// Returns [`DecimalError`] if `value` is not finite, out of range, or has more than six
    /// decimal places.
    pub const fn exact(value: f64) -> Result<Self, DecimalError> {
        #[expect(clippy::float_cmp, reason = "exactness is the point")]
        match Self::rounded(value) {
            Ok(decimal) if from_millionths(decimal.0) == value => Ok(decimal),
            Ok(_) => Err(DecimalError::TooPrecise),
            Err(error) => Err(error),
        }
    }

    /// The decimal nearest `value`, halves away from zero: for a sum or a product, which a
    /// double seldom leaves on six places exactly.
    ///
    /// # Errors
    ///
    /// Returns [`DecimalError`] if `value` is not finite or rounds outside the fifteen-digit range.
    pub const fn rounded(value: f64) -> Result<Self, DecimalError> {
        if !value.is_finite() {
            return Err(DecimalError::NotFinite);
        }
        let scaled = (value * 1e6).round();
        if scaled.abs() > i64_to_f64(MAX_MILLIONTHS) {
            return Err(DecimalError::OutOfRange);
        }
        #[expect(
            clippy::as_conversions,
            clippy::cast_possible_truncation,
            reason = "scaled is a whole number within the millionths bound"
        )]
        let millionths = scaled as i64;
        Ok(Self(millionths))
    }
}

impl TryFrom<f64> for Decimal {
    type Error = DecimalError;

    fn try_from(value: f64) -> Result<Self, DecimalError> {
        Self::exact(value)
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let magnitude = self.0.unsigned_abs();
        let (whole, mut fraction) = (
            magnitude.div_euclid(1_000_000),
            magnitude.rem_euclid(1_000_000),
        );
        if fraction == 0 {
            return write!(f, "{sign}{whole}");
        }
        let mut places = 6_usize;
        while fraction.is_multiple_of(10) {
            fraction = fraction.div_euclid(10);
            places = places.saturating_sub(1);
        }
        write!(f, "{sign}{whole}.{fraction:0places$}")
    }
}

impl From<Decimal> for f64 {
    fn from(value: Decimal) -> Self {
        from_millionths(value.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decimal(value: f64) -> Result<Decimal, DecimalError> {
        Decimal::try_from(value)
    }

    #[test]
    fn a_decimal_keeps_six_places_exactly() {
        for value in [
            -0.014,
            120.5,
            0.000_001,
            999_999_999.999_999,
            -999_999_999.999_999,
        ] {
            let written = serde_json::to_value(decimal(value).unwrap()).unwrap();
            assert_eq!(written, serde_json::json!(value));
        }
    }

    #[test]
    fn a_seventh_place_or_a_sixteenth_digit_is_refused() {
        assert_eq!(decimal(0.123_456_7), Err(DecimalError::TooPrecise));
        for (value, error) in [
            (1e9, DecimalError::OutOfRange),
            (-1e9, DecimalError::OutOfRange),
            (f64::MAX, DecimalError::OutOfRange),
            (f64::MIN, DecimalError::OutOfRange),
            (f64::NAN, DecimalError::NotFinite),
            (f64::INFINITY, DecimalError::NotFinite),
            (f64::NEG_INFINITY, DecimalError::NotFinite),
        ] {
            assert_eq!(decimal(value), Err(error));
            assert_eq!(Decimal::rounded(value), Err(error));
        }
    }

    #[test]
    fn decimals_read_from_json_numbers() {
        let read: Decimal = serde_json::from_value(serde_json::json!(-0.014)).unwrap();
        assert_eq!(read, decimal(-0.014).unwrap());
        serde_json::from_value::<Decimal>(serde_json::json!(0.123_456_7)).unwrap_err();
    }

    #[test]
    fn every_count_of_millionths_reads_back_as_itself() {
        let spread = (-MAX_MILLIONTHS..=MAX_MILLIONTHS).step_by(9_999_999_991);
        for millionths in spread.chain(-100_000..=100_000) {
            let original = Decimal::from_millionths(millionths).unwrap();
            let decoded = Decimal::exact(f64::from(original)).unwrap();
            assert_eq!(decoded.millionths(), millionths);
        }
    }

    #[test]
    fn decimals_show_as_their_shortest_decimal_text() {
        for (value, text) in [
            (-0.014, "-0.014"),
            (120.5, "120.5"),
            (120.0, "120"),
            (0.000_001, "0.000001"),
            (0.000_010, "0.00001"),
            (0.001_020, "0.00102"),
            (0.100_000, "0.1"),
            (-999_999_999.999_999, "-999999999.999999"),
        ] {
            assert_eq!(decimal(value).unwrap().to_string(), text);
        }
    }

    #[test]
    fn decimal_formatting_propagates_writer_errors() {
        struct RefuseWrites;

        #[expect(
            clippy::missing_trait_methods,
            reason = "the default write_char and write_fmt delegate to write_str"
        )]
        impl fmt::Write for RefuseWrites {
            fn write_str(&mut self, _: &str) -> fmt::Result {
                Err(fmt::Error)
            }
        }

        for value in [120.0, -0.014] {
            let value = decimal(value).unwrap();
            assert!(fmt::write(&mut RefuseWrites, format_args!("{value}")).is_err());
        }
    }

    #[test]
    fn constants_are_built_from_whole_millionths_within_range() {
        const FIVE: Option<Decimal> = Decimal::from_millionths(5_000_000);
        assert_eq!(FIVE, decimal(5.0).ok());
        assert_eq!(Decimal::from_millionths(MAX_MILLIONTHS + 1), None);
        assert_eq!(Decimal::from_millionths(-MAX_MILLIONTHS - 1), None);
    }

    #[test]
    fn a_decimal_reads_back_as_the_number_it_holds() {
        assert!((f64::from(decimal(-0.25).unwrap()) + 0.25).abs() < f64::EPSILON);
    }

    #[test]
    fn a_decimal_takes_the_value_of_six_places_nearest_a_sum() {
        // 128.2 - 1.0 is 127.19999999999999 as a double.
        assert_eq!(Decimal::rounded(128.2 - 1.0), Decimal::exact(127.2));
        assert_eq!(Decimal::rounded(1.234_567_8), Decimal::exact(1.234_568));
        assert_eq!(Decimal::rounded(-0.000_000_4), Decimal::exact(0.0));
        assert_eq!(Decimal::rounded(1e9), Err(DecimalError::OutOfRange));
        assert_eq!(Decimal::rounded(f64::NAN), Err(DecimalError::NotFinite));
    }

    #[test]
    fn rounding_breaks_ties_away_from_zero() {
        for (value, millionths) in [
            (0.000_000_4, 0),
            (-0.000_000_4, 0),
            (0.000_000_5, 1),
            (-0.000_000_5, -1),
            (0.000_001_5, 2),
            (-0.000_001_5, -2),
        ] {
            assert_eq!(
                Decimal::rounded(value).unwrap().millionths(),
                millionths,
                "{value}"
            );
        }
    }

    #[test]
    fn negative_zero_serializes_as_zero_and_nonfinite_numbers_are_refused() {
        let zero = decimal(-0.0).unwrap();
        assert_eq!(zero.to_string(), "0");
        assert_eq!(serde_json::to_string(&zero).unwrap(), "0.0");
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            decimal(bad).unwrap_err();
        }
    }

    #[test]
    fn rounding_does_not_silently_accept_a_seventh_decimal_place() {
        for bad in [0.000_000_5, -0.000_000_5, 0.000_001_4, -0.000_001_4] {
            decimal(bad).unwrap_err();
        }
        assert_eq!(decimal(0.000_001).unwrap().to_string(), "0.000001");
    }

    proptest::proptest! {
        #![proptest_config(crate::proptest_config())]

        #[test]
        fn every_representable_millionth_survives_a_round_trip(
            millionths in -MAX_MILLIONTHS..=MAX_MILLIONTHS
        ) {
            let decimal = Decimal::from_millionths(millionths).unwrap();
            let decoded: Decimal = serde_json::from_str(&serde_json::to_string(&decimal).unwrap()).unwrap();
            proptest::prop_assert_eq!(decoded, decimal);
        }
    }
}

/// Proofs for Kani, run with `cargo kani -p charter-primitives`. The round trip from millionths to a
/// double and back is tested instead: CBMC did not finish it in 15 minutes.
#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn no_double_reads_as_a_count_out_of_range() {
        let value: f64 = kani::any();
        if let Ok(decimal) = Decimal::exact(value) {
            assert!((-MAX_MILLIONTHS..=MAX_MILLIONTHS).contains(&decimal.millionths()));
        }
    }

    #[kani::proof]
    fn decimal_construction_accepts_exactly_the_bounded_millionths() {
        let millionths: i64 = kani::any();
        let parsed = Decimal::from_millionths(millionths);
        assert!(parsed.is_some() == (-MAX_MILLIONTHS..=MAX_MILLIONTHS).contains(&millionths));
        if let Some(decimal) = parsed {
            assert!(decimal.0 == millionths);
        }
    }
}
