# What a real CPU's F2XM1, FYL2X and FYL2XP1 give

`x87-transcendental.c` runs the three instructions, and FSQRT, FSIN,
FCOS, FPTAN and FPATAN at 64 bits of precision, on operands of its own:
whole numbers as C runtimes' `pow` takes them, random ones in each
instruction's range at every precision and rounding of the control word,
and every pair of zeros, denormals, the least and greatest normal
numbers, numbers beside 1, infinities, NaNs and unsupported formats.

`x87-transcendental.txt` is what it printed on an AMD Ryzen 7 7700X under
Windows 11 on 2027-01-01. A line has the instruction, the control word,
ST(0), for those with two operands ST(1), the result and the status word's
exception flags and C1, in hexadecimal. A register is its sign and
exponent, a point and its 64-bit significand.

    i686-w64-mingw32-gcc -O0 -o x87t.exe x87-transcendental.c
    x87t.exe > x87-transcendental.txt

`a_real_cpus_transcendental_results` in
`tests/cpu/fpu_transcendental_tests.rs` compares rust-dos with the three
instructions' lines. Two things it allows for:

- A result may be one unit in the last of the 64 bits away. Intel's
  manual (volume 1, 8.3.10) puts the worst error at less than one such
  unit when rounding to nearest and less than 1.5 in the other modes, and
  CPUs differ within that.
- C1 isn't compared. It says which way the CPU rounded its own, longer
  result.

Outside an instruction's range the manual leaves the result undefined
(volume 2, "F2XM1" and "FYL2XP1"), and the lines show what this CPU does
there.
