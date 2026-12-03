//! Display-only level controls. Audio sent to the speakers is never modified.
pub fn sensitivity(db: f32) -> f32 {
    10f32.powf(db.clamp(-12., 24.) / 20.)
}
/// Two-sided compression preserves ordering, reduces spectral dominance and
/// lifts quiet visible bands. A soft noise gate prevents near-silence being boosted.
pub fn band_level(raw: f32, gain: f32, balance: f32) -> f32 {
    let x = (raw.max(0.) * gain).max(0.);
    if x <= 0.000001 {
        return 0.;
    }
    let amount = balance.clamp(0., 1.);
    if amount == 0. {
        return x.min(1.);
    }
    let ratio = 1. + 3. * amount;
    let db = 20. * x.log10();
    let compressed = if db < -18. {
        -18. + (db + 18.) / ratio
    } else if db > -6. {
        -6. + (db + 6.) / ratio
    } else {
        db
    };
    let gate = ((x - 0.005) / 0.015).clamp(0., 1.);
    let gate = gate * gate * (3. - 2. * gate);
    (10f32.powf(compressed / 20.) * (1. - amount + amount * gate)).clamp(0., 1.)
}
// Shared logarithmic display transfer. Its inverse lets the virtual band gain be
// applied to preserved linear FFT energy, rather than averaging logarithmic heights.
pub const FFT_REFERENCE: f32 = 65.68633; // exp(4.2) - 1
pub fn display_level(amplitude: f32) -> f32 {
    ((amplitude.max(0.) * FFT_REFERENCE).ln_1p() / 4.2).clamp(0., 1.)
}
pub fn display_amplitude(level: f32) -> f32 {
    (level.clamp(0., 1.) * 4.2).exp_m1() / FFT_REFERENCE
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compression_balances_bands_without_inverting_them() {
        let quiet = band_level(0.04, 1., 1.);
        let loud = band_level(0.9, 1., 1.);
        assert!(quiet > 0.04 && loud < 0.9 && quiet < loud);
        assert!(loud / quiet < 0.9 / 0.04);
        let mut previous = 0.;
        for i in 0..2000 {
            let y = band_level(i as f32 / 1000., 1., 1.);
            assert!(y.is_finite() && y >= previous && y <= 1.);
            previous = y;
        }
    }
    #[test]
    fn silence_and_noise_are_not_normalized_into_a_signal() {
        for amount in [0., 0.25, 1.] {
            assert_eq!(band_level(0., sensitivity(24.), amount), 0.);
        }
        assert_eq!(band_level(0.004, 1., 1.), 0.);
        assert!(band_level(0.006, 1., 1.) < 0.006);
    }
    #[test]
    fn default_is_unmodified_and_gain_is_in_decibels() {
        assert!((sensitivity(6.) - 1.9952623).abs() < 0.0001);
        assert!((band_level(0.2, sensitivity(6.), 0.) - 0.39905247).abs() < 0.0001);
        for x in [0., 0.1, 0.4, 1.] {
            assert_eq!(band_level(x, 1., 0.), x);
        }
    }
}
