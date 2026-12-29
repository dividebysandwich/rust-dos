"""Write a self-loading Windows program (NE flags 0B0Ah, as GeoSafari
History's) named NAME, from loader.bin and code.bin, which fasm makes
from loader.asm and code.asm.

    python mkself.py LOADER.BIN CODE.BIN NAME BOOT_LOADS OUT [MODULE]
    python mkself.py LOADER.BIN CODE.BIN NAME BOOT_LOADS OUT library
    python mkself.py LOADER.BIN CODE.BIN NAME BOOT_LOADS OUT fixed

Words such as HEAP=200, STACK=4000 and SP=1100 (in hex) at the end change
those numbers in the header.

BOOT_LOADS, a number, goes into the loader at 3Fh: the options of
loader.asm's boot_loads, which say what its BootApp loads itself and
returns. MODULE is a second module that the program refers to, after
KERNEL. With "library" the file is a library without exports, whose
loader segment is moveable; with "fixed" it is one whose loader segment
is fixed, as a program's is.

Segment 1 is the loader, fixed and preloaded, which Windows loads and
relocates: the far pointers of its table at 4 and 8 point to its
BootApp and LoadAppSeg stubs at 80h and 83h, and its imports from
KERNEL are the far pointers at 40h on. Segment 2 is the code, moveable
and discardable, and segment 3 the automatic data segment, moveable,
with 'DGRP' in its first four bytes, a minimum allocation of 100h,
a heap of 400h and a stack of 1000h, and SS:SP 3:0000 in the header,
so that Windows works out SP. CS:IP is 2:0000.
"""

import struct
import sys

SHIFT = 4
DESCRIPTION = b"Self-loading program probe"

# KERNEL's ordinals in the order of the loader's imports at 40h.
IMPORTS = [36, 84, 82, 16, 18, 19, 175, 176, 177, 29, 37, 50]

FARPTR = 3
INTERNAL = 0
IMPORT_ORDINAL = 1


def relocation_internal(offset, segment, target):
    return struct.pack("<BBHBBH", FARPTR, INTERNAL, offset, segment, 0, target)


def relocation_import(offset, module, ordinal):
    return struct.pack("<BBHHH", FARPTR, IMPORT_ORDINAL, offset, module, ordinal)


def main():
    numbers = {"HEAP": 0x400, "STACK": None, "SP": 0}
    for word in sys.argv[6:]:
        if "=" in word:
            numbers[word.split("=")[0]] = int(word.split("=")[1], 16)
            sys.argv.remove(word)
    loader = bytearray(open(sys.argv[1], "rb").read())
    name = sys.argv[3].encode()
    loader[0x3F] = int(sys.argv[4])
    loader = bytes(loader)
    code = open(sys.argv[2], "rb").read()
    data = b"DGRP" + bytes(0x1C)

    loader_relocs = [
        relocation_internal(4, 1, 0x80),
        relocation_internal(8, 1, 0x83),
    ]
    for i, ordinal in enumerate(IMPORTS):
        loader_relocs.append(relocation_import(0x40 + 4 * i, 1, ordinal))

    # (data, flags, minimum allocation, relocations)
    library = sys.argv[6:] in (["library"], ["fixed"])
    moveable = sys.argv[6:] == ["library"]
    fixed = 0x0C40 | 0x0100
    segments = [
        (loader, fixed | 0x10 if moveable else fixed, len(loader), loader_relocs),
        (code, 0x1C10, len(code), []),
        (data, 0x0C51, 0x100, []),
    ]

    ne = 0x80
    seg_table = 0x40
    res_table = seg_table + 8 * len(segments)
    res_names = res_table
    resident = bytes([len(name)]) + name + struct.pack("<H", 0) + b"\0"
    mod_refs = res_names + len(resident)
    imported = b"\0"
    references = b""
    modules = ["KERNEL"] + ([] if library else sys.argv[6:])
    for module in modules:
        references += struct.pack("<H", len(imported))
        imported += bytes([len(module)]) + module.encode()
    imp_names = mod_refs + len(references)
    entry = imp_names + len(imported)
    entry_table = b"\0"
    nonresident = bytes([len(DESCRIPTION)]) + DESCRIPTION + struct.pack("<H", 0) + b"\0"
    nonres_at = ne + entry + len(entry_table)
    tables_end = nonres_at + len(nonresident)

    # Segment data and relocations, each at a multiple of 1 << SHIFT.
    body = bytearray()
    pos = (tables_end + 15) & ~15
    seg_entries = []
    for seg_data, flags, alloc, relocs in segments:
        while (pos + len(body)) % (1 << SHIFT):
            body.append(0)
        sector = (pos + len(body)) >> SHIFT
        body += seg_data
        if relocs:
            body += struct.pack("<H", len(relocs)) + b"".join(relocs)
        seg_entries.append(struct.pack("<HHHH", sector, len(seg_data), flags, alloc))

    header = bytearray(0x40)
    header[0:2] = b"NE"
    header[2] = 5
    header[3] = 10
    struct.pack_into("<HH", header, 0x04, entry, len(entry_table))
    struct.pack_into("<HHHH", header, 0x0C, 0x8B09 if library else 0x0B0A, 3, numbers["HEAP"],
                     (0 if library else 0x1000) if numbers["STACK"] is None else numbers["STACK"])
    struct.pack_into("<HHHH", header, 0x14, 0, 2, numbers["SP"], 0 if library else 3)
    struct.pack_into("<HHH", header, 0x1C, len(segments), len(modules), len(nonresident))
    struct.pack_into(
        "<HHHHH", header, 0x22, seg_table, res_table, res_names, mod_refs, imp_names
    )
    struct.pack_into("<IHH", header, 0x2C, nonres_at, 0, SHIFT)
    header[0x36] = 2  # Windows
    struct.pack_into("<H", header, 0x3E, 0x030A)

    mz = bytearray(0x40)
    mz[0:2] = b"MZ"
    struct.pack_into("<HHHHHHHHH", mz, 2, 0x80 % 512, 1, 0, 4, 0, 0xFFFF, 0, 0xB8, 0)
    struct.pack_into("<HH", mz, 0x14, 0, 0)
    struct.pack_into("<H", mz, 0x18, 0x40)
    struct.pack_into("<I", mz, 0x3C, ne)
    stub = bytes([0xB8, 0x01, 0x4C, 0xCD, 0x21])  # mov ax,4C01h; int 21h

    out = bytearray(mz + stub)
    out += bytes(ne - len(out))
    out += header
    out += b"".join(seg_entries)
    out += resident + references + imported + entry_table
    assert len(out) == nonres_at
    out += nonresident
    out += bytes(pos - len(out))
    out += body
    open(sys.argv[5], "wb").write(out)


main()
