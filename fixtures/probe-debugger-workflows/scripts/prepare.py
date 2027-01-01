#!/usr/bin/env python3
"""Build the authored fixtures and audio shim under the shared run lock."""
from __future__ import annotations

import argparse
import hashlib
from pathlib import Path
import subprocess

from bench_support import children


def run(command, capture=False):
    process = children.start(command, stdout=subprocess.PIPE if capture else None,
                             start_new_session=True)
    try:
        output, _ = process.communicate(timeout=120)
        if process.returncode:
            raise subprocess.CalledProcessError(process.returncode, command)
        return output
    finally:
        # Finish this group now: keeping its ID until later commands end
        # could mistake a reused ID for a descendant of this compiler.
        children.stop(process)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--root', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    root, out = args.root.resolve(strict=True), args.out.resolve(strict=True)
    fixtures = out / 'fixtures'
    run(['nasm', '-f', 'bin', '-DOUTER=10000', '-o', str(fixtures / 'B100.COM'),
         str(root / 'fixtures' / 'BENCH.ASM')])
    run(['nasm', '-f', 'bin', '-o', str(fixtures / 'GFX.COM'),
         str(root / 'fixtures' / 'GFX.ASM')])
    expected = {
        'B100.COM': '8d58ff9805ea5dcaa1c6acf7b09f886cc9a721929487e42839014bb4e923391a',
        'GFX.COM': '5f3a5f4e1ab152b454203c347599bc35932a7bd2e5bb4afc0c21e1288581d7e8',
    }
    for name, digest in expected.items():
        actual = hashlib.sha256((fixtures / name).read_bytes()).hexdigest()
        if actual != digest:
            raise RuntimeError(f'Fixture build differs: {name}: {actual}')
    library = run(['pkg-config', '--variable=libdir', 'sdl2'], capture=True).decode().strip()
    if not library:
        raise RuntimeError('pkg-config did not report the SDL2 library directory')
    run(['clang', '-dynamiclib', '-O2', '-o', str(out / 'libheadless_coreaudio.dylib'),
         str(root / 'scripts' / 'headless_coreaudio_interpose.c'),
         f'-L{library}', '-lSDL2', f'-Wl,-rpath,{library}'])


if __name__ == '__main__':
    with children:
        main()
