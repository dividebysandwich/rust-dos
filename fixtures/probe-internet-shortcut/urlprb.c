/* URLPRB.EXE: what the InternetShortcut class does on Windows 98 SE,
   for a setup that makes .url files: CoCreateInstance with
   IUniformResourceLocatorA, SetURL and GetURL with and without a scheme
   and with each flag, the other interfaces it gives, IShellLinkA's
   GetPath, IPersistFile's GetClassID, IsDirty, Save and GetCurFile, the
   file Save wrote, byte for byte, and Load of a file written by hand.
   Writes C:\PRB\URLPRB.TXT. Built without the C runtime (build.cmd). */
#include <windows.h>
#include <objbase.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[1024];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static const GUID CLSID_InternetShortcut_ = {
    0xFBF23B40, 0xE3F0, 0x101B, {0x84, 0x88, 0x00, 0xAA, 0x00, 0x3E, 0x56, 0xF8}};
static const GUID IID_IUniformResourceLocatorA_ = {
    0xFBF23B80, 0xE3F0, 0x101B, {0x84, 0x88, 0x00, 0xAA, 0x00, 0x3E, 0x56, 0xF8}};
static const GUID IID_IUniformResourceLocatorW_ = {
    0xCABB0DA0, 0xDA57, 0x11CF, {0x99, 0x74, 0x00, 0x20, 0xAF, 0xD7, 0x97, 0x62}};
