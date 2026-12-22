"""Makes the probe's cabinets with Windows' makecab.exe and writes them
as C arrays to cabs.h. Run from this folder: python -I mkcab.py ."""
import os, shutil, subprocess, sys, tempfile, time

out = sys.argv[1]
work = tempfile.mkdtemp()

# A small file and one of about 80 KB of text that repeats with changes,
# so that MSZIP takes three blocks and later blocks refer back across a
# block's end.
small = b'A small file in a cabinet.\r\n'
lines = []
for i in range(2600):
    lines.append(b'Line %05d of the big file, %s.\r\n' % (i, b'xyz' * (i % 7)))
big = b''.join(lines)
open(os.path.join(work, 'SMALL.TXT'), 'wb').write(small)
open(os.path.join(work, 'BIG.TXT'), 'wb').write(big)
# makecab stamps each file with its local time: a fixed one keeps the
# cabinets the same from run to run (2026-12-18 17:24:36).
stamp = time.mktime((2026, 12, 18, 17, 24, 36, 0, 0, -1))
for n in ('SMALL.TXT', 'BIG.TXT'):
    os.utime(os.path.join(work, n), (stamp, stamp))

def make(name, compress, files, kind='MSZIP'):
    ddf = os.path.join(work, name + '.ddf')
    with open(ddf, 'w') as f:
        f.write('.OPTION EXPLICIT\n')
        f.write('.Set CabinetNameTemplate=%s\n' % name)
        f.write('.Set DiskDirectoryTemplate=%s\n' % work)
        f.write('.Set Cabinet=on\n')
        f.write('.Set Compress=%s\n' % ('on' if compress else 'off'))
        f.write('.Set CompressionType=%s\n' % kind)
        f.write('.Set MaxDiskSize=0\n')
        f.write('.Set RptFileName=nul\n.Set InfFileName=nul\n')
        for n in files:
            f.write('"%s" %s\n' % (os.path.join(work, n), n))
    subprocess.check_call(['makecab', '/F', ddf], cwd=work, stdout=subprocess.DEVNULL)
    return open(os.path.join(work, name), 'rb').read()

zipped = make('ZIP.CAB', True, ['SMALL.TXT', 'BIG.TXT'])
stored = make('STORED.CAB', False, ['SMALL.TXT'])
lzx = make('LZX.CAB', True, ['SMALL.TXT', 'BIG.TXT'], 'LZX')

def arr(name, data):
    s = 'static const unsigned char %s[%d] = {\n' % (name, len(data))
    for i in range(0, len(data), 16):
        s += '    ' + ', '.join('0x%02x' % b for b in data[i:i + 16]) + ',\n'
    return s + '};\n'

def sum32(data):
    return sum(data) & 0xFFFFFFFF

with open(os.path.join(out, 'cabs.h'), 'w', newline='\n') as f:
    f.write('/* The probe\'s cabinets, made by mkcab.py with makecab.exe from the\n'
            '   probe\'s own text: SMALL.TXT and BIG.TXT, MSZIP (zip_cab),\n'
            '   SMALL.TXT stored (stored_cab), and both in LZX (lzx_cab). */\n')
    f.write(arr('zip_cab', zipped))
    f.write(arr('stored_cab', stored))
    f.write(arr('lzx_cab', lzx))
    f.write('#define SMALL_SIZE %d\n#define SMALL_SUM 0x%08xUL\n' % (len(small), sum32(small)))
    f.write('#define BIG_SIZE %d\n#define BIG_SUM 0x%08xUL\n' % (len(big), sum32(big)))
shutil.rmtree(work)
print(len(zipped), len(stored), len(lzx), len(big))
