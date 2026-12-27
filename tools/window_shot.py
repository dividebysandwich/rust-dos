"""Find a process's windows, save a picture of one, or stop the process.

    python tools/window_shot.py PID list
    python tools/window_shot.py PID shot OUT.png
    python tools/window_shot.py PID stop [--grace SECONDS]

For probes that need a picture of what an emulator shows, such as
86Box's window while tools/guest_probe.py waits for a probe. Windows
hosts only.

Everything here goes by the process ID, so it touches only the windows
of that process, never another program's. `shot` saves the largest
visible window of the process with PrintWindow, which draws the window
into a bitmap: it works with the window behind others, and doesn't
activate it or take the keyboard's focus. 86Box's software renderer
(qt_software, which tools/run_86box.py sets) draws into such a bitmap;
an OpenGL or Vulkan one may give a black picture. `stop` posts WM_CLOSE
to the process's windows, waits --grace seconds, and ends the process
if it is still running.

Nothing here sends keys or clicks: no SendInput, and no activating or
raising a window. Design a probe that needs no input instead.
"""

import argparse
import struct
import sys
import time
import zlib

PW_RENDERFULLCONTENT = 2
WM_CLOSE = 0x0010
PROCESS_TERMINATE = 0x0001
SYNCHRONIZE = 0x00100000


def png(width, height, bgra):
    """A PNG file's bytes from rows of 32-bit BGRA pixels, top row first.
    The alpha byte is dropped."""
    stride = width * 4
    rows = bytearray()
    for y in range(height):
        row = bgra[y * stride : (y + 1) * stride]
        rgb = bytearray(width * 3)
        rgb[0::3] = row[2::4]
        rgb[1::3] = row[1::4]
        rgb[2::3] = row[0::4]
        rows += b"\0" + rgb

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(bytes(rows), 6)) + chunk(b"IEND", b""))


