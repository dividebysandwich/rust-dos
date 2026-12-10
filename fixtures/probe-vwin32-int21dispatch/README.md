# VWIN32's Int21Dispatch and the process's database on Windows 98 SE

This probe was for Battle Isle: The Andosia War, whose protection
starts a second copy of the program, and in it calls VWIN32's
Int21Dispatch, `VxDCall0(002A0010h, EAX, ECX)`, with AX=5200h (DOS's
List of Lists). It then tells Windows 95 from Windows NT by fs:[30h]:
a value below 2 GB is NT's PEB, which it walks.

`i21prb.c` logs, one line a call:

- GetProcAddress(KERNEL32, ordinal 1), and VxDCall0 read from KERNEL32's
  export table, as protections read it;
- what GetModuleHandleA(NULL) leaves in ECX and EDX, and the 32 bytes
  EDX points to when it is above 2 GB;
- fs:[18h] (the TIB), fs:[30h] (the process's database),
  GetCommandLineA and GetCurrentProcessId;
- Int21Dispatch for 30h (the version), 52h (the List of Lists), 19h,
  2Ah, 36h, 4400h, a function DOS doesn't have (FFh), 30h with high
  words in EAX and ECX, and 47h with a flat buffer in DS:SI. Each line
  has the registers before and after, the carry, DS and ES, and how far
  the stack moved. After 52h, the 32 bytes at ES:BX as a real-mode
  address, at EBX and at EBX-12;
- then eight children, copies of the program started with a letter, each
  logging one read of the first megabyte (0CB6h, 0 or 9000h) before
  any Int21Dispatch call or after one (30h, 52h, or 30h then 52h), and
  one after IsBadReadPtr. A child that faults logs that from its
  unhandled-exception filter and ends.

The log is `I21PRB.TXT` next to the program (`I21PRBa.TXT` to
`I21PRBh.TXT` for the children, which the parent copies into its log).

`build.cmd` builds `I21PRB.EXE` with Visual Studio 2019's compiler in an
x86 developer command prompt, without the C runtime, and `subsys.py`
sets its subsystem version to 4.0.

The program prints the bytes it dumps, which are the system's memory.
In the results here they are left out ("reads (the bytes left out)"):
only whether the address reads is kept.

## The runs

`results-win98se-86box.txt`: Windows 98 SE in 86Box
(`tools/guest_probe.py --kind windows`), the program started from
WIN.INI's `run=`. `results-rust-dos-branch.txt`: the built-in Windows
98 SE, on the pull request's build, in the same run of the script.

## What Windows 98 SE does

- Int21Dispatch is DOS's INT 21h with EAX and ECX the two arguments and
  the caller's EBX, EDX, ESI and EDI. The caller gets the 16-bit
  registers DOS sets, the high words of all as they were, the carry,
  its own DS and ES, and the stack as it was before it pushed the
  service and the two arguments.
- 52h gives EBX whole: the flat address of the List of Lists, ES * 16 +
  BX (0CB6h, 00C9:0026), and ES stays the caller's. The bytes there are
  the list (the first DPB's far pointer at 0, the SFT's at 4).
- 47h writes the directory into the flat buffer DS:SI: VWIN32 maps the
  caller's addresses for DOS.
- FFh changes nothing and clears the carry.
- In the children, reads of 0CB6h, 0 and 9000h fault, before a call
  and after one, as tests/win32/data/win98-first-megabyte.txt found for
  the first ten pages. In the program started from WIN.INI they read
  (the dumps after 52h); what makes that process different isn't
  known.
- fs:[30h] (81719620h), fs:[18h] and GetCommandLineA are above 2 GB,
  in the shared arena, close together.
- GetProcAddress(KERNEL32, 1) gives NULL with error 50.
- GetModuleHandleA(NULL) leaves EDX pointing at a structure of KERNEL32's
  in the shared arena, and ECX at another.

## What the built-in Windows does with the pull request

The same for 30h, 52h (EBX the flat address, 1626h), 19h, 2Ah, 36h and
FFh (the values are the emulated machine's: DOS 5.0, its drive), and
fs:[30h] and GetCommandLineA above 2 GB. 4400h gives the same DX and
no carry, but leaves AX as it was, where Windows 98 SE's DOS copies DX
into it. 47h fails with the carry and Invalid Function: Int21Dispatch
runs in DOS only the functions that take no address and give none. The
reads of the first megabyte fault, as in the children. GetProcAddress
by ordinal and GetModuleHandleA's ECX and EDX differ, as before.
