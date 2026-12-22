#!/usr/bin/env python3
"""Focused checks for benchmark completion and child ownership.

These use only the standard library and short-lived Python children. They
do not start an emulator, load a game, or require the fDisBull package.
"""
from __future__ import annotations

import json
import os
from pathlib import Path
import selectors
import signal
import subprocess
import sys
import time
import unittest

from bench_support import (ChildProcesses, require_doom_marker, require_gradient,
                           verified_doom_medians)


CHILD_COMMAND = [sys.executable, '-c', 'import time; time.sleep(20)']


def read_event(process, timeout=10, initial=b''):
    """Read one worker event without an unbounded pipe read."""
    data = bytearray(initial)
    if b'\n' in data:
        line, remainder = data.split(b'\n', 1)
        return json.loads(line), bytes(remainder)
    deadline = time.monotonic() + timeout
    with selectors.DefaultSelector() as selector:
        selector.register(process.stdout, selectors.EVENT_READ)
        while time.monotonic() < deadline:
            events = selector.select(max(0, deadline - time.monotonic()))
            quiet = os.environ.get('RUST_DOS_QUIET_FLAG')
            if quiet and Path(quiet).exists():
                raise RuntimeError('Quiet flag ended the child-process check')
            if not events:
                break
            chunk = os.read(process.stdout.fileno(), 4096)
            if not chunk:
                raise RuntimeError('Signal worker ended before its ready event')
            data.extend(chunk)
            if b'\n' in data:
                line, remainder = data.split(b'\n', 1)
                return json.loads(line), bytes(remainder)
    raise TimeoutError('Signal worker did not become ready')


def stop_worker(process):
    """Clean this test's process group, including failed-worker children."""
    try:
        os.killpg(process.pid, signal.SIGTERM)
    except ProcessLookupError:
        pass
    try:
        process.wait(timeout=12)
    except subprocess.TimeoutExpired:
        os.killpg(process.pid, signal.SIGKILL)
        process.wait(timeout=5)
    finally:
        # The worker may have exited before its child if the test caught a
        # regression. Its separate process group still identifies our child.
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        process.stdout.close()
        process.stderr.close()


def signal_worker(signum, during_start, during_exit=False):
    """Private subprocess mode for PID-directed cancellation checks."""
    created = []

    class InterruptedExit(ChildProcesses):
        def __exit__(self, *args):
            # A signal can arrive before the base cleanup body starts. Its
            # handler must reap registered children without relying on that
            # interrupted body being entered again.
            os.kill(os.getpid(), signum)
            return super().__exit__(*args)

    def launch(*args, **kwargs):
        child = subprocess.Popen(*args, **kwargs)
        created.append(child)
        if during_start:
            print(json.dumps({'event': 'ready', 'child_pid': child.pid}),
                  flush=True)
            # This is the boundary between creating the child and recording
            # it with its owner. Cancellation must not strand it here.
            os.kill(os.getpid(), signum)
        return child

    try:
        owner_type = InterruptedExit if during_exit else ChildProcesses
        with owner_type() as owner:
            child = owner.start(CHILD_COMMAND, popen=launch,
                                stdin=subprocess.DEVNULL,
                                stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL)
            if not during_start:
                print(json.dumps({'event': 'ready', 'child_pid': child.pid}),
                      flush=True)
            if not during_exit:
                child.wait(timeout=20)
                raise RuntimeError('Signal worker reached its own deadline')
    finally:
        for child in created:
            try:
                os.waitpid(child.pid, os.WNOHANG)
                reaped = False
            except ChildProcessError:
                reaped = True
            print(json.dumps({'event': 'finished', 'child_pid': child.pid,
                              'returncode': child.returncode,
                              'reaped': reaped}), flush=True)


