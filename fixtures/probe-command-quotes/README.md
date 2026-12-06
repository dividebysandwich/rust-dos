# Program names in quotes at Windows 98's prompt

This probe is for #3340: how COMMAND.COM of Windows 98 SE (in an
MS-DOS Prompt window) takes a command line whose program name has
double quotes.

`SHOW.COM` prints `SHOW:` and then its command tail. Its 30 bytes, made
by `show.py`:

```
BA 18 01        mov dx, 118h     ; "SHOW:$"
B4 09 CD 21     mov ah, 9 / int 21h
B4 40           mov ah, 40h      ; write the tail to standard output
BB 01 00        mov bx, 1
8A 0E 80 00     mov cl, [80h]
32 ED           xor ch, ch
BA 81 00        mov dx, 81h
CD 21           int 21h
C3              ret
"SHOW:$"
```

`T.BAT` is the line `@echo [%0] [%1]`.

Both went in `C:\Program Files`, and `SHOW.COM` in `C:\` too. The
lines typed at `C:\>` and what they gave are in `results-win98se.txt`,
copied from the window without the blank lines between them. Windows 98
SE ran in 86Box 6.0 (an Intel 440BX board with a Pentium II and an S3
ViRGE).

What they show:

- Text in quotes is part of the name, and so is what follows the
  closing quote up to a blank: `"C:\Program Files"\SHOW.COM` runs
  `C:\Program Files\SHOW.COM`, and `"C:\Program Files\SHOW.COM"x y`
  looks for `SHOW.COMx`.
- A batch file's `%0` keeps the quotes it was named with.
- A built-in's name in quotes isn't a built-in (`"ECHO" hi` and `"CD"`
  give "Bad command or file name"), but a drive's is: `"D:"` switches
  to D:.
- `""` alone does nothing, and `"" SHOW` gives "Bad command or file
  name".
- `LH` takes a name in quotes as the prompt does.
