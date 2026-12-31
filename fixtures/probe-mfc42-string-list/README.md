# The MFC42 calls that Sorry! imports: lists, archives and more

`calls.c` calls the functions of MFC42.DLL that Sorry! 1.3 imports and
that no other probe here covers. The settings that it writes are in
[probe-mfc42-profile-write](../probe-mfc42-profile-write/README.md). It
runs in InitInstance of its own CWinApp. The last error is 4242 before
each call.

## Results

The two runtimes differ only in the size of a CString's buffer: 6.00
gives at least 64 characters, and 4.21 the text's length.

- **Runtime classes.** 3584 gives CCriticalSection's, 3693 CPen's, 3702
  CPtrList's and 3706 CRgn's, with the sizes, bases and exported
  ordinals in the log. MFC's own library lists its serial classes with
  CStringList before CObList, and CObArray after both.
- **CStringList** (542, 802) has the fields of CPtrList. A node's data is
  a CString. AddTail (1085) takes a text, copies it, takes NULL for an
  empty one, and returns the node. RemoveAll (5601) also frees the node
  blocks, and keeps the block size. The class can make an object, with 10
  nodes to a block.
- **CPtrList** AddTail (1083) and RemoveAll (5600) do the same with
  pointers, on the nodes that AddHead takes too.
- **CArchive::Write** (6383) fills the window, and leaves a full one as
  it is until more comes. It then writes the window, and the whole windows
  of the rest directly, and starts a new window even with nothing left for
  it. A CString whose text ends where the window does (882) leaves it full
  too.
- **CArchive::Read** (5440) takes what the window has, reads the whole
  windows of the rest directly, and then fills the window, even with
  nothing left to take. When the file ends within the direct part, the
  window stays used up. It returns the bytes that there were.
- **WriteCount** (6394) stores a word, or FFFFh and a double word from
  FFFFh on. **ReadCount** (5450) reads it. Neither splits a part between
  two windows. With one byte left in the file, ReadCount throws a
  CArchiveException for the end of the file, and the byte stays.
- **CDC::DeleteDC** (2405) deletes the DC, clears both handles, takes the
  object out of the map and sets the last error to 0. If the DC is gone,
  it returns 0 but does the rest. Without a DC it returns 0 and changes
  nothing.
- **CWnd::MessageBox** (4224) shows the text with the title and type as
  they are. NULL for the title gives the application's name. The owner is
  the window, or for a child the window at its top. The last error is 0
  afterwards.
- **CListBox::Create** (2099) takes the style, rectangle, parent and ID,
  makes a LISTBOX window without text and attaches it. Without a parent it
  returns 0 for a child.

Not compared: the list box's height, which follows the system's font.

## The runs

`build.cmd` builds `calls.exe` in an x86 Visual Studio 2022 developer
prompt. It ran as `C:\CALLS.EXE` in the same two runs, on Windows 98 SE
booted in rust-dos, as the profile probe, whose README gives the
configuration, the image and the runtimes. The log is `C:\CALLS.TXT`.

What it shows are results of calls and what they write to the probe's own
objects, and state that Windows keeps in its tables (the first two kinds
that [real-behaviour.md](../../docs/real-behaviour.md) allows), the boxes'
windows for clicks that the probe posts itself (the third), and a file
that it wrote (the fifth). MFC42, MSVCRT, USER32, GDI32 and KERNEL32
compute them from the probe's own inputs. The DC is a memory DC, of which
only the handle is used. MFC raises the exception with RaiseException.

## Built-in comparison

Set `$probe` to the built program's folder and `$exe` to the emulator:

```powershell
python tools/guest_probe.py --kind windows --no-86box --rust-dos $exe --put "$probe/calls.exe=C:\CALLS.EXE" --run 'C:\CALLS.EXE' --log 'C:\CALLS.TXT' --done done --work $work --rust-dos-out $out
```

The log is the same as `results-win98se-booted.txt`, but for the serial
classes that the built-in MFC42 doesn't have, which its list leaves out.
