# What WIN87EM's __fpMath does

`__fpMath` (WIN87EM.DLL, ordinal 1) takes a function in BX. Microsoft's
16-bit C and Visual Basic 3 programs call it. Visual Basic's `Int` and
`Fix` are its function 6. This probe logs what each function does on a
machine with a coprocessor (#4987).

`em.c` and `fp.asm` (`EM16.EXE`) call functions 0, 1, 3, 4, 5, 10 and 11
in the order a program does. Then they call functions 6 and 7 for 26
values, with each rounding control in AX and two control words. Each
line has the registers and the carry flag after the call, the
coprocessor's control, status and tag words, and the top of its stack.

## Building and running

    WATCOM=/path/to/openwatcom sh build.sh

    python tools/guest_probe.py --kind windows --image w98se.img \
        --put fixtures/probe-win16-win87em/em16.exe='C:\EM16.EXE' \
        --run 'C:\EM16.EXE' --log 'C:\EM.LOG' --done done \
        --out results-win98se.txt

`results-win98se.txt` is from Windows 98 SE (English) on 86Box 6.0, on
that script's standard machine, a Pentium II.

## What it found

| BX | What it does | Returns |
|---|---|---|
| 0, start | empties the stack, control word 1332h | AX 0 |
| 1, reset | the same | AX 0, CF set |
| 3, set the error handler | takes DX:AX | both unchanged |
| 4, set the control word | sets AX, less bits 0, 1, 6 and 7 | AX as set |
| 5, get the control word | | the AX given to 4, or 1332h |
| 6, round | rounds the top of the stack to an integer, by bits 10 and 11 of AX | AX the control word with those bits, CX without |
| 7, to a long | pops the top of the stack, rounded to the nearest | DX:AX |
| 10, status | | AX, CX and DX 0 |
| 11, coprocessor | | AX 1 |

- Function 6 goes through a 64-bit integer: -0 becomes 0, and 2^70, an
  infinity and a NaN become -2^63. It leaves the control word as it was.
- Function 7 gives 80000000h for what a long doesn't hold, and for
  2147483647 too.
- Neither leaves an exception flag set.
- BX comes back changed. CX and function 0's DX hold selectors of
  WIN87EM's own data.

Functions 2, 8 and 9 aren't called. Nor is the handler that function 3
sets: rust-dos's x87 doesn't raise unmasked exceptions yet (#914).
