# Launching an RTF Read Me with WRITE.EXE

The probe checks for `WRITE.EXE` in the Windows directory. It creates
two short RTF documents, with `.rtf` and `.wri` extensions, and opens
each through `WinExec` with a quoted path containing a space. For the
first document it gives the full path of `WRITE.EXE`, and for the
second it lets Windows find the program by name. It reads the resulting
window's class, title and the start of its text, and closes the window.
It reads the child text with `GetWindowTextA`, falling back to
`WM_GETTEXT` if that returns an empty string.

Build `write.c` with `build.cmd` from an x86 Visual Studio developer
prompt. Run `WRITEPRB.EXE` in Windows 98 SE on the standard AX6BC,
Pentium II and S3 ViRGE machine described in `docs/guest-probes.md`.
The Windows 98 SE CD was mounted on the secondary IDE slave with the
primary CD drive empty. No game media is used.

    rust-dos-lock shared --name write-readme-win98se -- \
        python tools/guest_probe.py --kind windows --image WIN98SE.IMG \
        --set 'Floppy and CD-ROM drives.cdrom_01_ide_channel=1:0' \
        --set 'Floppy and CD-ROM drives.cdrom_01_parameters=8, atapi' \
        --set 'Floppy and CD-ROM drives.cdrom_02_ide_channel=1:1' \
        --set 'Floppy and CD-ROM drives.cdrom_02_parameters=8, atapi' \
        --set 'Floppy and CD-ROM drives.cdrom_02_image_path=WIN98SE.ISO' \
        --put 'writeprb.exe=C:\PRB\WRITEPRB.EXE' \
        --run 'C:\PRB\WRITEPRB.EXE' --log 'C:\PRB\WRITE.TXT' --done done \
        --out fixtures/probe-write-readme/results-win98se-86box.txt

On Windows 98 SE in 86Box 6.0, both calls opened windows of class
`WordPadClass`, captioned `read me - WordPad`. Both contained the text
decoded from the RTF, including the file with the `.wri` extension.
