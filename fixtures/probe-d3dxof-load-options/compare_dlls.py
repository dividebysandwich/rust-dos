"""Compare builds of a PE DLL, such as d3dxof.dll from several releases.

    python compare_dlls.py LABEL=FILE LABEL=FILE...

For each file it prints its SHA-1, file version, link time, image base
and file alignment. Then it compares each file with the first: it maps
both as the loader does, applies the second's base relocations so that
both sit at the first's base address, and counts the bytes that differ
in each section, apart from the import address table, the import
descriptors' time stamps (both change when a DLL is bound) and the debug
directory. Same code, data and resources show as 0 in each section.
"""

import hashlib
import struct
import sys
import time


def load(path):
    data = open(path, "rb").read()
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    sections = struct.unpack_from("<H", data, pe + 6)[0]
    stamp = struct.unpack_from("<I", data, pe + 8)[0]
    opt_size = struct.unpack_from("<H", data, pe + 20)[0]
    opt = pe + 24
    base = struct.unpack_from("<I", data, opt + 28)[0]
    align = struct.unpack_from("<I", data, opt + 36)[0]
    size = struct.unpack_from("<I", data, opt + 56)[0]
    dirs = [struct.unpack_from("<II", data, opt + 96 + 8 * i) for i in range(16)]
    image = bytearray(size)
    table = []
    for i in range(sections):
        at = opt + opt_size + 40 * i
        name = data[at:at + 8].rstrip(b"\0").decode()
        vsize, va, rsize, raw = struct.unpack_from("<IIII", data, at + 8)
        part = data[raw:raw + min(vsize, rsize)]
        image[va:va + len(part)] = part
        table.append((name, va, vsize))
    relocs = []
    at, end = dirs[5][0], dirs[5][0] + dirs[5][1]
    while at < end:
        page, block = struct.unpack_from("<II", image, at)
        if block == 0:
            break
        for k in range((block - 8) // 2):
            entry = struct.unpack_from("<H", image, at + 8 + 2 * k)[0]
            if entry >> 12 == 3:
                relocs.append(page + (entry & 0xFFF))
        at += block
    return {
        "sha1": hashlib.sha1(data).hexdigest(),
        "version": file_version(data),
        "stamp": stamp,
        "base": base,
        "align": align,
        "image": image,
        "sections": table,
        "dirs": dirs,
        "relocs": relocs,
    }


def file_version(data):
    at = data.find(b"\xbd\x04\xef\xfe")  # VS_FIXEDFILEINFO's signature
    if at < 0:
        return "none"
    ms, ls = struct.unpack_from("<II", data, at + 8)
    return f"{ms >> 16}.{ms & 0xFFFF}.{ls >> 16}.{ls & 0xFFFF}"


def ignored(dll):
    """The ranges that binding and the debug directory change."""
    iat, imports, debug = dll["dirs"][12], dll["dirs"][1], dll["dirs"][6]
    # The debug directory: in these builds it holds up to four entries
    # where its size names one. An entry counts while its type is one of
    # IMAGE_DEBUG_TYPE_* (1 to 16) and its data has a size; the empty
    # entries of a stripped copy are compared.
    end = debug[0]
    while end < debug[0] + 4 * 28:
        kind, size = struct.unpack_from("<II", dll["image"], end + 12)
        if not (1 <= kind <= 16 and size):
            break
        end += 28
    out = [(iat[0], iat[0] + iat[1]), (debug[0], max(end, debug[0] + debug[1]))]
    for at in range(imports[0], imports[0] + imports[1], 20):
        out.append((at + 4, at + 12))  # TimeDateStamp and ForwarderChain
    return out


def main():
    dlls = []
    for arg in sys.argv[1:]:
        label, path = arg.split("=", 1)
        dll = load(path)
        dlls.append((label, dll))
        when = time.strftime("%Y-%m-%d %H:%M:%S", time.gmtime(dll["stamp"]))
        print(f"{label}: sha1 {dll['sha1']}, version {dll['version']}, linked {when} UTC, "
              f"base {dll['base']:08X}, file alignment {dll['align']:X}")
    first_label, first = dlls[0]
    for label, dll in dlls[1:]:
        same_layout = [(n, v, s) for n, v, s in dll["sections"]] == first["sections"]
        same_relocs = dll["relocs"] == first["relocs"]
        image = bytearray(dll["image"])
        for at in dll["relocs"]:
            value = struct.unpack_from("<I", image, at)[0]
            struct.pack_into("<I", image, at, (value - dll["base"] + first["base"]) & 0xFFFFFFFF)
        skip = ignored(first) + ignored(dll)
        counts = []
        for name, va, size in first["sections"]:
            if name == ".reloc":
                continue
            kept = [i for i in range(va, va + size) if not any(a <= i < b for a, b in skip)]
            differ = sum(1 for i in kept if image[i] != first["image"][i])
            counts.append(f"{name} {differ} of {len(kept)} compared ({size - len(kept)} left out)")
        left = ", ".join(f"{a:X}-{b:X}" for a, b in sorted(set(skip)) if b > a)
        print(f"{label} against {first_label}: same sections {same_layout}, "
              f"same relocations {same_relocs}, left out (RVAs) {left}; "
              f"bytes that differ: {', '.join(counts)}")


if __name__ == "__main__":
    main()
