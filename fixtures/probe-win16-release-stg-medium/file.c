#include <windows.h>
#include <ole2.h>
#include <stdio.h>
#include <string.h>

static const char name[] = "C:\\PRB\\FNAME.TMP";
static const char output[] = "C:\\PRB\\MFILE.TXT";
static IMalloc FAR *allocator;
static char FAR *path;
static STGMEDIUM medium;
static ULONG before, after;
static int owns_before, owns_after;

int PASCAL WinMain(HINSTANCE parent, HINSTANCE previous, LPSTR cmd, int show)
{
    FILE *file;
    FILE *log;
    int exists;
    (void)parent;
    (void)previous;
    (void)cmd;
    (void)show;
    log = fopen(output, "w");
    if (!log)
        return 1;
    fputs("begin\n", log);
    fclose(log);
    if (FAILED(OleInitialize(NULL)) ||
        FAILED(CoGetMalloc(MEMCTX_TASK, &allocator)))
        return 2;
    file = fopen(name, "w");
    if (!file)
        return 3;
    fputs("probe file\n", file);
    fclose(file);
    path = (char FAR *)allocator->lpVtbl->Alloc(allocator, sizeof(name));
    if (!path)
        return 4;
    _fstrcpy(path, name);
    memset(&medium, 0, sizeof(medium));
    medium.tymed = TYMED_FILE;
    medium.lpszFileName = path;
    before = allocator->lpVtbl->GetSize(allocator, path);
    owns_before = allocator->lpVtbl->DidAlloc(allocator, path);
    log = fopen(output, "a");
    if (!log)
        return 5;
    fprintf(log, "before size=%lu owns=%d name=%d\n",
            before, owns_before, _fstrcmp(path, name) == 0);
    fclose(log);
    ReleaseStgMedium(&medium);
    after = allocator->lpVtbl->GetSize(allocator, path);
    owns_after = allocator->lpVtbl->DidAlloc(allocator, path);
    file = fopen(name, "r");
    exists = file != NULL;
    if (file)
        fclose(file);
    log = fopen(output, "a");
    if (!log)
        return 6;
    fprintf(log, "after type=%lu same=%d null=%d exists=%d size=%lu owns=%d name=%d\n",
            medium.tymed, medium.lpszFileName == path,
            medium.lpszFileName == NULL, exists, after, owns_after,
            owns_after == 1 && _fstrcmp(path, name) == 0);
    fputs("done\n", log);
    fclose(log);
    if (exists)
        remove(name);
    if (owns_after == 1)
        allocator->lpVtbl->Free(allocator, path);
    allocator->lpVtbl->Release(allocator);
    OleUninitialize();
    return 0;
}
