# UTF-8 and UTF-7 on Windows 98 SE

`win98-utf8-conversion.c` calls MultiByteToWideChar, WideCharToMultiByte,
IsValidCodePage, GetCPInfo, IsDBCSLeadByteEx and EnumSystemCodePages for
code pages 65001 (UTF-8) and 65000 (UTF-7), and the two conversions for
1252 beside them. `win98-utf8-conversion.txt` is its log on Windows 98 SE
(4.10.2222A, US) in 86Box 6.0, from 2027-01-01.

    i686-w64-mingw32-gcc -O1 -mwindows -march=i486 -o utf8.exe \
        win98-utf8-conversion.c
    python tools/guest_probe.py --kind windows --image w98se.img \
        --put 'utf8.exe=C:\PRB\UTF8.EXE' --run 'C:\PRB\UTF8.EXE' \
        --log 'C:\PRB\UTF8.TXT' --done done --out win98-utf8-conversion.txt

What it shows:

- Both code pages are valid. GetCPInfo gives 3 bytes a character for UTF-8
  and 5 for UTF-7, `?` as the default character and no lead bytes.
  IsDBCSLeadByteEx fails for them with error 87, and EnumSystemCodePages
  lists neither.
- Neither takes a flag: MB_ERR_INVALID_CHARS, or any other, fails with
  error 1004. WideCharToMultiByte fails with 87 when it is given a default
  character or the pointer that says whether one was used, and leaves what
  the pointer points to as it was.
- Wrong arguments are found before wrong flags, for 1252 too: error 87 for
  no source, a length of 0, a negative size or a size without a buffer.
- UTF-8 takes sequences as they come, overlong ones and surrogates
  included. One of four bytes gives a single unit, the low 16 bits of its
  character. Bytes that start no sequence are left out. Surrogates are
  written as three bytes each.
- A sequence cut off by the end isn't counted. What it had so far is still
  written behind the result when the buffer has room there.
- A buffer that is too small gets the characters that fit, and the call
  fails with 122. UTF-7 then writes one byte past the buffer in one case
  (`size 9`).

`conversions_are_windows_98s` in `src/win32/kernel32/utf.rs` replays the
log's conversions.
