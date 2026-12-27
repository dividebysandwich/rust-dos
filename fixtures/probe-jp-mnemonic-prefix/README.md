# How Windows 98 SE treats 1Eh, 1Fh and '&' prefixes

Japanese Windows uses two control bytes as prefixes in prefix-processed
text, beside '&': setup programs such as Microsoft Dinosaurs' write
"(\x1eX\x1fｼ)" for a button whose mnemonic is X in English and ｼ in
kana. `jmnem.c` is a Win32 program that shows what DrawTextA, a
dialog's mnemonic search (IsDialogMessageA) and a popup menu's
(TrackPopupMenu) do with them, and with '&', on Japanese Windows 98 SE
(code page 932) and English Windows 98 SE (code page 1252) for
contrast. The comment at its top says how each part works.

`build.cmd` builds `jmnem.exe` with Visual Studio 2019's x86 tools.
`tools/guest_probe.py` ran it in 86Box 6.0 on the standard Windows
machine, with `C:\JMNEM\JMNEM.EXE` and its log `C:\JMNEM\JMNEM.TXT`:

```
python tools/guest_probe.py --kind windows --image IMAGE \
    --put jmnem.exe='C:\JMNEM\JMNEM.EXE' --run 'C:\JMNEM\JMNEM.EXE' \
    --log 'C:\JMNEM\JMNEM.TXT' --done done --out RESULTS
```

- `results-win98se-jp-86box.txt`: Japanese Windows 98 SE, the retail
  CD, installed in 86Box with its typical setup and the 101-key
  keyboard.
- `results-win98se-86box.txt`: English Windows 98 SE.
- `results-rust-dos-main-ja.txt`, `results-rust-dos-main-en.txt`:
  rust-dos main 774accb3b (user32's text, dialog and menu code and the
  fonts are the same up to bb1e87239, which the change is on), with
  `windows_locale=ja-JP` and `en-US`, on its built-in Windows 98 SE with
  the configuration `guest_probe.py` writes.
- `results-rust-dos-branch-ja.txt`, `results-rust-dos-branch-en.txt`:
  the change, 7d920b2e6, the same way.

## Reading the log

`widths:` gives GetTextExtentPoint32A's width, with the system font, of
A, B, C, D, X, e, &, ｼ (BCh), テ (83h 65h), 1Eh and 1Fh, and the line
after it the width of 83h alone. Each `draw` line gives a case's
DT_CALCRECT size and the candidate texts whose own size (drawn with
DT_NOPREFIX) is the same, every candidate's size in brackets, and which
candidate the drawing matches, with the characters and columns of its
underline and, after `runs`, each stretch of underlined columns.
Candidate 0 is the case's text itself; the others are in `jmnem.c`.
"underline under chars -1" means an underline after the text. Where the
drawing matches no candidate, `ink` gives where it drew. The pixel
numbers depend on the fonts, which differ between the systems; the
candidates and characters are what to compare.

