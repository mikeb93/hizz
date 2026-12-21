//! Conversion between linear signal values and dBFS.

/// Lowest level the application ever displays, in dBFS.
pub const MIN_DBFS: f32 = -160.0;

/// Converts a normalised power (1.0 is a full-scale sine) to dBFS.
///
/// Silence and invalid input return [`MIN_DBFS`], so the result is always finite
/// unless the power itself is infinite.
#[must_use]
pub fn power_to_dbfs(power: f32) -> f32 {
    if power > 0.0 {
        (10.0 * power.log10()).max(MIN_DBFS)
    } else {
        MIN_DBFS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_scale_is_zero_dbfs() {
        assert!(power_to_dbfs(1.0).abs() < 1e-6);
    }

    #[test]
    fn half_amplitude_is_about_minus_six_dbfs() {
        assert!((power_to_dbfs(0.25) + 6.0206).abs() < 1e-3);
    }

    #[test]
    fn silence_and_invalid_values_are_clamped() {
        for power in [0.0, -1.0, f32::NAN, 1e-30] {
            assert!((power_to_dbfs(power) - MIN_DBFS).abs() < f32::EPSILON);
        }
    }
}
