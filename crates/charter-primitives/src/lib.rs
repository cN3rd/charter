//! Exact six-place decimals and validated-string representation for Charter's domain types.
//!
//! [`string_newtype!`] generates validated string types with serde support. Consumers provide
//! their own validation and error types and depend on `serde`, with its `derive` feature enabled,
//! and `ecow`.

/// Exact decimal representation and numeric conversion.
mod number;
/// Validated-string representation and conversions.
mod string;

#[expect(
    clippy::pub_use,
    clippy::useless_attribute,
    reason = "the exact decimal and its error form this crate's public interface"
)]
pub use number::{Decimal, DecimalError};

#[cfg(test)]
fn proptest_config() -> proptest::test_runner::Config {
    proptest::test_runner::Config {
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(0),
        ..proptest::test_runner::Config::default()
    }
}
