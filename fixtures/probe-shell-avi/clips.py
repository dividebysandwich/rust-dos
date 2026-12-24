"""Prints the headers of the "AVI" resources of the DLLs given: the
resource's id, the picture's size, the bits a pixel, the compression, the
number of frames, the microseconds of a frame and the resource's
language.

    python clips.py SHELL32.DLL SETUPAPI.DLL
"""
import struct
import sys

for path in sys.argv[1:]:
    with open(path, "rb") as f:
        dll = f.read()
    pe = struct.unpack_from("<I", dll, 0x3C)[0]
    count, optional = (struct.unpack_from("<H", dll, pe + n)[0] for n in (6, 20))
    sections = [
        struct.unpack_from("<8sIIII", dll, pe + 24 + optional + 40 * i)
        for i in range(count)
    ]
    rsrc = next(s for s in sections if s[0].startswith(b".rsrc"))
    base, address = rsrc[4], rsrc[2]

    def entries(at):
        at = base + (at & 0x7FFFFFFF)
        named, ids = struct.unpack_from("<HH", dll, at + 12)
        return [struct.unpack_from("<II", dll, at + 16 + 8 * i) for i in range(named + ids)]

    def name(entry):
        if not entry >> 31:
            return entry
        at = base + (entry & 0x7FFFFFFF)
        length = struct.unpack_from("<H", dll, at)[0]
        return dll[at + 2 : at + 2 + 2 * length].decode("utf-16le")

    for kind, ids in entries(0):
        if name(kind) != "AVI":
            continue
        for number, languages in entries(ids):
            for language, leaf in entries(languages):
                rva, size = struct.unpack_from("<II", dll, base + leaf)
                clip = dll[base + rva - address :][:size]
                header = clip.index(b"avih") + 8
                us, frames = (struct.unpack_from("<I", clip, header + n)[0] for n in (0, 16))
                fmt = clip.index(b"strf") + 8
                w, h = struct.unpack_from("<ii", clip, fmt + 4)
                bits, compression = struct.unpack_from("<HI", clip, fmt + 14)
                print(
                    f"{path} {name(number)}: {w}x{h}, {bits} bits, compression {compression}, "
                    f"{frames} frames, {us} us, language {language:04X}"
                )