def fake_driver():
    """A compiler-like driver that waits for its TERM-sensitive child."""
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
    command = [sys.executable, '-B', str(Path(__file__).resolve()), '--fake-leaf']
    leaf = subprocess.Popen(command, stdin=subprocess.DEVNULL,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        ready, _ = read_event(leaf, timeout=5)
        print(json.dumps(ready), flush=True)
        leaf.wait(timeout=15)
        print(json.dumps({'event': 'leaf-finished', 'leaf_pid': leaf.pid,
                          'returncode': leaf.returncode}), flush=True)
    finally:
        if leaf.poll() is None:
            leaf.kill()
        leaf.wait(timeout=5)
        leaf.stdout.close()
        leaf.stderr.close()


def driver_worker():
    """Cancel an owner whose compiler-like child has its own process group."""
    driver = None
    pending = b''
    try:
        with ChildProcesses() as owner:
            command = [sys.executable, '-B', str(Path(__file__).resolve()),
                       '--fake-driver']
            driver = owner.start(command, stdin=subprocess.DEVNULL,
                                 stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                 start_new_session=True)
            print(json.dumps({'event': 'driver-started',
                              'driver_pid': driver.pid}), flush=True)
            try:
                ready, pending = read_event(driver, timeout=5)
                print(json.dumps(ready), flush=True)
                driver.wait(timeout=15)
                raise RuntimeError('Driver worker reached its own deadline')
            finally:
                owner.stop(driver)
    finally:
        if driver is not None:
            returncode = driver.returncode
            try:
                os.waitpid(driver.pid, os.WNOHANG)
                reaped = False
            except ChildProcessError:
                reaped = True
            stdout, _ = driver.communicate(timeout=5)
            events = [json.loads(line) for line in (pending + stdout).splitlines()]
            print(json.dumps({'event': 'driver-finished', 'returncode': returncode,
                              'reaped': reaped, 'events': events}), flush=True)


class CompletionChecks(unittest.TestCase):
    def test_doom_marker_requires_the_expected_completed_work(self):
        for text in ('timed 1710 gametics',
                     'timed 1710 gametics in 200 realtics\n',
                     'output\ntimed\t1710\n gametics\n'):
            with self.subTest(text=text):
                self.assertEqual(require_doom_marker(text), 1710)

    def test_doom_marker_rejects_errors_and_different_counts(self):
        for text in ('', 'Error opening demo1', 'timed 1709 gametics',
                     'timed 17100 gametics', 'untimed 1710 gametics',
                     'timed 1710 gametics_extra', 'timed1710 gametics'):
            with self.subTest(text=text):
                with self.assertRaises(RuntimeError):
                    require_doom_marker(text)

    def test_doom_failure_does_not_include_guest_output(self):
        private_output = 'PRIVATE_DIAGNOSTIC_TEXT: timed 1709 gametics'
        with self.assertRaises(RuntimeError) as caught:
            require_doom_marker(private_output)
        self.assertNotIn('PRIVATE_DIAGNOSTIC_TEXT', str(caught.exception))

    def test_doom_summary_excludes_unverified_exit_samples(self):
        rows = [
            {'path': 'rust-batch', 'wall_ms': 1.111, 'timedemo_verified': True},
            {'path': 'rust-batch', 'wall_ms': 3.333, 'timedemo_verified': True},
            {'path': 'rust-batch', 'wall_ms': 0.001, 'timedemo_verified': False},
            {'path': 'rust-debug', 'wall_ms': 10.125, 'timedemo_verified': True},
            {'path': 'rust-debug', 'wall_ms': 20.25, 'timedemo_verified': True},
            {'path': 'rust-debug', 'wall_ms': 30.375, 'timedemo_verified': True},
            {'path': 'dosbox-agent', 'wall_ms': 0.001,
             'guest_exit_code': 1, 'timedemo_verified': False},
            {'path': 'dosbox-agent', 'wall_ms': 0.002, 'guest_exit_code': 1},
            {'path': 'dosbox-agent', 'wall_ms': 0.003,
             'guest_exit_code': 1, 'timedemo_verified': 1},
        ]
        self.assertEqual(verified_doom_medians(rows),
                         {'rust-batch': 2.222, 'rust-debug': 20.25})

    def test_gradient_accepts_all_authored_pixels(self):
        require_gradient(bytes(range(256)) * 250)

    def test_gradient_rejects_partial_and_different_images(self):
        complete = bytes(range(256)) * 250
        different = bytearray(complete)
        different[32000] ^= 1
        for pixels in (b'', complete[:-1], bytes(64000), bytes(different),
                       complete + b'\x00'):
            with self.subTest(length=len(pixels)):
                with self.assertRaises(RuntimeError):
                    require_gradient(pixels)


@unittest.skipUnless(os.name == 'posix' and hasattr(signal, 'SIGHUP'),
                     'The benchmark harness and its signals target macOS')
class ChildOwnershipChecks(unittest.TestCase):
    def test_exception_cleanup_waits_for_every_owned_child(self):
        class InjectedFailure(Exception):
            pass

        started = []
        try:
            with self.assertRaises(InjectedFailure):
                with ChildProcesses() as owner:
                    for _ in range(2):
                        started.append(owner.start(
                            CHILD_COMMAND, stdin=subprocess.DEVNULL,
                            stdout=subprocess.DEVNULL,
                            stderr=subprocess.DEVNULL))
                    raise InjectedFailure()
            for child in started:
                self.assertIsNotNone(child.returncode)
                with self.assertRaises(ChildProcessError):
                    os.waitpid(child.pid, os.WNOHANG)
                with self.assertRaises(ProcessLookupError):
                    os.kill(child.pid, 0)
        finally:
            for child in started:
                if child.poll() is None:
                    child.kill()
                child.wait(timeout=5)

    def check_signal(self, signum, during_start=False, during_exit=False):
        command = [sys.executable, '-B', str(Path(__file__).resolve()),
                   '--signal-worker', str(signum)]
        if during_start:
            command.append('--during-start')
        if during_exit:
            command.append('--during-exit')
        worker = subprocess.Popen(command, stdin=subprocess.DEVNULL,
                                  stdout=subprocess.PIPE,
                                  stderr=subprocess.PIPE,
                                  start_new_session=True)
        try:
            ready, pending = read_event(worker)
            self.assertEqual(ready['event'], 'ready')
            child_pid = ready['child_pid']
            if not during_start and not during_exit:
                worker.send_signal(signum)
            stdout, stderr = worker.communicate(timeout=12)
            self.assertEqual(worker.returncode, 128 + signum,
                             stderr.decode(errors='replace'))
            events = [json.loads(line) for line in (pending + stdout).splitlines()]
            self.assertEqual(len(events), 1, events)
            finished = events[0]
            self.assertEqual(finished['event'], 'finished')
            self.assertEqual(finished['child_pid'], child_pid)
            self.assertTrue(finished['reaped'], finished)
            self.assertIsNotNone(finished['returncode'], finished)
            with self.assertRaises(ProcessLookupError):
                os.kill(child_pid, 0)
        finally:
            stop_worker(worker)

    def test_term_cleans_children_before_exit(self):
        self.check_signal(signal.SIGTERM)

    def test_hup_cleans_children_before_exit(self):
        self.check_signal(signal.SIGHUP)

    def test_int_cleans_children_before_exit(self):
        self.check_signal(signal.SIGINT)

    def test_signal_between_spawn_and_registration_keeps_child_owned(self):
        self.check_signal(signal.SIGTERM, during_start=True)

    def test_signal_at_context_exit_reaps_children_before_exit(self):
        self.check_signal(signal.SIGTERM, during_exit=True)

    def test_term_cleans_a_driver_and_its_isolated_group(self):
        command = [sys.executable, '-B', str(Path(__file__).resolve()),
                   '--driver-worker']
        worker = subprocess.Popen(command, stdin=subprocess.DEVNULL,
                                  stdout=subprocess.PIPE,
                                  stderr=subprocess.PIPE,
                                  start_new_session=True)
        driver_pid = None
        try:
            started, pending = read_event(worker)
            self.assertEqual(started['event'], 'driver-started')
            driver_pid = started['driver_pid']
            ready, pending = read_event(worker, initial=pending)
            self.assertEqual(ready['event'], 'leaf-ready')
            leaf_pid = ready['leaf_pid']
            worker.send_signal(signal.SIGTERM)
            stdout, stderr = worker.communicate(timeout=12)
            self.assertEqual(worker.returncode, 128 + signal.SIGTERM,
                             stderr.decode(errors='replace'))
            events = [json.loads(line) for line in (pending + stdout).splitlines()]
            self.assertEqual(len(events), 1, events)
            finished = events[0]
            self.assertEqual(finished['event'], 'driver-finished')
            self.assertTrue(finished['reaped'], finished)
            self.assertEqual(finished['returncode'], 0, finished)
            self.assertEqual(finished['events'], [{
                'event': 'leaf-finished', 'leaf_pid': leaf_pid,
                'returncode': -signal.SIGTERM}])
            for pid in (driver_pid, leaf_pid):
                with self.assertRaises(ProcessLookupError):
                    os.kill(pid, 0)
        finally:
            try:
                if driver_pid is not None:
                    try:
                        os.killpg(driver_pid, signal.SIGTERM)
                    except ProcessLookupError:
                        pass
                stop_worker(worker)
            finally:
                if driver_pid is not None:
                    try:
                        os.killpg(driver_pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass


if __name__ == '__main__':
    if sys.argv[1:] == ['--fake-leaf']:
        signal.signal(signal.SIGTERM, signal.SIG_DFL)
        print(json.dumps({'event': 'leaf-ready', 'leaf_pid': os.getpid()}),
              flush=True)
        time.sleep(20)
    elif sys.argv[1:] == ['--fake-driver']:
        fake_driver()
    elif sys.argv[1:] == ['--driver-worker']:
        driver_worker()
    elif len(sys.argv) >= 3 and sys.argv[1] == '--signal-worker':
        signal_worker(int(sys.argv[2]), '--during-start' in sys.argv[3:],
                      '--during-exit' in sys.argv[3:])
    else:
        unittest.main()
