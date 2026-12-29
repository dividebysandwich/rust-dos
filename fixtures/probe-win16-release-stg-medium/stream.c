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
    FILE *log = fopen("C:\\PRB\\MSTREAM.TXT", "a");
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
    (void)parent;
    (void)previous;
    (void)cmd;
    (void)show;
    log = fopen("C:\\PRB\\MSTREAM.TXT", "w");
    if (!log)
        return 1;
    fputs("begin\n", log);
    fclose(log);
    hr = OleInitialize(NULL);
    log = fopen("C:\\PRB\\MSTREAM.TXT", "a");
    if (!log)
        return 2;
    fprintf(log, "initialize=%08lX\n", (unsigned long)hr);
    fclose(log);
    if (FAILED(hr))
        return 3;
    memset(&medium, 0, sizeof(medium));
    medium.tymed = TYMED_ISTREAM;
    medium.pstm = (IStream FAR *)&owner;
    ReleaseStgMedium(&medium);
    log = fopen("C:\\PRB\\MSTREAM.TXT", "a");
    if (!log)
        return 4;
    fprintf(log, "stream type=%lu data=%d owner=%d releases=%u queries=%u\n",
            medium.tymed, medium.pstm != NULL, medium.pUnkForRelease != NULL,
            releases, queries);
    OleUninitialize();
    fputs("done\n", log);
    fclose(log);
    return 0;
}
