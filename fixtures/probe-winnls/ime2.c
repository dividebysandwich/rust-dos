/* IME2.EXE: when the flag that WINNLSGetEnableStatus(NULL) reads is on,
 * each case in a thread of its own. Writes C:\PRB\IME2.TXT. */
#include <windows.h>
#include <stdio.h>

static BOOL(WINAPI *enable)(HWND, BOOL);
static BOOL(WINAPI *status)(HWND);
static HWND first;

static void say(const char *fmt, ...)
{
    static char line[300];
    va_list ap;
    FILE *f = fopen("C:\\PRB\\IME2.TXT", "ab");
    va_start(ap, fmt);
    vsprintf(line, fmt, ap);
    va_end(ap);
    fprintf(f, "%s\r\n", line);
    fclose(f);
}

/* 0: status(NULL), w: status(window), x: status(1234h), d: the desktop,
 * D/E: enable(the desktop, 0 or 1), f: status(the first thread's window), +/-: enable(NULL, 1 or 0),
 * W/w-: enable(window, 1), V: enable(window, 0), F: enable(first, 0),
 * p: pump messages, s: SetFocus(window), h: a hidden window from here,
 * v: a visible one, c: a child of it. */
static DWORD WINAPI run(void *arg)
{
    const char *p = arg;
    HWND w = 0;
    MSG m;
    char out[300];
    int n = 0;
    for (; *p; p++) {
        int r = -1;
        switch (*p) {
        case 'v':
        case 'h':
            w = CreateWindowA("STATIC", "ime", WS_OVERLAPPEDWINDOW | (*p == 'v' ? WS_VISIBLE : 0),
                              0, 0, 200, 100, 0, 0, GetModuleHandleA(0), 0);
            if (!first)
                first = w;
            break;
        case 'c':
            CreateWindowA("EDIT", "", WS_CHILD | WS_VISIBLE, 0, 0, 50, 20, w, 0,
                          GetModuleHandleA(0), 0);
            break;
        case 'p':
            while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
                DispatchMessageA(&m);
            break;
        case 's': SetFocus(w); break;
        case '0': r = status(0); break;
        case 'w': r = status(w); break;
        case 'x': r = status((HWND)0x1234); break;
        case 'd': r = status(GetDesktopWindow()); break;
        case 'f': r = status(first); break;
        case '+': r = enable(0, 1); break;
        case '-': r = enable(0, 0); break;
        case 'W': r = enable(w, 1); break;
        case 'V': r = enable(w, 0); break;
        case 'D': r = enable(GetDesktopWindow(), 0); break;
        case 'E': r = enable(GetDesktopWindow(), 1); break;
        case 'F': r = enable(first, 0); break;
        }
        n += r < 0 ? wsprintfA(out + n, "%c ", *p) : wsprintfA(out + n, "%c=%d ", *p, r);
    }
    say("%s", out);
    if (w && w != first)
        DestroyWindow(w);
    return 0;
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static const char *const cases[] = {
        "v000w0", "vp0w0", "vs0w0", "vps0w0", "v0x0w0", "v0d0w0", "v+0w0", "v-0w0", "V0", "vV0+0",
        "vW0", "h0w0", "hp0w0", "vc0w0", "x0", "d0", "w0", "+0", "vf0w0", "vF0fw", "f0", "vw0V0w",
        "-vw0", "-vpw0", "-vp0w", "+vpw0", "vpDw0", "vp-Dw", "vpEw", "vp-Ew0", "hV0+0", "hpV0+0w",
    };
    HMODULE user = GetModuleHandleA("USER32.DLL");
    DWORD id;
    int i;
    remove("C:\\PRB\\IME2.TXT");
    enable = (void *)GetProcAddress(user, "WINNLSEnableIME");
    status = (void *)GetProcAddress(user, "WINNLSGetEnableStatus");
    say("version %08lX ACP %u", GetVersion(), GetACP());
    run("v0w0");
    for (i = 0; i < (int)(sizeof cases / sizeof cases[0]); i++) {
        HANDLE t = CreateThread(0, 0, run, (void *)cases[i], 0, &id);
        while (MsgWaitForMultipleObjects(1, &t, FALSE, 10000, QS_ALLINPUT) == WAIT_OBJECT_0 + 1) {
            MSG m;
            while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
                DispatchMessageA(&m);
        }
        CloseHandle(t);
    }
    run("0w0");
    say("done");
    return 0;
}
