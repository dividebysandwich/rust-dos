//! The FPU's tags, which also say which registers may have no double yet.

use super::{FPU_TAG_EMPTY, FPU_TAG_VALID};
use crate::savestate::{Reader, Result, State, Writer};

/// Valid, as an MMX instruction leaves every register, but the register's
/// double may not have been made (`f80::FpuRegs`). Only this module and the
/// recompiler's code see it.
pub(crate) const FPU_TAG_MMX: u8 = 2;

/// The tags, by physical register. They read as `FPU_TAG_VALID` or
/// `FPU_TAG_EMPTY`, and are compared, printed and saved as those; inside, a
/// valid one may be `FPU_TAG_MMX`. One is stored as `FPU_TAG_VALID` only
/// where the register's double has been made: the recompiler's x87
/// instructions read the double then. So only `Cpu`'s own methods set a
/// tag valid (`Cpu::fpu_set_tag` for other code).
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct FpuTags([u8; 8]);

impl FpuTags {
    pub const EMPTY: FpuTags = FpuTags([FPU_TAG_EMPTY; 8]);
    /// As every MMX instruction but EMMS leaves them.
    pub const MMX: FpuTags = FpuTags([FPU_TAG_MMX; 8]);

    /// The tags, each `FPU_TAG_VALID` or `FPU_TAG_EMPTY`.
    pub fn get(&self) -> [u8; 8] {
        std::array::from_fn(|i| self[i])
    }

    pub fn set_empty(&mut self, i: usize) {
        self.0[i] = FPU_TAG_EMPTY;
    }

    /// Set register `i`'s tag valid, its double made.
    pub(super) fn set_valid(&mut self, i: usize) {
        self.0[i] = FPU_TAG_VALID;
    }

    /// Whether register `i`'s tag says that its double has been made.
    pub(super) fn says_made(&self, i: usize) -> bool {
        self.0[i] == FPU_TAG_VALID
    }

    /// All the registers' doubles have been made.
    pub(super) fn doubles_made(&mut self) {
        self.0 = self.get();
    }
}

impl std::ops::Index<usize> for FpuTags {
    type Output = u8;

    #[inline]
    fn index(&self, i: usize) -> &u8 {
        if self.0[i] == FPU_TAG_EMPTY {
            &FPU_TAG_EMPTY
        } else {
            &FPU_TAG_VALID
        }
    }
}

impl PartialEq for FpuTags {
    fn eq(&self, other: &FpuTags) -> bool {
        self.get() == other.get()
    }
}

impl std::fmt::Debug for FpuTags {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.get().fmt(f)
    }
}

impl State for FpuTags {
    fn save(&self, w: &mut Writer) {
        self.get().save(w);
    }

    /// (The registers' load makes their doubles.)
    fn load(&mut self, r: &mut Reader) -> Result<()> {
        self.0.load(r)?;
        self.0 = self.get();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_mmx_tag_reads_compares_prints_and_saves_as_valid() {
        let mut valid = FpuTags::EMPTY;
        (0..8).for_each(|i| valid.set_valid(i));
        assert_eq!(FpuTags::MMX.get(), [FPU_TAG_VALID; 8]);
        assert!((0..8).all(|i| FpuTags::MMX[i] == FPU_TAG_VALID));
        assert_eq!(FpuTags::MMX, valid);
        assert_ne!(FpuTags::MMX, FpuTags::EMPTY);
        assert_eq!(format!("{:?}", FpuTags::MMX), format!("{:?}", valid));
        let saved = |tags: FpuTags| {
            let mut w = Writer::new();
            tags.save(&mut w);
            w.buf
        };
        assert_eq!(saved(FpuTags::MMX), saved(valid));
    }
}
