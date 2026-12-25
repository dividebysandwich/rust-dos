"""Print just the file version and observed named fiber export ordinals."""
import sys

import pefile

pe = pefile.PE(data=sys.stdin.buffer.read())
info = pe.VS_FIXEDFILEINFO[0]
hi, lo = info.FileVersionMS, info.FileVersionLS
print(f"{hi >> 16}.{hi & 65535:02}.{lo >> 16}.{lo & 65535}")
exports = {item.name: item.ordinal for item in pe.DIRECTORY_ENTRY_EXPORT.symbols}
for name in ("ConvertThreadToFiber", "CreateFiber", "DeleteFiber", "SwitchToFiber"):
    print(name, exports.get(name.encode("ascii"), "absent"))
