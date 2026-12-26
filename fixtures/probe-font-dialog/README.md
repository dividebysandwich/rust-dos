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
of the sample's text, any message box with its text and its icon, and what
ChooseFont returned, with the structures and CommDlgExtendedError. A hook
writes the messages it gets, the `owner at` runs have the owner in other
places, and the `colors` runs count the colors of the pixels of the sample
and the list of fonts.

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

Names in quotes are runs of the probe.

**The start.** Without CF_INITTOLOGFONTSTRUCT the LOGFONT is cleared and
gets the height -13 and the weight of the style shown, before the user does
anything, and keeps them after Cancel. A LOGFONT that names no known font
starts with no font chosen, also Helv and Tms Rmn ("Helv", "Tms Rmn", "typed
font helv"), and one with the height 0 with an empty size. Any other height
gives its size as that of the letters, also a positive one, which is a
cell's. A NULL lpLogFont is like an empty one with the flag ("no LOGFONT").
Only the 32-bit program tries it.

**The style** chosen in the list goes into lfWeight (400 or 700) and
lfItalic of the program's LOGFONT at once and stays there after Cancel
("what is written when"). Nothing else does before OK. The style of another
font's lists is the one these two ask for, bold from the weight 600 on: a
style that is only typed is forgotten ("typed style italic, then System"),
and Italic comes back after System, which has only Bold and Bold Italic
("Italic, then System"). A list without the style gives one of the same
slant. After CF_NOSTYLESEL no style is selected until the user chooses one.
CF_USESTYLE's name counts whatever its case, and one that isn't in the list
selects nothing.

**OK** checks in this order:

1. The size is a whole number, or empty: "Size must be a number." Spaces
   may come before it and a minus is taken, a space after it or a plus isn't.
2. It is within CF_LIMITSIZE's limits: "Size must be between 10 and 14
   points." An empty size counts as 10.
3. The LOGFONT, iPointSize and the flags are written.
4. With CF_FORCEFONTEXIST, the font and then the style are in the lists.
5. nFontType, the color and, with CF_USESTYLE, the style's name are
   written.

A refusal is a box with the icon of MB_ICONASTERISK. It puts the focus in
the box it is about, and what step 3 wrote stays even if the user then
cancels. CF_NOFACESEL, CF_NOSTYLESEL and CF_NOSIZESEL come back set for a
box with nothing chosen. An empty size gives 100 and -13, 0 gives 0 and -13,
and a size that isn't in the list is used as typed (13 gives 130 and -17). A
typed font that isn't in the list leaves the last one chosen in the LOGFONT,
and with no style chosen it is the font's first. IDABORT ends the dialog
with 0 and the error FFFFh, or no error in a 16-bit program.

**Fonts and styles.** A font has its own styles and, unless CF_NOSIMULATIONS
is given, those of the four it lacks, made from it; nFontType then has
SIMULATED_FONTTYPE. lfItalic is 255 for an italic of the font's own and 1
for a made one. The script stays when another font that has it is chosen.
The sample's text has letters of the script in it, and nothing is drawn with
no font ("colors, no font" and "colors, Arial" count the pixels), though the
hidden control still has the Western text. 800h leaves out only Terminal,
the font of the OEM character set.

CF_SELECTSCRIPT lists only the fonts that have the LOGFONT's character set.
Without CF_INITTOLOGFONTSTRUCT that is Western, whatever the LOGFONT had,
and DEFAULT_CHARSET gives all fonts, each with its first script. With
CF_NOSCRIPTSEL the box of scripts is disabled and lfCharSet comes back as 1.

With CF_BOTH the line under the lists says how the font prints: one text for
a TrueType font, one for a raster font and one for a made-up style.

**Messages.** WM_CHOOSEFONT_GETLOGFONT fills a LOGFONT and answers 0, or 1
if something isn't chosen, whose CF_NO*SEL flag it sets in the program's
structure. WM_CHOOSEFONT_SETFLAGS takes the flags in lParam, writes them into
the program's structure and answers with the old ones. (Microsoft's page
"WM_CHOOSEFONT_SETFLAGS message" says lParam points to a CHOOSEFONT.)
Limits, CF_FORCEFONTEXIST and the like count from then on, but the list of
fonts and the box of scripts stay as they were, and no control appears: with
CF_EFFECTS set this way the color comes back as FFFFFFFFh.
WM_CHOOSEFONT_SETLOGFONT copies the weight and the slant into the program's
LOGFONT, shows their style, and leaves the font, the size, the script and
the effects; in a 16-bit program's dialog it does nothing. DWL_USER is free
for the program.

**The hook** gets WM_SETFONT and the WM_MEASUREITEMs that come while the
dialog is made, then WM_INITDIALOG with the program's structure once the
lists are filled. After that the probe logs WM_SHOWWINDOW, WM_ACTIVATE and
WM_COMMAND, and as the dialog closes WM_SETFOCUS, WM_ACTIVATE and
WM_DESTROY. Answering 1 to WM_COMMAND keeps OK from working ("the hook takes
OK"). When it returns 1 for WM_INITDIALOG the first box has the focus ("the
hook takes the start"), when it returns 0 no window has. Apply does nothing
but send WM_COMMAND, which a hook sees ("apply with a hook").

**Errors.** A wrong lStructSize gives 1, CF_ENABLEHOOK without a hook Bh, a
maximum below the minimum 2002h. With no font to list, as without
CF_SCREENFONTS and CF_PRINTERFONTS, a box says so and the error is 2001h.

**The place** is 13,54 in dialog units from the owner's client area, or from
the screen's corner without an owner. Where the dialog would go below the
work area it moves up, as every dialog does: in most runs its top is at 104
for that reason ("no owner" shows it unmoved).

**A 16-bit program's dialog** is wider, since its font is bold; with a hook
it isn't. The flags have 20000000h from the start, and 10000000h too if there
is a hook. Once WM_CHOOSEFONT_SETFLAGS takes 20000000h away, the box of
scripts stays as it is when another font is chosen. The messages say "Click a
font" where the others say "Choose a font". With no style chosen nFontType is
A000h, the LOGFONT's name is what the box of fonts has and its last bytes
are 0. The TrueType mark is gray and black, not colored.

## Where rust-dos differs

- Its fonts are its own: ten faces, without Tahoma, Symbol or Arial Black
  and with no Hebrew or Arabic, so the steps that choose those give
  other results.
- Its dialog manager has no "?" button for DS_CONTEXTHELP, in any dialog,
  and its message box has windows of its own. The dialog's extended style
  lacks WS_EX_CONTEXTHELP for that, and WS_EX_CONTROLPARENT.
- A simple combo box puts its list a pixel higher, and Windows makes the
  owner-drawn ones 8 pixels less high.
- After a hook returns 0 to WM_INITDIALOG, the first box has the focus;
  on Windows no window has it.
- A program's own template (CF_ENABLETEMPLATE) isn't used. With a hook
  Windows shows a 16-bit program a narrower dialog (401 pixels and not
  466); here it is as wide as without one.
- In a 16-bit program's dialog the style has bits of the 32-bit one, and the
  list of scripts leaves out an empty item that Windows adds for Tahoma.
- Bold Italic of Terminal gives nFontType A701h, where Windows has A301h.
- The printer's fonts (CF_PRINTERFONTS, CF_WYSIWYG) are the screen's. The
  Windows 98 of the probe has no printer, so it says there are no fonts for
  either flag alone.
