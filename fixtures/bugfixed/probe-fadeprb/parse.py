"""Read FADE.BIN from fadeprb.com and print the fade's passes.

parse.py FADE.BIN
"""
import struct
import sys

d = open(sys.argv[1], 'rb').read()
assert d[:8] == b'FADEPRB1', d[:8]
now, nent = struct.unpack_from('<IH', d, 12)
lastrem, lastcnt = struct.unpack_from('<HH', d, 20)
tail = struct.unpack_from('<10H', d, 24)
buf = len(d) - nent * 32
names = ['add', 'vs1', 'pal', 'fade', 'vs2', 'copy', 'clear', 'frame', 'other', 'irq']
print('samples %d (%.1f s at 1024 Hz), records %d' % (now, now / 1024, nent))
recs = []
for i in range(nent):
    t, rem, cnt, ip, reg = struct.unpack_from('<IHHHH', d, buf + i * 32)
    h = struct.unpack_from('<10H', d, buf + i * 32 + 12)
    recs.append((t, rem, cnt, ip, reg, h))
recs.append((now, lastrem, lastcnt, 0, -1, tail))
print('%8s %7s %4s %4s %5s  %s' % ('t(s)', 'dt(ms)', 'rem', 'cnt', 'ip', ' '.join('%5s' % n for n in names)))
prev = None
for r in recs:
    t, rem, cnt, ip, reg, h = r
    dt = (t - prev) * 1000 / 1024 if prev is not None else 0
    prev = t
    print('%8.3f %7.1f %4d %4d %5X  %s' % (t / 1024, dt, rem, cnt, ip, ' '.join('%5d' % x for x in h)))
