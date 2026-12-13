# GetKerningPairsA on Windows 98 SE

`kern.c` is a Win32 program that calls GDI32's GetKerningPairsA on a
memory DC for Arial at 16, 128 and 256 pixels, Arial Bold, Arial made
narrower than its own width, Times New Roman, Courier New, the raster
font MS Sans Serif, and Arial on a DC whose logical units are two
pixels. For each font it logs the count the call gives without a
buffer, what a buffer of that many pairs gets, whether the pairs come
sorted, the sum of their amounts, the first, second and last pair,
twelve pairs by their characters, what a buffer of three pairs gets
and what a count of 5 without a buffer gives, and GetFontLanguageInfo.
It ends by logging whether GDI32 exports GetKerningPairsW. Chemicus's
text Xtra, the Director Xtra that lays out its titles, asks for the
pairs of Arial at 256 pixels and kerns its text with them (#4174).

`build.cmd` builds `kern.exe` with Visual Studio 2019's x86 tools.
`tools/guest_probe.py` ran it on Windows 98 SE in 86Box, with
`C:\KERN\KERN.EXE` and its log `C:\KERN\KERN.TXT`:
`results-win98se-86box.txt` is Windows 98 SE's log. The program
appends each line and closes the log, so a call that ends it leaves
the lines before it.
