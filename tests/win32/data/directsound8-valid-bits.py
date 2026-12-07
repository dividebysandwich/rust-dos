"""Probe valid-bit ranges and GetFormat on native Windows DirectSound."""

import ctypes as c
from ctypes import wintypes as w

class Guid(c.Structure):
    _fields_ = [('d1', c.c_uint32), ('d2', c.c_uint16), ('d3', c.c_uint16),
                ('d4', c.c_ubyte * 8)]

class Wfx(c.Structure):
    _pack_ = 1
    _fields_ = [('tag', w.WORD), ('channels', w.WORD), ('rate', w.DWORD),
                ('avg', w.DWORD), ('block', w.WORD), ('bits', w.WORD),
                ('extra', w.WORD)]

class Ext(c.Structure):
    _fields_ = [('format', Wfx), ('valid', w.WORD), ('mask', w.DWORD),
                ('sub', Guid)]

class Desc(c.Structure):
    _fields_ = [('size', w.DWORD), ('flags', w.DWORD), ('bytes', w.DWORD),
                ('reserved', w.DWORD), ('fmt', c.POINTER(Wfx)), ('algorithm', Guid)]

hr = c.c_int32
ptr = c.c_void_p
dll = c.WinDLL('dsound')
user = c.WinDLL('user32')
user.GetDesktopWindow.restype = ptr

def call(obj, slot, out, args, *values):
    table = c.cast(obj, c.POINTER(c.POINTER(ptr))).contents
    return c.WINFUNCTYPE(out, ptr, *args)(table[slot])(obj, *values)

sub = Guid(1, 0, 0x10, (0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71))
assert c.sizeof(Wfx) == 18 and c.sizeof(Ext) == 40
for name in ['DirectSoundCreate', 'DirectSoundCreate8']:
    create = getattr(dll, name)
    create.argtypes = [ptr, c.POINTER(ptr), ptr]
    create.restype = hr
    sound = ptr()
    assert create(None, c.byref(sound), None) == 0
    assert call(sound, 6, hr, (ptr, w.DWORD), user.GetDesktopWindow(), 1) == 0
    print(name, c.sizeof(ptr) * 8)
    for bits in (8, 16, 24, 32):
        row = []
        block = bits // 4
        for valid in range(34):
            ext = Ext(Wfx(0xfffe, 2, 22050, 22050 * block, block, bits, 22), valid, 3, sub)
            desc = Desc(c.sizeof(Desc), 8, 4080, 0, c.pointer(ext.format))
            buf = ptr()
            result = call(sound, 3, hr, (ptr, c.POINTER(ptr), ptr),
                          c.byref(desc), c.byref(buf), None)
            if result == 0:
                got = Ext()
                written = w.DWORD()
                assert call(buf, 5, hr, (ptr, w.DWORD, ptr),
                            c.byref(got), c.sizeof(got), c.byref(written)) == 0
                assert written.value == 40
                row.append(f'{valid}->{got.valid}')
                if (bits, valid) == (16, 16):
                    for dst, size, count in [(got, 18, True),
                                             (got, 0, True),
                                             (None, 0, True),
                                             (None, 18, True),
                                             (None, 0, False)]:
                        written = w.DWORD(0xdeadbeef)
                        code = call(buf, 5, hr, (ptr, w.DWORD, ptr),
                                    c.byref(dst) if dst is not None else None,
                                    size, c.byref(written) if count else None)
                        print(f'dst={dst is not None} len={size} count={count} '
                              f'hr={code & 0xFFFFFFFF:08x} '
                              f'written={written.value:08x}')
                call(buf, 2, w.DWORD, ())
            else:
                assert result & 0xFFFFFFFF == 0x80070057
        print(f'{bits}: {", ".join(row)}')
    call(sound, 2, w.DWORD, ())
