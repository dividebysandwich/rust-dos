//! Values MMX instructions write over FPU registers, and what x87
//! instructions then read of them.

/// Significands for an MMX register, quiet NaNs: a write gives the FPU
/// register they are part of a sign and an exponent of all ones (Intel's
/// manual, volume 3A, chapter 11: bits 64 to 79 are set to 1s).
pub const MMX_NANS: [u64; 2] = [0xC123_4567_89AB_C800, 0xE765_4321_0FED_C000];

/// What FST stores as a double of the register an MMX instruction wrote
/// the quiet NaN significand `mm` (its top two bits set) to: negative, its
/// low 11 bits cut off.
pub fn mmx_nan(mm: u64) -> u64 {
    0xFFF0_0000_0000_0000 | (mm << 1 >> 12)
}
