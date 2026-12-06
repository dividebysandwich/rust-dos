#!/usr/bin/env python3
"""Bounded local rust-dos/DOSBox-X debugger microbenchmarks.

Run under the rust-dos exclusive run lock. Synthetic SPIN.COM only.
"""
from __future__ import annotations

import argparse
import base64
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
import time

SHIM = Path(os.environ['BENCH_AUDIO_SHIM']).resolve(strict=True)

import fdisbull.dosbox_rpc as dr


def median_ms(values):
    return round(statistics.median(values), 3)


def measured(call):
    start = time.perf_counter_ns()
    value = call()
    return value, round((time.perf_counter_ns() - start) / 1_000_000, 6)


def process_cpu_times():
    output = subprocess.check_output(['ps', '-axo', 'pid=,time='], text=True)
    result = {}
    for line in output.splitlines():
        fields = line.split()
        if len(fields) != 2:
            continue
        day, sep, clock = fields[1].partition('-')
        days = int(day) if sep else 0
        if not sep:
            clock = fields[1]
        seconds = 0.0
        for part in clock.split(':'):
            seconds = seconds * 60 + float(part)
        result[int(fields[0])] = seconds + days * 86400
    return result


def background_cpu_seconds(before, excluded):
    after = process_cpu_times()
    return round(sum(max(0, value - before.get(pid, value))
                     for pid, value in after.items() if pid not in excluded), 3)


class RustSession:
    def __init__(self, binary, directory):
        self.directory = directory
        self.directory.mkdir()
        drive = self.directory / 'drive'
        drive.mkdir()
        (drive / 'SPIN.COM').write_bytes(bytes.fromhex('ebfe'))
        args = [str(binary), '--no-config', '--hidden', '--mute',
                '--audio-output', 'null', '--debug-server', '127.0.0.1:0',
                '--core', 'normal', '--cycles', '10000', '--fps-cap', 'off',
                '-d', str(drive), '--log', str(self.directory / 'emulator.log')]
        env = {k: v for k, v in os.environ.items() if not k.startswith('SDL_')}
        env['SDL_VIDEO_DRIVER'] = 'dummy'
        self.log = self.directory / 'stdout.log'
        with self.log.open('wb') as stream:
            self.proc = subprocess.Popen(args, cwd=self.directory, env=env,
                                         stdin=subprocess.DEVNULL, stdout=stream,
                                         stderr=subprocess.STDOUT)
        self.conn = None
        try:
            deadline = time.monotonic() + 30
            while time.monotonic() < deadline:
                if self.proc.poll() is not None:
                    raise RuntimeError('rust-dos exited during startup')
                match = re.search(r'http://127\.0\.0\.1:(\d+)', self.log.read_text())
                if match:
                    self.conn = http.client.HTTPConnection('127.0.0.1', int(match.group(1)), timeout=65)
                    break
                time.sleep(.02)
            if self.conn is None:
                raise TimeoutError('rust-dos debug server startup')
            start = self.call('POST', '/api/control/run',
                              {'command': 'SPIN.COM', 'queue': True,
                               'stop_at_entry': True, 'timeout_ms': 20000})
            assert start['reason'] == 'program_start', start
            status = self.call('GET', '/api/status')
            assert status['paused'] and status['audio']['driver'] == 'null', status
            assert status['video']['fps_cap'] is None, status['video']
            assert status['cycles_per_ms'] == 10000, status['cycles_per_ms']
            self.entry = start
        except BaseException:
            self.close()
            raise

    def call(self, method, path, body=None, raw=False):
        data = None if body is None else json.dumps(body).encode()
        self.conn.request(method, path, data, {'Content-Type': 'application/json'})
        reply = self.conn.getresponse()
        value = reply.read()
        if not 200 <= reply.status < 300:
            raise RuntimeError(f'rust-dos {path}: HTTP {reply.status}: {value[:250]!r}')
        return value if raw else json.loads(value)

    def close(self):
        if self.conn is not None and self.proc.poll() is None:
            try:
                self.call('POST', '/api/control/quit', {})
                self.proc.wait(timeout=5)
            except Exception:
                self.proc.terminate()
        if self.conn is not None:
            self.conn.close()
        if self.proc.poll() is None:
            try:
                self.proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait(timeout=5)


