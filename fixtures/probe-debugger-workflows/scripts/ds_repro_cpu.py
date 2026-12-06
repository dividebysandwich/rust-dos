#!/usr/bin/env python3
"""Re-run DS B100 CPU paths with the installed headless DOSBox-X agent."""
from __future__ import annotations

import argparse
import hashlib
import http.client
import json
import os
from pathlib import Path
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import threading
import time

import fdisbull.dosbox_rpc as dr

MARKER = b'BENCH_DONE\r\n'
SAMPLE_RSS = False


class RssSampler:
    def __init__(self, pid):
        import psutil
        self.process = psutil.Process(pid)
        self.samples = []
        self.stop_event = threading.Event()
        self.thread = threading.Thread(target=self._sample, daemon=True)
        self.thread.start()

    def _sample(self):
        while not self.stop_event.is_set():
            try:
                self.samples.append(self.process.memory_info().rss)
            except Exception:
                break
            self.stop_event.wait(.005)

    def stop(self):
        self.stop_event.set()
        self.thread.join(timeout=2)
        return {'peak_rss_bytes_sampled': max(self.samples, default=None),
                'rss_samples': len(self.samples)}


def cpu_times():
    output = subprocess.check_output(['ps', '-axo', 'pid=,time='], text=True)
    result = {}
    for line in output.splitlines():
        bits = line.split()
        if len(bits) != 2:
            continue
        clock = bits[1]
        days = 0
        if '-' in clock:
            day, clock = clock.split('-', 1)
            days = int(day)
        seconds = 0.0
        for part in clock.split(':'):
            seconds = seconds * 60 + float(part)
        result[int(bits[0])] = days * 86400 + seconds
    return result


def other_cpu(before, excluded):
    after = cpu_times()
    return round(sum(max(0, value - before.get(pid, value))
                     for pid, value in after.items() if pid not in excluded), 3)


def drive_at(folder, fixture):
    folder.mkdir()
    drive = folder / 'drive'
    drive.mkdir()
    shutil.copy2(fixture, drive / 'B100.COM')
    return drive


