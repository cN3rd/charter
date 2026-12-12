//! Mono audio brought from one sample rate to another, band-limited, for the models that hear it
//! at a rate of their own.

use audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};

use crate::SampleRate;

/// Mono samples with their sample rate.
#[derive(Clone, Debug, PartialEq)]
pub struct Mono {
    /// Samples per second.
    rate: SampleRate,
    /// Audio from first to last sample.
    samples: Vec<f32>,
}

impl Mono {
    /// Mono `samples` recorded at `rate`.
    #[must_use]
    pub const fn new(rate: SampleRate, samples: Vec<f32>) -> Self {
        Self { rate, samples }
    }

    /// Samples per second.
    #[must_use]
    pub const fn rate(&self) -> SampleRate {
        self.rate
    }

    /// Samples in playback order.
    #[must_use]
    pub fn samples(&self) -> &[f32] {
        &self.samples
    }

    /// Takes the samples for an API with its own fixed rate.
    #[must_use]
    pub fn into_samples(self) -> Vec<f32> {
        self.samples
    }

    /// The same audio at `to` samples per second.
    ///
    /// # Errors
    ///
    /// Returns [`ResampleError`] when the resampler cannot convert between the rates.
    pub fn resampled(&self, to: SampleRate) -> Result<Self, ResampleError> {
        if self.rate == to || self.samples.is_empty() {
            return Ok(Self::new(to, self.samples.clone()));
        }
        let input = InterleavedSlice::new(&self.samples, 1, self.samples.len()).map_err(why)?;
        let mut resampler = Fft::<f32>::new(
            usize::try_from(self.rate.get()).map_err(why)?,
            usize::try_from(to.get()).map_err(why)?,
            1024,
            1,
            FixedSync::Input,
        )
        .map_err(why)?;
        let output = resampler
            .process_all(&input, self.samples.len(), None)
            .map_err(why)?;
        Ok(Self::new(to, output.take_data()))
    }
}

/// Why audio would not resample.
#[derive(Debug, thiserror::Error)]
#[error("the audio would not resample: {0}")]
pub struct ResampleError(String);

/// `error` as the reason audio would not resample.
fn why(error: impl std::fmt::Display) -> ResampleError {
    ResampleError(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SampleRate, Track};

    #[test]
    fn mono_keeps_its_source_rate_and_resampling_sets_the_target_rate() {
        let mono = Track::from_frames(48_000, vec![[0.0, 0.5]; 4_800]).to_mono();
        assert_eq!(mono.rate(), SampleRate::new(48_000).unwrap());
        assert_eq!(mono.samples()[0], 0.25);
        let slower = mono.resampled(SampleRate::new(24_000).unwrap()).unwrap();
        assert_eq!(slower.rate(), SampleRate::new(24_000).unwrap());
        assert!(slower.samples().len().abs_diff(2_400) <= 1);
        assert!(
            slower.samples()[200..2_000]
                .iter()
                .all(|sample| (sample - 0.25).abs() < 1e-3)
        );
        assert_eq!(mono.samples().len(), 4_800);
    }

    #[test]
    fn audio_at_twice_the_rate_resamples_to_half_the_samples() {
        let mono = Mono::new(SampleRate::new(44_100).unwrap(), vec![0.25; 44_100]);
        let resampled = mono
            .resampled(SampleRate::new(22_050).unwrap())
            .unwrap()
            .into_samples();
        assert!(resampled.len().abs_diff(22_050) <= 1, "{}", resampled.len());
        assert!(
            resampled[1000..21_000]
                .iter()
                .all(|s| (s - 0.25).abs() < 1e-3)
        );
    }

    #[test]
    fn non_integer_rate_conversion_preserves_duration_and_level() {
        let mono = Mono::new(SampleRate::new(48_000).unwrap(), vec![0.25; 4_800]);
        let got = mono
            .resampled(SampleRate::new(22_050).unwrap())
            .unwrap()
            .into_samples();
        assert!(got.len().abs_diff(2_205) <= 1, "{}", got.len());
        assert!(
            got[200..2_000]
                .iter()
                .all(|sample| (sample - 0.25).abs() < 1e-3)
        );
        let cd = Mono::new(SampleRate::new(44_100).unwrap(), vec![0.25; 4_800]);
        let sixteen = cd
            .resampled(SampleRate::new(16_000).unwrap())
            .unwrap()
            .into_samples();
        assert!(sixteen.len().abs_diff(1_741) <= 1, "{}", sixteen.len());
    }

    #[test]
    fn the_same_rate_is_unchanged_and_empty_audio_can_change_rate() {
        let rate = SampleRate::new(22_050).unwrap();
        let mono = Mono::new(rate, vec![0.0, 0.25, -0.5, 1.0]);
        assert_eq!(mono.resampled(rate).unwrap(), mono);
        let empty = Mono::new(SampleRate::new(44_100).unwrap(), Vec::new());
        let empty = empty.resampled(rate).unwrap();
        assert_eq!(empty.rate(), rate);
        assert!(empty.samples().is_empty());
    }
}
