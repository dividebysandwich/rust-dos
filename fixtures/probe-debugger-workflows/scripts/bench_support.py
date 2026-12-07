"""Process ownership and completion checks shared by the benchmark scripts."""
from __future__ import annotations

import os
import re
import signal
import statistics
import subprocess


_POPEN = subprocess.Popen
_CANCEL_SIGNALS = (signal.SIGINT, signal.SIGTERM, signal.SIGHUP)


def stop_process(process, *, group=False):
    """Reap an owned child, escalating only if it ignores termination."""
    if group:
        try:
            os.killpg(process.pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            pass
        finally:
            # A compiler driver can end before its compiler or linker does.
            # Its dedicated group keeps those descendants inside this hold.
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            if process.poll() is None:
                process.kill()
            process.wait(timeout=5)
        return
    if process.poll() is not None:
        return
    process.terminate()
    try:
        process.wait(timeout=5)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait(timeout=5)


class ChildProcesses:
    """Keep children inside the caller's run-lock hold, including on signals."""

    def __init__(self):
        self.processes = []
        self.groups = set()
        self.handlers = {}
        self.changing_owner = False
        self.closing = False
        self.cancel_signal = None

    @property
    def cancelled(self):
        return self.cancel_signal is not None

    def __enter__(self):
        for signum in _CANCEL_SIGNALS:
            self.handlers[signum] = signal.signal(signum, self._cancel)
        return self

    def _cancel(self, signum, _frame):
        if self.cancel_signal is None:
            self.cancel_signal = signum
        if not self.changing_owner and not self.closing:
            self._raise_cancel()

    def _raise_cancel(self):
        # A second cancellation must not interrupt child cleanup. Defer the
        # first one while Popen returns, until its child has an owner.
        for signum in _CANCEL_SIGNALS:
            signal.signal(signum, signal.SIG_IGN)
        # Cancellation can arrive as __exit__ begins, before its cleanup
        # body runs. Reap registered children before raising from that frame.
        self.close()
        raise SystemExit(128 + self.cancel_signal)

    def start(self, *args, popen=_POPEN, **kwargs):
        self.changing_owner = True
        try:
            process = popen(*args, **kwargs)
            self.processes.append(process)
            if kwargs.get('start_new_session'):
                self.groups.add(process)
        finally:
            self.changing_owner = False
            if self.cancelled:
                self._raise_cancel()
        return process

    def stop(self, process):
        self.changing_owner = True
        try:
            if process not in self.processes:
                return
            stop_process(process, group=process in self.groups)
            self.groups.discard(process)
            self.processes.remove(process)
        finally:
            self.changing_owner = False
            if self.cancelled and not self.closing:
                self._raise_cancel()

    def close(self):
        errors = []
        was_closing = self.closing
        self.closing = True
        try:
            for process in reversed(self.processes[:]):
                try:
                    self.stop(process)
                except Exception as error:
                    errors.append(error)
        finally:
            self.closing = was_closing
        if errors:
            raise RuntimeError('An owned emulator could not be stopped') from errors[0]

    def __exit__(self, _exc_type, _exc, _traceback):
        self.closing = True
        try:
            for signum in self.handlers:
                signal.signal(signum, signal.SIG_IGN)
            self.close()
        finally:
            for signum, handler in self.handlers.items():
                signal.signal(signum, handler)
        if self.cancelled and _exc_type is None:
            raise SystemExit(128 + self.cancel_signal)


children = ChildProcesses()


def close_rust(process, connection, quit_request):
    """Try a bounded normal quit, or stop directly when cancelling."""
    try:
        if connection is not None and process.poll() is None and not children.cancelled:
            connection.timeout = 5
            if connection.sock is not None:
                connection.sock.settimeout(5)
            try:
                quit_request()
                process.wait(timeout=5)
            except Exception:
                pass
    finally:
        try:
            if connection is not None:
                connection.close()
        finally:
            stop_process(process)


def require_doom_marker(text):
    """An exit code alone cannot distinguish Doom's timedemo from an error."""
    if not re.search(r'\btimed\s+1710\s+gametics\b', text):
        raise RuntimeError('Doom did not report completing 1710 gametics')
    return 1710


def verified_doom_medians(rows):
    """Exclude exits without the positive completion marker from comparisons."""
    by_path = {}
    for row in rows:
        if row.get('timedemo_verified') is True:
            by_path.setdefault(row['path'], []).append(row['wall_ms'])
    return {path: round(statistics.median(values), 3)
            for path, values in by_path.items()}


def require_gradient(data):
    """Check all authored mode-13h pixels before timing screenshot requests."""
    if data != bytes(range(256)) * 250:
        raise RuntimeError('GFX gradient did not finish drawing')
