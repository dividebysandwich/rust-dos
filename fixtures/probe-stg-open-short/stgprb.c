/* What Windows 98 SE's OLE32 does with docfiles that a failed save can
   leave: an empty one, one cut short, and an empty one in version 4 (4096
   byte sectors), as rust-dos's OLE32 wrote them before this probe.
   Logs to C:\STGPRB\STGPRB.TXT. Built without the C runtime. */
#include <windows.h>
#include <objbase.h>

static HANDLE out;
static char buf[512];

static void put(const char *s) {
    DWORD n;
    WriteFile(out, s, lstrlenA(s), &n, NULL);
}

static void logf(const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    wvsprintfA(buf, fmt, ap);
    va_end(ap);
    put(buf);
    put("\r\n");
}

static void put32(BYTE *p, DWORD v) {
    p[0] = (BYTE)v;
    p[1] = (BYTE)(v >> 8);
    p[2] = (BYTE)(v >> 16);
    p[3] = (BYTE)(v >> 24);
}

static BYTE v4[12288];

/* An empty version 4 docfile: a 4096-byte header, one FAT sector and one
   directory sector with only the root entry, as the cfb crate writes it. */
static void make_v4(void) {
    static const BYTE sig[8] = {0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1};
    static const char root[] = "Root Entry";
    BYTE *h = v4, *fat = v4 + 4096, *dir = v4 + 8192;
    int i;
    for (i = 0; i < 8; i++) h[i] = sig[i];
    h[0x18] = 0x3E; h[0x1A] = 4; h[0x1C] = 0xFE; h[0x1D] = 0xFF;
    h[0x1E] = 12; h[0x20] = 6;
    put32(h + 0x28, 1); /* directory sectors */
    put32(h + 0x2C, 1); /* FAT sectors */
    put32(h + 0x30, 1); /* first directory sector */
    put32(h + 0x38, 4096);
    put32(h + 0x3C, 0xFFFFFFFE);
    put32(h + 0x44, 0xFFFFFFFE);
    put32(h + 0x4C, 0);
    for (i = 0x50; i < 0x200; i++) h[i] = 0xFF;
    put32(fat, 0xFFFFFFFD);
    put32(fat + 4, 0xFFFFFFFE);
    for (i = 8; i < 4096; i++) fat[i] = 0xFF;
    for (i = 0; i < 32; i++) {
        BYTE *e = dir + i * 128;
        put32(e + 0x44, 0xFFFFFFFF);
        put32(e + 0x48, 0xFFFFFFFF);
        put32(e + 0x4C, 0xFFFFFFFF);
        e[0x40] = 2;
    }
    for (i = 0; root[i]; i++) dir[i * 2] = root[i];
    dir[0x40] = 22; dir[0x42] = 5; dir[0x43] = 1;
    put32(dir + 0x74, 0xFFFFFFFE);
}

static void write_file(const char *name, const BYTE *data, DWORD size) {
    DWORD n;
    HANDLE f = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    WriteFile(f, data, size, &n, NULL);
    CloseHandle(f);
}

static BYTE copy[65536 + 8192];

