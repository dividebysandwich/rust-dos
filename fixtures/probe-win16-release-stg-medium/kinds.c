#include <windows.h>
#include <ole2.h>
#include <stddef.h>
#include <stdio.h>
#include <string.h>

static const char output[] = "C:\\PRB\\MKINDS.TXT";
static const char storage_name[] = "C:\\PRB\\STORAGE.TMP";
static STGMEDIUM medium;
static IStream FAR *stream;
static IStorage FAR *storage;
static HGLOBAL stream_handle;
static BITMAP info;

static void reset(DWORD kind)
{
    memset(&medium, 0, sizeof(medium));
    medium.tymed = kind;
}

static void stream_case(void)
{
    FILE *log;
    HRESULT hr = CreateStreamOnHGlobal(0, TRUE, &stream);
    ULONG before, remaining;
    if (FAILED(hr) || !stream)
        return;
    if (FAILED(GetHGlobalFromStream(stream, &stream_handle)))
        stream_handle = 0;
    before = stream->lpVtbl->AddRef(stream);
    reset(TYMED_ISTREAM);
    medium.pstm = stream;
    ReleaseStgMedium(&medium);
    remaining = stream->lpVtbl->Release(stream);
    log = fopen(output, "a");
    if (log) {
        fprintf(log, "stream type=%lu same=%d refs=%lu/%lu\n",
                medium.tymed, medium.pstm == stream, before, remaining);
        fclose(log);
    }
    if (remaining)
        stream->lpVtbl->Release(stream);
}

static void storage_case(void)
{
    FILE *log;
    ULONG before, remaining;
    HRESULT hr = StgCreateDocfile(storage_name,
        STGM_CREATE | STGM_READWRITE | STGM_SHARE_EXCLUSIVE | STGM_DELETEONRELEASE,
        0, &storage);
    if (FAILED(hr) || !storage)
        return;
    before = storage->lpVtbl->AddRef(storage);
    reset(TYMED_ISTORAGE);
    medium.pstg = storage;
    ReleaseStgMedium(&medium);
    remaining = storage->lpVtbl->Release(storage);
    log = fopen(output, "a");
    if (log) {
        fprintf(log, "storage type=%lu same=%d refs=%lu/%lu\n",
                medium.tymed, medium.pstg == storage, before, remaining);
        fclose(log);
    }
    if (remaining)
        storage->lpVtbl->Release(storage);
}

static void bitmap_case(void)
{
    HBITMAP object = CreateBitmap(2, 2, 1, 1, NULL);
    int before = GetObject(object, sizeof(info), &info);
    int after;
    FILE *log;
    reset(TYMED_GDI);
    medium.hGlobal = object;
    ReleaseStgMedium(&medium);
    after = GetObject(object, sizeof(info), &info);
    log = fopen(output, "a");
    if (log) {
        fprintf(log, "bitmap type=%lu same=%d bytes=%d/%d\n",
                medium.tymed, medium.hGlobal == object, before, after);
        fclose(log);
    }
    if (after)
        DeleteObject(object);
}

static void metafile_case(void)
{
    FILE *log;
    HDC dc;
    static HGLOBAL picture_handle;
    static HMETAFILE metafile;
    static DWORD size_before, size_after;
    static int copy_before, copy_after;
    HMETAFILE duplicate;
    METAFILEPICT FAR *picture;
    dc = CreateMetaFile(NULL);
    if (!dc)
        return;
    MoveTo(dc, 0, 0);
    LineTo(dc, 4, 4);
    metafile = CloseMetaFile(dc);
    if (!metafile)
        return;
    duplicate = CopyMetaFile(metafile, NULL);
    copy_before = duplicate != 0;
    if (duplicate)
        DeleteMetaFile(duplicate);
    picture_handle = GlobalAlloc(GMEM_MOVEABLE, sizeof(METAFILEPICT));
    picture = (METAFILEPICT FAR *)GlobalLock(picture_handle);
    if (!picture)
        return;
    picture->mm = MM_ANISOTROPIC;
    picture->xExt = 4;
    picture->yExt = 4;
    picture->hMF = metafile;
    GlobalUnlock(picture_handle);
    size_before = GlobalSize(picture_handle);
    memset(&medium, 0, sizeof(medium));
    medium.tymed = TYMED_MFPICT;
    medium.hGlobal = picture_handle;
    ReleaseStgMedium(&medium);
    size_after = GlobalSize(picture_handle);
    duplicate = CopyMetaFile(metafile, NULL);
    copy_after = duplicate != 0;
    if (duplicate)
        DeleteMetaFile(duplicate);
    log = fopen(output, "a");
    if (!log)
        return;
    fprintf(log, "metafile type=%lu same=%d size=%lu/%lu copy=%d/%d\n",
            medium.tymed, medium.hGlobal == picture_handle,
            size_before, size_after, copy_before, copy_after);
    fputs("done\n", log);
    fclose(log);
}

int PASCAL WinMain(HINSTANCE parent, HINSTANCE previous, LPSTR cmd, int show)
{
    FILE *log;
    (void)parent;
    (void)previous;
    (void)cmd;
    (void)show;
    log = fopen(output, "w");
    if (!log)
        return 1;
    fprintf(log, "size=%u type=%u data=%u owner=%u handle=%u\n",
            (unsigned)sizeof(medium), (unsigned)offsetof(STGMEDIUM, tymed),
            (unsigned)offsetof(STGMEDIUM, hGlobal),
            (unsigned)offsetof(STGMEDIUM, pUnkForRelease),
            (unsigned)sizeof(medium.hGlobal));
    fclose(log);
    if (FAILED(OleInitialize(NULL)))
        return 2;
    stream_case();
    storage_case();
    bitmap_case();
    metafile_case();
    OleUninitialize();
    return 0;
}
