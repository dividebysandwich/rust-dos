# COMDLG32's Font dialog on Windows 98

This probe is for ChooseFont (#5048). The built-in Windows answered it as
if the user had pressed Cancel, so Special > Font in Déjà Vu and the font
settings of Mordor did nothing. The probe asks what the dialog looks
like, what its boxes hold, and what a program gets back, for a 32-bit
program (COMDLG32's ChooseFontA) and a 16-bit one (COMMDLG's).

## The program

`fontdlg.c`, one source for Win32 and Win16, opens the dialog once for
each line of its table `runs` and works it with a timer. The table gives
the flags, the LOGFONT to start from and the steps: choose an item in a
box, type into it, press a button, ask for the font with
WM_CHOOSEFONT_GETLOGFONT, write the boxes' contents. The comment over
`step` lists the letters. It writes the dialog's windows with their
styles and places, each box's items and selection, the focus, the bytes
of the sample's text, any message box with its text, and what ChooseFont
returned, with the structures and CommDlgExtendedError.

It also writes pictures of some dialogs as lines that start with `pic`.
They show the system's own drawing, so the logs here leave them out.

- `build.cmd` builds FONTDLG.EXE with MSVC 14.29 and sets its versions
  to 4.0, as `../probe-kernel32-win98/subsys.py` does.
- `build16.sh` builds FONTDL16.EXE with Open Watcom C 2.0 (`WATCOM` is
  its folder).

## Where it ran

- **Windows 98 SE** on 86Box (`tools/guest_probe.py`, a clean install,
  640x480): `fontdlg-win98se-86box.txt` and
  `fontdl16-win98se-86box.txt`.
- **rust-dos** with this change, built-in Windows
  (`windows_version=98se`): `fontdlg-rust-dos-branch.txt` and
  `fontdl16-rust-dos-branch.txt`.

## What Windows does

**The start.** Without CF_INITTOLOGFONTSTRUCT the LOGFONT is cleared and
gets the height -13 and the weight of the style shown, before the user does
anything, and keeps them after Cancel. With the flag, Cancel leaves it
alone. A LOGFONT that names no known font starts with no font chosen, and
one with the height 0 with an empty size. Any other height gives its size as
that of the letters, also a positive one, which is a cell's. A NULL
lpLogFont is like an empty one with the flag; COMMDLG faults on it, so only
the 32-bit program tries it.

**OK** checks in this order:

1. The size is a whole number, or empty: "Size must be a number."
2. It is within CF_LIMITSIZE's limits: "Size must be between 10 and 14
   points."
3. The LOGFONT, iPointSize and the flags are written.
4. With CF_FORCEFONTEXIST, the font and then the style are in the lists.
5. nFontType, the color and, with CF_USESTYLE, the style's name are
   written.

A refusal puts the focus in the box it is about, and what step 3 wrote
stays even if the user then cancels. CF_NOFACESEL, CF_NOSTYLESEL and
CF_NOSIZESEL come back set for a box with nothing chosen. An empty size
gives 100 and -13, 0 gives 0 and -13, and a size that isn't in the list
is used as typed (13 gives 130 and -17). A typed font that isn't in the
list leaves the last one chosen in the LOGFONT.

**Fonts and styles.** A font has its own styles and, unless CF_NOSIMULATIONS
is given, those of the four it lacks, made from it; nFontType then has
SIMULATED_FONTTYPE. lfItalic is 255 for an italic of the font's own and 1
for a made one. The script stays when another font that has it is chosen.
The sample's text has letters of the script in it, and nothing is drawn with
no font, though the hidden control still has the Western text (seen in the
pictures the logs leave out). CF_SELECTSCRIPT lists only the fonts that have
the LOGFONT's character set. Without CF_INITTOLOGFONTSTRUCT that is Western,
whatever the LOGFONT had.

**Messages.** WM_CHOOSEFONT_GETLOGFONT fills a LOGFONT.
WM_CHOOSEFONT_SETFLAGS takes the flags in lParam, though its documentation
has a pointer to a CHOOSEFONT there, writes them into the program's
structure and answers with the old ones. Limits, CF_FORCEFONTEXIST and the
like count from then on, but the list of fonts stays as it was, and no
control appears: with CF_EFFECTS set this way the color comes back as
FFFFFFFFh. WM_CHOOSEFONT_SETLOGFONT makes the style that of the LOGFONT's
weight and slant, and leaves the font, the size and the effects; in a 16-bit
program's dialog it does nothing. DWL_USER is free for the program.

**Errors.** A wrong lStructSize gives 1, CF_ENABLEHOOK without a hook Bh, a
maximum below the minimum 2002h. With no font to list, as without
CF_SCREENFONTS and CF_PRINTERFONTS, a box says so and the error is 2001h.

**The place.** The template's position is that of the client area. Other
dialogs have their window's corner there, so COMDLG32 seems to move this one
itself.

**A 16-bit program's dialog** is wider, since its font is bold. The flags
come back with 20000000h, and with 10000000h too if there is a hook. The
messages say "Click a font" where the others say "Choose a font". With no
style chosen nFontType is A000h, and with an unknown one the LOGFONT's last
bytes are 0.

## Where rust-dos differs

- Its fonts are its own: ten faces, without Tahoma, Symbol or Arial Black
  and with no Hebrew or Arabic, so the steps that choose those give
  other results.
- Its dialog manager has no "?" button for DS_CONTEXTHELP, in any dialog,
  and its message box has windows of its own.
- A simple combo box puts its list a pixel higher, and Windows makes the
  owner-drawn ones 8 pixels less high.
- After a hook returns 0 to WM_INITDIALOG, the first box has the focus;
  on Windows the dialog itself has it.
- A 16-bit program's hook isn't called, as with the file dialog, and
  neither program's own template (CF_ENABLETEMPLATE) is used. With a hook
  Windows shows a 16-bit program a narrower dialog (401 pixels and not
  466); here it is as wide as without one.
- In a 16-bit program's dialog the TrueType mark is colored where
  Windows' is black, the style has bits of the 32-bit one, and the list
  of scripts leaves out an empty item that Windows adds in one case.
- The printer's fonts (CF_PRINTERFONTS) are the screen's. The probe
  doesn't ask for them.