def batch(binary, fixture, folder):
    drive = drive_at(folder, fixture)
    command = [str(binary), '--no-config', '--core', 'normal',
               '--audio-output', 'null', 'run', '--dir', str(drive), 'B100.COM']
    before = cpu_times()
    started = time.perf_counter_ns()
    proc = subprocess.Popen(command, cwd=folder, stdin=subprocess.DEVNULL,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    sampler = RssSampler(proc.pid) if SAMPLE_RSS else None
    try:
        output, _ = proc.communicate(timeout=45)
        rss = sampler.stop() if sampler else {}
        wall_ms = (time.perf_counter_ns() - started) / 1e6
        background = other_cpu(before, {os.getpid(), proc.pid})
        (folder / 'stdout.log').write_bytes(output)
        if proc.returncode != 0 or (drive / 'DONE.TXT').read_bytes() != MARKER:
            raise RuntimeError('rust batch did not complete B100')
        return {'path': 'rust-batch', 'wall_ms': round(wall_ms, 3),
                'background_cpu_s_lower_bound': background,
                'exit_code': proc.returncode, 'marker_verified': True, **rss}
    finally:
        if sampler and sampler.thread.is_alive():
            sampler.stop()
        if proc.poll() is None:
            proc.kill()
            proc.wait()


def dosbox(binary, shim, fixture, folder):
    drive = drive_at(folder, fixture)
    original = dr.subprocess.Popen

    def patched(args, **kwargs):
        args = list(args)
        idx = args.index('--agent-config')
        args[idx:idx] = ['-set', 'cpu cycles=max', '-set', 'cpu core=dynamic']
        kwargs['env']['DYLD_INSERT_LIBRARIES'] = str(shim)
        return original(args, **kwargs)

    dr.subprocess.Popen = patched
    try:
        rpc = dr.DOSBoxRPC(str(binary), str(drive), window=False)
    finally:
        dr.subprocess.Popen = original
    try:
        start = rpc.call('session.start', {
            'target': {'command': 'B100.COM', 'arguments': []},
            'mounts': [{'drive': 'C', 'host_path': str(drive)}],
            'break_at': 'entry'}, timeout_ms=30000)
        sid = start['session_id']
        log = Path(rpc.temporary.name) / 'emulator.log'
        if 'Video dummy, Audio coreaudio' not in log.read_text(errors='replace'):
            raise RuntimeError('DOSBox-X did not select headless CoreAudio')
        sampler = RssSampler(rpc.process.pid) if SAMPLE_RSS else None
        before = cpu_times()
        started = time.perf_counter_ns()
        op = rpc.call('execution.continue', {'session_id': sid})['operation_id']
        deadline = time.monotonic() + 45
        while time.monotonic() < deadline:
            result = rpc.call('execution.wait', {
                'session_id': sid, 'operation_id': op, 'timeout_ms': 1000},
                timeout_ms=2000)
            if not result.get('running'):
                break
        else:
            raise TimeoutError('DOSBox-X B100 completion')
        wall_ms = (time.perf_counter_ns() - started) / 1e6
        rss = sampler.stop() if sampler else {}
        background = other_cpu(before, {os.getpid(), rpc.process.pid})
        if result.get('state') != 'exited' or (drive / 'DONE.TXT').read_bytes() != MARKER:
            raise RuntimeError(f'DOSBox-X B100 stopped: {result.get("state")}')
        return {'path': 'dosbox-agent', 'wall_ms': round(wall_ms, 3),
                'background_cpu_s_lower_bound': background,
                'exit_state': result['state'], 'marker_verified': True,
                'audio_driver': 'coreaudio', 'video_driver': 'dummy', **rss}
    finally:
        if 'sampler' in locals() and sampler and sampler.thread.is_alive():
            sampler.stop()
        log = Path(rpc.temporary.name) / 'emulator.log'
        if log.exists():
            shutil.copy2(log, folder / 'emulator.log')
        rpc.close()


def debug(binary, fixture, folder):
    drive = drive_at(folder, fixture)
    stdout = folder / 'stdout.log'
    command = [str(binary), '--no-config', '--hidden', '--mute',
               '--audio-output', 'null', '--debug-server', '127.0.0.1:0',
               '--core', 'auto', '--cycles', 'max', '--fps-cap', 'off',
               '-d', str(drive), '--log', str(folder / 'emulator.log')]
    env = {k: v for k, v in os.environ.items() if not k.startswith('SDL_')}
    env['SDL_VIDEO_DRIVER'] = 'dummy'
    with stdout.open('wb') as log:
        proc = subprocess.Popen(command, cwd=folder, env=env,
                                stdin=subprocess.DEVNULL, stdout=log,
                                stderr=subprocess.STDOUT)
    conn = None
    try:
        deadline = time.monotonic() + 30
        while time.monotonic() < deadline:
            if proc.poll() is not None:
                raise RuntimeError('rust debug server exited early')
            match = re.search(r'http://127\.0\.0\.1:(\d+)',
                              stdout.read_text(errors='replace'))
            if match:
                conn = http.client.HTTPConnection('127.0.0.1',
                                                  int(match.group(1)), timeout=50)
                break
            time.sleep(.02)
        if conn is None:
            raise TimeoutError('rust debug server startup')

        def api(method, path, payload=None):
            body = None if payload is None else json.dumps(payload).encode()
            conn.request(method, path, body, {'Content-Type': 'application/json'})
            reply = conn.getresponse()
            data = reply.read()
            if not 200 <= reply.status < 300:
                raise RuntimeError(f'{path}: HTTP {reply.status}: {data[:200]!r}')
            return json.loads(data)

        status = api('GET', '/api/status')
        if status['audio']['driver'] != 'null' or status['video']['fps_cap'] is not None:
            raise RuntimeError('rust debug audio or cap mismatch')
        entry = api('POST', '/api/control/run', {
            'command': 'B100.COM', 'queue': True, 'stop_at_entry': True,
            'timeout_ms': 30000})
        if entry['reason'] != 'program_start':
            raise RuntimeError('rust debug did not stop at B100 entry')
        sampler = RssSampler(proc.pid) if SAMPLE_RSS else None
        before = cpu_times()
        started = time.perf_counter_ns()
        api('POST', '/api/control/resume', {})
        deadline = time.monotonic() + 45
        while time.monotonic() < deadline:
            status = api('GET', '/api/status')
            if (drive / 'DONE.TXT').exists() and not status.get('program'):
                break
            time.sleep(.01)
        else:
            raise TimeoutError('rust debug B100 completion')
        wall_ms = (time.perf_counter_ns() - started) / 1e6
        rss = sampler.stop() if sampler else {}
        background = other_cpu(before, {os.getpid(), proc.pid})
        if (drive / 'DONE.TXT').read_bytes() != MARKER:
            raise RuntimeError('rust debug marker wrong')
        stats = api('GET', '/api/stats')
        (folder / 'stats.json').write_text(json.dumps(stats, indent=2) + '\n')
        return {'path': 'rust-debug', 'wall_ms': round(wall_ms, 3),
                'background_cpu_s_lower_bound': background,
                'marker_verified': True,
                'icount_entry': entry['icount'],
                'icount_end': status['icount'],
                'icount_delta': status['icount'] - entry['icount'],
                'audio_driver': status['audio']['driver'],
                'program_at_end': status.get('program'), **rss}
    finally:
        if 'sampler' in locals() and sampler and sampler.thread.is_alive():
            sampler.stop()
        if conn is not None and proc.poll() is None:
            try:
                api('POST', '/api/control/quit', {})
                proc.wait(timeout=5)
            except Exception:
                proc.terminate()
        if conn is not None:
            conn.close()
        if proc.poll() is None:
            proc.kill()
            proc.wait(timeout=5)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--rust', type=Path, required=True)
    parser.add_argument('--dosbox', type=Path, required=True)
    parser.add_argument('--shim', type=Path, required=True)
    parser.add_argument('--fixture', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--rounds', type=int, default=5)
    parser.add_argument('--sample-rss', action='store_true')
    args = parser.parse_args()
    global SAMPLE_RSS
    SAMPLE_RSS = args.sample_rss
    rust, dosbox_binary = args.rust.resolve(strict=True), args.dosbox.resolve(strict=True)
    shim, fixture = args.shim.resolve(strict=True), args.fixture.resolve(strict=True)
    root = args.out.resolve()
    root.mkdir(parents=True, exist_ok=False)
    temp = root / 'temp'
    temp.mkdir()
    os.environ['TMPDIR'] = str(temp)
    tempfile.tempdir = str(temp)
    results = {'metadata': {
        'rust_sha256': hashlib.sha256(rust.read_bytes()).hexdigest(),
        'dosbox_sha256': hashlib.sha256(dosbox_binary.read_bytes()).hexdigest(),
        'shim_sha256': hashlib.sha256(shim.read_bytes()).hexdigest(),
        'fixture_sha256': hashlib.sha256(fixture.read_bytes()).hexdigest(),
        'rounds': args.rounds, 'sample_rss': args.sample_rss,
        'methods': {'rust-batch': 'whole run including startup',
                    'rust-debug': 'entry-to-completion',
                    'dosbox-agent': 'entry-to-exit'}}, 'runs': []}
    for round_no in range(1, args.rounds + 1):
        order = ['rust-batch', 'dosbox-agent', 'rust-debug']
        if round_no % 2 == 0:
            order.reverse()
        for path in order:
            folder = root / f'{round_no}-{path}'
            if path == 'rust-batch':
                row = batch(rust, fixture, folder)
            elif path == 'rust-debug':
                row = debug(rust, fixture, folder)
            else:
                row = dosbox(dosbox_binary, shim, fixture, folder)
            row['round'] = round_no
            results['runs'].append(row)
            (root / 'results.json').write_text(json.dumps(results, indent=2) + '\n')
            print(json.dumps(row), flush=True)
    results['medians_ms'] = {
        path: round(statistics.median(r['wall_ms'] for r in results['runs']
                                      if r['path'] == path), 3)
        for path in ('rust-batch', 'rust-debug', 'dosbox-agent')}
    (root / 'results.json').write_text(json.dumps(results, indent=2) + '\n')
    print(json.dumps({'medians_ms': results['medians_ms']}), flush=True)


if __name__ == '__main__':
    main()
