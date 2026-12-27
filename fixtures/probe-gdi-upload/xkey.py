"""xkey.py NAME KEY: focuses the X window whose name has NAME and presses
KEY (an X keysym name, such as Escape) in it with XTest, on the display
DISPLAY names. run_board.py's BOOT_ESC uses it."""
import ctypes
import sys
import time

X = ctypes.cdll.LoadLibrary("libX11.so.6")
T = ctypes.cdll.LoadLibrary("libXtst.so.6")
X.XOpenDisplay.restype = ctypes.c_void_p
X.XDefaultRootWindow.restype = ctypes.c_ulong
X.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
X.XQueryTree.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(ctypes.c_ulong),
                         ctypes.POINTER(ctypes.c_ulong),
                         ctypes.POINTER(ctypes.POINTER(ctypes.c_ulong)),
                         ctypes.POINTER(ctypes.c_uint)]
X.XFetchName.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(ctypes.c_char_p)]
X.XKeysymToKeycode.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
X.XKeysymToKeycode.restype = ctypes.c_ubyte
X.XStringToKeysym.argtypes = [ctypes.c_char_p]
X.XStringToKeysym.restype = ctypes.c_ulong
X.XSetInputFocus.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_ulong]
X.XRaiseWindow.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
X.XFlush.argtypes = [ctypes.c_void_p]
T.XTestFakeKeyEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]


def find(display, window, part):
    root, parent = ctypes.c_ulong(), ctypes.c_ulong()
    children, count = ctypes.POINTER(ctypes.c_ulong)(), ctypes.c_uint()
    X.XQueryTree(display, window, ctypes.byref(root), ctypes.byref(parent),
                 ctypes.byref(children), ctypes.byref(count))
    for i in range(count.value):
        name = ctypes.c_char_p()
        X.XFetchName(display, children[i], ctypes.byref(name))
        if name.value and part in name.value.decode("utf8", "replace"):
            return children[i]
        found = find(display, children[i], part)
        if found:
            return found
    return 0


part, key = sys.argv[1], sys.argv[2]
display = X.XOpenDisplay(None)
window = find(display, X.XDefaultRootWindow(display), part)
if window:
    X.XRaiseWindow(display, window)
    X.XSetInputFocus(display, window, 1, 0)
    X.XFlush(display)
    time.sleep(0.3)
    code = X.XKeysymToKeycode(display, X.XStringToKeysym(key.encode()))
    for down in (1, 0):
        T.XTestFakeKeyEvent(display, code, down, 0)
        X.XFlush(display)
        time.sleep(0.08)
