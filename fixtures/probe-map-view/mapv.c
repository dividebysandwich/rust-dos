/* Where Windows 98 SE puts a view of a file mapping, and what lies just
   before it. Windows Installer 1.2 (INSTMSIA.EXE) maps WININIT.INI, empty
   when it isn't there yet, with CreateFileMappingA for its size plus the
   new lines, and reads the two bytes before the view (the end of the old
   text, at offset size - 2). This probe does the same with a new empty
   file and with other files and mappings, and logs the view's address,
   VirtualQuery of the view and of the byte before it, IsBadReadPtr of the
   two bytes before it, and those bytes when they can be read. Writes
   C:\MAPV\MAPV.TXT, then shuts Windows down. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static char text[16384];
static char *out = text;

static void save(void)
{
    DWORD written;
    HANDLE file;
    CreateDirectoryA("C:\\MAPV", NULL);
    file = CreateFileA("C:\\MAPV\\MAPV.TXT", GENERIC_WRITE, 0, NULL,
                       CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        WriteFile(file, text, (DWORD)(out - text), &written, NULL);
        CloseHandle(file);
    }
}

static void query(const char *what, DWORD at)
{
    MEMORY_BASIC_INFORMATION m;
    DWORD n = VirtualQuery((void *)at, &m, sizeof m);
    out += wsprintfA(out, "  %s %08lx: VirtualQuery = %lu, base %08lx, alloc %08lx, "
                     "alloc prot %lx, size %lx, state %lx, prot %lx, type %lx\r\n",
                     what, at, n, (DWORD)m.BaseAddress, (DWORD)m.AllocationBase,
                     m.AllocationProtect, m.RegionSize, m.State, m.Protect, m.Type);
}

/* The view's surroundings. */
static void around(BYTE *view)
{
    DWORD at = (DWORD)view;
    int bad = IsBadReadPtr(view - 2, 2);
    query("view", at);
    query("view-1", at - 1);
    query("view-0x10000", at - 0x10000);
    out += wsprintfA(out, "  IsBadReadPtr(view-2, 2) = %d\r\n", bad);
    if (!bad)
        out += wsprintfA(out, "  bytes at view-2: %02x %02x\r\n", view[-2], view[-1]);
    out += wsprintfA(out, "  IsBadWritePtr(view-2, 2) = %d\r\n", IsBadWritePtr(view - 2, 2));
    save();
}

/* A file opened as Windows Installer opens WININIT.INI: OPEN_ALWAYS,
   read and write, no sharing, sequential scan. `content` is written
   first when the file is new; the mapping is its size plus `extra`. */
static void file_case(const char *name, const char *content, DWORD extra, int unmap)
{
    HANDLE file, mapping;
    DWORD size, written;
    BYTE *view;
    out += wsprintfA(out, "%s (content %lu bytes, mapping size + %lu)\r\n", name,
                     content ? lstrlenA(content) : 0, extra);
    DeleteFileA(name);
    file = CreateFileA(name, GENERIC_READ | GENERIC_WRITE, 0, NULL, OPEN_ALWAYS,
                       FILE_ATTRIBUTE_NORMAL | FILE_FLAG_SEQUENTIAL_SCAN, NULL);
    if (file == INVALID_HANDLE_VALUE) {
        out += wsprintfA(out, "  CreateFileA failed %lu\r\n", GetLastError());
        save();
        return;
    }
    if (content) {
        WriteFile(file, content, lstrlenA(content), &written, NULL);
        SetFilePointer(file, 0, NULL, FILE_BEGIN);
    }
    size = GetFileSize(file, NULL);
    mapping = CreateFileMappingA(file, NULL, PAGE_READWRITE, 0, size + extra, NULL);
    out += wsprintfA(out, "  GetFileSize %lu, CreateFileMappingA %08lx (error %lu)\r\n",
                     size, (DWORD)mapping, GetLastError());
    if (!mapping) {
        CloseHandle(file);
        save();
        return;
    }
    view = (BYTE *)MapViewOfFile(mapping, FILE_MAP_WRITE, 0, 0, 0);
    out += wsprintfA(out, "  MapViewOfFile %08lx (error %lu)\r\n", (DWORD)view,
                     GetLastError());
    if (view) {
        around(view);
        if (unmap)
            UnmapViewOfFile(view);
    }
    if (unmap) {
        CloseHandle(mapping);
        CloseHandle(file);
    }
    save();
}

static void pagefile_case(DWORD size)
{
    HANDLE mapping;
    BYTE *view;
    mapping = CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, PAGE_READWRITE, 0, size,
                                 NULL);
    out += wsprintfA(out, "page file mapping of %lx bytes: %08lx\r\n", size,
                     (DWORD)mapping);
    if (!mapping)
        return;
    view = (BYTE *)MapViewOfFile(mapping, FILE_MAP_WRITE, 0, 0, 0);
    out += wsprintfA(out, "  MapViewOfFile %08lx\r\n", (DWORD)view);
    if (view)
        around(view);
}

void entry(void)
{
    out += wsprintfA(out, "GetVersion %08lx\r\n", GetVersion());
    save();
    /* Windows Installer's case: a new, empty file, mapped for 0x4A bytes. */
    file_case("C:\\MAPV\\EMPTY1.INI", NULL, 0x4A, 1);
    /* The same again, and once more while the first stays mapped. */
    file_case("C:\\MAPV\\EMPTY2.INI", NULL, 0x4A, 0);
    file_case("C:\\MAPV\\EMPTY3.INI", NULL, 0x4A, 0);
    /* A file with text. */
    file_case("C:\\MAPV\\TEXT.INI", "[rename]\r\nNUL=C:\\X.TMP\r\n", 0x4A, 1);
    /* Larger mappings. */
    file_case("C:\\MAPV\\BIG.INI", NULL, 0x12345, 1);
    pagefile_case(0x1000);
    pagefile_case(0x20000);
    out += wsprintfA(out, "done\r\n");
    save();
    ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
    ExitProcess(0);
}