class DosboxSession:
    def __init__(self, binary, directory, core='normal'):
        self.directory = directory
        self.directory.mkdir()
        drive = self.directory / 'drive'
        drive.mkdir()
        (drive / 'SPIN.COM').write_bytes(bytes.fromhex('ebfe'))
        original = dr.subprocess.Popen
        def patched(args, **kwargs):
            args = list(args)
            idx = args.index('--agent-config')
            args[idx:idx] = ['-set', 'cpu cycles=max', '-set', f'cpu core={core}']
            kwargs['env']['SDL_AUDIODRIVER'] = 'coreaudio'
            kwargs['env']['DYLD_INSERT_LIBRARIES'] = str(SHIM)
            return original(args, **kwargs)
        dr.subprocess.Popen = patched
        try:
            self.rpc = dr.DOSBoxRPC(str(binary), str(drive), window=False)
        finally:
            dr.subprocess.Popen = original
        try:
            start = self.rpc.call('session.start', {
                'target': {'command': 'SPIN.COM', 'arguments': []},
                'mounts': [{'drive': 'C', 'host_path': str(drive)}],
                'break_at': 'entry'}, timeout_ms=30000)
            self.sid = start['session_id']
            self.entry = start
            log = (Path(self.rpc.temporary.name) / 'emulator.log').read_text()
            assert re.search(r'SDL: version[^\n]*Audio coreaudio', log), log[:1500]
        except BaseException:
            self.close()
            raise

    def call(self, method, body=None):
        return self.rpc.call(method, {'session_id': self.sid, **(body or {})})

    def close(self):
        log = Path(self.rpc.temporary.name) / 'emulator.log'
        if log.exists():
            shutil.copy2(log, self.directory / 'emulator.log')
        self.rpc.close()


def rust_inspect(session, count):
    lat = {'step': [], 'registers': [], 'memory_4k': [], 'triplet': []}
    icount = session.entry['icount']
    for _ in range(count):
        iteration_start = time.perf_counter_ns()
        step, ms = measured(lambda: session.call('POST', '/api/control/step', {'count': 1}))
        assert step['reason'] == 'step' and step['icount'] == icount + 1, step
        icount = step['icount']
        lat['step'].append(ms)
        regs, ms = measured(lambda: session.call('GET', '/api/registers'))
        assert regs['stop_seq'] == step['stop_seq']
        assert all(regs[k] == v for k, v in step['registers'].items())
        lat['registers'].append(ms)
        memory, ms = measured(lambda: session.call('GET', '/api/memory?addr=DS:0100&len=4096&format=raw', raw=True))
        assert len(memory) == 4096 and memory[:2] == bytes.fromhex('ebfe')
        lat['memory_4k'].append(ms)
        lat['triplet'].append(round((time.perf_counter_ns() - iteration_start) / 1_000_000, 6))
    return {'samples': count, 'median_ms': {k: median_ms(v) for k, v in lat.items()},
            'latencies_ms': lat, 'step_registers_equal': count,
            'memory_verified': count, 'memory_bytes_per_read': 4096}


def dosbox_inspect(session, count):
    lat = {'step': [], 'registers': [], 'memory_4k': [], 'memory_decode': [], 'triplet': []}
    extra_waits = 0
    regs = session.call('state.get_registers')
    assert regs['cpu_mode'] == 'real', regs
    ds = regs['segments']['ds']
    address = {'space': 'segmented', 'segment': ds, 'offset': '0x00000100'}
    for _ in range(count):
        iteration_start = time.perf_counter_ns()
        step, ms = measured(lambda: session.call('execution.step', {'mode': 'into'}))
        lat['step'].append(ms)
        if step.get('operation_id'):
            extra_waits += 1
            step = session.call('execution.wait', {'operation_id': step['operation_id'], 'timeout_ms': 3000})
        assert step.get('stop_reason', {}).get('kind') == 'step', step
        regs, ms = measured(lambda: session.call('state.get_registers'))
        lat['registers'].append(ms)
        assert regs['segments']['ds'] == ds and int(regs['instruction_pointer'], 16) == 0x100
        reply, ms = measured(lambda: session.call('memory.read', {'address': address, 'length': 4096}))
        lat['memory_4k'].append(ms)
        memory, decode_ms = measured(lambda: base64.b64decode(reply['data_base64'], validate=True))
        lat['memory_decode'].append(decode_ms)
        assert len(memory) == 4096 and memory[:2] == bytes.fromhex('ebfe')
        lat['triplet'].append(round((time.perf_counter_ns() - iteration_start) / 1_000_000, 6))
    return {'samples': count, 'median_ms': {k: median_ms(v) for k, v in lat.items()},
            'latencies_ms': lat, 'memory_verified': count,
            'memory_bytes_per_read': 4096, 'step_extra_waits': extra_waits}


def rust_buffer(session, guest_ms):
    before = session.call('GET', '/api/status')['activity']['emulated_ns']
    cpu_before = process_cpu_times()
    started = time.perf_counter_ns()
    session.call('POST', '/api/control/resume', {})
    deadline = time.monotonic() + 30
    polls = 0
    while time.monotonic() < deadline:
        status = session.call('GET', '/api/status')
        polls += 1
        if status['activity']['emulated_ns'] - before >= guest_ms * 1_000_000:
            break
        time.sleep(.01)
    else:
        raise TimeoutError('rust-dos guest time')
    wall_ms = (time.perf_counter_ns() - started) / 1_000_000
    bg_cpu = background_cpu_seconds(cpu_before, {os.getpid(), session.proc.pid})
    stop = session.call('POST', '/api/control/pause', {})
    assert stop['reason'] == 'request', stop
    after = session.call('GET', '/api/status')['activity']['emulated_ns']
    return {'wall_ms_to_threshold': round(wall_ms, 3), 'guest_ms_after_pause': round((after-before)/1e6, 3),
            'polls': polls, 'background_cpu_seconds_lower_bound': bg_cpu}


