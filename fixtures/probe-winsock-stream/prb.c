#include <windows.h>
#include <winsock.h>

static HANDLE file;

static void output(const char *label, int value) {
    char text[96];
    DWORD count;
    int n = wsprintfA(text, "%s %d\r\n", label, value);
    WriteFile(file, text, n, &count, NULL);
}

static void check_type(SOCKET s) {
    int t = -1;
    int size = sizeof(t);
    output("getsockopt", getsockopt(s, SOL_SOCKET, SO_TYPE, (char *)&t, &size));
    output("type", t);
    output("length", size);
}

static void idle_option(SOCKET s, int name, int size) {
    int value = -1;
    int result = getsockopt(s, SOL_SOCKET, name, (char *)&value, &size);
    output("query error", result ? WSAGetLastError() : 0);
    output("value", value);
    output("length", size);
}

static void idle(SOCKET s) {
    int enable = 1;
    u_long count = 42, mode = 1;
    int result;
    idle_option(s, SO_TYPE, 2);
    idle_option(s, SO_ERROR, sizeof(int));
    idle_option(s, SO_KEEPALIVE, sizeof(int));
    result = setsockopt(s, SOL_SOCKET, SO_KEEPALIVE,
                        (const char *)&enable, sizeof(enable));
    output("enable keepalive error", result ? WSAGetLastError() : 0);
    idle_option(s, SO_KEEPALIVE, sizeof(int));
    enable = 0;
    result = setsockopt(s, SOL_SOCKET, SO_KEEPALIVE,
                        (const char *)&enable, sizeof(enable));
    output("disable keepalive error", result ? WSAGetLastError() : 0);
    idle_option(s, SO_KEEPALIVE, sizeof(int));
    result = ioctlsocket(s, FIONREAD, &count);
    output("readable error", result ? WSAGetLastError() : 0);
    output("readable bytes", count);
    output("nonblocking", ioctlsocket(s, FIONBIO, &mode));
}

static void registration(SOCKET s) {
    HWND w = CreateWindowA("STATIC", "test", WS_POPUP, 0, 0, 80, 60,
                           NULL, NULL, GetModuleHandleA(NULL), NULL);
    MSG msg;
    u_long mode = 0;
    int opt = 0;
    int result;
    output("window", w != NULL);
    /* Same option tuple as Space Empires IV Gold on startup. */
    result = setsockopt(s, 0xff7f, 0x80, (const char *)&opt, sizeof(opt));
    output("option error", result ? WSAGetLastError() : 0);
    output("async", WSAAsyncSelect(s, w, WM_USER + 101, 0x3f));
    result = ioctlsocket(s, FIONBIO, &mode);
    output("blocking when selected", result ? WSAGetLastError() : 0);
    Sleep(80);
    output("message", PeekMessageA(&msg, w, WM_USER + 101, WM_USER + 101,
                                   PM_REMOVE) != 0);
    output("cancel", WSAAsyncSelect(s, w, 0, 0));
    output("restore blocking", ioctlsocket(s, FIONBIO, &mode));
    DestroyWindow(w);
}

void start(void) {
    WSADATA data;
    SOCKET a, b;
    file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL,
                       CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    output("startup", WSAStartup(0x101, &data));
    output("second startup", WSAStartup(0x101, &data));
    a = socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
    output("explicit", a != INVALID_SOCKET);
    b = socket(AF_INET, SOCK_STREAM, 0);
    output("default", b != INVALID_SOCKET);
    if (a != INVALID_SOCKET && b != INVALID_SOCKET) {
        output("distinct", a != b);
        output("explicit fits", a > 0 && a < 65535);
        output("default fits", b > 0 && b < 65535);
        check_type(a);
        idle(a);
        registration(a);
        output("close first", closesocket(a));
        output("nonfinal cleanup", WSACleanup());
        check_type(b);
        output("close second", closesocket(b));
    }
    output("final cleanup", WSACleanup());
    output("done", 1);
    CloseHandle(file);
    ExitProcess(0);
}
