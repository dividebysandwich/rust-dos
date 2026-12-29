#include <windows.h>
#include <ole2.h>
#include <stdio.h>
#include <string.h>

static STGMEDIUM medium;
static WORD queries;
static WORD retains;
static WORD releases;
static ULONG refs = 1;

static HRESULT STDMETHODCALLTYPE __loadds query(IUnknown FAR *object,
                                                 REFIID iid, void FAR * FAR *out)
{
    ++queries;
    if (iid->Data1 == 0 && iid->Data2 == 0 && iid->Data3 == 0) {
        *out = object;
        ++refs;
        return S_OK;
    }
    *out = 0;
    return E_NOINTERFACE;
}

static ULONG STDMETHODCALLTYPE __loadds retain(IUnknown FAR *object)
{
    (void)object;
    ++retains;
    return ++refs;
}

static ULONG STDMETHODCALLTYPE __loadds release(IUnknown FAR *object)
{
    (void)object;
    ++releases;
    return --refs;
}

static IUnknownVtbl methods = { query, retain, release };
static IUnknown owner = { &methods };

int PASCAL WinMain(HINSTANCE parent, HINSTANCE previous, LPSTR cmd, int show)
{
    static const char filename[] = "C:\\PRB\\MWIDTH.TXT";
    static const DWORD types[] = { TYMED_HGLOBAL, TYMED_HGLOBAL,
                                   TYMED_NULL, 0xA55A0001UL };
    static HGLOBAL handle;
    static DWORD size_before, size_after;
    static IUnknown FAR *owner_before;
    FILE *log;
    unsigned mode;
    (void)parent;
    (void)previous;
    (void)cmd;
    (void)show;
    log = fopen(filename, "w");
    if (!log)
        return 1;
    fputs("begin\n", log);
    fclose(log);
    if (FAILED(OleInitialize(NULL)))
        return 2;
    for (mode = 0; mode < 4; ++mode) {
        memset(&medium, 0, sizeof(medium));
        if (mode != 2)
            handle = GlobalAlloc(GMEM_MOVEABLE, 16);
        else
            handle = 0;
        medium.tymed = types[mode];
        medium.hGlobal = handle;
        medium.pUnkForRelease = mode == 1 || mode == 3 ? &owner : 0;
        owner_before = medium.pUnkForRelease;
        size_before = handle ? GlobalSize(handle) : 0;
        ReleaseStgMedium(&medium);
        size_after = handle ? GlobalSize(handle) : 0;
        log = fopen(filename, "a");
        if (!log)
            return 3;
        fprintf(log, "in=%08lX out=%08lX same-handle=%d same-owner=%d"
                     " size=%lu/%lu QI=%u AddRef=%u Release=%u\n",
                types[mode], medium.tymed, medium.hGlobal == handle,
                medium.pUnkForRelease == owner_before, size_before, size_after,
                queries, retains, releases);
        fclose(log);
        if (size_after)
            GlobalFree(handle);
    }
    OleUninitialize();
    log = fopen(filename, "a");
    if (!log)
        return 4;
    fputs("done\n", log);
    fclose(log);
    return 0;
}