def dosbox_buffer(session, guest_ms, fast):
    before = session.call('execution.timing')['guest_ticks']
    state = session.call('execution.timing', {'fast_forward': fast})
    assert state['fast_forward'] is fast, state
    cpu_before = process_cpu_times()
    started = time.perf_counter_ns()
    op = session.call('execution.continue')['operation_id']
    deadline = time.monotonic() + 30
    polls = 0
    while time.monotonic() < deadline:
        waited = session.call('execution.wait', {'operation_id': op, 'timeout_ms': 10})
        assert waited.get('running'), waited
        timing = session.call('execution.timing')
        polls += 1
        if timing['guest_ticks'] - before >= guest_ms:
            break
    else:
        raise TimeoutError('DOSBox-X guest time')
    wall_ms = (time.perf_counter_ns() - started) / 1_000_000
    bg_cpu = background_cpu_seconds(cpu_before, {os.getpid(), session.rpc.process.pid})
    pause = session.call('execution.pause')['operation_id']
    session.call('execution.wait', {'operation_id': pause, 'timeout_ms': 3000})
    after = session.call('execution.timing')['guest_ticks']
    return {'wall_ms_to_threshold': round(wall_ms, 3), 'guest_ms_after_pause': after-before,
            'polls': polls, 'background_cpu_seconds_lower_bound': bg_cpu}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--rust', type=Path, required=True)
    ap.add_argument('--dosbox', type=Path, required=True)
    ap.add_argument('--output', type=Path, required=True)
    ap.add_argument('--rounds', type=int, default=3)
    ap.add_argument('--inspection-steps', type=int, default=32)
    ap.add_argument('--guest-ms', type=int, default=5000)
    args = ap.parse_args()
    root = args.output.resolve()
    root.mkdir(exist_ok=False, parents=True)
    rust = args.rust.resolve(strict=True)
    dosbox = args.dosbox.resolve(strict=True)
    results = {'metadata': {
        'rust_sha256': hashlib.sha256(rust.read_bytes()).hexdigest(),
        'dosbox_sha256': hashlib.sha256(dosbox.read_bytes()).hexdigest(),
        'fixture_sha256': hashlib.sha256(bytes.fromhex('ebfe')).hexdigest(),
        'guest_ms_target': args.guest_ms, 'inspection_steps': args.inspection_steps,
        'rounds': args.rounds, 'rust_audio': 'null', 'dosbox_sdl_audio': 'coreaudio',
        'dosbox_window': False, 'dosbox_mixer_nosound': True,
        'audio_shim_sha256': hashlib.sha256(SHIM.read_bytes()).hexdigest(),
        'dosbox_inspect_core': 'normal', 'dosbox_buffer_core': 'dynamic',
    }, 'inspection': {}, 'buffer': []}
    for label, cls, binary, fn in [('rust-dos', RustSession, rust, rust_inspect),
                                   ('DOSBox-X agent', DosboxSession, dosbox, dosbox_inspect)]:
        session = cls(binary, root / ('inspect-rust' if label == 'rust-dos' else 'inspect-dosbox'))
        try:
            results['inspection'][label] = fn(session, args.inspection_steps)
        finally:
            session.close()
        (root / 'results.json').write_text(json.dumps(results, indent=2) + '\n')
        print(json.dumps({'inspection': label, 'summary': results['inspection'][label]['median_ms']}), flush=True)
    for round_no in range(1, args.rounds + 1):
        order = [('DOSBox-X fast', True), ('DOSBox-X normal', False), ('rust-dos', None)]
        if round_no % 2 == 0:
            order.reverse()
        for label, fast in order:
            slug = label.lower().replace(' ', '-').replace('-', '_')
            cls = RustSession if fast is None else DosboxSession
            binary = rust if fast is None else dosbox
            session = cls(binary, root / f'buffer-{round_no}-{slug}') if fast is None else cls(binary, root / f'buffer-{round_no}-{slug}', core='dynamic')
            try:
                row = rust_buffer(session, args.guest_ms) if fast is None else dosbox_buffer(session, args.guest_ms, fast)
            finally:
                session.close()
            row.update({'round': round_no, 'path': label})
            results['buffer'].append(row)
            (root / 'results.json').write_text(json.dumps(results, indent=2) + '\n')
            print(json.dumps(row), flush=True)
    summary = {}
    for label in ('rust-dos', 'DOSBox-X normal', 'DOSBox-X fast'):
        rows = [r for r in results['buffer'] if r['path'] == label]
        summary[label] = median_ms([r['wall_ms_to_threshold'] for r in rows])
    results['buffer_median_ms'] = summary
    (root / 'results.json').write_text(json.dumps(results, indent=2) + '\n')
    print(json.dumps({'buffer_median_ms': summary}), flush=True)


if __name__ == '__main__':
    main()
