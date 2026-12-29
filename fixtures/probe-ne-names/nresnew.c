/* A library with a DllEntryPoint, which Windows calls when it loads one
 * marked for Windows 4.0, and a type library in its resources. cut.py
 * makes the variants of it. Both entries write to NRESONE.TXT that they
 * ran, as the library's startup clears its variables. */
#include <windows.h>

static void put(LPCSTR text) {
    HFILE out = _lopen("C:\\PRB\\NRESONE.TXT", WRITE | OF_SHARE_DENY_NONE);
    if (out == HFILE_ERROR) return;
    _llseek(out, 0, 2);
    _lwrite(out, text, lstrlen(text));
    _lclose(out);
}

int PASCAL LibMain(HINSTANCE instance, WORD data, WORD heap, LPSTR line) {
    (void)instance, (void)data, (void)heap, (void)line;
    put("  LibMain\r\n");
    return 1;
}

BOOL FAR PASCAL __loadds DllEntryPoint(DWORD reason, HINSTANCE instance, WORD data, WORD heap,
                                       DWORD reserved, WORD reserved2) {
    (void)instance, (void)data, (void)heap, (void)reserved, (void)reserved2;
    put(reason == 1 ? "  DllEntryPoint, attach\r\n"
        : reason == 0 ? "  DllEntryPoint, detach\r\n" : "  DllEntryPoint, another reason\r\n");
    return TRUE;
}
