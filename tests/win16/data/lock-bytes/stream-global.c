#include <windows.h>
#include <string.h>
#define NONAMELESSUNION
#include <ole2.h>

typedef HRESULT (FAR PASCAL *Init)(void FAR *);
typedef void (FAR PASCAL *Uninit)(void);
typedef HRESULT (FAR PASCAL *CreateStream)(HGLOBAL, BOOL, LPSTREAM FAR *);
typedef HRESULT (FAR PASCAL *GetGlobal)(LPSTREAM, HGLOBAL FAR *);
typedef HANDLE (FAR PASCAL *Duplicate)(HANDLE, CLIPFORMAT, UINT);

static void report(HFILE log, LPCSTR name, DWORD status)
{
    char line[116];
    int length = wsprintf(line, "%s %08lX\r\n", name, status);
    _lwrite(log, line, length);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    HINSTANCE ole = LoadLibrary("OLE2.DLL");
    HFILE log;
    Init init;
    Uninit uninit;
    CreateStream create;
    GetGlobal global;
    Duplicate duplicate;
    LPSTREAM stream = 0, clone = 0;
    HGLOBAL handle = 0, copy = 0;
    LARGE_INTEGER back;
    ULARGE_INTEGER position;
    STATSTG stat;
    LPSTR bytes;
    DWORD count = 0;
    static char source[] = "Clipboard bytes";
    char output[24];
    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;
    if (ole < 32)
        return 1;
    init = (Init)GetProcAddress(ole, MAKEINTRESOURCE(2));
    uninit = (Uninit)GetProcAddress(ole, MAKEINTRESOURCE(3));
    create = (CreateStream)GetProcAddress(ole, MAKEINTRESOURCE(84));
    global = (GetGlobal)GetProcAddress(ole, MAKEINTRESOURCE(85));
    duplicate = (Duplicate)GetProcAddress(ole, MAKEINTRESOURCE(51));
    if (!init || !uninit || !create || !global || !duplicate)
        return 2;
    log = _lcreat("C:\\STREAM16.TXT", 0);
    if (log == HFILE_ERROR)
        return 3;
    report(log, "OleInitialize", (DWORD)init(0));
    report(log, "create stream", (DWORD)create(0, TRUE, &stream));
    if (stream) {
        report(log, "stream initial global", (DWORD)global(stream, &handle));
        report(log, "stream initial global size", GlobalSize(handle));
        report(log, "write stream", (DWORD)stream->lpVtbl->Write(stream, source, sizeof(source), &count));
        report(log, "write count", count);
        memset(&stat, 0, sizeof(stat));
        report(log, "stat", (DWORD)stream->lpVtbl->Stat(stream, &stat, STATFLAG_NONAME));
        report(log, "stat type", stat.type);
        report(log, "stat length", stat.cbSize.LowPart);
        report(log, "clone", (DWORD)stream->lpVtbl->Clone(stream, &clone));
        back.LowPart = 0;
        back.HighPart = 0;
        if (clone) {
            report(log, "clone position", (DWORD)clone->lpVtbl->Seek(clone, back, STREAM_SEEK_CUR, &position));
            report(log, "clone initial offset", position.LowPart);
            report(log, "seek clone to start", (DWORD)clone->lpVtbl->Seek(clone, back, STREAM_SEEK_SET, &position));
            memset(output, 0xcc, sizeof(output));
            report(log, "read clone with larger buffer",
                   (DWORD)clone->lpVtbl->Read(clone, output, sizeof(output), &count));
            report(log, "read clone count", count);
            report(log, "clone full text", !memcmp(source, output, sizeof(source)));
            report(log, "clone read leaves tail unchanged", (BYTE)output[sizeof(source)] == 0xcc);
            clone->lpVtbl->Release(clone);
        }
        report(log, "get stream global", (DWORD)global(stream, &handle));
        copy = duplicate(handle, CF_TEXT, 0);
        report(log, "duplicate copies into distinct global", copy != 0 && copy != handle);
        if (copy) {
            bytes = GlobalLock(copy);
            report(log, "duplicate preserves full text", bytes && !_fmemcmp(bytes, source, sizeof(source)));
            if (bytes)
                GlobalUnlock(copy);
            GlobalFree(copy);
        }
        report(log, "duplicate null input", duplicate(0, CF_TEXT, 0));
        report(log, "last stream Release", stream->lpVtbl->Release(stream));
        report(log, "stream global size after Release", GlobalSize(handle));
    }
    report(log, "done", 0);
    _lclose(log);
    uninit();
    return 0;
}
