# MFC disk files and loading archives on Windows 98 SE

Use a fresh guest without ORD.BIN or ABSENT.BIN in the root. The
probe writes a small file of its own. It opens it for reading, loads
an integer and short ANSI string through a buffered CArchive, then
reopens the file for creation and writes 139 bytes. It checks that
refilling a 128-byte archive preserves the unread two bytes and that
closing it rewinds the file to the first unread byte.

Check that Close clears the file name and allows exclusive reopen
while the archive retains its name. Request a 32-byte buffer, check
the actual size of 128, consume seven bytes and Flush. Verify the
offset, read three more bytes and check for a null file pointer and
offset ten after Close.

Replace a nonempty CString with empty, 255-byte and 65534-byte ANSI
strings using the three length encodings. Each archive has a trailing
byte. Check the position after the destructor closes the archive.

The first file's virtual class query returns the exported CFile
class. Finally, open a missing file for reading. A top-level filter
records the exception parameters, the pointed-to error fields and
the C++ pointer types offered to catch handlers. It calls virtual
slot one with the deletion flag, checks the return value and stack,
then exits. The filter observes catchable type metadata and a
deleting destructor's return. It does not enter a catch clause or
inspect the allocator after deletion.

Use an x86 Visual Studio 2019 developer command prompt with PowerShell.
Set `$src` to this folder, `$build` to an empty private folder,
`$root` to the checkout, `$image` to the Windows 98 SE image, `$box` to
86Box and `$work` to a new run directory. The first run uses the
system's own ANSI runtime 6.00.8447.0. For the second, set `$mfc` to
the MFC42.DLL installed by the English CD of Sorry! (4.21.7160) and
set `$otherWork` to a different new run directory.

```powershell
Push-Location $build
rust-dos-lock shared --name mfc-disk-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
rust-dos-lock shared --name mfc-disk -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $work --out "$build/results-win98se.txt"
rust-dos-lock shared --name mfc-disk -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$mfc=C:\MFC42.DLL" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $otherWork --out "$build/results-421.txt"
```

The two runs produced `results-win98se.txt` and `results-421.txt`.
The first line reports the file version from the loaded module in
the guest. Compare the remaining 46 lines for behaviour.

For the finite-stream case, set `$firstBoundary` and `$secondBoundary`
to two new work directories. An empty marker selects a separate final
read. After consuming 127 of 129 bytes, request two more with FillBuffer.
The existing tail plus one newly read byte would suffice in total.
Both runtimes instead report end of file (cause 3), retain both bytes
and leave the file attached. The exception has an empty name.

```powershell
New-Item -ItemType File "$build/BOUNDARY.TXT"
rust-dos-lock shared --name mfc-disk -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$build/BOUNDARY.TXT=C:\BOUNDARY.TXT" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $firstBoundary --out "$build/eof-win98se.txt"
rust-dos-lock shared --name mfc-disk -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$mfc=C:\MFC42.DLL" --put "$build/BOUNDARY.TXT=C:\BOUNDARY.TXT" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $secondBoundary --out "$build/eof-421.txt"
```

Compare the 28 behaviour lines after each version in
`eof-win98se.txt` and `eof-421.txt`.
