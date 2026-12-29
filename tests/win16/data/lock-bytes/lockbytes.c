#include <windows.h>
#include <string.h>
#define NONAMELESSUNION
#include <ole2.h>

typedef HRESULT (FAR PASCAL *Init)(void FAR *);
typedef void (FAR PASCAL *Uninit)(void);
typedef HRESULT (FAR PASCAL *CreateBytes)(HGLOBAL, BOOL, LPLOCKBYTES FAR *);
typedef HRESULT (FAR PASCAL *GetGlobal)(LPLOCKBYTES, HGLOBAL FAR *);
typedef HRESULT (FAR PASCAL *CreateStorage)(LPLOCKBYTES, DWORD, DWORD, LPSTORAGE FAR *);
typedef HRESULT (FAR PASCAL *IsStorage)(LPLOCKBYTES);
typedef HRESULT (FAR PASCAL *ClassStorage)(LPSTORAGE, LPCLSID);
typedef HRESULT (FAR PASCAL *OpenStorage)(
    LPLOCKBYTES, LPSTORAGE, DWORD, SNB, DWORD, LPSTORAGE FAR *);

static void report(HFILE log, LPCSTR name, DWORD status)
{
    char line[116];
    int length = wsprintf(line, "%s %08lX\r\n", name, status);
    _lwrite(log, line, length);
}

static ULARGE_INTEGER offset(DWORD low)
{
    ULARGE_INTEGER position;
    position.LowPart = low;
    position.HighPart = 0;
    return position;
}

static void exercise_bytes(HFILE log, CreateBytes create, GetGlobal global)
{
    LPLOCKBYTES object = 0;
    HGLOBAL handle = 0, same = 0;
    char buffer[12], data[] = "ABCD";
    STATSTG stats;
    DWORD count = 0;
    HRESULT status;

    status = create(0, FALSE, &object);
    report(log, "create with null handle", (DWORD)status);
    if (status != 0 || !object)
        return;
    report(log, "global for new object", (DWORD)global(object, &handle));
    report(log, "created handle is nonzero", handle != 0);
    report(log, "new global size", GlobalSize(handle));
    memset(&stats, 0, sizeof(stats));
    report(log, "new Stat", (DWORD)object->lpVtbl->Stat(object, &stats, STATFLAG_NONAME));
    report(log, "new Stat type", stats.type);
    report(log, "new Stat size", stats.cbSize.LowPart);
    report(log, "write at 3",
           (DWORD)object->lpVtbl->WriteAt(object, offset(3), data, 4, &count));
    report(log, "written byte count", count);
    report(log, "global after write", (DWORD)global(object, &same));
    report(log, "same movable handle", handle == same);
    memset(buffer, 0xcc, sizeof(buffer));
    count = 0;
    report(log, "read 12 from 0",
           (DWORD)object->lpVtbl->ReadAt(object, offset(0), buffer, sizeof(buffer), &count));
    report(log, "short read byte count", count);
    report(log, "data at write offset", !memcmp(buffer + 3, data, 4));
    report(log, "read leaves bytes past end untouched", (BYTE)buffer[7] == 0xcc);
    report(log, "write gap is zero", buffer[0] == 0 && buffer[1] == 0 && buffer[2] == 0);
    report(log, "shrink to 5", (DWORD)object->lpVtbl->SetSize(object, offset(5)));
    report(log, "shrunken Stat", (DWORD)object->lpVtbl->Stat(object, &stats, STATFLAG_NONAME));
    report(log, "shrunken Stat size", stats.cbSize.LowPart);
    report(log, "Flush", (DWORD)object->lpVtbl->Flush(object));
    report(log, "LockRegion",
           (DWORD)object->lpVtbl->LockRegion(object, offset(0), offset(2), LOCK_EXCLUSIVE));
    report(log, "UnlockRegion",
           (DWORD)object->lpVtbl->UnlockRegion(object, offset(0), offset(2), LOCK_EXCLUSIVE));
    report(log, "last Release with delete clear", object->lpVtbl->Release(object));
    report(log, "retained global flags", GlobalFlags(handle));
    report(log, "retained global size after Release", GlobalSize(handle));
    if (handle)
        GlobalFree(handle);

    handle = GlobalAlloc(GMEM_MOVEABLE, 19);
    if (handle) {
        status = create(handle, TRUE, &object);
        report(log, "create around existing global", (DWORD)status);
        if (!status && object) {
            report(log, "existing Stat",
                   (DWORD)object->lpVtbl->Stat(object, &stats, STATFLAG_NONAME));
            report(log, "existing Stat size", stats.cbSize.LowPart);
            report(log, "last Release with delete set", object->lpVtbl->Release(object));
            report(log, "existing global flags after release",
                   GlobalFlags(handle));
            report(log, "deleted global size after Release", GlobalSize(handle));
        } else {
            GlobalFree(handle);
        }
    }
}


static DWORD contains_payload(LPLOCKBYTES bytes, const char *payload, DWORD size)
{
    static char buffer[8192];
    DWORD read = 0, i;
    if (bytes->lpVtbl->ReadAt(bytes, offset(0), buffer, sizeof(buffer), &read))
        return 2;
    for (i = 0; i + size <= read; ++i) {
        if (!memcmp(buffer + i, payload, size))
            return 1;
    }
    return 0;
}

