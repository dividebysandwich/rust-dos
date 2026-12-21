// Run only on a disposable test drive with CLIP.AVI from rgb555_avi().
typedef unsigned long U;
typedef void *P;
#define API __stdcall
__declspec(dllimport) P API LoadLibraryA(const char *);
__declspec(dllimport) P API GetProcAddress(P, const char *);
__declspec(dllimport) P API CreateFileA(const char *, U, U, P, U, U, P);
__declspec(dllimport) int API WriteFile(P, const void *, U, U *, P);
__declspec(dllimport) int API FlushFileBuffers(P);
__declspec(dllimport) int API CloseHandle(P);
__declspec(dllimport) void API ExitProcess(U);
typedef U (API *Open)(P *, const void *, U, const U *);
typedef U (API *Stream)(P *, const char *, U, U, U, const U *);
typedef U (API *Release)(P);
typedef void (API *Init)(void);

static P log_file;
static Release release;
static void write_text(const char *s) {
    U n = 0, written;
    while (s[n]) n++;
    WriteFile(log_file, s, n, &written, 0);
    FlushFileBuffers(log_file);
}
static void result(const char *label, U hr, P file) {
    char hex[9];
    for (int i = 7; i >= 0; --i, hr >>= 4)
        hex[i] = "0123456789ABCDEF"[hr & 15];
    hex[8] = 0;
    write_text(label);
    write_text(" ");
    write_text(hex);
    write_text(!file ? " null\r\n" : file == (P)1 ? " unchanged\r\n" : " object\r\n");
}
static const void *clip_name;
static void check(Open open, const char *label, const void *path, U mode, const U *clsid) {
    P file = (P)1;
    U hr = open(&file, path, mode, clsid);
    result(label, hr, file);
    if (!hr && file && file != (P)1) {
        if (path == clip_name && !clsid) {
            for (U share = 1; share <= 3; ++share) {
                P other = CreateFileA("C:\\CLIP.AVI", 0x80000000, share, 0, 3, 0, 0);
                write_text(share == 1 ? "share R " : share == 2 ? "share W " : "share RW ");
                if (other == (P)-1) write_text("denied\r\n");
                else {
                    write_text("allowed\r\n");
                    CloseHandle(other);
                }
            }
        }
        release(file);
    }
}
static void writer(void) {
    P other = CreateFileA("C:\\CLIP.AVI", 0x40000000, 3, 0, 3, 0, 0);
    if (other == (P)-1) write_text("writer denied\r\n");
    else {
        write_text("writer allowed\r\n");
        CloseHandle(other);
    }
}
void entry(void) {
    P dll = LoadLibraryA("AVIFIL32.DLL");
    Open a = (Open)GetProcAddress(dll, "AVIFileOpenA");
    Open w = (Open)GetProcAddress(dll, "AVIFileOpenW");
    release = (Release)GetProcAddress(dll, "AVIFileRelease");
    log_file = CreateFileA("C:\\AVIPROBE.TXT", 0x40000000, 1, 0, 2, 0, 0);
    if (!a || !release) ExitProcess(1);
    ((Init)GetProcAddress(dll, "AVIFileInit"))();
    if (w)
        write_text(GetProcAddress(dll, (const char *)18) == (P)w
                   ? "ordinal 18 = W\r\n" : "ordinal differs\r\n");
    else
        write_text("no W export\r\n");
    const U unknown[4] = {0x31925713, 0x730b484a, 0x9b07e859, 0xa526afef};
    const U standard[4] = {0x00020000, 0, 0xc0, 0x46000000};
    Release drop = (Release)GetProcAddress(dll, "AVIStreamRelease");
    for (int index = 0; index != 2; ++index) {
        const char *name = index ? "AVIStreamOpenFromFileA" : "AVIStreamOpenFromFile";
        Stream stream = (Stream)GetProcAddress(dll, name);
        if (!stream || !drop) continue;
        write_text(name);
        write_text("\r\n");
        P obj = (P)1;
        U hr = stream(&obj, "C:\\CLIP.AVI", 0x73646976, 0, 0, unknown);
        result("unknown", hr, obj);
        if (!hr && obj) drop(obj);
        obj = (P)1;
        hr = stream(&obj, "C:\\CLIP.AVI", 0x73646976, 0, 0x10, 0);
        result("exclusive", hr, obj);
        if (!hr && obj) {
            check(a, "second", "C:\\CLIP.AVI", 0x40, 0);
            drop(obj);
        }
    }
    for (int wide = 0; wide != (w ? 2 : 1); ++wide) {
        Open open = wide ? w : a;
        const void *clip = wide ? (P)L"C:\\CLIP.AVI" : (P)"C:\\CLIP.AVI";
        write_text(wide ? "W\r\n" : "A\r\n");
        clip_name = clip;
        check(open, "read", clip, 0, 0);
        check(open, "accent", wide ? (P)L"C:\\caf\x00e9.avi" : (P)"C:\\caf\xe9.avi", 0, 0);
        check(open, "missing", wide ? (P)L"C:\\ABSENT.AVI" : (P)"C:\\ABSENT.AVI", 0, 0);
        check(open, "bad", wide ? (P)L"C:\\BAD.AVI" : (P)"C:\\BAD.AVI", 0, 0);
        check(open, "write", clip, 1, 0);
        check(open, "readwrite", clip, 2, 0);
        check(open, "standard", clip, 0, standard);
        check(open, "unknown", clip, 0, unknown);
        const void *copy = wide ? (P)L"C:\\TESTW.AVI" : (P)"C:\\TESTA.AVI";
        check(open, "unknown create", copy, 0x1001, unknown);
        check(open, "reopen", copy, 0, 0);
        for (U mode = 0; mode <= 0x40; mode += 0x10) {
            P first = 0;
            U hr = open(&first, clip, mode, 0);
            result("first mode", mode, first);
            result("open", hr, first);
            if (!hr && first) {
                check(open, "second", clip, 0x40, 0);
                writer();
                release(first);
            }
        }
        const void *out = wide ? (P)L"C:\\OUTW.AVI" : (P)"C:\\OUTA.AVI";
        P created = 0;
        U create_hr = open(&created, out, 0x1011, 0);
        result("create", create_hr, created);
        if (!create_hr && created) {
            P other = CreateFileA(wide ? "C:\\OUTW.AVI" : "C:\\OUTA.AVI",
                                  0x80000000, 3, 0, 3, 0, 0);
            if (other == (P)-1) write_text("reader denied\r\n");
            else {
                write_text("reader allowed\r\n");
                CloseHandle(other);
            }
            release(created);
        }
    }
    ((Init)GetProcAddress(dll, "AVIFileExit"))();
    write_text("end\r\n");
    CloseHandle(log_file);
    ExitProcess(0);
}
