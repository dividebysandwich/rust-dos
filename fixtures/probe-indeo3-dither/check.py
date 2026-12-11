"""How close the dither in src/win32/vfw/indeo3.rs comes to what
ir32_32.dll wrote, from the probe's output.

    python check.py OUT.BIN FILM-PLANES [SYNTHETIC-PLANES]

OUT.BIN is the probe's. FILM-PLANES is planes.rs's output for the probe's
IN.BIN (`planes IN.BIN FILM-PLANES`), SYNTHETIC-PLANES its output for the
compressed frames in OUT.BIN (`planes OUT.BIN SYNTHETIC-PLANES x`).
`model` mirrors `indeo3::indexes`; `nearest` is the nearest of the
codec's colours to the DLL's own 24-bit picture, with no dither, as
rust-dos wrote before. For each film and size it prints how many
pixels get the DLL's luma level and index, and how far the colours,
averaged over 4 by 4 pixels, are from the DLL's."""
import struct
import sys

import numpy as np

POINTS = [(16, 16), (48, -16), (32, -32), (0, -32), (-48, -16), (-48, 16), (-16, 48), (-48, 48),
          (0, 0), (32, 0), (16, -16), (-16, -16), (-32, 0), (-16, 16), (0, 32), (-32, 32)]
LUMA = {1: [[10, 2, 8, 0], [6, 14, 4, 12], [8, 0, 10, 2], [4, 12, 6, 14]],
        2: [[3, 15, 7, 11], [7, 11, 3, 15], [15, 7, 11, 3], [11, 3, 15, 7]]}
CHROMA = {1: [[(-8, 2), (-10, 4), (0, 2), (2, 0)], [(0, 2), (2, 0), (-8, 2), (0, -14)],
              [(0, 14), (-8, 2), (2, 0), (0, 2)], [(2, 0), (0, 2), (0, -14), (-8, 2)]],
          2: [[(0, 2), (2, 0), (0, 2), (2, 0)], [(-8, 2), (0, -14), (-8, 2), (-10, 4)],
              [(2, 0), (0, 2), (2, 0), (0, 2)], [(0, -14), (-8, 2), (0, 14), (-8, 2)]]}


def index(point, level):
    k = level // 16
    return 12 + 8 * (min(k, 14) - 1) + point if point < 8 else 124 + 8 * (15 - k) + point - 8


INDEX = np.array([[index(p, l) if l >= 16 else 0 for l in range(0, 241, 16)] for p in range(16)])
# The luma level of each of the codec's indexes.
LEVEL = np.zeros(256, int)
LEVEL[12:124] = 16 * (np.arange(112) // 8 + 1)
LEVEL[124:244] = 240 - 16 * (np.arange(120) // 8)


def model(Y, U, V, zoom):
    h, w = Y.shape[0] * zoom, Y.shape[1] * zoom
    oy, ox = np.mgrid[0:h, 0:w]
    sy, sx = oy // zoom, ox // zoom
    t = np.array(LUMA[zoom])[oy % 4, ox % 4]
    level = np.clip(16 * ((Y[sy, sx] + t) // 16), 16, 240)
    off = np.array(CHROMA[zoom])[oy % 4, ox % 4]
    u = U[sy // 4, sx // 4] - 128 + off[..., 0]
    v = V[sy // 4, sx // 4] - 128 + off[..., 1]
    pts = np.array(POINTS)
    d = (u[..., None] - pts[:, 0]) ** 2 + (v[..., None] - pts[:, 1]) ** 2
    return INDEX[d.argmin(-1), level // 16]


def records(path):
    d = open(path, 'rb').read()
    off = 0
    while off + 8 <= len(d):
        n = struct.unpack('<I', d[off + 4:off + 8])[0]
        yield d[off:off + 4], d[off + 8:off + 8 + n]
        off += 8 + n


def main():
    films, gpal, cur, w, h = [], None, None, 0, 0
    for t, b in records(sys.argv[1]):
        if t == b'gpal':
            gpal = np.frombuffer(b, np.uint8).reshape(256, 4)[:, [2, 1, 0]].astype(int)
        elif t == b'film':
            w, h = struct.unpack('<ii', b[4:12])
            films.append([])
        elif t == b'r24 ':
            cur = {'r24': np.frombuffer(b, np.uint8).reshape(h, w, 3)[::-1, :, ::-1].astype(int)}
        elif t == b'i8  ':
            cur[1] = np.frombuffer(b, np.uint8).reshape(h, w)[::-1].astype(int)
        elif t == b'i8x2':
            cur[2] = np.frombuffer(b, np.uint8).reshape(2 * h, 2 * w)[::-1].astype(int)
            films[-1].append(cur)
    frames = [f for film in films for f in film]
    planes = [p for path in sys.argv[2:] for p in records(path)]
    for i in range(0, len(planes), 3):
        f = frames[i // 3]
        hh, ww = f[1].shape
        cw = (ww + 3) // 4
        f['Y'] = np.frombuffer(planes[i][1], np.uint8).reshape(hh, ww).astype(int)
        f['U'] = np.frombuffer(planes[i + 1][1], np.uint8).reshape(-1, cw).astype(int)
        f['V'] = np.frombuffer(planes[i + 2][1], np.uint8).reshape(-1, cw).astype(int)
    cols = gpal[10:246]

    def averaged(i):
        c = gpal[i].astype(float)
        hh, ww = (c.shape[0] // 4) * 4, (c.shape[1] // 4) * 4
        return c[:hh, :ww].reshape(hh // 4, 4, ww // 4, 4, 3).mean(axis=(1, 3))

    for n, film in enumerate(films):
        for zoom in (1, 2):
            s = {'level': 0, 'index': 0, 'diff': 0, 'nearest index': 0, 'nearest diff': 0}
            for f in film:
                if 'Y' not in f:
                    continue
                dll = f[zoom]
                m = model(f['Y'], f['U'], f['V'], zoom)
                rgb = f['r24']
                if zoom == 2:
                    rgb = rgb.repeat(2, 0).repeat(2, 1)
                near = ((rgb.reshape(-1, 1, 3) - cols[None]) ** 2).sum(2).argmin(1) + 10
                near = near.reshape(dll.shape)
                s['level'] += (LEVEL[m] == LEVEL[dll]).mean() / len(film)
                s['index'] += (m == dll).mean() / len(film)
                s['diff'] += np.abs(averaged(m) - averaged(dll)).mean() / len(film)
                s['nearest index'] += (near == dll).mean() / len(film)
                s['nearest diff'] += np.abs(averaged(near) - averaged(dll)).mean() / len(film)
            print(f'film {n} ({len(film)} frames) at {zoom}x: ' +
                  ', '.join(f'{key} {value:.3f}' for key, value in s.items()))


if __name__ == '__main__':
    main()
