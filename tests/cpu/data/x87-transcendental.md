# What a real CPU's F2XM1, FYL2X and FYL2XP1 give

`x87-transcendental.c` runs the three instructions, and FSQRT, FSIN,
FCOS, FPTAN and FPATAN at 64 bits of precision, on operands of its own:

- whole numbers, and random ones in each instruction's range, at every
  precision and rounding of the control word, and at 64 bits of precision
  under each rounding also results that are exact, denormal, too small and
  too large;
- numbers beyond the range, for FYL2XP1 under each rounding and for F2XM1
  to nearest and toward zero;
- every pair of zeros, denormals, the least and greatest normal numbers,
  numbers beside 1, infinities, NaNs and an unsupported format;
- pseudo-denormals, pseudo-infinities and pseudo-NaNs, NaNs of one
  payload, and empty registers;
- numbers, a zero, an infinity, a NaN, an unsupported format and empty
  registers with C1 set beforehand, the STATE lines, which also have the
  top of the register stack (in the status word) and the tag word after
  the instruction;
- and whole numbers to whole powers, the POW lines, with the instructions
  of `pow_of_whole_numbers_is_exact` in `tests/cpu/fpu_arithmetic_tests.rs`.

Every exception is masked.

`x87-transcendental.txt` is what it printed on an AMD Ryzen 7 7700X under
Windows 11 on 2027-01-01. A line has the instruction, the control word,
ST(0), for those with two operands ST(1), the result and the status word's
exception flags, SF and C1, in hexadecimal. A register is its sign and
exponent, a point and its 64-bit significand, and - is an empty one.

    i686-w64-mingw32-gcc -O0 -o x87t.exe x87-transcendental.c
    x87t.exe > x87-transcendental.txt

`a_real_cpus_transcendental_results` in
`tests/cpu/fpu_transcendental_tests.rs` compares rust-dos with the three
instructions' lines. Two things it allows for:

- A rounded result may be one unit in the last of the 64 bits away.
  Intel's manual (volume 1, 8.3.10) puts the worst error at less than one
  such unit when rounding to nearest and less than 1.5 in the other modes.
  For FYL2X and FYL2XP1 it gives that only for a y of 1, and up to 1.35
  units to nearest otherwise. So F2XM1 of 1 is 1 in rust-dos under every
  rounding, and one unit less on this CPU when it rounds down or to zero.
- C1, which tells whether the result was rounded up, isn't compared for a
  rounded result, where it follows from the CPU's own error.

Outside an instruction's range the manual leaves the result undefined
(volume 2, "F2XM1" and "FYL2XP1"), and the lines show what this CPU does
there. Rust-dos does the same on every CPU it emulates. None of those was
measured, and the manual says that the ones before the Pentium were less
exact.
