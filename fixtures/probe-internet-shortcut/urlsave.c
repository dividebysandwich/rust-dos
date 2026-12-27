/* URLSAVE.EXE: when an Internet shortcut's Save writes `URL=` and what
   time `Modified=` holds, on Windows 98 SE. It logs the system time
   before each save, saves with seconds between, saves a dirty object to
   a file it doesn't remember and a clean one to a file it does, and
   saves setters given their default values. It also logs the current
   directory around SetURL(""), on a new object and on one with a URL,
   and saves an object that never changed. Writes C:\PRB\URLSAVE.TXT.
   Built without the C runtime (build.cmd). */
#include <windows.h>
#include <objbase.h>

static HANDLE out;

static void put(const char *fmt, ...)
{
    char line[1024];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(out, 0, 0, FILE_END);
    WriteFile(out, line, n, &w, 0);
    FlushFileBuffers(out);
}

static const GUID CLSID_InternetShortcut_ = {
    0xFBF23B40, 0xE3F0, 0x101B, {0x84, 0x88, 0x00, 0xAA, 0x00, 0x3E, 0x56, 0xF8}};
static const GUID IID_IUniformResourceLocatorA_ = {
    0xFBF23B80, 0xE3F0, 0x101B, {0x84, 0x88, 0x00, 0xAA, 0x00, 0x3E, 0x56, 0xF8}};
