"""Print what Windows 98 SE's system directory has of the ACM's codecs.

    python fixtures/probe-acm-codec-files/codecs.py W98SE.IMG

W98SE.IMG is the installed Windows 98 SE disk image that
tools/guest_probe.py runs probes on (docs/guest-probes.md). The script
lists WINDOWS\\SYSTEM's *.ACM files and MSACM32.DLL with their sizes,
and for MSADP32.ACM and IMAADP32.ACM, the file version, dwFileOS,
dwFileType and dwFileSubtype of their version resources, their image
bases, entry points and exports. It reads the files with
tools/fat_image.py and parses them with pefile.
"""

import pathlib
import subprocess
import sys
import tempfile

import pefile

TOOLS = pathlib.Path(__file__).resolve().parents[2] / "tools"


def fat(image, *args):
    return subprocess.run(
        [sys.executable, str(TOOLS / "fat_image.py"), image, *args],
        check=True,
        capture_output=True,
    ).stdout


def main():
    image = sys.argv[1]
    listing = fat(image, "ls", "WINDOWS/SYSTEM").decode("latin-1")
    for line in listing.splitlines():
        name = line.split()[-1] if line.split() else ""
        if name.upper().endswith(".ACM") or name.upper() == "MSACM32.DLL":
            print(line.strip())
    with tempfile.TemporaryDirectory() as folder:
        for name in ("MSADP32.ACM", "IMAADP32.ACM"):
            path = pathlib.Path(folder) / name
            subprocess.run(
                [sys.executable, str(TOOLS / "fat_image.py"), image, "get",
                 "WINDOWS/SYSTEM/" + name, str(path)],
                check=True,
                capture_output=True,
            )
            pe = pefile.PE(data=path.read_bytes())
            info = pe.VS_FIXEDFILEINFO[0]
            version = "%d.%d.%d.%d" % (
                info.FileVersionMS >> 16,
                info.FileVersionMS & 0xFFFF,
                info.FileVersionLS >> 16,
                info.FileVersionLS & 0xFFFF,
            )
            exports = [e.name.decode() for e in pe.DIRECTORY_ENTRY_EXPORT.symbols]
            print(
                "%s: version %s, dwFileOS %Xh, type %d, subtype %d, "
                "base %08Xh, entry point %Xh, exports %s"
                % (
                    name,
                    version,
                    info.FileOS,
                    info.FileType,
                    info.FileSubtype,
                    pe.OPTIONAL_HEADER.ImageBase,
                    pe.OPTIONAL_HEADER.AddressOfEntryPoint,
                    ", ".join(exports),
                )
            )


main()
