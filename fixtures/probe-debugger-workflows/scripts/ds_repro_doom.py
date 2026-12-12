#!/usr/bin/env python3
"""Re-run DS Doom timedemo paths with the installed headless DOSBox-X agent."""
from __future__ import annotations

import argparse
import hashlib
import http.client
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time

import fdisbull.dosbox_rpc as dr

from bench_support import children, close_rust, require_doom_marker, verified_doom_medians

DOOM_ARGS = ['-timedemo', 'demo1', '-nosound']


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


def drive_at(folder, game_dir):
    folder.mkdir()
    drive = folder / 'drive'
    drive.mkdir()
    shutil.copy2(game_dir / 'DOOM.EXE', drive / 'DOOM.EXE')
    shutil.copy2(game_dir / 'DOOM.WAD', drive / 'DOOM.WAD')
    return drive


def batch(binary, game_dir, folder):
    drive = drive_at(folder, game_dir)
    command = [str(binary), '--no-config', '--core', 'normal',
               '--audio-output', 'null', 'run', '--dir', str(drive),
               'DOOM.EXE', *DOOM_ARGS]
    before = cpu_times()
    started = time.perf_counter_ns()
    proc = children.start(command, cwd=folder, stdin=subprocess.DEVNULL,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    try:
        output, _ = proc.communicate(timeout=150)
        wall_ms = (time.perf_counter_ns() - started) / 1e6
        background = other_cpu(before, {os.getpid(), proc.pid})
        (folder / 'stdout.log').write_bytes(output)
        if proc.returncode != 1:
            raise RuntimeError(f'rust batch Doom timedemo did not complete: {proc.returncode}')
        gametics = require_doom_marker(output.decode(errors='replace'))
        return {'path': 'rust-batch', 'wall_ms': round(wall_ms, 3),
                'background_cpu_s_lower_bound': background,
                'exit_code': proc.returncode, 'timedemo_verified': True,
                'timedemo_gametics': gametics,
                'completion_validation': 'stdout_marker'}
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait()


def dosbox(binary, shim, game_dir, folder):
    drive = drive_at(folder, game_dir)
    original = dr.subprocess.Popen

    def patched(args, **kwargs):
        args = list(args)
        idx = args.index('--agent-config')
        args[idx:idx] = ['-set', 'cpu cycles=max', '-set', 'cpu core=dynamic']
        kwargs['env']['DYLD_INSERT_LIBRARIES'] = str(shim)
        return children.start(args, popen=original, **kwargs)

    dr.subprocess.Popen = patched
    try:
        rpc = dr.DOSBoxRPC(str(binary), str(drive), window=False)
    finally:
        dr.subprocess.Popen = original
    try:
        start = rpc.call('session.start', {
            'target': {'command': 'DOOM.EXE', 'arguments': DOOM_ARGS},
            'mounts': [{'drive': 'C', 'host_path': str(drive)}],
            'break_at': 'entry'}, timeout_ms=30000)
        sid = start['session_id']
        log = Path(rpc.temporary.name) / 'emulator.log'
        if 'Video dummy, Audio coreaudio' not in log.read_text(errors='replace'):
            raise RuntimeError('DOSBox-X did not select headless CoreAudio')
        before = cpu_times()
        started = time.perf_counter_ns()
        op = rpc.call('execution.continue', {'session_id': sid})['operation_id']
        deadline = time.monotonic() + 150
        while time.monotonic() < deadline:
            result = rpc.call('execution.wait', {
                'session_id': sid, 'operation_id': op, 'timeout_ms': 1000},
                timeout_ms=2000)
            if not result.get('running'):
                break
        else:
            raise TimeoutError('DOSBox-X Doom timedemo completion')
        wall_ms = (time.perf_counter_ns() - started) / 1e6
        background = other_cpu(before, {os.getpid(), rpc.process.pid})
        (folder / 'stop.json').write_text(json.dumps(result, indent=2) + '\n')
        if result.get('state') != 'exited':
            raise RuntimeError(f'DOSBox-X Doom stopped: {result.get("state")}')
        guest_exit = result.get('stop_reason', {}).get('guest_exit', {})
        if guest_exit.get('requested_exit_code') != 1:
            raise RuntimeError(f'DOSBox-X Doom exit code not verified: {guest_exit}')
        # The measured agent exposes neither its screen nor DOS text after
        # exit. Keep this diagnostic out of marker-verified comparisons.
        return {'path': 'dosbox-agent', 'wall_ms': round(wall_ms, 3),
                'background_cpu_s_lower_bound': background,
                'exit_state': result['state'], 'guest_exit_code': 1,
                'guest_exit_observed': True, 'timedemo_verified': False,
                'completion_validation': 'exit_only_no_completion_marker',
                'audio_driver': 'coreaudio', 'video_driver': 'dummy'}
    finally:
        log = Path(rpc.temporary.name) / 'emulator.log'
        if log.exists():
            shutil.copy2(log, folder / 'emulator.log')
        rpc.close()


def debug(binary, game_dir, folder):
    drive = drive_at(folder, game_dir)
    stdout = folder / 'stdout.log'
    command = [str(binary), '--no-config', '--hidden', '--mute', '--exit-with-parent',
               '--audio-output', 'null', '--debug-server', '127.0.0.1:0',
               '--core', 'auto', '--cycles', 'max', '--fps-cap', 'off',
               '-d', str(drive), '--log', str(folder / 'emulator.log')]
    env = {k: v for k, v in os.environ.items() if not k.startswith('SDL_')}
    env['SDL_VIDEO_DRIVER'] = 'dummy'
    with stdout.open('wb') as log:
        proc = children.start(command, cwd=folder, env=env,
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
                                                  int(match.group(1)), timeout=150)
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
            'command': 'DOOM.EXE ' + ' '.join(DOOM_ARGS),
            'queue': True, 'stop_at_entry': True,
            'timeout_ms': 30000})
        if entry['reason'] != 'program_start':
            raise RuntimeError('rust debug did not stop at Doom entry')
        before = cpu_times()
        started = time.perf_counter_ns()
        api('POST', '/api/control/resume', {})
        deadline = time.monotonic() + 150
        while time.monotonic() < deadline:
            status = api('GET', '/api/status')
            if not status.get('program'):
                break
            time.sleep(.01)
        else:
            raise TimeoutError('rust debug Doom timedemo completion')
        wall_ms = (time.perf_counter_ns() - started) / 1e6
        background = other_cpu(before, {os.getpid(), proc.pid})
        last_exit = status.get('last_exit')
        if (not isinstance(last_exit, dict)
                or last_exit.get('name', '').upper() != 'DOOM.EXE'
                or last_exit.get('code') != 1
                or last_exit.get('resident') is not False
                or last_exit.get('aborted') is not False):
            raise RuntimeError(f'rust debug Doom exit not verified: {last_exit}')
        screen = api('GET', '/api/screen/text')
        gametics = require_doom_marker('\n'.join(screen['lines']))
        stats = api('GET', '/api/stats')
        (folder / 'stats.json').write_text(json.dumps(stats, indent=2) + '\n')
        return {'path': 'rust-debug', 'wall_ms': round(wall_ms, 3),
                'background_cpu_s_lower_bound': background,
                'timedemo_exit_observed': True,
                'timedemo_verified': True, 'timedemo_gametics': gametics,
                'completion_validation': 'screen_text_marker',
                'guest_exit_code': last_exit['code'],
                'icount_entry': entry['icount'],
                'icount_end': status['icount'],
                'icount_delta': status['icount'] - entry['icount'],
                'audio_driver': status['audio']['driver'],
                'program_at_end': status.get('program')}
    finally:
        close_rust(proc, conn, lambda: api('POST', '/api/control/quit', {}))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--rust', type=Path, required=True)
    parser.add_argument('--dosbox', type=Path, required=True)
    parser.add_argument('--shim', type=Path, required=True)
    parser.add_argument('--game-dir', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--rounds', type=int, default=5)
    args = parser.parse_args()
    rust, dosbox_binary = args.rust.resolve(strict=True), args.dosbox.resolve(strict=True)
    shim, game_dir = args.shim.resolve(strict=True), args.game_dir.resolve(strict=True)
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
        'doom_exe_sha256': hashlib.sha256((game_dir / 'DOOM.EXE').read_bytes()).hexdigest(),
        'doom_wad_sha256': hashlib.sha256((game_dir / 'DOOM.WAD').read_bytes()).hexdigest(),
        'rounds': args.rounds,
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
                row = batch(rust, game_dir, folder)
            elif path == 'rust-debug':
                row = debug(rust, game_dir, folder)
            else:
                row = dosbox(dosbox_binary, shim, game_dir, folder)
            row['round'] = round_no
            results['runs'].append(row)
            (root / 'results.json').write_text(json.dumps(results, indent=2) + '\n')
            print(json.dumps(row), flush=True)
    results['medians_ms'] = verified_doom_medians(results['runs'])
    results['unverified_paths'] = sorted({r['path'] for r in results['runs']
                                         if r.get('timedemo_verified') is not True})
    (root / 'results.json').write_text(json.dumps(results, indent=2) + '\n')
    print(json.dumps({'medians_ms': results['medians_ms'],
                      'unverified_paths': results['unverified_paths']}), flush=True)


if __name__ == '__main__':
    with children:
        main()
