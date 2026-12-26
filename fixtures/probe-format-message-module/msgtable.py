"""Write the message tables of FMTMOD.EXE, one RT_MESSAGETABLE per
language, as fmtmod.rc includes them: msg409.bin, msg40c.bin and
msg407.bin. An entry is (id, text, unicode); a table's blocks are runs
of ids that follow each other.

    python msgtable.py
"""

import struct

TABLES = {
    "409": [
        (1, "Hello %1, number %2!d!.\r\n", False),
        (2, "Wide caf\u00e9 %1\r\n", True),
        (3, "No line end", False),
        (100, "English only\r\n", False),
    ],
    "40c": [
        (1, "Bonjour %1, nombre %2!d!.\r\n", False),
        (2, "Large caf\u00e9 %1\r\n", True),
        (3, "Sans fin de ligne", False),
        (200, "French only\r\n", False),
    ],
    "407": [
        (1, "Hallo %1\r\n", False),
        (300, "German only\r\n", False),
    ],
}


def entry(text, unicode):
    data = text.encode("utf-16-le") + b"\0\0" if unicode else text.encode("cp1252") + b"\0"
    data += b"\0" * (-(len(data) + 4) % 4)
    return struct.pack("<HH", len(data) + 4, 1 if unicode else 0) + data


def table(entries):
    blocks = []
    for id, text, unicode in entries:
        if blocks and blocks[-1][1] == id - 1:
            blocks[-1][1] = id
            blocks[-1][2].append(entry(text, unicode))
        else:
            blocks.append([id, id, [entry(text, unicode)]])
    at = 4 + 12 * len(blocks)
    head = struct.pack("<I", len(blocks))
    body = b""
    for low, high, items in blocks:
        head += struct.pack("<III", low, high, at + len(body))
        body += b"".join(items)
    return head + body


for name, entries in TABLES.items():
    open("msg%s.bin" % name, "wb").write(table(entries))
