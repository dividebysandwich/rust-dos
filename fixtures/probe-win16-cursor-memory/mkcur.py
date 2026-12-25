"""test.cur for curbits.rc: 32 by 32, black but for a white square."""
import struct
rows = [(0x00FFFFFF, 0x00000000) if y < 8 else (0xFFFFFFFF, 0) for y in range(32)]
xor = b''.join(struct.pack('>I', x) for a, x in reversed(rows))
mask = b''.join(struct.pack('>I', a) for a, x in reversed(rows))
bits = struct.pack('<IIIHHIIIIII', 40, 32, 64, 1, 1, 0, 256, 0, 0, 0, 0) + bytes([0, 0, 0, 0, 255, 255, 255, 0]) + xor + mask
open('test.cur', 'wb').write(struct.pack('<HHHBBBBHHII', 0, 2, 1, 32, 32, 0, 0, 1, 2, len(bits), 22) + bits)
