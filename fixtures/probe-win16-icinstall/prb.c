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
static int reject, fail_info, partial, refuse;
static int different, reject_second;
static DWORD instance = 7;
typedef UINT (FAR PASCAL *LOCATE)(DWORD, DWORD, LPVOID, LPVOID, UINT);
static LOCATE locate;
static UINT previous, last;
static HINSTANCE lib;
typedef LONG (FAR PASCAL *GETINFO)(UINT, LPVOID, DWORD);
typedef LONG (FAR __cdecl *MESSAGE)(UINT, UINT, UINT, ...);
typedef LONG (FAR __cdecl *DECOMPRESS)(UINT, DWORD, LPVOID, LPVOID,
                                       LPVOID, LPVOID, DWORD);
static GETINFO get_info;
static MESSAGE message;
static DECOMPRESS decompress;
typedef LONG (FAR PASCAL *SEND)(UINT, UINT, LPARAM, LPARAM);
static SEND send_codec;
static INSTALL install;
static REMOVE erase;
static INFO lookup;
static OPEN open_codec;
static CLOSE close_codec;

static void put(LPCSTR s)
{
    OFSTRUCT of;
    file = OpenFile("C:\\PRB\\PRB.TXT", &of, OF_WRITE);
    _llseek(file, 0, 2);
    _lwrite(file, s, lstrlen(s));
    _lclose(file);
}

static void answer(LPCSTR label, LONG value)
{
    wsprintf(buf, "%s=%08lX calls=%u\r\n", label, value, calls);
    put(buf);
}

static LONG dispatch(DWORD id, UINT driver, UINT msg,
                              LPARAM a, LPARAM b)
{

    ++calls;
    wsprintf(buf, "message=%u id=%lu driver=%u same=%u\r\n",
             msg, id, !!driver, driver == previous);
    previous = last = driver;
    put(buf);
    if (msg == 3 || msg == 0x5002) {
        DWORD FAR *p = (DWORD FAR *)(msg == 3 ? b : a);
        if (p && (msg == 3 || b >= 16)) {
            wsprintf(buf, "size=%lu type=%08lX handler=%08lX flags=%08lX\r\n",
                     p[0], p[1], p[2], p[msg == 3 ? 4 : 3]);
            put(buf);
        }
    }
    if (msg == 3) {
        DWORD FAR *p = (DWORD FAR *)b;
        wsprintf(buf, "first zero=%u version=%08lX zero fields=%u/%u/%u/%u\r\n",
                 !a, p[3], !p[5], !p[6], !p[7], !p[8]);
        put(buf);
        return reject ? 0 : instance;
    }
    if (msg == 4) {
        wsprintf(buf, "close args zero=%u/%u\r\n", !a, !b);
        put(buf);
        return 1;
    }
    if (msg == 0x5002) {
        DWORD FAR *p = (DWORD FAR *)a;
        wsprintf(buf, "capacity=%lu\r\n", b);
        put(buf);
        wsprintf(buf, "same buffer=%u\r\n", p == (DWORD FAR *)info);
        put(buf);
        if (p && b >= 296) {
            wsprintf(buf, "version zero=%u icm=%08lX\r\n", !p[4], p[5]);
            put(buf);
        }
        if (partial && b >= 296) {
            p[3] = 0x1234;
            p[4] = 0x5678;
            p[5] = 0x9876;
            ((LPSTR)p)[24] = 'Q';
            ((LPSTR)p)[25] = 0;
            return fail_info ? 0 : 296;
        }
        if (fail_info) return 0;
        if (!p || b < 296) return 0;
        p[1] = VIDEO;
        p[2] = TEST;
        p[5] = 123;
        return 296;
    }
    if (msg == 0x400d || msg == 0x4011) {
        DWORD FAR *p = (DWORD FAR *)a;
        wsprintf(buf, "bytes=%lu first=%08lX\r\n", b, p[0]);
        put(buf);
        if (msg == 0x400d) {
            wsprintf(buf, "last marker=%u\r\n", p[5] == 0x12348765UL);
            put(buf);
            wsprintf(buf, "pointers=%u/%u/%u/%u\r\n",
                     p[1] == (DWORD)(LPVOID)&info[0],
                     p[2] == (DWORD)(LPVOID)&info[1],
                     p[3] == (DWORD)(LPVOID)&info[2],
                     p[4] == (DWORD)(LPVOID)&info[3]);
            put(buf);
        }
        return 0x4567002bL;
    }
    if (msg == 0x4001) {
        wsprintf(buf, "send args=%08lX/%08lX\r\n", a, b);
        put(buf);
        return 0x2345002aL;
    }
    if (msg == 0x4002) {
        wsprintf(buf, "send pointer=%u second=%lu\r\n", (LPVOID)a == info, b);
        put(buf);
        return 0x12345678L;
    }
    if (msg == 0x400b) {
        wsprintf(buf, "query=%u/%u output=%u\r\n", (LPVOID)a == info, !b,
                 (LPVOID)b == &info[16]);
        put(buf);
        return refuse ? -1 : 0;
    }
    return 1;
}