static void exercise_doc(HFILE log, CreateBytes create,
                         CreateStorage storage, IsStorage is_storage, OpenStorage open,
                         ClassStorage write_class, ClassStorage read_class)
{
    LPLOCKBYTES bytes = 0;
    LPSTORAGE doc = 0;
    LPSTREAM stream = 0;
    static char name[] = "Payload";
    static char data[] = "Bricks";
    static CLSID class = {0x11223344, 0x5566, 0x7788, {0, 1, 2, 3, 4, 5, 6, 7}};
    CLSID observed;
    char header[8], payload[12];
    DWORD count = 0;
    HRESULT status;
    const DWORD mode = STGM_CREATE | STGM_READWRITE | STGM_SHARE_EXCLUSIVE;

    status = create(0, TRUE, &bytes);
    report(log, "create bytes for compound storage", (DWORD)status);
    if (status || !bytes)
        return;
    report(log, "empty bytes IsStorage", (DWORD)is_storage(bytes));
    status = storage(bytes, mode, 0, &doc);
    report(log, "create compound storage", (DWORD)status);
    if (!status && doc) {
        report(log, "write class to compound storage", (DWORD)write_class(doc, &class));
        memset(&observed, 0, sizeof(observed));
        report(log, "read class before commit", (DWORD)read_class(doc, &observed));
        report(log, "class matches before commit", !memcmp(&class, &observed, sizeof(class)));
        status = doc->lpVtbl->CreateStream(
            doc, name, STGM_WRITE | STGM_SHARE_EXCLUSIVE, 0, 0, &stream);
        report(log, "create named stream", (DWORD)status);
        if (!status && stream) {
            report(log, "write named stream",
                   (DWORD)stream->lpVtbl->Write(stream, data, sizeof(data), &count));
            report(log, "named stream byte count", count);
            report(log, "payload visible before stream release",
                   contains_payload(bytes, data, sizeof(data)));
            stream->lpVtbl->Release(stream);
        }
        report(log, "payload visible before storage commit",
               contains_payload(bytes, data, sizeof(data)));
        report(log, "commit compound storage", (DWORD)doc->lpVtbl->Commit(doc, 0));
        report(log, "payload visible after storage commit",
               contains_payload(bytes, data, sizeof(data)));
        doc->lpVtbl->Release(doc);
    }
    report(log, "compound bytes IsStorage", (DWORD)is_storage(bytes));
    memset(header, 0, sizeof(header));
    report(log, "read compound header",
           (DWORD)bytes->lpVtbl->ReadAt(bytes, offset(0), header, sizeof(header), &count));
    report(log, "compound header byte count", count);
    report(log, "compound header signature",
           (BYTE)header[0] == 0xd0 && (BYTE)header[1] == 0xcf &&
           (BYTE)header[2] == 0x11 && (BYTE)header[3] == 0xe0);

    doc = 0;
    stream = 0;
    status = open(bytes, 0, STGM_READ | STGM_SHARE_EXCLUSIVE, 0, 0, &doc);
    report(log, "reopen compound storage", (DWORD)status);
    if (!status && doc) {
        memset(&observed, 0, sizeof(observed));
        report(log, "read committed class", (DWORD)read_class(doc, &observed));
        report(log, "class survives reopen", !memcmp(&class, &observed, sizeof(class)));
        status = doc->lpVtbl->OpenStream(doc, name, 0,
                                         STGM_READ | STGM_SHARE_EXCLUSIVE, 0, &stream);
        report(log, "open committed stream", (DWORD)status);
        if (!status && stream) {
            count = 0;
            memset(payload, 0xcc, sizeof(payload));
            status = stream->lpVtbl->Read(stream, payload, sizeof(payload), &count);
            report(log, "read committed stream", (DWORD)status);
            report(log, "committed stream byte count", count);
            report(log, "payload survives reopen", count == sizeof(data) &&
                   !memcmp(payload, data, sizeof(data)));
            stream->lpVtbl->Release(stream);
        }
        bytes->lpVtbl->AddRef(bytes);
        report(log, "bytes references while open", bytes->lpVtbl->Release(bytes));
        doc->lpVtbl->Release(doc);
    }
    bytes->lpVtbl->AddRef(bytes);
    report(log, "bytes references after closing storage", bytes->lpVtbl->Release(bytes));
    report(log, "last bytes Release", bytes->lpVtbl->Release(bytes));
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    HINSTANCE ole = LoadLibrary("OLE2.DLL"), stg = LoadLibrary("STORAGE.DLL");
    HFILE log;
    Init init;
    Uninit uninit;
    CreateBytes create;
    GetGlobal global;
    CreateStorage storage;
    IsStorage is_storage;
    OpenStorage open;
    ClassStorage write_class, read_class;
    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;
    if (ole < 32 || stg < 32)
        return 1;
    init = (Init)GetProcAddress(ole, MAKEINTRESOURCE(2));
    uninit = (Uninit)GetProcAddress(ole, MAKEINTRESOURCE(3));
    create = (CreateBytes)GetProcAddress(ole, MAKEINTRESOURCE(54));
    global = (GetGlobal)GetProcAddress(ole, MAKEINTRESOURCE(55));
    storage = (CreateStorage)GetProcAddress(stg, MAKEINTRESOURCE(2));
    is_storage = (IsStorage)GetProcAddress(stg, MAKEINTRESOURCE(6));

    open = (OpenStorage)GetProcAddress(stg, MAKEINTRESOURCE(4));
    write_class = (ClassStorage)GetProcAddress(ole, MAKEINTRESOURCE(19));
    read_class = (ClassStorage)GetProcAddress(ole, MAKEINTRESOURCE(18));
    if (!init || !uninit || !create || !global || !storage ||
        !is_storage || !open || !write_class || !read_class)
        return 2;
    log = _lcreat("C:\\LOCKBYTE.TXT", 0);
    if (log == HFILE_ERROR)
        return 3;
    report(log, "OleInitialize", (DWORD)init(0));
    exercise_bytes(log, create, global);
    exercise_doc(log, create, storage, is_storage, open, write_class, read_class);
    report(log, "done", 0);
    _lclose(log);
    uninit();
    return 0;
}