static const GUID IID_IShellLinkA_ = {
    0x000214EE, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID IID_IPersistFile_ = {
    0x0000010B, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID IID_IPersist_ = {0x0000010C, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID IID_IPersistStream_ = {
    0x00000109, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID IID_IUnknown_ = {0, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID IID_IDispatch_ = {0x00020400, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};

/* Method `n` of the interface `p`. */
#define VT(p, n) ((*(void ***)(p))[n])
typedef HRESULT(STDMETHODCALLTYPE *qi_fn)(void *, const GUID *, void **);
typedef ULONG(STDMETHODCALLTYPE *rel_fn)(void *);
typedef HRESULT(STDMETHODCALLTYPE *seturl_fn)(void *, const char *, DWORD);
typedef HRESULT(STDMETHODCALLTYPE *geturl_fn)(void *, char **);
typedef HRESULT(STDMETHODCALLTYPE *getpath_fn)(void *, char *, int, void *, DWORD);
typedef HRESULT(STDMETHODCALLTYPE *classid_fn)(void *, GUID *);
typedef HRESULT(STDMETHODCALLTYPE *dirty_fn)(void *);
typedef HRESULT(STDMETHODCALLTYPE *load_fn)(void *, const WCHAR *, DWORD);
typedef HRESULT(STDMETHODCALLTYPE *save_fn)(void *, const WCHAR *, BOOL);
typedef HRESULT(STDMETHODCALLTYPE *curfile_fn)(void *, WCHAR **);

static void *url;

static void geturl(const char *what)
{
    char *got = (char *)1;
    HRESULT hr = ((geturl_fn)VT(url, 4))(url, &got);
    if (hr == S_OK && got) {
        put("  GetURL after %s %08X \"%s\"\r\n", what, (UINT)hr, got);
        CoTaskMemFree(got);
    } else {
        put("  GetURL after %s %08X pointer %08X\r\n", what, (UINT)hr, (UINT)got);
    }
}

static void seturl(const char *text, DWORD flags)
{
    HRESULT hr = ((seturl_fn)VT(url, 3))(url, text, flags);
    put("SetURL(\"%s\", %u) %08X\r\n", text ? text : "(null)", flags, (UINT)hr);
    geturl("it");
}

static void ask(const GUID *iid, const char *name)
{
    void *p = 0;
    HRESULT hr = ((qi_fn)VT(url, 0))(url, iid, &p);
    put("QueryInterface(%s) %08X, %s\r\n", name, (UINT)hr, p ? "an interface" : "null");
    if (p)
        ((rel_fn)VT(p, 2))(p);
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

void start(void)
{
    HRESULT hr;
    void *pf = 0, *sl = 0;
    GUID id;
    char path[MAX_PATH];
    WCHAR *cur;
    DWORD w;
    HANDLE f;
    static const char by_hand[] =
        "[DEFAULT]\r\nBASEURL=http://a.example/\r\n[InternetShortcut]\r\nURL=http://b.example/x\r\n";

    CreateDirectoryA("C:\\PRB", 0);
    log = CreateFileA("C:\\PRB\\URLPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      0, 0);
    put("GetVersion %08X\r\n", GetVersion());
    put("CoInitialize %08X\r\n", (UINT)CoInitialize(0));
    hr = CoCreateInstance(&CLSID_InternetShortcut_, 0, CLSCTX_INPROC_SERVER,
                          &IID_IUniformResourceLocatorA_, &url);
    put("CoCreateInstance(InternetShortcut, IUniformResourceLocatorA) %08X\r\n", (UINT)hr);
    if (!url)
        goto end;
    geturl("nothing");
    ask(&IID_IUnknown_, "IUnknown");
    ask(&IID_IUniformResourceLocatorW_, "IUniformResourceLocatorW");
    ask(&IID_IShellLinkA_, "IShellLinkA");
    ask(&IID_IPersistFile_, "IPersistFile");
    ask(&IID_IPersist_, "IPersist");
    ask(&IID_IPersistStream_, "IPersistStream");
    ask(&IID_IDispatch_, "IDispatch");

    seturl("http://www.example.com/a b", 0);
    seturl("www.example.com", 0);
    seturl("www.example.com", 1);
    seturl("ftp.example.com", 1);
    seturl("example.com", 1);
    seturl("example.com", 2);
    seturl("example.com", 3);
    seturl("mailto:a@example.com", 0);
    seturl("C:\\WINDOWS", 0);
    seturl("", 0);
    seturl(0, 0);
    seturl("http://www.squaresoft.com/", 0);

    ((qi_fn)VT(url, 0))(url, &IID_IShellLinkA_, &sl);
    if (sl) {
        path[0] = 'x';
        path[1] = 0;
        hr = ((getpath_fn)VT(sl, 3))(sl, path, sizeof path, 0, 0);
        put("IShellLinkA::GetPath %08X \"%s\"\r\n", (UINT)hr, path);
        ((rel_fn)VT(sl, 2))(sl);
    }

    ((qi_fn)VT(url, 0))(url, &IID_IPersistFile_, &pf);
    if (!pf)
        goto end;
    hr = ((classid_fn)VT(pf, 3))(pf, &id);
    put("GetClassID %08X {%08X-%04X-%04X-%02X%02X-...}\r\n", (UINT)hr, (UINT)id.Data1,
        id.Data2, id.Data3, id.Data4[0], id.Data4[1]);
    put("IsDirty %08X\r\n", (UINT)((dirty_fn)VT(pf, 4))(pf));
    cur = (WCHAR *)1;
    hr = ((curfile_fn)VT(pf, 8))(pf, &cur);
    put("GetCurFile before a save %08X pointer %08X\r\n", (UINT)hr, (UINT)cur);
    hr = ((save_fn)VT(pf, 6))(pf, L"C:\\PRB\\SAVED.URL", TRUE);
    put("Save(C:\\PRB\\SAVED.URL, TRUE) %08X\r\n", (UINT)hr);
    dump("C:\\PRB\\SAVED.URL");
    put("IsDirty after %08X\r\n", (UINT)((dirty_fn)VT(pf, 4))(pf));
    cur = 0;
    hr = ((curfile_fn)VT(pf, 8))(pf, &cur);
    if (hr == S_OK && cur) {
        WideCharToMultiByte(CP_ACP, 0, cur, -1, path, sizeof path, 0, 0);
        put("GetCurFile %08X \"%s\"\r\n", (UINT)hr, path);
        CoTaskMemFree(cur);
    } else {
        put("GetCurFile %08X pointer %08X\r\n", (UINT)hr, (UINT)cur);
    }
    hr = ((save_fn)VT(pf, 6))(pf, 0, TRUE);
    put("Save(NULL, TRUE) %08X\r\n", (UINT)hr);
    hr = ((save_fn)VT(pf, 6))(pf, L"C:\\PRB\\NOREM.URL", FALSE);
    put("Save(C:\\PRB\\NOREM.URL, FALSE) %08X\r\n", (UINT)hr);
    dump("C:\\PRB\\NOREM.URL");
    hr = ((save_fn)VT(pf, 6))(pf, L"C:\\PRB\\NODIR\\X.URL", TRUE);
    put("Save(C:\\PRB\\NODIR\\X.URL, TRUE) %08X\r\n", (UINT)hr);

    f = CreateFileA("C:\\PRB\\HAND.URL", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(f, by_hand, sizeof by_hand - 1, &w, 0);
    CloseHandle(f);
    hr = ((load_fn)VT(pf, 5))(pf, L"C:\\PRB\\HAND.URL", 0);
    put("Load(C:\\PRB\\HAND.URL) %08X\r\n", (UINT)hr);
    geturl("Load");
    hr = ((load_fn)VT(pf, 5))(pf, L"C:\\PRB\\NONE.URL", 0);
    put("Load(C:\\PRB\\NONE.URL) %08X\r\n", (UINT)hr);
    geturl("a failed Load");
    ((rel_fn)VT(pf, 2))(pf);
    put("Release %u\r\n", ((rel_fn)VT(url, 2))(url));

    /* A new object: IsDirty, GetCurFile, Load, then IShellLinkA's
       SetPath. */
    url = 0;
    pf = 0;
    sl = 0;
    CoCreateInstance(&CLSID_InternetShortcut_, 0, CLSCTX_INPROC_SERVER,
                     &IID_IUniformResourceLocatorA_, &url);
    if (!url)
        goto end;
    ((qi_fn)VT(url, 0))(url, &IID_IPersistFile_, &pf);
    put("new: IsDirty %08X\r\n", (UINT)((dirty_fn)VT(pf, 4))(pf));
    cur = 0;
    hr = ((curfile_fn)VT(pf, 8))(pf, &cur);
    if (cur) {
        WideCharToMultiByte(CP_ACP, 0, cur, -1, path, sizeof path, 0, 0);
        put("new: GetCurFile %08X \"%s\"\r\n", (UINT)hr, path);
    } else {
        put("new: GetCurFile %08X null\r\n", (UINT)hr);
    }
    hr = ((load_fn)VT(pf, 5))(pf, L"C:\\PRB\\NONE.URL", 0);
    put("new: Load(C:\\PRB\\NONE.URL) %08X\r\n", (UINT)hr);
    geturl("Load of a missing file");
    hr = ((load_fn)VT(pf, 5))(pf, L"C:\\PRB\\HAND.URL", 0);
    put("new: Load(C:\\PRB\\HAND.URL) %08X\r\n", (UINT)hr);
    geturl("Load");
    put("new: IsDirty after Load %08X\r\n", (UINT)((dirty_fn)VT(pf, 4))(pf));
    cur = 0;
    hr = ((curfile_fn)VT(pf, 8))(pf, &cur);
    if (cur) {
        WideCharToMultiByte(CP_ACP, 0, cur, -1, path, sizeof path, 0, 0);
        put("new: GetCurFile after Load %08X \"%s\"\r\n", (UINT)hr, path);
    }
    ((qi_fn)VT(url, 0))(url, &IID_IShellLinkA_, &sl);
    if (sl) {
        typedef HRESULT(STDMETHODCALLTYPE * setpath_fn)(void *, const char *);
        hr = ((setpath_fn)VT(sl, 20))(sl, "http://c.example/");
        put("new: IShellLinkA::SetPath %08X\r\n", (UINT)hr);
        geturl("SetPath");
        ((rel_fn)VT(sl, 2))(sl);
    }
    seturl("www.example.com/x", 1);
    seturl("http://www.example.com", 0);
    hr = ((save_fn)VT(pf, 6))(pf, L"C:\\PRB\\HAND.URL", TRUE);
    put("new: Save(C:\\PRB\\HAND.URL, TRUE) %08X\r\n", (UINT)hr);
    dump("C:\\PRB\\HAND.URL");
    ((rel_fn)VT(pf, 2))(pf);
    put("new: Release %u\r\n", ((rel_fn)VT(url, 2))(url));
    /* A third object: URLs with a query, a later "://" and a UNC path;
       SetPath(NULL); GetPath's find data; IShellLinkA's other setters
       and what Save writes of them; Save(NULL, FALSE). */
    url = 0;
    pf = 0;
    sl = 0;
    CoCreateInstance(&CLSID_InternetShortcut_, 0, CLSCTX_INPROC_SERVER,
                     &IID_IUniformResourceLocatorA_, &url);
    if (!url)
        goto end;
    seturl("http://example.com?id=1", 0);
    seturl("http://example.com#top", 0);
    seturl("mailto:a@example.com?body=see http://x.example", 0);
    seturl("\\\\server\\share\\f.htm", 0);
    ((qi_fn)VT(url, 0))(url, &IID_IShellLinkA_, &sl);
    if (sl) {
        typedef HRESULT(STDMETHODCALLTYPE * setpath_fn)(void *, const char *);
        typedef HRESULT(STDMETHODCALLTYPE * setstr_fn)(void *, const char *);
        typedef HRESULT(STDMETHODCALLTYPE * setword_fn)(void *, WORD);
        typedef HRESULT(STDMETHODCALLTYPE * setint_fn)(void *, int);
        typedef HRESULT(STDMETHODCALLTYPE * seticon_fn)(void *, const char *, int);
        WIN32_FIND_DATAA fd;
        unsigned char *b = (unsigned char *)&fd;
        DWORD i;
        hr = ((setpath_fn)VT(sl, 20))(sl, 0);
        put("third: SetPath(NULL) %08X\r\n", (UINT)hr);
        geturl("SetPath(NULL)");
        ((setpath_fn)VT(sl, 20))(sl, "http://d.example/");
        for (i = 0; i < sizeof fd; i++)
            b[i] = 0xCC;
        path[0] = 'x';
        path[1] = 0;
        hr = ((getpath_fn)VT(sl, 3))(sl, path, sizeof path, &fd, 0);
        put("third: GetPath with find data %08X \"%s\" attributes %08X size %u name \"%.20s\" byte0 %02X\r\n",
            (UINT)hr, path, (UINT)fd.dwFileAttributes, (UINT)fd.nFileSizeLow,
            fd.cFileName, b[0]);
        put("third: SetWorkingDirectory %08X\r\n", (UINT)((setstr_fn)VT(sl, 9))(sl, "C:\\WINDOWS"));
        put("third: SetHotkey %08X\r\n", (UINT)((setword_fn)VT(sl, 13))(sl, 0x0641));
        put("third: SetShowCmd %08X\r\n", (UINT)((setint_fn)VT(sl, 15))(sl, 3));
        put("third: SetIconLocation %08X\r\n",
            (UINT)((seticon_fn)VT(sl, 17))(sl, "C:\\WINDOWS\\NOTEPAD.EXE", 2));
        ((rel_fn)VT(sl, 2))(sl);
    }
    ((qi_fn)VT(url, 0))(url, &IID_IPersistFile_, &pf);
    if (pf) {
        hr = ((save_fn)VT(pf, 6))(pf, L"C:\\PRB\\THIRD.URL", TRUE);
        put("third: Save(C:\\PRB\\THIRD.URL, TRUE) %08X\r\n", (UINT)hr);
        dump("C:\\PRB\\THIRD.URL");
        seturl("http://e.example/", 0);
        put("third: IsDirty %08X\r\n", (UINT)((dirty_fn)VT(pf, 4))(pf));
        hr = ((save_fn)VT(pf, 6))(pf, 0, FALSE);
        put("third: Save(NULL, FALSE) %08X\r\n", (UINT)hr);
        put("third: IsDirty after %08X\r\n", (UINT)((dirty_fn)VT(pf, 4))(pf));
        dump("C:\\PRB\\THIRD.URL");
        ((rel_fn)VT(pf, 2))(pf);
    }
    put("third: Release %u\r\n", ((rel_fn)VT(url, 2))(url));
end:
    CoUninitialize();
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