LONG CALLBACK _export sample(DWORD id, UINT driver, UINT msg,
                              LPARAM a, LPARAM b)
{
    return dispatch(id, driver, msg, a, b);
}

LONG CALLBACK _export second(DWORD id, UINT driver, UINT msg,
                              LPARAM a, LPARAM b)
{
    LONG answer;
    put("second\r\n");
    answer = dispatch(id, driver, msg, a, b);
    if (msg == 3 && reject_second) {
        put("reject second open\r\n");
        return 0;
    }
    if (different && msg == 0x5002 && b >= 296)
        ((DWORD FAR *)a)[2] = different == 2 ? 0x5a585051UL : 0x746e7071UL;
    return answer;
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
    wsprintf(buf, "type=%08lX handler=%08lX icm=%08lX\r\n",
             info[1], info[2], info[5]);
    put(buf);
    h = open_codec(kind, handler, 2);
    result("open", !!h);
    if (h) {
        answer("send", send_codec(h, 0x4001, 0, 0));
        answer("close", close_codec(h));
    }
}

static void snapshot(void)
{
    LPSTR p = (LPSTR)info;
    wsprintf(buf, "size=%08lX type=%08lX handler=%08lX flags=%08lX\r\n",
             info[0], info[1], info[2], info[3]);
    put(buf);
    wsprintf(buf, "version=%08lX icm=%08lX edge=%u\r\n",
             info[4], info[5], info[74] == 0x5a5a5a5aUL);
    put(buf);
    wsprintf(buf, "empty=%u/%u/%u\r\n", !p[24], !p[40], !p[168]);
    put(buf);
    wsprintf(buf, "name=%u/%u desc=%u/%u file=%u/%u last=%u\r\n",
             p[24] == 'Q', p[25] == 90, !p[40], p[41] == 90,
             !p[168], p[169] == 90, p[295] == 90);
    put(buf);
}

static void probe_info(UINT h, DWORD n)
{
    memset(info, 0x5a, sizeof(info));
    if (h) answer("get", get_info(h, info, n));
    else result("lookup", lookup(VIDEO, TEST, info));
    snapshot();
}

static void more(void)
{
    UINT h, h2, d;
    previous = 0;
    instance = 0x12340007UL;
    h = open_codec(VIDEO, TEST, 2);
    d = last;
    result("driver equals handle", h == d);
    result("driver is module", d == (UINT)lib);
    instance = 0x34560008UL;
    h2 = open_codec(VIDEO, TEST, 1);
    result("different drivers", d != last);
    result("different handles", h != h2);
    if (h2) {
        answer("second send", send_codec(h2, 0x4001, 0x12346789L, 0x23124567L));
        answer("second close", close_codec(h2));
    }
    instance = 7;
    if (!h) return;
    answer("far send", send_codec(h, 0x4002, (LPARAM)(LPVOID)info, 55));
    probe_info(h, 296);
    probe_info(h, 16);
    probe_info(h, 0);
    fail_info = 1;
    probe_info(h, 296);
    fail_info = 0;
    partial = 1;
    probe_info(0, 0);
    probe_info(h, 296);
    fail_info = 1;
    probe_info(0, 0);
    probe_info(h, 296);
    partial = fail_info = 0;
    answer("message", message(h, 0x4011, 4, 0x12345678UL));
    answer("decompress", decompress(h, 42, &info[0], &info[1],
                                    &info[2], &info[3], 0x12348765UL));
    answer("close", close_codec(h));
}

