/* STAPROBE: which thread runs the methods of an object of a
 * single-threaded apartment when another thread calls it through
 * CoMarshalInterThreadInterfaceInStream and
 * CoGetInterfaceAndReleaseStream, as InstallShield 6's engine calls its
 * user interface object, and what the same thread gets back when it
 * unmarshals its own object. Also when the object is released after
 * a proxy's last Release, and what a proxy gives once the object's
 * thread has called CoUninitialize. The object's
 * IDispatch::GetTypeInfoCount gives the id of the thread it runs in;
 * IDispatch's calls go through OLE Automation's proxy, which Windows
 * has without a type library.
 * The results go to staprobe.txt in the current folder.
 *
 * win98-sta-marshal.txt has what it wrote on Windows 98 SE, booted in
 * rust-dos. The thread ids differ from run to run, so the probe prints
 * which thread each one is.
 *
 * Built with MinGW: i686-w64-mingw32-gcc -O2 -o staprobe.exe
 * win98-sta-marshal.c -lole32 -luuid (OpenWatcom builds it too). */
#include <windows.h>
#include <ole2.h>
#include <stdio.h>

static FILE *out;
static DWORD main_tid, object_tid;
static IStream *stream;
static HANDLE marshalled, ended, go_on;
static LONG refs = 1;

static HRESULT WINAPI query(IDispatch *this, REFIID iid, void **p)
{
    if (IsEqualIID(iid, &IID_IUnknown) || IsEqualIID(iid, &IID_IDispatch)) {
        *p = this;
        InterlockedIncrement(&refs);
        return S_OK;
    }
    *p = NULL;
    return E_NOINTERFACE;
}

static ULONG WINAPI add_ref(IDispatch *this) { return InterlockedIncrement(&refs); }
static ULONG WINAPI release(IDispatch *this) { return InterlockedDecrement(&refs); }

/* The thread the call runs in. */
static HRESULT WINAPI count(IDispatch *this, UINT *n)
{
    *n = GetCurrentThreadId();
    return S_OK;
}

static HRESULT WINAPI type_info(IDispatch *this, UINT i, LCID l, ITypeInfo **t)
{
    return E_NOTIMPL;
}

static HRESULT WINAPI ids(IDispatch *this, REFIID iid, LPOLESTR *names, UINT n, LCID l,
                          DISPID *id)
{
    return E_NOTIMPL;
}

static HRESULT WINAPI invoke(IDispatch *this, DISPID id, REFIID iid, LCID l, WORD flags,
                             DISPPARAMS *params, VARIANT *result, EXCEPINFO *e, UINT *arg)
{
    return E_NOTIMPL;
}

static IDispatchVtbl vtbl = {query, add_ref, release, count, type_info, ids, invoke};
static IDispatch object = {&vtbl};

static const char *who(DWORD tid)
{
    if (tid == main_tid) return "the calling thread";
    if (tid == object_tid) return "the object's thread";
    return "another thread";
}

/* The object's thread: its apartment, the object marshalled for the
 * main thread, then messages until WM_QUIT. With `stay`, it then tells
 * the main thread its apartment has ended and waits to be let go. */
static DWORD WINAPI object_thread(void *stay)
{
    MSG msg;
    HRESULT hr;
    CoInitialize(NULL);
    object_tid = GetCurrentThreadId();
    hr = CoMarshalInterThreadInterfaceInStream(&IID_IDispatch, (IUnknown *)&object, &stream);
    fprintf(out, "CoMarshalInterThreadInterfaceInStream: %08lx\n", hr);
    SetEvent(marshalled);
    while (GetMessageA(&msg, NULL, 0, 0)) DispatchMessageA(&msg);
    CoUninitialize();
    if (stay) {
        SetEvent(ended);
        WaitForSingleObject(go_on, INFINITE);
    }
    return 0;
}

int main(void)
{
    IDispatch *p = NULL;
    IStream *own = NULL;
    UINT tid = 0;
    HRESULT hr;
    DWORD id;
    HANDLE thread;
    out = fopen("staprobe.txt", "w");
    fprintf(out, "Windows %08lx\n", GetVersion());
    CoInitialize(NULL);
    main_tid = GetCurrentThreadId();

    /* Another thread's object. */
    marshalled = CreateEventA(NULL, FALSE, FALSE, NULL);
    ended = CreateEventA(NULL, FALSE, FALSE, NULL);
    go_on = CreateEventA(NULL, FALSE, FALSE, NULL);
    thread = CreateThread(NULL, 0, object_thread, NULL, 0, &id);
    WaitForSingleObject(marshalled, INFINITE);
    hr = CoGetInterfaceAndReleaseStream(stream, &IID_IDispatch, (void **)&p);
    fprintf(out, "CoGetInterfaceAndReleaseStream: %08lx, %s\n", hr,
            p == &object ? "the object itself" : p ? "another pointer" : "NULL");
    if (p) {
        hr = p->lpVtbl->GetTypeInfoCount(p, &tid);
        fprintf(out, "GetTypeInfoCount from the main thread: %08lx, ran in %s\n", hr, who(tid));
        p->lpVtbl->Release(p);
        fprintf(out, "references when the proxy's Release returned: %ld\n", refs);
    }
    PostThreadMessageA(id, WM_QUIT, 0, 0);
    WaitForSingleObject(thread, INFINITE);

    /* An object whose thread has left COM, and lives on. */
    p = NULL;
    thread = CreateThread(NULL, 0, object_thread, (void *)1, 0, &id);
    WaitForSingleObject(marshalled, INFINITE);
    hr = CoGetInterfaceAndReleaseStream(stream, &IID_IDispatch, (void **)&p);
    fprintf(out, "unmarshalled again: %08lx\n", hr);
    PostThreadMessageA(id, WM_QUIT, 0, 0);
    WaitForSingleObject(ended, INFINITE);
    fprintf(out, "references after its CoUninitialize: %ld\n", refs);
    if (p) {
        hr = p->lpVtbl->GetTypeInfoCount(p, &tid);
        fprintf(out, "GetTypeInfoCount through the proxy then: %08lx\n", hr);
        p->lpVtbl->Release(p);
    }
    SetEvent(go_on);
    WaitForSingleObject(thread, INFINITE);

    /* The thread's own object. */
    p = NULL;
    hr = CoMarshalInterThreadInterfaceInStream(&IID_IDispatch, (IUnknown *)&object, &own);
    fprintf(out, "own object marshalled: %08lx\n", hr);
    hr = CoGetInterfaceAndReleaseStream(own, &IID_IDispatch, (void **)&p);
    fprintf(out, "own object unmarshalled: %08lx, %s\n", hr,
            p == &object ? "the object itself" : p ? "another pointer" : "NULL");
    if (p) p->lpVtbl->Release(p);
    fprintf(out, "references left: %ld\n", refs);
    CoUninitialize();
    fclose(out);
    return 0;
}
