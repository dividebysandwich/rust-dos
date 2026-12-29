#include <windows.h>
#include <ole2.h>
#include <stdio.h>
#include <string.h>

static STGMEDIUM medium;
static WORD releases;
static WORD queries;

static HRESULT STDMETHODCALLTYPE query(IUnknown FAR *object, REFIID iid,
                                       void FAR * FAR *out)
{
    ++queries;
    if (iid->Data1 == 0 && iid->Data2 == 0 && iid->Data3 == 0) {
        *out = object;
        return S_OK;
    }
    *out = 0;
    return E_NOINTERFACE;
}

static ULONG STDMETHODCALLTYPE retain(IUnknown FAR *object)
{
    (void)object;
    return 2;
}

static ULONG STDMETHODCALLTYPE __loadds release(IUnknown FAR *object)
{
    FILE *log = fopen("C:\\PRB\\MOWNER.TXT", "a");
    (void)object;
    ++releases;
    if (log) {
        fprintf(log, "release type=%lu data=%d owner=%d\n",
                medium.tymed, medium.hGlobal != 0,
                medium.pUnkForRelease != NULL);
        fclose(log);
    }
    return 1;
}

static IUnknownVtbl methods = { query, retain, release };
static IUnknown owner = { &methods };

int PASCAL WinMain(HINSTANCE parent, HINSTANCE previous, LPSTR cmd, int show)
{
    FILE *log;
    HRESULT hr;
    static HGLOBAL handle;
    static DWORD size_before;
    static DWORD size_after;
    unsigned mode;
    (void)parent;
    (void)previous;
    (void)cmd;
    (void)show;
    log = fopen("C:\\PRB\\MOWNER.TXT", "w");
    if (!log)
        return 1;
    fputs("begin\n", log);
    fclose(log);
    hr = OleInitialize(NULL);
    log = fopen("C:\\PRB\\MOWNER.TXT", "a");
    if (!log)
        return 2;
    fprintf(log, "initialize=%08lX\n", (unsigned long)hr);
    fclose(log);
    if (FAILED(hr))
        return 3;
    for (mode = 0; mode < 2; ++mode) {
        handle = GlobalAlloc(GMEM_MOVEABLE, 16);
        size_before = GlobalSize(handle);
        memset(&medium, 0, sizeof(medium));
        medium.tymed = TYMED_HGLOBAL;
        medium.hGlobal = handle;
        if (mode)
            medium.pUnkForRelease = (IUnknown FAR *)&owner;
        log = fopen("C:\\PRB\\MOWNER.TXT", "a");
        if (!log)
            return 4;
        fprintf(log, "before mode=%u size=%lu owner=%d\n",
                mode, (unsigned long)size_before, medium.pUnkForRelease != NULL);
        fclose(log);
        ReleaseStgMedium(&medium);
        size_after = GlobalSize(handle);
        log = fopen("C:\\PRB\\MOWNER.TXT", "a");
        if (!log)
            return 5;
        fprintf(log, "after type=%lu data=%d owner=%d size=%lu releases=%u queries=%u\n",
                medium.tymed, medium.hGlobal != 0, medium.pUnkForRelease != NULL,
                (unsigned long)size_after, releases, queries);
        fclose(log);
        if (size_after)
            GlobalFree(handle);
    }
    log = fopen("C:\\PRB\\MOWNER.TXT", "a");
    if (!log)
        return 6;
    OleUninitialize();
    fputs("done\n", log);
    fclose(log);
    return 0;
}
