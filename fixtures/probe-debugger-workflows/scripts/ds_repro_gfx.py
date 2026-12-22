#!/usr/bin/env python3
"""Re-run DS paused GFX.COM screenshot timing with verified headless CoreAudio."""
from __future__ import annotations

import argparse
import base64
import hashlib
import http.client
import io
import json
import os
from pathlib import Path
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

import fdisbull.dosbox_rpc as dr
from fdisbull.screenshot_codecs import decode_screenshot
from PIL import Image

from bench_support import children, close_rust, require_gradient


def drive_at(folder, fixture):
    folder.mkdir()
    drive = folder / 'drive'
    drive.mkdir()
    shutil.copy2(fixture, drive / 'GFX.COM')
    return drive


def rust(binary, fixture, folder, count):
    drive = drive_at(folder, fixture)
    log = folder / 'stdout.log'
    launch_started = time.perf_counter_ns()
    command = [str(binary), '--no-config', '--hidden', '--mute', '--exit-with-parent',
               '--audio-output', 'null', '--debug-server', '127.0.0.1:0',
               '--core', 'normal', '--cycles', '10000', '--fps-cap', 'off',
               '-d', str(drive), '--log', str(folder / 'emulator.log')]
    env = {k: v for k, v in os.environ.items() if not k.startswith('SDL_')}
    env['SDL_VIDEO_DRIVER'] = 'dummy'
    with log.open('wb') as stream:
        proc = children.start(command, cwd=folder, env=env,
                                stdin=subprocess.DEVNULL, stdout=stream,
                                stderr=subprocess.STDOUT)
    conn = None
    try:
        deadline = time.monotonic() + 30
        while time.monotonic() < deadline:
            if proc.poll() is not None:
                raise RuntimeError('rust-dos exited during startup')
            match = re.search(r'http://127\.0\.0\.1:(\d+)',
                              log.read_text(errors='replace'))
            if match:
                conn = http.client.HTTPConnection('127.0.0.1',
                                                  int(match.group(1)), timeout=30)
                break
            time.sleep(.02)
        if conn is None:
            raise TimeoutError('rust debug startup')
        service_ready_ms = (time.perf_counter_ns() - launch_started) / 1e6

        def call(method, path, payload=None, raw=False):
            body = None if payload is None else json.dumps(payload).encode()
            conn.request(method, path, body, {'Content-Type': 'application/json'})
            response = conn.getresponse()
            data = response.read()
            if not 200 <= response.status < 300:
                raise RuntimeError(f'{path}: HTTP {response.status}: {data[:150]!r}')
            return data if raw else json.loads(data)

        entry = call('POST', '/api/control/run', {
            'command': 'GFX.COM', 'queue': True, 'stop_at_entry': True,
            'timeout_ms': 30000})
        assert entry['reason'] == 'program_start', entry
        entry_ready_ms = (time.perf_counter_ns() - launch_started) / 1e6
        call('POST', '/api/control/resume', {})
        time.sleep(.5)
        call('POST', '/api/control/pause', {})
        assert call('GET', '/api/status')['paused']
        pixels = call('GET', '/api/memory?addr=phys:A0000&len=64000&format=raw', raw=True)
        require_gradient(pixels)
        warm = call('GET', '/api/screenshot', raw=True)
        assert warm[:8] == b'\x89PNG\r\n\x1a\n'
        warm_image = Image.open(io.BytesIO(warm))
        assert warm_image.size == (640, 400) and warm_image.mode == 'RGBA'
        warm_hash = hashlib.sha256(warm).hexdigest()
        shots = []
        for _ in range(count):
            start = time.perf_counter_ns()
            png = call('GET', '/api/screenshot', raw=True)
            elapsed = (time.perf_counter_ns() - start) / 1e6
            assert png[:8] == b'\x89PNG\r\n\x1a\n'
            image = Image.open(io.BytesIO(png))
            digest = hashlib.sha256(png).hexdigest()
            assert image.size == (640, 400) and image.mode == 'RGBA'
            assert digest == warm_hash, 'rust-dos GFX frame changed'
            shots.append({'wall_ms': round(elapsed, 6), 'bytes': len(png),
                          'width': int.from_bytes(png[16:20], 'big'),
                          'height': int.from_bytes(png[20:24], 'big'),
                          'png_mode': image.mode, 'sha256': digest})
        return {'path': 'rust-debug', 'shots': shots, 'audio_driver': 'null',
                'gradient_verified': True,
                'service_ready_ms': round(service_ready_ms, 3),
                'entry_ready_ms': round(entry_ready_ms, 3)}
    finally:
        close_rust(proc, conn, lambda: call('POST', '/api/control/quit', {}))


