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
__declspec(dllimport) int API CopyFileA(const char *, const char *, int);
__declspec(dllimport) U API GetFileSize(P, U *);
__declspec(dllimport) int API ReadFile(P, void *, U, U *, P);
__declspec(dllimport) U API GetModuleFileNameA(P, char *, U);
__declspec(dllimport) char *API GetCommandLineA(void);
__declspec(dllimport) int API CreateProcessA(const char *, char *, P, P, int, U, P,
                                             const char *, P, P);
__declspec(dllimport) U API WaitForSingleObject(P, U);
__declspec(dllimport) int API GetExitCodeProcess(P, U *);
typedef U (API *Open)(P *, const void *, U, const U *);
typedef U (API *Info)(P, void *, U);
typedef U (API *GetStream)(P, P *, U, U);
typedef U (API *CreateStream)(P, P *, void *);
typedef U (API *StreamWrite)(P, U, U, const void *, U, U, U *, U *);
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
static void value(const char *label, U v) {
    char hex[9];
    for (int i = 7; i >= 0; --i, v >>= 4)
        hex[i] = "0123456789ABCDEF"[v & 15];
    hex[8] = 0;
    write_text(label);
    write_text(" ");
    write_text(hex);
    write_text("\r\n");
}
// The size of a file and an FNV-1a hash of its bytes, or "absent".
static void file_state(const char *label, const char *path) {
    P f = CreateFileA(path, 0x80000000, 3, 0, 3, 0, 0);
    if (f == (P)-1) {
        write_text(label);
        write_text(" absent\r\n");
        return;
    }
    U size = GetFileSize(f, 0), hash = 2166136261u, got;
    unsigned char buf[256];
    while (ReadFile(f, buf, sizeof buf, &got, 0) && got)
        for (U i = 0; i < got; ++i) hash = (hash ^ buf[i]) * 16777619u;
    CloseHandle(f);
    write_text(label);
    write_text(" size");
    value("", size);
    write_text(label);
    write_text(" fnv");
    value("", hash);
}
static void access_checks(const char *path) {
    P other = CreateFileA(path, 0x80000000, 3, 0, 3, 0, 0);
    write_text(other == (P)-1 ? "reader denied\r\n" : "reader allowed\r\n");
    if (other != (P)-1) CloseHandle(other);
    other = CreateFileA(path, 0x40000000, 3, 0, 3, 0, 0);
    write_text(other == (P)-1 ? "writer denied\r\n" : "writer allowed\r\n");
    if (other != (P)-1) CloseHandle(other);
}
static char self_path[260];
static U startup[17];
static P process_info[4];
// Run this program again as "child MODE", which opens CLIP.AVI with
// AVIFileOpenA in MODE and exits with the HRESULT.
static U child(U mode) {
    char line[300];
    U n = 0;
    line[n++] = '"';
    for (U i = 0; self_path[i]; ++i) line[n++] = self_path[i];
    const char *tail = "\" child ";
    for (U i = 0; tail[i]; ++i) line[n++] = tail[i];
    line[n++] = "0123456789ABCDEF"[(mode >> 4) & 15];
    line[n++] = "0123456789ABCDEF"[mode & 15];
    line[n] = 0;
    startup[0] = sizeof startup;
    if (!CreateProcessA(0, line, 0, 0, 0, 0, 0, 0, startup, process_info))
        return 0xFFFFFFFF;
    U code = 0xFFFFFFFE;
    WaitForSingleObject(process_info[0], 0xFFFFFFFF);
    GetExitCodeProcess(process_info[0], &code);
    CloseHandle(process_info[0]);
    CloseHandle(process_info[1]);
    return code;
}
static U hex_digit(char c) {
    return c >= 'A' ? (U)(c - 'A' + 10) : (U)(c - '0');
}
void entry(void) {
    P dll = LoadLibraryA("AVIFIL32.DLL");
    Open a = (Open)GetProcAddress(dll, "AVIFileOpenA");
    Open w = (Open)GetProcAddress(dll, "AVIFileOpenW");
    release = (Release)GetProcAddress(dll, "AVIFileRelease");
    const char *command = GetCommandLineA();
    U length = 0;
    while (command[length]) length++;
    while (length && command[length - 1] == ' ') length--;
    if (length > 8 && command[length - 8] == 'c' && command[length - 3] == ' ') {
        U mode = hex_digit(command[length - 2]) << 4 | hex_digit(command[length - 1]);
        ((Init)GetProcAddress(dll, "AVIFileInit"))();
        P file = 0;
        U hr = a(&file, "C:\\CLIP.AVI", mode, 0);
        if (!hr && file) release(file);
        ((Init)GetProcAddress(dll, "AVIFileExit"))();
        ExitProcess(hr);
    }
    GetModuleFileNameA(0, self_path, sizeof self_path);
    log_file = CreateFileA("C:\\AVIPROBE.TXT", 0x40000000, 1, 0, 2, 0, 0);
    if (!a || !release) ExitProcess(1);
    // The inputs other than CLIP.AVI.
    CopyFileA("C:\\CLIP.AVI", "C:\\caf\xe9.avi", 0);
    CopyFileA("C:\\CLIP.AVI", "C:\\TESTA.AVI", 0);
    CopyFileA("C:\\CLIP.AVI", "C:\\TESTW.AVI", 0);
    {
        P bad = CreateFileA("C:\\BAD.AVI", 0x40000000, 0, 0, 2, 0, 0);
        U written;
        WriteFile(bad, "not an AVI", 10, &written, 0);
        CloseHandle(bad);
    }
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
    write_text("X\r\n");
    file_state("OUTA", "C:\\OUTA.AVI");
    file_state("OUTW", "C:\\OUTW.AVI");
    file_state("TESTA", "C:\\TESTA.AVI");
    file_state("CLIP", "C:\\CLIP.AVI");
    // A W name goes through the ANSI code page: U+2019 is byte 92h in
    // code page 1252, and U+0416 has no byte there.
    CopyFileA("C:\\CLIP.AVI", "C:\\DON\x92T.AVI", 0);
    if (w) {
        check(w, "w 2019", L"C:\\DON\x2019T.AVI", 0, 0);
        check(w, "w 0416", L"C:\\DON\x0416T.AVI", 0, 0);
    }
    // A create over an existing file, released with no streams.
    CopyFileA("C:\\CLIP.AVI", "C:\\OVER.AVI", 0);
    P made = (P)1;
    U made_hr = a(&made, "C:\\OVER.AVI", 0x1001, 0);
    result("over", made_hr, made);
    if (!made_hr && made && made != (P)1) release(made);
    file_state("OVER", "C:\\OVER.AVI");
    // Who can open the file while a write or read/write open holds it.
    for (U mode = 1; mode <= 2; ++mode) {
        P held = 0;
        U hr = a(&held, "C:\\CLIP.AVI", mode, 0);
        result(mode == 1 ? "hold write" : "hold readwrite", hr, held);
        if (!hr && held) {
            check(a, "second", "C:\\CLIP.AVI", 0x40, 0);
            writer();
            release(held);
        }
    }
    // Creates in each sharing mode.
    for (U share = 0; share <= 0x40; share += 0x10) {
        char name[] = "C:\\NEW0.AVI";
        name[6] = (char)('0' + share / 0x10);
        P created = 0;
        U hr = a(&created, name, 0x1001 | share, 0);
        value("create mode", 0x1001 | share);
        result("create", hr, created);
        if (!hr && created) {
            access_checks(name);
            release(created);
        }
    }
    // Share values beyond OF_SHARE_DENY_NONE.
    for (U mode = 0x50; mode <= 0x70; mode += 0x10) {
        P first = 0;
        U hr = a(&first, "C:\\CLIP.AVI", mode, 0);
        result("first mode", mode, first);
        result("open", hr, first);
        if (!hr && first) {
            check(a, "second", "C:\\CLIP.AVI", 0x40, 0);
            writer();
            release(first);
        }
    }
    // A second open in the same process after compatibility mode, and
    // opens from another process while this one holds the file.
    {
        P first = 0;
        U hr = a(&first, "C:\\CLIP.AVI", 0, 0);
        result("compat", hr, first);
        if (!hr && first) {
            check(a, "same 20", "C:\\CLIP.AVI", 0x20, 0);
            check(a, "same 10", "C:\\CLIP.AVI", 0x10, 0);
            check(a, "same 00", "C:\\CLIP.AVI", 0, 0);
            value("child 00", child(0));
            value("child 20", child(0x20));
            value("child 40", child(0x40));
            release(first);
        }
        static const U modes[] = {0x40, 0x20, 0x10};
        for (U i = 0; i != 3; ++i) {
            hr = a(&first, "C:\\CLIP.AVI", modes[i], 0);
            result("first mode", modes[i], first);
            result("open", hr, first);
            if (!hr && first) {
                value("child 00", child(0));
                value("child 40", child(0x40));
                release(first);
            }
        }
    }
    // What a write open of an existing file allows. AVIFILEINFOA's
    // dwFlags and dwCaps are its second and third fields, and
    // AVISTREAMINFOA's dwFlags and dwCaps its third and fourth.
    Info file_info = (Info)GetProcAddress(dll, "AVIFileInfoA");
    Info stream_info = (Info)GetProcAddress(dll, "AVIStreamInfoA");
    GetStream get_stream = (GetStream)GetProcAddress(dll, "AVIFileGetStream");
    CreateStream create_stream = (CreateStream)GetProcAddress(dll, "AVIFileCreateStreamA");
    StreamWrite stream_write = (StreamWrite)GetProcAddress(dll, "AVIStreamWrite");
    Release stream_release = (Release)GetProcAddress(dll, "AVIStreamRelease");
    CopyFileA("C:\\CLIP.AVI", "C:\\EDIT1.AVI", 0);
    CopyFileA("C:\\CLIP.AVI", "C:\\EDIT2.AVI", 0);
    for (U index = 0; index != 4; ++index) {
        static const char *const paths[] = {"C:\\CLIP.AVI", "C:\\CLIP.AVI", "C:\\EDIT1.AVI",
                                            "C:\\EDIT2.AVI"};
        static const U open_modes[] = {0, 2, 2, 1};
        P file = 0;
        U hr = a(&file, paths[index], open_modes[index], 0);
        value("edit mode", open_modes[index]);
        result("edit open", hr, file);
        if (hr || !file) continue;
        U info[70];
        for (U i = 0; i != 70; ++i) info[i] = 0;
        hr = file_info(file, info, 108);
        value("file info", hr);
        value("file flags", info[1]);
        value("file caps", info[2]);
        P stream = 0;
        hr = get_stream(file, &stream, 0, 0);
        result("get stream", hr, stream);
        if (!hr && stream) {
            for (U i = 0; i != 70; ++i) info[i] = 0;
            hr = stream_info(stream, info, 140);
            value("stream info", hr);
            value("stream flags", info[2]);
            value("stream caps", info[3]);
            if (index == 3) {
                static const unsigned char frame[6] = {0, 0xFC, 0xE0, 0x83, 0, 0};
                U samples = 0, bytes = 0;
                hr = stream_write(stream, 1, 1, frame, 6, 0x10, &samples, &bytes);
                value("stream write", hr);
            }
            stream_release(stream);
        }
        if (index == 2) {
            // AVISTREAMINFOA for a 4x4 video stream like CLIP.AVI's.
            for (U i = 0; i != 70; ++i) info[i] = 0;
            info[0] = 0x73646976;
            info[5] = 1;
            info[6] = 10;
            info[8] = 1;
            P made_stream = (P)1;
            hr = create_stream(file, &made_stream, info);
            result("create stream", hr, made_stream);
            if (!hr && made_stream && made_stream != (P)1) stream_release(made_stream);
        }
        release(file);
    }
    file_state("CLIP", "C:\\CLIP.AVI");
    file_state("EDIT1", "C:\\EDIT1.AVI");
    file_state("EDIT2", "C:\\EDIT2.AVI");
    // Handlers: the WAVE file handler on an AVI file and on a WAVE file.
    {
        static const unsigned char wave[48] = {
            'R', 'I', 'F', 'F', 40, 0, 0, 0, 'W', 'A', 'V', 'E', 'f', 'm', 't', ' ',
            16, 0, 0, 0, 1, 0, 1, 0, 0x11, 0x2B, 0, 0, 0x11, 0x2B, 0, 0,
            1, 0, 8, 0, 'd', 'a', 't', 'a', 4, 0, 0, 0, 0x80, 0x80, 0x80, 0x80};
        P f = CreateFileA("C:\\TONE.WAV", 0x40000000, 0, 0, 2, 0, 0);
        U written;
        WriteFile(f, wave, sizeof wave, &written, 0);
        CloseHandle(f);
        const U wave_handler[4] = {0x00020003, 0, 0xc0, 0x46000000};
        check(a, "wave on avi", "C:\\CLIP.AVI", 0, wave_handler);
        check(a, "wave on wav", "C:\\TONE.WAV", 0, wave_handler);
        check(a, "default on wav", "C:\\TONE.WAV", 0, 0);
    }
    // The stream open wrappers with a missing and a malformed file.
    {
        Stream stream = (Stream)GetProcAddress(dll, "AVIStreamOpenFromFileA");
        P obj = (P)1;
        U hr = stream(&obj, "C:\\ABSENT.AVI", 0x73646976, 0, 0, 0);
        result("stream missing", hr, obj);
        obj = (P)1;
        hr = stream(&obj, "C:\\BAD.AVI", 0x73646976, 0, 0, 0);
        result("stream bad", hr, obj);
    }
    ((Init)GetProcAddress(dll, "AVIFileExit"))();
    write_text("end\r\n");
    CloseHandle(log_file);
    ExitProcess(0);
}
