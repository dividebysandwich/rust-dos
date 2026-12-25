/* What MMSYSTEM's mciLoadCommandResource and mciFreeCommandResource return,
   and whom DriverCallback calls. README.md says how to run it. */
#include <windows.h>
#include <mmsystem.h>

/* mmddk.h's kinds of callback. */
#define DCB_NULL 0
#define DCB_WINDOW 1
#define DCB_TASK 2
#define DCB_FUNCTION 3
#define DCB_NOSWITCH 8

#define LOG "C:\\PRB\\MCITABLE.TXT"

typedef UINT(WINAPI *LOAD)(HINSTANCE, LPCSTR, UINT);
typedef BOOL(WINAPI *UNLOAD)(UINT);
typedef BOOL(WINAPI *CALLER)(DWORD, UINT, HANDLE, UINT, DWORD, DWORD, DWORD);

static char line[300], got[200];
static LOAD load;
static UNLOAD unload;
static CALLER callback;
static DWORD last = 0x55556666;
static UINT ax_, dx_;

static void put(LPCSTR text) {
    HFILE out = _lopen(LOG, OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, text, lstrlen(text));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
}

static UINT one(LPCSTR what, HINSTANCE from, LPCSTR name, UINT type) {
    UINT table = load(from, name, type);
    wsprintf(line, "load %s, type %u: %d", what, type, table);
    put(line);
    return table;
}

static void gone(UINT table) {
    wsprintf(line, "free %d: %d", table, unload(table));
    put(line);
}

static void heard(LPCSTR by, UINT device, UINT msg, DWORD a, DWORD b, DWORD c) {
    wsprintf(got + lstrlen(got), " [%s: %X %X %lX %lX %lX]", by, device, msg, a, b, c);
}

void FAR PASCAL __export Called(HANDLE device, UINT msg, DWORD user, DWORD p1, DWORD p2) {
    heard("function", (UINT)device, msg, user, p1, p2);
}

LONG FAR PASCAL __export Proc(HWND w, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_USER + 5) heard("window", wp, msg, lp, 0, 0);
    return DefWindowProc(w, msg, wp, lp);
}

/* The call with 7777h in AX and 8888h in DX, and what they are after it. */
static void raw(DWORD to, UINT flags) {
    static DWORD who;
    static UINT how;
    who = to;
    how = flags;
    _asm {
        push word ptr who+2
        push word ptr who
        push how
        push 1234h
        push 405h
        push 1111h
        push 2222h
        push 3333h
        push 4444h
        push word ptr last+2
        push word ptr last
        mov ax, 7777h
        mov dx, 8888h
        call dword ptr callback
        mov ax_, ax
        mov dx_, dx
    }
}

static void call(LPCSTR what, DWORD to, UINT flags) {
    MSG msg;
    got[0] = 0;
    raw(to, flags);
    wsprintf(line, "DriverCallback %s, flags %X, p2 %lX = AX %X DX %X, at once:%s", what, flags, last, ax_, dx_, (LPSTR)got);
    put(line);
    got[0] = 0;
    while (PeekMessage(&msg, 0, 0, 0, PM_REMOVE)) {
        if (msg.message == WM_USER + 5 && !msg.hwnd) heard("task", msg.wParam, msg.message, msg.lParam, 0, 0);
        DispatchMessage(&msg);
    }
    wsprintf(line, "  once messages are read:%s", (LPSTR)got);
    put(line);
}

int PASCAL WinMain(HINSTANCE me, HINSTANCE before, LPSTR args, int how) {
    HINSTANCE mm = LoadLibrary("MMSYSTEM.DLL");
    UINT a, b, c;
    WNDCLASS wc;
    HWND w;
    int i;

    _lclose(_lcreat(LOG, 0));
    load = (LOAD)GetProcAddress(mm, MAKEINTRESOURCE(705));
    unload = (UNLOAD)GetProcAddress(mm, MAKEINTRESOURCE(713));
    callback = (CALLER)GetProcAddress(mm, MAKEINTRESOURCE(31));
    if (load && unload) {
        a = one("PRBTAB", me, "PRBTAB", 0);
        b = one("PRBTAB again", me, "PRBTAB", 0);
        c = one("PRBTWO", me, "prbtwo", 0);
        one("a name that isn't there", me, "NOSUCH", 0);
        one("PRBTAB with a type", me, "PRBTAB", MCI_DEVTYPE_WAVEFORM_AUDIO);
        gone(b);
        gone(b);
        one("PRBTAB after that", me, "PRBTAB", 0);
        gone(a);
        gone(a);
        gone(c);
        one("PRBTWO after those", me, "PRBTWO", 0);
        gone(100);
        gone(0xFFFF);
    } else
        put("MMSYSTEM lacks 705 or 713");
    if (callback) {
        for (i = 0; i < (int)sizeof wc; i++) ((char *)&wc)[i] = 0;
        wc.lpfnWndProc = Proc;
        wc.hInstance = me;
        wc.lpszClassName = "prbtable";
        RegisterClass(&wc);
        w = CreateWindow("prbtable", "", WS_OVERLAPPED, 0, 0, 50, 50, 0, 0, me, 0);
        call("none", 0, DCB_NULL);
        call("none, with a window", (DWORD)(UINT)w, DCB_NULL);
        call("a function", (DWORD)MakeProcInstance((FARPROC)Called, me), DCB_FUNCTION);
        call("a function", (DWORD)MakeProcInstance((FARPROC)Called, me), DCB_FUNCTION | DCB_NOSWITCH);
        call("no function", 0, DCB_FUNCTION);
        call("a window", (DWORD)(UINT)w, DCB_WINDOW);
        call("no window", 0, DCB_WINDOW);
        call("a window that isn't there", 0x4321, DCB_WINDOW);
        call("the task", (DWORD)(UINT)GetCurrentTask(), DCB_TASK);
        call("no task", 0, DCB_TASK);
        call("flags 4", (DWORD)(UINT)w, 4);
        last = 0x55550000;
        call("a window", (DWORD)(UINT)w, DCB_WINDOW);
        call("a function", (DWORD)MakeProcInstance((FARPROC)Called, me), DCB_FUNCTION);
        call("none", 0, DCB_NULL);
        last = 0x00001234;
        call("no window", 0, DCB_WINDOW);
        DestroyWindow(w);
    } else
        put("MMSYSTEM lacks 31");
    if (load && unload) {
        for (i = 0; i < 6; i++) gone(i);
        one("PRBTAB without an instance", 0, "PRBTAB", 0);
    }
    put("done");
    return 0;
}
