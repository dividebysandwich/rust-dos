"""A deterministic run sampled every 10 ms of emulated time, paced or --unpaced.

    python probe.py RUST_DOS [--unpaced]

Builds ticks.asm with nasm (-DDIV=5041 -DBUSY: a JMP loop and a 236.7 Hz IRQ 0
handler counting into a dword at CS:0102) into a temporary folder and runs it in
RUST_DOS (a rust-dos program) with --deterministic, and --unpaced if given. It
stops at 1000 ms, runs 10 s of emulated time in one resume, then 10 s more in
1000 resumes of 10 ms, reading the counter after each. It prints the host time
of each part, and the instructions run, the counter and a hash of the 1000
readings, which have to be the same paced and unpaced. It exits with 1 if a
resume doesn't stop at the time it asked for.
"""
import hashlib
import http.client
import json
import pathlib
import re
import struct
import subprocess
import sys
import tempfile
import time

HERE = pathlib.Path(__file__).resolve().parent


def start(exe, folder, extra):
    """Start rust-dos on a free port; its host:port and process."""
    # The child keeps its own handles to the files. Its stderr goes apart:
    # while it waits for the run lock it prints each holder there, with that
    # holder's debug server address, which isn't ours to drive.
    with open(folder / 'stdout.txt', 'w') as out, open(folder / 'stderr.txt', 'w') as err:
        p = subprocess.Popen([exe, '--no-config', '--hidden', '--audio-output', 'null',
                              '--deterministic', *extra, '--debug-server', '127.0.0.1:0',
                              '--log', str(folder / 'rust-dos.log'), '-d', str(folder)],
                             stdout=out, stderr=err)
    try:
        deadline = time.time() + 60
        while time.time() < deadline:
            # Only the child's own line: it prints it once its server listens.
            text = (folder / 'stdout.txt').read_text(errors='replace')
            found = re.search(r'Debug server listening on http://127\.0\.0\.1:(\d+)/', text)
            if found:
                return int(found.group(1)), p
            if p.poll() is not None:
                sys.exit(f'rust-dos exited with {p.returncode} before its debug server started')
            time.sleep(0.2)
        sys.exit('no debug server address on stdout')
    except BaseException:
        p.kill()
        p.wait()  # else the folder's cleanup finds its files still open
        raise


def main():
    if len(sys.argv) not in (2, 3) or sys.argv[2:] not in ([], ['--unpaced']):
        sys.exit(__doc__)
    extra = sys.argv[2:]
    with tempfile.TemporaryDirectory() as tmp:
        folder = pathlib.Path(tmp)
        subprocess.run(['nasm', '-f', 'bin', '-DDIV=5041', '-DBUSY', '-o', str(folder / 'BUSY.COM'),
                        str(HERE / 'ticks.asm')], check=True)
        port, p = start(sys.argv[1], folder, extra)
        # One kept-alive connection, so that setting one up isn't in the times.
        conn = http.client.HTTPConnection('127.0.0.1', port, timeout=600)

        def req(method, path, body=None):
            data = None if body is None else json.dumps(body).encode()
            headers = {'content-type': 'application/json'} if data else {}
            conn.request(method, '/api/' + path, body=data, headers=headers)
            r = conn.getresponse()
            out = r.read()
            if r.status >= 400:
                sys.exit(f'{method} {path}: {r.status} {out[:200]!r}')
            return out

        def api(method, path, body=None):
            return json.loads(req(method, path, body))

        def run_to(ms):
            """Resume until ms of emulated time; exit unless it stopped there."""
            op = api('POST', 'control/resume', {'until_ms': ms})
            stop = api('GET', f'control/wait?after={op["seq"]}&timeout_ms=300000')
            if stop.get('paused') is not True or stop.get('reason') != 'time':
                sys.exit(f'the run to {ms} ms stopped otherwise: {json.dumps(stop)}')

        try:
            version = api('GET', 'version')
            commit = version.get('build', {}).get('commit_short', '?')
            print('rust-dos', version['version'], commit, ' '.join(extra) or '(paced)')
            api('POST', 'control/run', {'command': 'busy', 'stop_at_entry': True})
            run_to(1000)
            cs = api('GET', 'status')['cs_ip'].split(':')[0]

            t = time.perf_counter()
            run_to(11000)
            print(f'10 s in one resume:       {time.perf_counter() - t:7.2f} s')

            readings = []
            t = time.perf_counter()
            for ms in range(11010, 21001, 10):
                run_to(ms)
                raw = req('GET', f'memory?addr={cs}:0102&len=4&format=raw')
                readings.append(struct.unpack('<I', raw)[0])
            print(f'10 s in 1000 resumes:     {time.perf_counter() - t:7.2f} s')

            status = api('GET', 'status')
            digest = hashlib.sha256(struct.pack(f'<{len(readings)}I', *readings)).hexdigest()
            print(f'at 21000 ms: {status["icount"]} instructions, counter {readings[-1]}, '
                  f'readings {readings[0]}..{readings[-1]} sha256 {digest[:16]}')
        finally:
            try:
                api('POST', 'control/quit')
            except (OSError, http.client.HTTPException):
                pass
            conn.close()
            try:
                p.wait(10)
            except subprocess.TimeoutExpired:
                p.kill()
                p.wait()


if __name__ == '__main__':
    main()
