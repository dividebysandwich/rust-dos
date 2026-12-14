/* Observe the Win16 installable compression manager on Windows 98 SE.
 * Only our own callback and a fictional codec identifier are used.
 */
#include <windows.h>
#include <string.h>

typedef BOOL (FAR PASCAL *INSTALL)(DWORD, DWORD, LPARAM, LPSTR, UINT);
typedef BOOL (FAR PASCAL *REMOVE)(DWORD, DWORD, UINT);
typedef BOOL (FAR PASCAL *INFO)(DWORD, DWORD, LPVOID);
typedef UINT (FAR PASCAL *OPEN)(DWORD, DWORD, UINT);
typedef LONG (FAR PASCAL *CLOSE)(UINT);

#define VIDEO 0x63646976UL
#define TEST 0x7a787071UL
#define FUNCTION 1
#define DRIVER 2
static HFILE file;
static char buf[192];
static DWORD info[100];
static unsigned calls;
#define OTHER 0x74736574UL
static int reject;
typedef LONG (FAR PASCAL *SEND)(UINT, UINT, LPARAM, LPARAM);
static SEND send_codec;
static INSTALL install;
static REMOVE erase;
static INFO lookup;
static OPEN open_codec;
static CLOSE close_codec;

static void put(LPCSTR s) { _lwrite(file, s, lstrlen(s)); }

LONG CALLBACK _export sample(DWORD id, UINT driver, UINT msg,
                              LPARAM a, LPARAM b)
{
    ++calls;
    wsprintf(buf, "message=%u id=%lu driver=%u\r\n", msg, id, !!driver);
    put(buf);
    if (msg == 3 || msg == 0x5002) {
        DWORD FAR *p = (DWORD FAR *)(msg == 3 ? b : a);
        if (p) {
            wsprintf(buf, "size=%lu type=%08lX handler=%08lX flags=%08lX\r\n",
                     p[0], p[1], p[2], p[4]);
            put(buf);
        }
    }
    if (msg == 0x5002) {
        DWORD FAR *p = (DWORD FAR *)a;
        wsprintf(buf, "capacity=%lu\r\n", b);
        put(buf);
        p[1] = VIDEO;
        p[2] = TEST;
        p[5] = 123;
        return 296;
    }
    if (msg == 0x4001) return 42;
    if (msg == 3) return reject ? 0 : 7;
    return 1;
}

static void result(LPCSTR label, int value)
{
    wsprintf(buf, "%s=%d calls=%u\r\n", label, value, calls);
    put(buf);
}

static void check(DWORD kind, DWORD handler)
{
    UINT h;
    memset(info, 0, sizeof(info));
    info[0] = 296;
    result("info", lookup(kind, handler, info));
    wsprintf(buf, "type=%08lX handler=%08lX version=%08lX\r\n",
             info[1], info[2], info[5]);
    put(buf);
    h = open_codec(kind, handler, 2);
    result("open", !!h);
    if (h) {
        result("send", send_codec(h, 0x4001, 0, 0));
        result("close", close_codec(h));
    }
}

static void profile(void)
{
    char s[256];
    GetPrivateProfileString("drivers", "vidc.qpxz", "", s, 256, "system.ini");
    result("drivers", !lstrcmpi(s, "SAMPLE.DRV"));
    GetPrivateProfileString("drivers32", "vidc.qpxz", "", s, 256, "system.ini");
    result("drivers32", !lstrcmpi(s, "SAMPLE.DRV"));
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HINSTANCE lib = LoadLibrary("MSVIDEO.DLL");
    OFSTRUCT of;
    FARPROC f = MakeProcInstance((FARPROC)sample, inst);
    file = OpenFile("C:\\PRB\\PRB.TXT", &of, OF_CREATE | OF_WRITE);
    install = (INSTALL)GetProcAddress(lib, MAKEINTRESOURCE(201));
    erase = (REMOVE)GetProcAddress(lib, MAKEINTRESOURCE(202));
    lookup = (INFO)GetProcAddress(lib, MAKEINTRESOURCE(200));
    open_codec = (OPEN)GetProcAddress(lib, MAKEINTRESOURCE(203));
    close_codec = (CLOSE)GetProcAddress(lib, MAKEINTRESOURCE(204));
    send_codec = (SEND)GetProcAddress(lib, MAKEINTRESOURCE(205));
    if (send_codec && install && erase && lookup && open_codec && close_codec) {
        result("other type", install(OTHER, TEST, (LPARAM)f, NULL, FUNCTION));
        check(OTHER, TEST);
        result("remove other", erase(OTHER, TEST, 0));
        check(OTHER, TEST);
        result("remove absent", erase(VIDEO, TEST, 0));
        check(VIDEO, TEST);
        result("install", install(VIDEO, TEST, (LPARAM)f, "Sample", FUNCTION));
        check(VIDEO, TEST);
        result("by index", lookup(VIDEO, 0, info));
        result("first is ours", info[2] == TEST);
        result("duplicate", install(VIDEO, TEST, (LPARAM)f, NULL, FUNCTION));
        result("remove", erase(VIDEO, TEST, 0));
        check(VIDEO, TEST);
        result("remove again", erase(VIDEO, TEST, 0));
        result("install no name", install(VIDEO, TEST, (LPARAM)f, NULL, FUNCTION));
        reject = 1;
        check(VIDEO, TEST);
        reject = 0;
        result("remove uppercase", erase(0x43444956UL, 0x5a585051UL, 0));
        check(VIDEO, TEST);
        result("remove lowercase", erase(VIDEO, TEST, 0));
        result("null", install(VIDEO, TEST, 0, NULL, FUNCTION));
        result("remove null", erase(VIDEO, TEST, 0));
        result("invalid", install(VIDEO, TEST, (LPARAM)f, NULL, 0));
        result("remove invalid", erase(VIDEO, TEST, 0));
        result("driver", install(VIDEO, TEST, (LPARAM)(LPSTR)"SAMPLE.DRV",
                                 "Sample", DRIVER));
        profile();
        check(VIDEO, TEST);
        result("driver name", !lstrcmpi((LPSTR)info + 168, "SAMPLE.DRV"));
        result("remove driver", erase(VIDEO, TEST, 0));
        profile();
        check(VIDEO, TEST);
    } else put("missing export\r\n");
    put("done\r\n");
    _lclose(file);
    return 0;
}
