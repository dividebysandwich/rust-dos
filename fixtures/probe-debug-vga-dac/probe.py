"""Read the VGA DAC through the debug server after dac.asm set entries 10h and C8h.

    python probe.py RUST_DOS

Builds dac.asm with nasm into a temporary folder, runs it in RUST_DOS (a rust-dos
program) with --deterministic to 2000 ms, then prints the DAC as /api/status gives
it (video.vga.dac) and as /api/vga/dac does, or the HTTP error where the build
has no such endpoint.
"""
import json
import pathlib
import re
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request

HERE = pathlib.Path(__file__).resolve().parent


def start(exe, folder):
    """Start rust-dos on a free port; its base URL and process."""
    # The child keeps its own handle to the file.
    with open(folder / 'stdout.txt', 'w') as out:
        p = subprocess.Popen([exe, '--no-config', '--hidden', '--audio-output', 'null',
                              '--deterministic', '--debug-server', '127.0.0.1:0',
                              '--log', str(folder / 'rust-dos.log'), '-d', str(folder)],
                             stdout=out, stderr=subprocess.STDOUT)
    deadline = time.time() + 60
    while time.time() < deadline:
        found = re.search(r'127\.0\.0\.1:\d+', (folder / 'stdout.txt').read_text(errors='replace'))
        if found:
            return f'http://{found.group(0)}/api/', p
        if p.poll() is not None:
            sys.exit('rust-dos exited before its debug server started')
        time.sleep(0.2)
    p.kill()
    sys.exit('no debug server address on stdout')


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    with tempfile.TemporaryDirectory() as tmp:
        folder = pathlib.Path(tmp)
        subprocess.run(['nasm', '-f', 'bin', '-o', str(folder / 'DAC.COM'), str(HERE / 'dac.asm')],
                       check=True)
        base, p = start(sys.argv[1], folder)

        def api(method, path, body=None):
            data = None if body is None else json.dumps(body).encode()
            headers = {'content-type': 'application/json'} if data else {}
            r = urllib.request.Request(base + path, data=data, method=method, headers=headers)
            with urllib.request.urlopen(r, timeout=600) as f:
                return json.loads(f.read())

        try:
            print('rust-dos', api('GET', 'version')['version'])
            api('POST', 'control/run', {'command': 'dac'})
            op = api('POST', 'control/resume', {'until_ms': 2000})
            api('GET', f'control/wait?after={op["seq"]}&timeout_ms=60000')
            entries = api('GET', 'status')['video']['vga']['dac'].split()
            c8 = entries[0xC8] if len(entries) > 0xC8 else 'not given'
            print(f'status video.vga.dac: {len(entries)} entries; [10h] = {entries[0x10]}, [C8h] = {c8}')
            try:
                dac = api('GET', 'vga/dac')
            except urllib.error.HTTPError as e:
                print(f'/api/vga/dac: HTTP {e.code}')
            else:
                entries = dac.pop('entries')
                fields = {k: v for k, v in dac.items() if k not in ('req', 'state_seq', 'stop_seq')}
                print(f'/api/vga/dac: {len(entries)} entries; [10h] = {entries[0x10]}, '
                      f'[C8h] = {entries[0xC8]}; {json.dumps(fields, sort_keys=True)}')
        finally:
            try:
                api('POST', 'control/quit')
            except OSError:
                pass
            try:
                p.wait(10)
            except subprocess.TimeoutExpired:
                p.kill()


if __name__ == '__main__':
    main()