class Windows:
    """The calls into user32, gdi32 and kernel32, set up once."""

    def __init__(self):
        import ctypes
        from ctypes import wintypes as w

        self.ctypes, self.w = ctypes, w
        self.user = ctypes.WinDLL("user32", use_last_error=True)
        self.gdi = ctypes.WinDLL("gdi32")
        self.kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        u, g, k = self.user, self.gdi, self.kernel
        # Window rectangles in pixels, whatever the display's scale.
        u.SetProcessDPIAware()
        self.enum_proc = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
        u.EnumWindows.argtypes = [self.enum_proc, w.LPARAM]
        u.GetWindowThreadProcessId.argtypes = [w.HWND, ctypes.POINTER(w.DWORD)]
        u.IsWindowVisible.argtypes = [w.HWND]
        u.GetWindowRect.argtypes = [w.HWND, ctypes.POINTER(w.RECT)]
        u.GetClassNameW.argtypes = [w.HWND, w.LPWSTR, ctypes.c_int]
        u.GetWindowTextW.argtypes = [w.HWND, w.LPWSTR, ctypes.c_int]
        u.GetWindowDC.argtypes = [w.HWND]
        u.GetWindowDC.restype = w.HDC
        u.ReleaseDC.argtypes = [w.HWND, w.HDC]
        u.PrintWindow.argtypes = [w.HWND, w.HDC, w.UINT]
        u.PostMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
        g.CreateCompatibleDC.argtypes = [w.HDC]
        g.CreateCompatibleDC.restype = w.HDC
        g.CreateCompatibleBitmap.argtypes = [w.HDC, ctypes.c_int, ctypes.c_int]
        g.CreateCompatibleBitmap.restype = w.HBITMAP
        g.SelectObject.argtypes = [w.HDC, w.HGDIOBJ]
        g.SelectObject.restype = w.HGDIOBJ
        g.GetDIBits.argtypes = [w.HDC, w.HBITMAP, w.UINT, w.UINT, ctypes.c_void_p,
                                ctypes.c_void_p, w.UINT]
        g.DeleteDC.argtypes = [w.HDC]
        g.DeleteObject.argtypes = [w.HGDIOBJ]
        k.OpenProcess.argtypes = [w.DWORD, w.BOOL, w.DWORD]
        k.OpenProcess.restype = w.HANDLE
        k.TerminateProcess.argtypes = [w.HANDLE, w.UINT]
        k.WaitForSingleObject.argtypes = [w.HANDLE, w.DWORD]
        k.CloseHandle.argtypes = [w.HANDLE]

    def windows(self, pid):
        """The top-level windows of a process: (handle, class, title,
        visible, (left, top, right, bottom)) for each."""
        ctypes, w, u = self.ctypes, self.w, self.user
        out = []

        def each(hwnd, _):
            owner = w.DWORD()
            u.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
            if owner.value == pid:
                cls = ctypes.create_unicode_buffer(256)
                title = ctypes.create_unicode_buffer(256)
                u.GetClassNameW(hwnd, cls, 256)
                u.GetWindowTextW(hwnd, title, 256)
                r = w.RECT()
                u.GetWindowRect(hwnd, ctypes.byref(r))
                out.append((hwnd, cls.value, title.value, bool(u.IsWindowVisible(hwnd)),
                            (r.left, r.top, r.right, r.bottom)))
            return True

        u.EnumWindows(self.enum_proc(each), 0)
        return out

    def main_window(self, pid):
        """The largest visible window of a process, or None."""
        shown = [x for x in self.windows(pid) if x[3]]
        if not shown:
            return None
        return max(shown, key=lambda x: (x[4][2] - x[4][0]) * (x[4][3] - x[4][1]))[0]

    def shot(self, pid, path):
        """Save the process's main window as a PNG. Returns False if the
        process has no visible window, and raises OSError if Windows
        couldn't draw the window into the bitmap."""
        ctypes, w, u, g = self.ctypes, self.w, self.user, self.gdi
        hwnd = self.main_window(pid)
        if hwnd is None:
            return False
        r = w.RECT()
        u.GetWindowRect(hwnd, ctypes.byref(r))
        width, height = r.right - r.left, r.bottom - r.top
        wdc = u.GetWindowDC(hwnd)
        dc = g.CreateCompatibleDC(wdc)
        bitmap = g.CreateCompatibleBitmap(wdc, width, height)
        try:
            old = g.SelectObject(dc, bitmap)
            try:
                drawn = u.PrintWindow(hwnd, dc, PW_RENDERFULLCONTENT)
            finally:
                g.SelectObject(dc, old)
            # GetDIBits needs the bitmap out of every device context, so
            # it runs once the bitmap is deselected. BITMAPINFOHEADER: 32
            # bits a pixel, a negative height for the top row first.
            info = struct.pack("<IiiHHIIiiII", 40, width, -height, 1, 32, 0, 0, 0, 0, 0, 0)
            pixels = ctypes.create_string_buffer(width * height * 4)
            rows = g.GetDIBits(dc, bitmap, 0, height, pixels, info, 0) if drawn else 0
        finally:
            g.DeleteObject(bitmap)
            g.DeleteDC(dc)
            u.ReleaseDC(hwnd, wdc)
        if rows != height:
            raise OSError(f"window {hwnd:#x}: PrintWindow or GetDIBits failed")
        with open(path, "wb") as f:
            f.write(png(width, height, pixels.raw))
        return True

    def stop(self, pid, grace=5.0):
        """Post WM_CLOSE to the process's windows, then end it if it is
        still running after `grace` seconds. Returns False if there was
        no such process."""
        k = self.kernel
        handle = k.OpenProcess(PROCESS_TERMINATE | SYNCHRONIZE, False, pid)
        if not handle:
            return False
        try:
            for x in self.windows(pid):
                self.user.PostMessageW(x[0], WM_CLOSE, 0, 0)
            if k.WaitForSingleObject(handle, int(grace * 1000)) != 0:
                k.TerminateProcess(handle, 1)
                k.WaitForSingleObject(handle, 10000)
        finally:
            k.CloseHandle(handle)
        return True


def main():
    p = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    p.add_argument("pid", type=int)
    sub = p.add_subparsers(dest="command", required=True)
    sub.add_parser("list", help="list the process's top-level windows")
    shot = sub.add_parser("shot", help="save its largest visible window as a PNG")
    shot.add_argument("out")
    stop = sub.add_parser("stop", help="close its windows, then end it")
    stop.add_argument("--grace", type=float, default=5.0,
                      help="seconds to wait after WM_CLOSE [%(default)s]")
    a = p.parse_args()
    if sys.platform != "win32":
        sys.exit("window_shot.py runs on Windows only")
    win = Windows()
    if a.command == "list":
        for hwnd, cls, title, visible, rect in win.windows(a.pid):
            print(f"{hwnd:#x} {'shown' if visible else 'hidden':6} {rect} {cls!r} {title!r}")
    elif a.command == "shot":
        try:
            if not win.shot(a.pid, a.out):
                sys.exit(f"process {a.pid} has no visible window")
        except OSError as e:
            sys.exit(str(e))
    elif a.command == "stop":
        if not win.stop(a.pid, a.grace):
            sys.exit(f"no process {a.pid}")


if __name__ == "__main__":
    main()
