"""Write SHOW.COM and T.BAT, the probe's two files (see README.md)."""

SHOW = bytes([
    0xBA, 0x18, 0x01,  # mov dx, 118h
    0xB4, 0x09, 0xCD, 0x21,  # mov ah, 9 / int 21h
    0xB4, 0x40,  # mov ah, 40h
    0xBB, 0x01, 0x00,  # mov bx, 1
    0x8A, 0x0E, 0x80, 0x00,  # mov cl, [80h]
    0x32, 0xED,  # xor ch, ch
    0xBA, 0x81, 0x00,  # mov dx, 81h
    0xCD, 0x21,  # int 21h
    0xC3,  # ret
]) + b"SHOW:$"

with open("SHOW.COM", "wb") as f:
    f.write(SHOW)
with open("T.BAT", "wb") as f:
    f.write(b"@echo [%0] [%1]\r\n")
