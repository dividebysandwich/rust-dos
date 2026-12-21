"""Make the archive the browser page's long-name check copies to C:.

Usage: python make_zip.py LSNAMES.EXE OUT.zip

All its files are in one directory, "Long Names Test", which the page
puts on C: as it is. It has long names in a directory and in files, a
DOS name in lower case, and DOS names in upper case, which need no long
name. lsnames.exe is the build of lsnames.c.
"""

import sys
import zipfile

exe, out = sys.argv[1], sys.argv[2]
top = "Long Names Test/"
files = {
    "Read me first.txt": b"The first file.\r\n",
    "Saved Games/Slot one.sav": b"slot 1\r\n",
    "Saved Games/Slot two.sav": b"slot 2\r\n",
    "readme.txt": b"lower case\r\n",
    "GO.BAT": b"@LSNAMES C:\\LONGNA~1\r\n",
}
with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
    for name, data in files.items():
        z.writestr(zipfile.ZipInfo(top + name, (2024, 5, 12, 14, 30, 0)), data)
    z.write(exe, top + "LSNAMES.EXE")
