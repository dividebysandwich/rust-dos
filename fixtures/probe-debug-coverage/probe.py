"""/api/coverage against /api/trace, on the same emulated second of busy.com.

    python probe.py RUST_DOS

Builds ticks.asm with nasm (-DDIV=5041 -DBUSY: a JMP loop and a 236.7 Hz IRQ 0
handler) into a temporary folder and runs it in RUST_DOS (a rust-dos program) with
--deterministic to 2000 ms. Then it turns on both the trace and code coverage for
1 s of emulated time, pages the whole trace out as JSON and counts each CS:IP of
the program's segment, and fetches the coverage of the same segment in one
request. The two must agree on every address and its count: it exits with 1 if
they don't, the trace dropped entries or it has none in the segment, or a run
doesn't stop at the time it asked for, and with 0 if they do or the build has no
coverage to compare (as main before it).
"""
import collections
import json
import pathlib
import re
import subprocess
import sys
import tempfile
import time
import urllib.request

HERE = pathlib.Path(__file__).resolve().parent


def start(exe, folder):
    """Start rust-dos on a free port; its base URL and process."""
    # The child keeps its own handle to the file.
    with open(folder / 'stdout.txt', 'w') as out:
        p = subprocess.Popen([exe, '--no-config', '--hidden', '--audio-output', 'null',
                              '--deterministic', '--trace-capacity', '4000000',
                              '--debug-server', '127.0.0.1:0',
                              '--log', str(folder / 'rust-dos.log'), '-d', str(folder)],
                             stdout=out, stderr=subprocess.STDOUT)
    try:
        deadline = time.time() + 60
        while time.time() < deadline:
            text = (folder / 'stdout.txt').read_text(errors='replace')
            found = re.search(r'127\.0\.0\.1:\d+', text)
            if found:
                return f'http://{found.group(0)}/api/', p
            if p.poll() is not None:
                sys.exit(f'rust-dos exited with {p.returncode} before its debug server started')
            time.sleep(0.2)
        sys.exit('no debug server address on stdout')
    except BaseException:
        p.kill()
        p.wait()  # else the folder's cleanup finds its files still open
        raise


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    with tempfile.TemporaryDirectory() as tmp:
        folder = pathlib.Path(tmp)
        subprocess.run(['nasm', '-f', 'bin', '-DDIV=5041', '-DBUSY', '-o', str(folder / 'BUSY.COM'),
                        str(HERE / 'ticks.asm')], check=True)
        base, p = start(sys.argv[1], folder)

        def req(method, path, body=None):
            data = None if body is None else json.dumps(body).encode()
            headers = {'content-type': 'application/json'} if data else {}
            r = urllib.request.Request(base + path, data=data, method=method, headers=headers)
            with urllib.request.urlopen(r, timeout=600) as f:
                return f.read()

        def api(method, path, body=None):
            return json.loads(req(method, path, body))

        def run_to(ms):
            """Resume until ms of emulated time; exit unless it stopped there."""
            op = api('POST', 'control/resume', {'until_ms': ms})
            # Shorter than req's 600 s, so the server's answer comes first.
            stop = api('GET', f'control/wait?after={op["seq"]}&timeout_ms=300000')
            if stop.get('paused') is not True or stop.get('reason') != 'time':
                sys.exit(f'the run to {ms} ms stopped otherwise: {json.dumps(stop)}')

        try:
            version = api('GET', 'version')
            offered = 'coverage' in version.get('features', [])
            print('rust-dos', version['version'], '| features has coverage:', offered)
            api('POST', 'control/run', {'command': 'busy'})
            run_to(2000)
            cs = api('GET', 'status')['cs_ip'].split(':')[0]
            api('POST', 'trace', {'enabled': True, 'clear': True})
            if offered:
                api('POST', 'coverage', {'enabled': True, 'clear': True})
            run_to(3000)
            api('POST', 'trace', {'enabled': False})
            if offered:
                api('POST', 'coverage', {'enabled': False})

            traced, size, cursor, dropped = collections.Counter(), 0, 0, 0
            while True:
                body = req('GET', f'trace?since={cursor}&limit=200000&cs={cs}&format=json')
                size += len(body)
                page = json.loads(body)
                dropped += page.get('dropped', 0)
                traced.update(f'{e["cs"]}:{e["ip"]}' for e in page['entries'])
                if page['next'] == cursor:
                    break
                cursor = page['next']
            print(f'trace:    {sum(traced.values())} entries, {len(traced)} distinct CS:IP, '
                  f'{size} bytes of JSON, {dropped} dropped')
            # An empty trace and an empty coverage agree, but compare nothing:
            # the program didn't run in the window, or neither recorded.
            if not traced:
                sys.exit(f'the trace has no instructions in segment {cs}')

            if not offered:
                print('coverage: not offered by this build')
                return
            body = req('GET', f'coverage?seg={cs}')
            cov = json.loads(body)
            covered = collections.Counter({e['cs_ip']: e['hits'] for e in cov['entries']})
            print(f'coverage: {sum(covered.values())} hits, {len(covered)} distinct CS:IP, '
                  f'{len(body)} bytes of JSON; executed '
                  f'{cov["executed"]} in all segments, at {cov["instructions"]} addresses')
            ranges = api('GET', f'coverage?seg={cs}&format=ranges')['ranges']
            print('ranges:  ', ', '.join(f'{r["lin"]}+{r["len"]}' for r in ranges))
            for e in cov['entries']:
                print(f'  {e["cs_ip"]}  len {e["len"]}  hits {e["hits"]:>8}  '
                      f'trace {traced[e["cs_ip"]]:>8}')
            print('same addresses and counts as the trace:', traced == covered)
            if traced != covered or dropped:
                sys.exit(1)
        finally:
            try:
                api('POST', 'control/quit')
            except OSError:
                pass
            try:
                p.wait(10)
            except subprocess.TimeoutExpired:
                p.kill()
                p.wait()


if __name__ == '__main__':
    main()
