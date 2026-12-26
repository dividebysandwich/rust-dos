# What 3dfx's Direct3D driver does with ZBIAS (issue #2401)

Written before the probe's code, the register log's code, any build and
any boot of the image. The measurement is the emulated card's registers
at each triangle. No picture is part of it, and it can't pick a size by
the look.

## Set-up

- A copy for each run of an image with Windows 98 SE, DirectX 7
  according to its notes, and 3dfx driver 4.11.01.1151. The original is
  never booted or written. The DLL versions come from the files in the
  copy, not from the notes. If DirectX isn't 7, or the driver isn't
  4.11.01.1151, STOP.
- rust-dos from 56b960b0 with the local log, deterministic, software
  renderer, svga_voodoo3, headless. The log has its own switch. With
  the switch unset, and with it set, the machine must behave the same:
  the same instruction count and pictures at the same stops (CONTROL 1).
- `v3z.exe`, a Direct3D 7 probe, full screen at 640x480 and 16 bits.

## What the probe records

- The display driver's description and version, the HAL device's GUID
  and description, and `dwRasterCaps` for lines and triangles, with the
  ZBIAS and WBUFFER bits. Only IID_IDirect3DHALDevice is used. If
  creating it fails, there's no result.
- Each call's return code, with each ZBIAS value read back
  (GetRenderState). A failed draw or state has no result for its case.
- Depth modes: Z (D3DZB_TRUE) with a 16-bit Z buffer, then W
  (D3DZB_USEW) if WBUFFER is reported. If it isn't, W is NOT AVAILABLE.
- Two state sets: "opaque" (depth write on, no blending) and "blend"
  (depth write off, SRCALPHA/INVSRCALPHA, as Giants' alpha marks have).
  Both with LESSEQUAL. Two vertex depths: z 0.5 with rhw 0.5, and z 0.9
  with rhw 0.1. Every vertex of a triangle has the same z and rhw, so
  its gradients are 0.
- ZBIAS 0, 1, 2, 8, 16 and 17 in order A, then in order B: 17, 8, 0, 16,
  2, 1. 17 is outside the documented 0 to 16 and is judged apart.
- Then, also outside the range and judged apart: 32, 255 and 0xFFFFFFFE
  (a DWORD; the API has no negative values), each followed by 0.
- One triangle for each case, with its own colour: red is the case's
  number modulo 256, green is 128 plus the number divided by 256, and
  blue is 0x5A. The card gets the colour as start values. No colour
  repeats.

## What the log records, and which lines count

- For every triangle the card draws: fbzMode, zaColor, fbzColorPath,
  sSetupMode, startR, G and B, startZ, dZ, startW, dW (after the
  subpixel step), vertex A, and the setup unit's three vertices' z, wb
  and colour.
- A line is a probe's only if red, green and blue are one of its markers
  and it's the only line with that marker. A missing or repeated marker
  gives that case no result and makes the whole run UNCLEAR until it's
  explained.
- A case's registers are compared with ZBIAS 0's in the same order, mode,
  state set and depth. Its position, colour, z and rhw are its own, so
  only fbzMode, zaColor and the depth values (startZ, startW, z, wb) are
  compared. Everything else that differs is listed.
- CONTROL 2: orders A and B give the same registers for each case. If
  not, a state from an earlier draw could be involved: UNCLEAR.

## What each outcome means

"Level" is zaColor's low 16 bits as a signed number. It only counts as
the bias when fbzMode bit 16 is on. If bit 20 is on, the test uses
zaColor itself, so it's reported apart.
Bit 3 says W or Z, and bit 21 which value the W format comes from. Each
outcome needs every case in range: both orders, state sets and depths.

1. LINEAR: level = -k * ZBIAS with one k, bit 16 on for every ZBIAS over
   0, and the depth values the same as ZBIAS 0's. k is reported with its
   sign. At 0, the bit may be off or the level 0.
2. OFFSET or TABLE: the levels depend only on ZBIAS but no one k fits.
   Every value is listed. Values that weren't tried (3 to 7 and 9 to 15)
   stay unknown: no formula is assumed for them without another run.
3. CLAMPED: 17's registers are 16's. That says what the driver or
   Direct3D does with 17. If the value read back is also 16, Direct3D
   may have done it (not shown). 32, 255 and 0xFFFFFFFE are reported
   the same way, each as its own result.
4. THROUGH THE VERTICES: bit 16 and the level don't change, but startZ,
   startW, z or wb do. The change is listed for each depth. The same
   change at both depths is a fixed offset. If it depends on the depth,
   the rule isn't known from two depths alone.
5. BOTH: the level and the depth values change. Listed, and unclear until
   each part is understood.
6. IGNORED: no compared register changes for any ZBIAS. The driver
   drops it. What it reports in dwRasterCaps is part of the answer.
7. Z and W differ: each mode has its own outcome. W NOT AVAILABLE leaves
   the W mapping unknown. Giants uses USEW on our HAL, so what Giants
   would get on this driver is then a separate question.
8. UNCLEAR: anything else, a failed control, or a state or depth that
   changes the mapping. No fix comes from it.

## What it shows and doesn't show

- How this driver version, with this DirectX and on the emulated
  Voodoo3, turns ZBIAS into registers. It shows nothing about other
  versions, 3dfx's other cards or other makers.
- The registers are what the driver wrote. The card's add is checked
  apart, against 3dfx's Voodoo3 and Voodoo2 specifications.
- It doesn't show that Giants' shadow or dots are right on a real card.
  A clear result is what the HAL would copy, with its clamp, its Z and W
  cases and its capability bit. Whether that repairs the two problems is
  a separate test, and it doesn't decide the size.