static void identify(DWORD kind, DWORD key)
{
    wsprintf(buf, "identify=%08lX/%08lX\r\n", kind, key);
    put(buf);
    memset(info, 0x5a, sizeof(info));
    result("found", lookup(kind, key, info));
    result("ours", info[2] == TEST);
    result("another key", info[2] == 0x746e7071UL);
    result("upper key", info[2] == 0x5a585051UL);
}

static void priority(FARPROC f2, DWORD another)
{
    UINT h;
    put("two locate candidates\r\n");
    install(VIDEO, another, (LPARAM)f2, NULL, FUNCTION);
    different = 1;
    info[16] = 40;
    info[17] = info[18] = 16;
    info[19] = 0x00180001UL;
    info[4] = TEST;
    h = locate(VIDEO, another, info, &info[16], 2);
    result("preferred", !!h);
    if (h) close_codec(h);
    reject_second = 1;
    h = locate(VIDEO, another, info, &info[16], 2);
    result("open fallback", !!h);
    if (h) close_codec(h);
    reject_second = different = 0;
    erase(VIDEO, another, 0);
}

/* Record handler FourCCs only. Compare the final header and string
 * content without writing any installed driver's strings to the log.
 */
static void exhaustion(DWORD kind)
{
    DWORD old[74], index;
    memset(old, 0, sizeof(old));
    for (index = 0; index < 256; ++index) {
        memset(info, 0x5a, sizeof(info));
        if (!lookup(kind, index, info)) break;
        wsprintf(buf, "index=%lu handler=%08lX\r\n", index, info[2]);
        put(buf);
        memcpy(old, info, sizeof(old));
    }
    snapshot();
    if (index && index < 256) {
        result("same header", !memcmp(old, info, 24));
        result("same file", !_fmemcmp((LPSTR)info + 168, (LPSTR)old + 168,
                                     lstrlen((LPSTR)old + 168) + 1));
    }
}