static const GUID IID_IShellLinkA_ = {
    0x000214EE, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID IID_IPersistFile_ = {
    0x0000010B, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};

#define VT(p, n) ((*(void ***)(p))[n])
typedef HRESULT(STDMETHODCALLTYPE *qi_fn)(void *, const GUID *, void **);
typedef ULONG(STDMETHODCALLTYPE *rel_fn)(void *);
typedef HRESULT(STDMETHODCALLTYPE *seturl_fn)(void *, const char *, DWORD);
typedef HRESULT(STDMETHODCALLTYPE *geturl_fn)(void *, char **);
typedef HRESULT(STDMETHODCALLTYPE *dirty_fn)(void *);
typedef HRESULT(STDMETHODCALLTYPE *save_fn)(void *, const WCHAR *, BOOL);
typedef HRESULT(STDMETHODCALLTYPE *curfile_fn)(void *, WCHAR **);
typedef HRESULT(STDMETHODCALLTYPE *str_fn)(void *, const char *);
typedef HRESULT(STDMETHODCALLTYPE *word_fn)(void *, WORD);
typedef HRESULT(STDMETHODCALLTYPE *int_fn)(void *, int);
typedef HRESULT(STDMETHODCALLTYPE *icon_fn)(void *, const char *, int);

/* An object's three interfaces. */
static void *url, *pf, *sl;

static void make(const char *name)
{
    HRESULT hr = CoCreateInstance(&CLSID_InternetShortcut_, 0, CLSCTX_INPROC_SERVER,
                                  &IID_IUniformResourceLocatorA_, &url);
    put("-- %s: CoCreateInstance %08X\r\n", name, (UINT)hr);
    ((qi_fn)VT(url, 0))(url, &IID_IPersistFile_, &pf);
    ((qi_fn)VT(url, 0))(url, &IID_IShellLinkA_, &sl);
}

static void drop(void)
{
    ((rel_fn)VT(sl, 2))(sl);
    ((rel_fn)VT(pf, 2))(pf);
    ((rel_fn)VT(url, 2))(url);
}

static void geturl(void)
{
    char *got = 0;
    HRESULT hr = ((geturl_fn)VT(url, 4))(url, &got);
    put("  GetURL %08X \"%s\"\r\n", (UINT)hr, got ? got : "(null)");
    if (got)
        CoTaskMemFree(got);
}

static void seturl(const char *text)
{
    HRESULT hr = ((seturl_fn)VT(url, 3))(url, text, 0);
    put("SetURL(\"%s\") %08X\r\n", text, (UINT)hr);
}

static void dirty(void)
{
    put("  IsDirty %08X\r\n", (UINT)((dirty_fn)VT(pf, 4))(pf));
}

static void curfile(void)
{
    WCHAR *cur = 0;
    char name[MAX_PATH];
    HRESULT hr = ((curfile_fn)VT(pf, 8))(pf, &cur);
    name[0] = 0;
    if (cur) {
        WideCharToMultiByte(CP_ACP, 0, cur, -1, name, sizeof name, 0, 0);
        CoTaskMemFree(cur);
    }
    put("  GetCurFile %08X \"%s\"\r\n", (UINT)hr, name);
}

static void dump(const char *path)
{
    unsigned char bytes[512];
    char hex[4];
    DWORD n = 0, i;
    HANDLE f = CreateFileA(path, GENERIC_READ, 0, 0, OPEN_EXISTING, 0, 0);
    if (f == INVALID_HANDLE_VALUE) {
        put("  %s: can't open, error %u\r\n", path, GetLastError());
        return;
    }
    ReadFile(f, bytes, sizeof bytes, &n, 0);
    CloseHandle(f);
    put("  %s: %u bytes:", path, n);
    for (i = 0; i < n; i++) {
        wsprintfA(hex, " %02X", bytes[i]);
        put("%s", hex);
    }
    put("\r\n");
}

/* Save to `path` (NULL for the current file) with `remember`, after
   logging the system time as a FILETIME's bytes, and dump the file. */
static void save(const char *path, BOOL remember, const char *dumped)
{
    WCHAR wide[MAX_PATH];
    FILETIME ft;
    unsigned char *b = (unsigned char *)&ft;
    HRESULT hr;
    GetSystemTimeAsFileTime(&ft);
    put("  system time %02X%02X%02X%02X%02X%02X%02X%02X\r\n", b[0], b[1], b[2], b[3], b[4],
        b[5], b[6], b[7]);
    if (path)
        MultiByteToWideChar(CP_ACP, 0, path, -1, wide, MAX_PATH);
    hr = ((save_fn)VT(pf, 6))(pf, path ? wide : 0, remember);
    put("Save(%s, %d) %08X\r\n", path ? path : "NULL", remember, (UINT)hr);
    dump(dumped);
    dirty();
    curfile();
}

void start(void)
{
    char dir[MAX_PATH];
    CreateDirectoryA("C:\\PRB", 0);
    out = CreateFileA("C:\\PRB\\URLSAVE.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      0, 0);
    put("GetVersion %08X\r\n", GetVersion());
    put("CoInitialize %08X\r\n", (UINT)CoInitialize(0));

    /* `Modified=`: a dirty save, then clean saves seconds apart, then
       the same URL set again. */
    make("time");
    seturl("http://a.example/");
    Sleep(3000);
    save("C:\\PRB\\A1.URL", TRUE, "C:\\PRB\\A1.URL");
    Sleep(3000);
    save("C:\\PRB\\A2.URL", FALSE, "C:\\PRB\\A2.URL");
    Sleep(3000);
    save("C:\\PRB\\A3.URL", TRUE, "C:\\PRB\\A3.URL");
    Sleep(3000);
    seturl("http://a.example/");
    dirty();
    save(0, FALSE, "C:\\PRB\\A3.URL");
    Sleep(3000);
    seturl("http://a2.example/");
    save(0, FALSE, "C:\\PRB\\A3.URL");
    drop();

    /* `URL=`: a dirty object saved to a file it doesn't remember. */
    make("dirty, not remembered");
    seturl("http://b.example/");
    save("C:\\PRB\\B1.URL", FALSE, "C:\\PRB\\B1.URL");
    save("C:\\PRB\\B2.URL", TRUE, "C:\\PRB\\B2.URL");
    drop();

    /* SetURL("") from two current directories. */
    make("empty URL");
    SetCurrentDirectoryA("C:\\WINDOWS");
    GetCurrentDirectoryA(sizeof dir, dir);
    put("current directory \"%s\"\r\n", dir);
    seturl("");
    geturl();
    SetCurrentDirectoryA("C:\\");
    GetCurrentDirectoryA(sizeof dir, dir);
    put("current directory \"%s\"\r\n", dir);
    seturl("");
    geturl();
    /* The same after an object has a URL: an http one, then a path. */
    seturl("http://e.example/");
    seturl("");
    geturl();
    SetCurrentDirectoryA("C:\\WINDOWS");
    seturl("C:\\PRB");
    seturl("");
    geturl();
    SetCurrentDirectoryA("C:\\PRB");
    drop();

    /* An object that never changed, saved. */
    make("unchanged");
    save("C:\\PRB\\U1.URL", TRUE, "C:\\PRB\\U1.URL");
    drop();

    /* IShellLinkA's setters given their default values. */
    make("default setters");
    seturl("http://d.example/");
    put("SetWorkingDirectory(\"\") %08X\r\n", (UINT)((str_fn)VT(sl, 9))(sl, ""));
    put("SetHotkey(0) %08X\r\n", (UINT)((word_fn)VT(sl, 13))(sl, 0));
    put("SetShowCmd(1) %08X\r\n", (UINT)((int_fn)VT(sl, 15))(sl, SW_SHOWNORMAL));
    put("SetIconLocation(\"\", 0) %08X\r\n", (UINT)((icon_fn)VT(sl, 17))(sl, "", 0));
    save("C:\\PRB\\D1.URL", TRUE, "C:\\PRB\\D1.URL");
    put("SetWorkingDirectory(\"C:\\\") %08X\r\n", (UINT)((str_fn)VT(sl, 9))(sl, "C:\\"));
    dirty();
    save(0, FALSE, "C:\\PRB\\D1.URL");
    drop();

    put("done\r\n");
    CloseHandle(out);
}