`dlg` lines give, for a key sent as WM_CHAR or WM_SYSCHAR, the
WM_COMMAND IDs the dialog got (200 is the case's button) and the
control with the focus after it. `menu` lines give the ID
TrackPopupMenu returned and whether the owner got WM_MENUCHAR.

## What Windows 98 SE does

DrawTextA, in code page 932 (English Windows draws 1Eh and 1Fh as
characters, and does the same with '&'):

- 1Eh is left out and underlines the next character, as '&' does. "&&"
  draws one ampersand.
- 1Fh is left out with the one byte after it: of a double-byte
  character, the lead byte alone, and its trail byte is drawn (k-dbcs,
  k-dbcs-2). It hides an '&' or a 1Fh after it too (k-amp, k-k).
- Where prefixes follow each other, the last one's character is
  underlined (amp-then-e, e-then-amp, amp-a-amp-b on both systems). A
  prefix before a 1Fh underlines the character after the hidden byte
  (amp-k, e-k).
- The underline is as wide as the prefixed byte alone: under a
  double-byte character, as wide as its lead byte measured alone (8
  pixels under a 16-pixel テ).
- A prefix at the end of the text, or before a line end without
  DT_SINGLELINE, underlines the place after the text, as wide as a NUL
  measures (e-trailing, amp-trailing, e-lf, amp-lf; '&' on English too).
- The line is cut to its length less one byte for each '&', "&&" and
  1Eh and two for each 1Fh. A 1Fh at the end of a line, with no byte of
  its own to hide, so hides the character before it: "AB\x1f" draws
  "A", and "A\x1f" before a line end draws an empty line (k-trailing,
  k-trailing-3, k-lf, k-crlf, k-cr-x).
- With DT_SINGLELINE a line feed is a byte like any other, which a
  prefix takes (e-lf-single, k-lf-single).
- DT_CALCRECT doesn't measure what is drawn. It measures the line as it
  is and takes off the width of each '&', 1Eh and 1Fh and of the byte
  after each 1Fh (a NUL at the text's end; before a line end rust-dos
  takes the line end's width, which the probe can't tell from a NUL's),
  counting the 1Fh and '&' that a 1Fh hides too. "&&" takes nothing off
  in code page 932 and one '&' in 1252 (amp-amp). So "A\x1f\x83\x65B"
  measures 28 where it draws 29, and "A\x1f\x1fXB" 12 where it draws
  "AXB".
- With DT_EXPANDTABS each run between tabs is processed on its own. It
  has its own underline: "&A\tB&C" underlines A and C (tab-amp-two,
  runs 0-10 and 73-83), "&A&B\tC" B alone, and "AB&\tC" the place after
  "AB". It is cut on its own, and a 1Fh doesn't hide the tab after it:
  "AB\x1f\tCD" draws "A", the tab and "CD", and "A\x1f\tB" the tab and
  "B" (tab-k-before, tab-k-before-2). DT_CALCRECT takes a run's prefixes
  off before it finds the next tab stop (tab-amp-4 to tab-amp-7, where
  the '&' would carry the run past a stop, tab-e-5, tab-k-4), and the
  drawing puts each run at the tab stop that width gives, which in code
  page 932 can differ from where the drawn text would put it:
  "&&AAAAB\tD" draws "&AAAAB" and puts D at the stop after the width of
  "&&AAAAB" (tab-ampamp-5, drawn at x 1-137 where "&AAAAB\tD" spans 75).
- DT_CENTER and DT_RIGHT place a line by its DT_CALCRECT width, not by
  what is drawn: "A&&B", drawn "A&B" 29 pixels wide, is centred as 38
  pixels (ink from x 142 in 320) and right-aligned to end 9 pixels short
  (center-amp-amp, right-amp-amp, center-k-k, right-k-trailing).
- DT_NOPREFIX draws every byte.

Mnemonics, the same in dialogs and menus, WM_CHAR and WM_SYSCHAR:

- The mnemonic is the byte after the first '&' (or, in code page 932,
  1Eh) that isn't "&&". A later prefix doesn't count: "(\x1eX\x1eY)"
  answers X alone, "(&Y\x1eX)" Y alone.
- The kana after a 1Fh is no mnemonic, and 1Fh doesn't hide an '&' from
  the search: "(\x1f&X)" answers X.
- In code page 932 a 1Eh with an '&' after it is passed over with the
  '&', and the search goes on: "(\x1e&X)" answers no key, the '&'
  included, "(\x1e&X&Y)" answers Y, and "(\x1e&&X)" answers X.
- A prefix with another prefix after it gives the second one as the
  mnemonic, which no key matches: "(&\x1eX)" and "(\x1e\x1eX)" answer
  no key, though the drawing underlines X.
- After a prefix, a double-byte character's lead byte matches alone
  (83h for "(\x1eテ)").
- The button keeps the focus that was on the other one (focus 100).

## rust-dos

On main, 1Eh and 1Fh are drawn as characters in code page 932, a
trailing '&' is drawn as one, and an '&' before a line end joins the
two lines. The branch's logs match Windows 98 SE's
in every candidate, underline and mnemonic, but for these:

- DT_CALCRECT sizes where the candidates' widths differ by font: the
  built-in system font's widths aren't Japanese Windows', and rust-dos
  measures a lone lead byte as a whole double-byte character (17 pixels
  where Windows gives 8), which moves k-dbcs, k-dbcs-2, k-amp, k-lf,
  k-crlf and k-cr-x onto other candidates. With tabs, the font decides
  which runs an '&' would carry past a tab stop, which moves tab-amp-5,
  tab-amp-6, tab-amp-7 and tab-k-4. The sizes follow the rules above
  with rust-dos's own widths.
- The underline under a double-byte character: rust-dos measures its
  lead byte alone as the whole character, so the underline is as wide
  as the character (e-dbcs: 17 pixels where Windows draws 8; #4470).
- DT_CENTER and DT_RIGHT placements and tab-ampamp-5's tab stop, which
  follow the rules above with rust-dos's own widths.

What the probe doesn't cover yet (word breaks and ellipses with
prefixes, the other double-byte code pages, the Win16 entry points and
other controls) is in #4471.
- The focus after a mnemonic: rust-dos moves it to the button, on main
  too.
