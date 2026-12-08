# Star Wars: Episode I: The Gungan Frontier

Windows CD, version 1.0, dated April 14, 1999. Use a read-only copy of
the `GUNGAN_FRNTR` disc as `disc` and a private copy of the drive made
by the game's installer as `installed`.

On the built-in Windows 98 SE, mount the CD as D: and run `SETUP.EXE`
from `D:\LUCASLEA\THEGUNGA`. Use Typical install and keep the default
destination. Install the disc's QuickTime 3.0.2 runtime. If the nested
installer reports a missing `_SETUP.DLL`, run `SETUP.EXE` from
`D:\LUCASLEA\THEGUNGA\QUICKTIM`. Clear the optional Read Me and sample
movie boxes at the end of QuickTime setup. Keep the existing DirectX.
Use the game's default options. The fixture copies writes to an
overlay over the supplied installation.

## Training opening

`training-opening.plan.json` starts the installed game at power-on,
skips the opening logo, advances from the title to the menu, and
starts Training Mission. It captures the opening crawl and the first
scenes in the QuickTime film. It ends before character selection.

The `s3` setup uses built-in Windows 98 SE, `svga_s3`, `pentium_iii`,
128 MB, 150000 cycles and a start time of `1999-06-01 12:00:00`.

On `09381f1a77b11c4d907031c32efed33c62de5ced`, `QUICKTIME.QTS`
made 458 DirectDraw surface locks in the first 140 emulated seconds.
The count includes the repeat counts in the Win32 log. The module
snapshot at 140 s identifies QuickTime's code range.

| Stop (ms) | Instructions | Picture (XXH3-128) | Audio peak |
|---|---|---|---|
| 9000 | 1250064271 | `30be81b1733e760e81b4dc670014c4e9` | 32768 |
| 16000 | 2265217669 | `44ea8b736c422a5b272706f7efe7f850` | 0 |
| 21000 | 2988820882 | `51c0460156a4a17c4f001c4fd4785a65` | 13715 |
| 31000 | 4395964981 | `b57ca727ac58522c55781b7923c31be2` | 13713 |
| 50000 | 7069076446 | `fc5eccce96ac963d7692591dc63735bf` | 32339 |
| 95000 | 13316345669 | `7eb4e33e7d04c4ccdd2c3813205bdf7f` | 31637 |
| 125000 | 17503600564 | `ca6797d6e66805d6411afb440be03144` | 32768 |
| 140000 | 19546026228 | `d397011f7096956c4b5b67bffce231b5` | 32764 |