static void cases(FARPROC f, FARPROC f2)
{
    UINT h, located;
    DWORD upper = 0x43444956UL, key = 0x5a585051UL;
    DWORD another = 0x746e7071UL, msvc = 0x4356534dUL;
    put("enumerate installed\r\n");
    exhaustion(VIDEO);
    put("two entries\r\n");
    result("first install", install(VIDEO, TEST, (LPARAM)f, NULL, FUNCTION));
    result("another", install(VIDEO, another, (LPARAM)f2, NULL, FUNCTION));
    identify(VIDEO, 0);
    identify(VIDEO, 1);
    identify(VIDEO, 2);
    different = 1;
    put("distinct handlers\r\n");
    identify(VIDEO, 0);
    identify(VIDEO, 1);
    identify(VIDEO, 2);
    different = 2;
    put("same handler different case\r\n");
    identify(VIDEO, 0);
    identify(VIDEO, 1);
    different = 0;
    identify(VIDEO, another);
    identify(VIDEO, 0x6E6E6E6EUL);
    identify(OTHER, 0);
    snapshot();
    h = open_codec(VIDEO, another, 2);
    result("second open", !!h);
    if (h) close_codec(h);
    identify(0, 0);
    identify(0, 1);
    identify(0, TEST);
    snapshot();
    identify(0, 250);
    snapshot();
    identify(VIDEO, 250);
    snapshot();
    identify(upper, key);
    h = open_codec(upper, key, 2);
    result("opened uppercase", !!h);
    result("replace mixed", install(upper, key, (LPARAM)f2, NULL, FUNCTION));
    identify(VIDEO, TEST);
    identify(VIDEO, 0);
    identify(VIDEO, 1);
    result("remove flags", erase(VIDEO, TEST, 1));
    identify(VIDEO, TEST);
    if (h) {
        answer("after remove", send_codec(h, 0x4001, 1, 2));
        answer("after remove close", close_codec(h));
    }
    erase(upper, key, 0);
    erase(VIDEO, another, 0);
    put("flags\r\n");
    install(VIDEO, TEST, (LPARAM)f, NULL, FUNCTION);
    result("zero", install(VIDEO, TEST, (LPARAM)f2, NULL, 0));
    identify(VIDEO, TEST);
    result("combined", install(VIDEO, TEST, (LPARAM)f2, NULL, 3));
    identify(VIDEO, TEST);
    h = open_codec(VIDEO, TEST, 2);
    result("combined open", !!h);
    if (h) close_codec(h);
    erase(VIDEO, TEST, 0);
    result("combined alone", install(VIDEO, TEST, (LPARAM)f2, NULL, 3));
    identify(VIDEO, TEST);
    h = open_codec(VIDEO, TEST, 2);
    result("alone open", !!h);
    if (h) close_codec(h);
    erase(VIDEO, TEST, 0);
    install(VIDEO, TEST, (LPARAM)f, NULL, FUNCTION);
    result("unknown", install(VIDEO, TEST, (LPARAM)f2, NULL, 0x8000));
    identify(VIDEO, TEST);
    result("extra", install(VIDEO, TEST, (LPARAM)f2, NULL, 0x8001));
    identify(VIDEO, TEST);
    erase(VIDEO, TEST, 0);
    put("built-in overlap\r\n");
    result("present", lookup(VIDEO, msvc, info));
    result("overlay", install(VIDEO, msvc, (LPARAM)f, NULL, FUNCTION));
    identify(VIDEO, msvc);
    identify(VIDEO, 0);
    identify(VIDEO, 1);
    h = open_codec(VIDEO, msvc, 2);
    result("overlap open", !!h);
    if (h) close_codec(h);
    erase(VIDEO, msvc, 0);
    result("restored", lookup(VIDEO, msvc, info));
    put("locate\r\n");
    install(VIDEO, TEST, (LPARAM)f, NULL, FUNCTION);
    memset(info, 0, sizeof(info));
    info[0] = 40;
    info[1] = info[2] = 16;
    info[3] = 0x00180001UL;
    info[4] = TEST;
    located = locate(VIDEO, TEST, info, NULL, 2);
    result("located", !!located);
    if (located) close_codec(located);
    located = locate(VIDEO, 0, info, NULL, 2);
    result("located default", !!located);
    if (located) close_codec(located);
    located = locate(VIDEO, TEST, info, NULL, 3);
    result("located fast", !!located);
    if (located) close_codec(located);
    priority(f2, another);
    refuse = 1;
    located = locate(VIDEO, TEST, info, NULL, 2);
    result("located refused", !!located);
    if (located) close_codec(located);
    refuse = 0;
    erase(VIDEO, TEST, 0);
}