def dosbox(binary, shim, fixture, folder, count):
    drive = drive_at(folder, fixture)
    launch_started = time.perf_counter_ns()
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
    agent_ready_ms = (time.perf_counter_ns() - launch_started) / 1e6
    try:
        start = rpc.call('session.start', {
            'target': {'command': 'GFX.COM', 'arguments': []},
            'mounts': [{'drive': 'C', 'host_path': str(drive)}],
            'break_at': 'entry'}, timeout_ms=30000)
        sid = start['session_id']
        entry_ready_ms = (time.perf_counter_ns() - launch_started) / 1e6
        log = Path(rpc.temporary.name) / 'emulator.log'
        if 'Video dummy, Audio coreaudio' not in log.read_text(errors='replace'):
            raise RuntimeError('DOSBox-X did not select headless CoreAudio')
        rpc.call('execution.continue', {'session_id': sid})
        time.sleep(.5)
        pause = rpc.call('execution.pause', {'session_id': sid})
        stopped = rpc.call('execution.wait', {
            'session_id': sid, 'operation_id': pause['operation_id'],
            'timeout_ms': 5000}, timeout_ms=6000)
        assert stopped['state'] == 'stopped' and stopped['stop_reason']['kind'] == 'pause', stopped
        pixels = rpc.call('memory.read', {
            'session_id': sid,
            'address': {'space': 'segmented', 'segment': '0xA000', 'offset': '0x00000000'},
            'length': 64000})
        require_gradient(base64.b64decode(pixels['data_base64'], validate=True))

        def shot():
            return rpc.call('video.screenshot', {'session_id': sid})

        warm_png, warm_metadata = decode_screenshot(shot())
        warm_image = Image.open(io.BytesIO(warm_png))
        assert (warm_metadata['width'], warm_metadata['height']) == (320, 200)
        assert warm_image.size == (320, 200) and warm_image.mode == 'RGBA'
        warm_hash = hashlib.sha256(warm_png).hexdigest()
        shots = []
        for _ in range(count):
            start = time.perf_counter_ns()
            reply = shot()
            elapsed = (time.perf_counter_ns() - start) / 1e6
            wire_field = 'data_base64' if reply.get('format') == 'rgba-zstd' else 'png_base64'
            wire = base64.b64decode(reply[wire_field], validate=True)
            png, metadata = decode_screenshot(reply)
            image = Image.open(io.BytesIO(png))
            digest = hashlib.sha256(png).hexdigest()
            assert (metadata['width'], metadata['height']) == (320, 200)
            assert image.size == (320, 200) and image.mode == 'RGBA'
            assert digest == warm_hash, 'DOSBox-X GFX frame changed'
            shots.append({'wall_ms': round(elapsed, 6), 'bytes': len(png),
                          'width': metadata['width'], 'height': metadata['height'],
                          'format': metadata['format'],
                          'wire_format': reply.get('format'),
                          'wire_bytes': len(wire),
                          'png_mode': image.mode, 'sha256': digest})
        return {'path': 'dosbox-agent', 'shots': shots,
                'gradient_verified': True,
                'audio_driver': 'coreaudio', 'video_driver': 'dummy',
                'agent_ready_ms': round(agent_ready_ms, 3),
                'entry_ready_ms': round(entry_ready_ms, 3)}
    finally:
        log = Path(rpc.temporary.name) / 'emulator.log'
        if log.exists():
            shutil.copy2(log, folder / 'emulator.log')
        rpc.close()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--rust', type=Path, required=True)
    parser.add_argument('--dosbox', type=Path, required=True)
    parser.add_argument('--shim', type=Path, required=True)
    parser.add_argument('--fixture', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--rounds', type=int, default=3)
    parser.add_argument('--shots', type=int, default=5)
    args = parser.parse_args()
    rust_binary, dosbox_binary = args.rust.resolve(strict=True), args.dosbox.resolve(strict=True)
    shim, fixture = args.shim.resolve(strict=True), args.fixture.resolve(strict=True)
    root = args.out.resolve()
    root.mkdir(parents=True, exist_ok=False)
    temp = root / 'temp'
    temp.mkdir()
    os.environ['TMPDIR'] = str(temp)
    tempfile.tempdir = str(temp)
    results = {'metadata': {
        'rust_sha256': hashlib.sha256(rust_binary.read_bytes()).hexdigest(),
        'dosbox_sha256': hashlib.sha256(dosbox_binary.read_bytes()).hexdigest(),
        'shim_sha256': hashlib.sha256(shim.read_bytes()).hexdigest(),
        'fixture_sha256': hashlib.sha256(fixture.read_bytes()).hexdigest(),
        'rounds': args.rounds, 'shots_per_round': args.shots,
        'method': 'paused GFX.COM, one warm screenshot; timed RPC excludes decode'},
        'runs': []}
    for round_no in range(1, args.rounds + 1):
        order = ['rust-debug', 'dosbox-agent']
        if round_no % 2 == 0:
            order.reverse()
        for path in order:
            folder = root / f'{round_no}-{path}'
            if path == 'rust-debug':
                row = rust(rust_binary, fixture, folder, args.shots)
            else:
                row = dosbox(dosbox_binary, shim, fixture, folder, args.shots)
            row['round'] = round_no
            results['runs'].append(row)
            (root / 'results.json').write_text(json.dumps(results, indent=2) + '\n')
            print(json.dumps({'path': path, 'round': round_no,
                              'median_ms': round(statistics.median(
                                  shot['wall_ms'] for shot in row['shots']), 3)}), flush=True)
    results['medians_ms'] = {path: round(statistics.median(
        shot['wall_ms'] for row in results['runs'] if row['path'] == path
        for shot in row['shots']), 3) for path in ('rust-debug', 'dosbox-agent')}
    (root / 'results.json').write_text(json.dumps(results, indent=2) + '\n')
    print(json.dumps({'medians_ms': results['medians_ms']}), flush=True)


if __name__ == '__main__':
    with children:
        main()
