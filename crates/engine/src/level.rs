//! Conversion between linear signal values and dBFS.
//!
//! The cache stores levels as 16-bit codes. One step is 1/256 dB, which is far
//! below anything visible, and needs half the memory of a floating point number.

use std::sync::LazyLock;

/// Lowest level the application ever displays, in dBFS.
pub const MIN_DBFS: f32 = -160.0;

/// Level of code 0. Everything quieter is stored as code 0, too.
const CODE_FLOOR: f32 = -200.0;
const CODES_PER_DB: f32 = 256.0;
/// Power that corresponds to [`CODE_FLOOR`].
const FLOOR_POWER: f32 = 1e-20;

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

/// Converts a power to its code.
///
/// The logarithm is a short series instead of a library call, because this runs
/// for every value in the cache. The error stays below one step.
#[inline]
#[must_use]
pub fn power_to_code(power: f32) -> u16 {
    const DB_PER_OCTAVE: f32 = 3.010_3;
    // The comparison also turns NaN into the floor.
    let power = if power > FLOOR_POWER {
        power.min(f32::MAX)
    } else {
        FLOOR_POWER
    };
    let bits = power.to_bits();
    // Split into exponent and a mantissa between 0.707 and 1.414.
    let shifted = bits.wrapping_sub(0x3f35_04f3);
    let exponent = (shifted as i32) >> 23;
    let mantissa = f32::from_bits((shifted & 0x007f_ffff) + 0x3f35_04f3);
    let t = (mantissa - 1.0) / (mantissa + 1.0);
    let t2 = t * t;
    let series = t * (1.0 + t2 * (1.0 / 3.0 + t2 * (1.0 / 5.0)));
    let octaves = exponent as f32 + series * (2.0 * std::f32::consts::LOG2_E);
    // The cast saturates at both ends.
    ((octaves * DB_PER_OCTAVE - CODE_FLOOR) * CODES_PER_DB + 0.5) as u16
}

#[must_use]
pub fn code_to_dbfs(code: u16) -> f32 {
    f32::from(code) / CODES_PER_DB + CODE_FLOOR
}

/// Power for every code. Code 0 is silence.
pub fn code_powers() -> &'static [f32; 65536] {
    static TABLE: LazyLock<Box<[f32; 65536]>> = LazyLock::new(|| {
        let mut table = Box::new([0.0; 65536]);
        for (code, power) in table.iter_mut().enumerate().skip(1) {
            *power = 10.0_f32.powf(code_to_dbfs(code as u16) / 10.0);
        }
        table
    });
    &TABLE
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
            assert_eq!(power_to_code(power), 0);
        }
        assert_eq!(power_to_code(f32::INFINITY), u16::MAX);
    }

    #[test]
    fn codes_are_accurate() {
        let mut power = 1e-19_f32;
        while power < 1e5 {
            let exact = 10.0 * power.log10();
            let code = power_to_code(power);
            assert!((code_to_dbfs(code) - exact).abs() < 0.006, "{power}");
            let restored = 10.0 * code_powers()[usize::from(code)].log10();
            assert!((restored - exact).abs() < 0.006, "{power}");
            power *= 1.007;
        }
    }
}