static void shared(FARPROC f)
{
    UINT h, h2;
    put("child task\r\n");
    install(VIDEO, TEST, (LPARAM)f, NULL, FUNCTION);
    result("child started", WinExec("C:\\PRB\\PRB.EXE child", SW_HIDE) >= 32);
    Yield();
    h = open_codec(VIDEO, TEST, 2);
    result("held", !!h);
    instance = 8;
    h2 = open_codec(VIDEO, TEST, 2);
    result("held second", !!h2);
    instance = 7;
    FreeLibrary(lib);
    result("held loaded", !!GetModuleHandle("MSVIDEO"));
    lib = LoadLibrary("MSVIDEO.DLL");
    lookup = (INFO)GetProcAddress(lib, MAKEINTRESOURCE(200));
    erase = (REMOVE)GetProcAddress(lib, MAKEINTRESOURCE(202));
    install = (INSTALL)GetProcAddress(lib, MAKEINTRESOURCE(201));
    close_codec = (CLOSE)GetProcAddress(lib, MAKEINTRESOURCE(204));
    send_codec = (SEND)GetProcAddress(lib, MAKEINTRESOURCE(205));
    result("held found", lookup(VIDEO, TEST, info));
    if (h) {
        answer("held send", send_codec(h, 0x4001, 3, 4));
        answer("held close", close_codec(h));
    }
    erase(VIDEO, TEST, 0);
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

    OFSTRUCT of;
    FARPROC f = MakeProcInstance((FARPROC)sample, inst);
    FARPROC f2 = MakeProcInstance((FARPROC)second, inst);
    lib = LoadLibrary("MSVIDEO.DLL");
    if (!lstrcmpi(cmd, "child")) {
        lookup = (INFO)GetProcAddress(lib, MAKEINTRESOURCE(200));
        result("child found", lookup(VIDEO, TEST, info));
        FreeLibrary(lib);
        return 0;
    }
    file = OpenFile("C:\\PRB\\PRB.TXT", &of, OF_CREATE | OF_WRITE);
    _lclose(file);
    put("begin\r\n");
    install = (INSTALL)GetProcAddress(lib, MAKEINTRESOURCE(201));
    erase = (REMOVE)GetProcAddress(lib, MAKEINTRESOURCE(202));
    lookup = (INFO)GetProcAddress(lib, MAKEINTRESOURCE(200));
    open_codec = (OPEN)GetProcAddress(lib, MAKEINTRESOURCE(203));
    close_codec = (CLOSE)GetProcAddress(lib, MAKEINTRESOURCE(204));
    send_codec = (SEND)GetProcAddress(lib, MAKEINTRESOURCE(205));
    get_info = (GETINFO)GetProcAddress(lib, MAKEINTRESOURCE(212));
    locate = (LOCATE)GetProcAddress(lib, MAKEINTRESOURCE(213));
    message = (MESSAGE)GetProcAddress(lib, MAKEINTRESOURCE(207));
    decompress = (DECOMPRESS)GetProcAddress(lib, MAKEINTRESOURCE(230));
    if (send_codec && install && erase && lookup && open_codec && close_codec
        && locate && message && decompress && get_info) {
        if (OpenFile("C:\\PRB\\NULL.TAG", &of, OF_EXIST) != HFILE_ERROR) {
            result("null", install(VIDEO, TEST, 0, NULL, FUNCTION));
            identify(VIDEO, TEST);
            put("returned\r\n");
            return 0;
        }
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
        more();
        fail_info = 1;
        check(VIDEO, TEST);
        fail_info = 0;
        result("duplicate", install(VIDEO, TEST, (LPARAM)f2, NULL, FUNCTION));
        check(VIDEO, TEST);
        result("remove", erase(VIDEO, TEST, 0));
        check(VIDEO, TEST);
        memset(info, 0x5a, sizeof(info));
        result("absent", lookup(VIDEO, TEST, info));
        wsprintf(buf, "size=%08lX type=%08lX handler=%08lX flags=%08lX\r\n",
                 info[0], info[1], info[2], info[3]);
        put(buf);
        wsprintf(buf, "version=%08lX icm=%08lX name=%u desc=%u file=%u end=%u\r\n",
                 info[4], info[5], !((LPSTR)info)[24], !((LPSTR)info)[40],
                 !((LPSTR)info)[168], info[74] == 0x5a5a5a5aUL);
        put(buf);
        snapshot();
        cases(f, f2);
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
        shared(f);
        result("before unload", install(VIDEO, TEST, (LPARAM)f, NULL, FUNCTION));
        FreeLibrary(lib);
        result("stays loaded", !!GetModuleHandle("MSVIDEO"));
        lib = LoadLibrary("MSVIDEO.DLL");
        lookup = (INFO)GetProcAddress(lib, MAKEINTRESOURCE(200));
        erase = (REMOVE)GetProcAddress(lib, MAKEINTRESOURCE(202));
        result("after reload", lookup(VIDEO, TEST, info));
        result("remove after reload", erase(VIDEO, TEST, 0));
    } else put("missing export\r\n");
    put("done\r\n");
    return 0;
}