/* The first `size` bytes of `from` in `to`. */
static void cut(const char *from, const char *to, DWORD size) {
    DWORD n = 0;
    HANDLE f = CreateFileA(from, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    ReadFile(f, copy, size, &n, NULL);
    CloseHandle(f);
    write_file(to, copy, n);
}

static void header(const char *name) {
    BYTE h[0x54];
    DWORD n = 0, size;
    HANDLE f = CreateFileA(name, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    if (f == INVALID_HANDLE_VALUE) {
        logf("  file: not there");
        return;
    }
    size = GetFileSize(f, NULL);
    ReadFile(f, h, sizeof h, &n, NULL);
    CloseHandle(f);
    logf("  file: %lu bytes, major %u, minor %X, sector shift %u, FAT sectors %lu, dir start %lu",
         size, h[0x1A] | h[0x1B] << 8, h[0x18] | h[0x19] << 8, h[0x1E] | h[0x1F] << 8,
         h[0x2C] | h[0x2D] << 8, h[0x30] | h[0x31] << 8);
    logf("  mini FAT start %lX, FAT sectors at %lX and %lX",
         *(DWORD *)(h + 0x3C), *(DWORD *)(h + 0x4C), *(DWORD *)(h + 0x50));
}

static BYTE data[65536];

static void walk(IStorage *stg) {
    IEnumSTATSTG *en = NULL;
    STATSTG st;
    ULONG got;
    char name[100];
    HRESULT hr = stg->lpVtbl->EnumElements(stg, 0, NULL, 0, &en);
    logf("  EnumElements = %08lX", hr);
    if (SUCCEEDED(hr) && en) {
        int count = 0;
        for (;;) {
            got = 0;
            hr = en->lpVtbl->Next(en, 1, &st, &got);
            if (hr != S_OK || got != 1) break;
            WideCharToMultiByte(CP_ACP, 0, st.pwcsName, -1, name, sizeof name, NULL, NULL);
            logf("    element %s type %lu size %lu", name, st.type, st.cbSize.LowPart);
            CoTaskMemFree(st.pwcsName);
            count++;
        }
        logf("    Next ended %08lX after %d", hr, count);
        en->lpVtbl->Release(en);
    }
}

static void try_open(const char *label, const WCHAR *wname, const char *name, DWORD mode) {
    IStorage *stg = (IStorage *)0x1234;
    IStream *s = (IStream *)0x1234;
    HRESULT hr;
    ULONG n;
    logf("%s, mode %lX:", label, mode);
    header(name);
    logf("  StgIsStorageFile = %08lX", StgIsStorageFile(wname));
    hr = StgOpenStorage(wname, NULL, mode, NULL, 0, &stg);
    logf("  StgOpenStorage = %08lX, out %s", hr, stg == NULL ? "NULL" : stg == (IStorage *)0x1234 ? "unchanged" : "set");
    if (FAILED(hr) || !stg || stg == (IStorage *)0x1234) return;
    walk(stg);
    hr = stg->lpVtbl->OpenStream(stg, L"Data", NULL, STGM_READ | STGM_SHARE_EXCLUSIVE, 0, &s);
    logf("  OpenStream(Data) = %08lX, out %s", hr, s == NULL ? "NULL" : s == (IStream *)0x1234 ? "unchanged" : "set");
    if (SUCCEEDED(hr) && s && s != (IStream *)0x1234) {
        n = 0xFFFFFFFF;
        hr = s->lpVtbl->Read(s, data, sizeof data, &n);
        logf("  Read(65536) = %08lX, read %lu", hr, n);
        s->lpVtbl->Release(s);
    }
    s = (IStream *)0x1234;
    hr = stg->lpVtbl->OpenStream(stg, L"Missing", NULL, STGM_READ | STGM_SHARE_EXCLUSIVE, 0, &s);
    logf("  OpenStream(Missing) = %08lX, out %s", hr, s == NULL ? "NULL" : s == (IStream *)0x1234 ? "unchanged" : "set");
    logf("  Release = %lu", stg->lpVtbl->Release(stg));
}

/* Reads of the stream of a copy cut short, each at its own position:
   which fail, and which give fewer bytes. */
static void read_cut(const char *label, const WCHAR *wname) {
    static const DWORD at_count[][2] = {
        {0, 16}, {0, 4096}, {0, 65536}, {10230, 16}, {10240, 16}, {20000, 16},
        {64000, 16}, {65000, 16}, {65520, 16}, {65536, 16}, {70000, 16}};
    IStorage *stg = NULL;
    IStream *s = NULL;
    HRESULT hr;
    ULONG n;
    int i;
    LARGE_INTEGER at;
    logf("%s reads:", label);
    hr = StgOpenStorage(wname, NULL, STGM_READ | STGM_SHARE_EXCLUSIVE, NULL, 0, &stg);
    if (FAILED(hr)) {
        logf("  StgOpenStorage = %08lX", hr);
        return;
    }
    hr = stg->lpVtbl->OpenStream(stg, L"Data", NULL, STGM_READ | STGM_SHARE_EXCLUSIVE, 0, &s);
    if (SUCCEEDED(hr)) {
        for (i = 0; i < (int)(sizeof at_count / sizeof at_count[0]); i++) {
            at.HighPart = 0;
            at.LowPart = at_count[i][0];
            s->lpVtbl->Seek(s, at, STREAM_SEEK_SET, NULL);
            n = 0xFFFFFFFF;
            hr = s->lpVtbl->Read(s, data, at_count[i][1], &n);
            logf("  Read(%lu at %lu) = %08lX, read %lu", at_count[i][1], at_count[i][0], hr, n);
        }
        for (i = 0; i < 3; i++) {
            static const DWORD from[] = {0, 4096, 6000};
            IStorage *mem = NULL;
            IStream *t = NULL;
            ULARGE_INTEGER size, got, put;
            hr = StgCreateDocfile(NULL, STGM_READWRITE | STGM_SHARE_EXCLUSIVE | STGM_CREATE |
                                  STGM_DELETEONRELEASE, 0, &mem);
            if (SUCCEEDED(hr))
                hr = mem->lpVtbl->CreateStream(mem, L"T", STGM_READWRITE | STGM_SHARE_EXCLUSIVE, 0,
                                               0, &t);
            if (SUCCEEDED(hr)) {
                at.HighPart = 0;
                at.LowPart = from[i];
                s->lpVtbl->Seek(s, at, STREAM_SEEK_SET, NULL);
                size.HighPart = 0;
                size.LowPart = 65536;
                got.LowPart = put.LowPart = 0xFFFFFFFF;
                hr = s->lpVtbl->CopyTo(s, t, size, &got, &put);
                logf("  CopyTo(65536 at %lu) = %08lX, read %lu, written %lu", from[i], hr,
                     got.LowPart, put.LowPart);
                t->lpVtbl->Release(t);
            }
            if (mem) mem->lpVtbl->Release(mem);
        }
        s->lpVtbl->Release(s);
    }
    stg->lpVtbl->Release(stg);
}

/* Write, SetSize and CopyTo on the stream of a copy cut short, opened to
   read and write; then the file once the storage is released. */
static void write_cut(const char *label, const WCHAR *wname, const char *name, int how) {
    IStorage *stg = NULL, *mem = NULL;
    IStream *s = NULL, *t = NULL;
    HRESULT hr;
    ULONG n;
    STATSTG st;
    LARGE_INTEGER at;
    ULARGE_INTEGER size, got, put;
    cut("C:\\STGPRB\\FULL.STG", name, 12288);
    logf("%s:", label);
    hr = StgOpenStorage(wname, NULL, STGM_READWRITE | STGM_SHARE_EXCLUSIVE, NULL, 0, &stg);
    logf("  StgOpenStorage(read-write) = %08lX", hr);
    if (FAILED(hr)) return;
    hr = stg->lpVtbl->OpenStream(stg, L"Data", NULL, STGM_READWRITE | STGM_SHARE_EXCLUSIVE, 0, &s);
    logf("  OpenStream = %08lX", hr);
    if (FAILED(hr)) {
        stg->lpVtbl->Release(stg);
        return;
    }
    at.HighPart = 0;
    if (how == 0) {
        /* Write 4 bytes at 20000, past what the file holds. */
        at.LowPart = 20000;
        hr = s->lpVtbl->Seek(s, at, STREAM_SEEK_SET, NULL);
        n = 0xFFFFFFFF;
        hr = s->lpVtbl->Write(s, "WXYZ", 4, &n);
        logf("  Write(4 at 20000) = %08lX, wrote %lu", hr, n);
    } else if (how == 1) {
        size.HighPart = 0;
        size.LowPart = 30000;
        hr = s->lpVtbl->SetSize(s, size);
        logf("  SetSize(30000) = %08lX", hr);
    } else {
        hr = StgCreateDocfile(NULL, STGM_READWRITE | STGM_SHARE_EXCLUSIVE | STGM_CREATE |
                              STGM_DELETEONRELEASE, 0, &mem);
        if (SUCCEEDED(hr))
            hr = mem->lpVtbl->CreateStream(mem, L"T", STGM_READWRITE | STGM_SHARE_EXCLUSIVE, 0, 0, &t);
        logf("  target = %08lX", hr);
        if (SUCCEEDED(hr)) {
            size.HighPart = 0;
            size.LowPart = 65536;
            got.LowPart = put.LowPart = 0xFFFFFFFF;
            hr = s->lpVtbl->CopyTo(s, t, size, &got, &put);
            logf("  CopyTo(65536) = %08lX, read %lu, written %lu", hr, got.LowPart, put.LowPart);
            t->lpVtbl->Release(t);
        }
        if (mem) mem->lpVtbl->Release(mem);
    }
    hr = s->lpVtbl->Stat(s, &st, STATFLAG_NONAME);
    logf("  Stat = %08lX, size %lu", hr, st.cbSize.LowPart);
    at.LowPart = 10240;
    s->lpVtbl->Seek(s, at, STREAM_SEEK_SET, NULL);
    n = 0xFFFFFFFF;
    hr = s->lpVtbl->Read(s, data, 16, &n);
    logf("  Read(16 at 10240) = %08lX, read %lu, first %02X", hr, n, n ? data[0] : 0);
    at.LowPart = 20000;
    s->lpVtbl->Seek(s, at, STREAM_SEEK_SET, NULL);
    n = 0xFFFFFFFF;
    hr = s->lpVtbl->Read(s, data, 4, &n);
    logf("  Read(4 at 20000) = %08lX, read %lu", hr, n);
    s->lpVtbl->Release(s);
    logf("  Release = %lu", stg->lpVtbl->Release(stg));
    header(name);
    hr = StgOpenStorage(wname, NULL, STGM_READ | STGM_SHARE_EXCLUSIVE, NULL, 0, &stg);
    logf("  StgOpenStorage again = %08lX", hr);
    if (SUCCEEDED(hr)) {
        hr = stg->lpVtbl->OpenStream(stg, L"Data", NULL, STGM_READ | STGM_SHARE_EXCLUSIVE, 0, &s);
        if (SUCCEEDED(hr)) {
            n = 0xFFFFFFFF;
            hr = s->lpVtbl->Read(s, data, sizeof data, &n);
            logf("  Read(65536) = %08lX, read %lu", hr, n);
            s->lpVtbl->Release(s);
        }
        stg->lpVtbl->Release(stg);
    }
}

void start(void) {
    IStorage *stg = NULL;
    IStream *s = NULL;
    HRESULT hr;
    ULONG n;
    int i;
    CreateDirectoryA("C:\\STGPRB", NULL);
    out = CreateFileA("C:\\STGPRB\\STGPRB.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    logf("CoInitialize = %08lX", CoInitialize(NULL));

    /* An empty docfile, as StgCreateDocfile leaves one. */
    hr = StgCreateDocfile(L"C:\\STGPRB\\EMPTY.STG",
                          STGM_READWRITE | STGM_SHARE_EXCLUSIVE | STGM_CREATE, 0, &stg);
    logf("StgCreateDocfile(EMPTY) = %08lX", hr);
    if (SUCCEEDED(hr)) {
        header("C:\\STGPRB\\EMPTY.STG");
        logf("  Release = %lu", stg->lpVtbl->Release(stg));
    }

    /* A docfile with a 65536-byte stream "Data", to cut short. */
    for (i = 0; i < (int)sizeof data; i++) data[i] = (BYTE)i;
    hr = StgCreateDocfile(L"C:\\STGPRB\\FULL.STG",
                          STGM_READWRITE | STGM_SHARE_EXCLUSIVE | STGM_CREATE, 0, &stg);
    logf("StgCreateDocfile(FULL) = %08lX", hr);
    if (SUCCEEDED(hr)) {
        hr = stg->lpVtbl->CreateStream(stg, L"Data", STGM_READWRITE | STGM_SHARE_EXCLUSIVE | STGM_CREATE, 0, 0, &s);
        logf("  CreateStream = %08lX", hr);
        if (SUCCEEDED(hr)) {
            hr = s->lpVtbl->Write(s, data, sizeof data, &n);
            logf("  Write = %08lX, %lu", hr, n);
            s->lpVtbl->Release(s);
        }
        logf("  Release = %lu", stg->lpVtbl->Release(stg));
        header("C:\\STGPRB\\FULL.STG");
    }
    cut("C:\\STGPRB\\FULL.STG", "C:\\STGPRB\\CUT12K.STG", 12288);
    cut("C:\\STGPRB\\FULL.STG", "C:\\STGPRB\\CUT1536.STG", 1536);
    cut("C:\\STGPRB\\FULL.STG", "C:\\STGPRB\\CUT512.STG", 512);
    make_v4();
    write_file("C:\\STGPRB\\V4EMPTY.STG", v4, sizeof v4);

    try_open("EMPTY", L"C:\\STGPRB\\EMPTY.STG", "C:\\STGPRB\\EMPTY.STG", STGM_READ | STGM_SHARE_EXCLUSIVE);
    try_open("FULL", L"C:\\STGPRB\\FULL.STG", "C:\\STGPRB\\FULL.STG", STGM_READ | STGM_SHARE_EXCLUSIVE);
    try_open("CUT12K", L"C:\\STGPRB\\CUT12K.STG", "C:\\STGPRB\\CUT12K.STG", STGM_READ | STGM_SHARE_EXCLUSIVE);
    try_open("CUT1536", L"C:\\STGPRB\\CUT1536.STG", "C:\\STGPRB\\CUT1536.STG", STGM_READ | STGM_SHARE_EXCLUSIVE);
    try_open("CUT512", L"C:\\STGPRB\\CUT512.STG", "C:\\STGPRB\\CUT512.STG", STGM_READ | STGM_SHARE_EXCLUSIVE);
    try_open("V4EMPTY", L"C:\\STGPRB\\V4EMPTY.STG", "C:\\STGPRB\\V4EMPTY.STG", STGM_READ | STGM_SHARE_EXCLUSIVE);
    try_open("V4EMPTY", L"C:\\STGPRB\\V4EMPTY.STG", "C:\\STGPRB\\V4EMPTY.STG", STGM_READ | STGM_SHARE_DENY_WRITE);
    try_open("CUT12K", L"C:\\STGPRB\\CUT12K.STG", "C:\\STGPRB\\CUT12K.STG", STGM_READ | STGM_SHARE_DENY_WRITE);

    read_cut("CUT12K", L"C:\\STGPRB\\CUT12K.STG");
    read_cut("CUT1536", L"C:\\STGPRB\\CUT1536.STG");
    read_cut("FULL", L"C:\\STGPRB\\FULL.STG");
    write_cut("WRITE", L"C:\\STGPRB\\W.STG", "C:\\STGPRB\\W.STG", 0);
    write_cut("SETSIZE", L"C:\\STGPRB\\S.STG", "C:\\STGPRB\\S.STG", 1);
    write_cut("COPYTO", L"C:\\STGPRB\\C.STG", "C:\\STGPRB\\C.STG", 2);

    CoUninitialize();
    logf("done");
    CloseHandle(out);
    ExitProcess(0);
}
