/* SACAB.EXE: what Windows 98 SE's SETUPAPI.DLL gives for the two
   functions that DirectX 9.0c's DSETUP32.DLL looks up beside those
   probe-setupapi covers (#2830): SetupIterateCabinetA, without which it
   gives up loading SETUPAPI, and SetupGetInfInformationA. The
   probe writes its own cabinets (cabs.h, made by mkcab.py) and INF
   files, makes each call, and logs what it returned, the last error, each
   notification its callback got, and the files it got. Writes
   C:\SACAB\SACAB.TXT. Built without the C runtime (build.cmd). */
#include <windows.h>
#include <setupapi.h>
#include "cabs.h"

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

static void write_bytes(const char *path, const void *data, DWORD n)
{
    DWORD w;
    HANDLE h = CreateFileA(path, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    WriteFile(h, data, n, &w, 0);
    CloseHandle(h);
}

static void write_file(const char *path, const char *text)
{
    write_bytes(path, text, lstrlenA(text));
}

static const char *text(const char *s)
{
    return s ? s : "(null)";
}

/* What the callback does in a run. */
static struct {
    const char *out;       /* folder files go to */
    const char *skip;      /* name to skip, or 0 */
    const char *abort;     /* name to abort at, or 0 */
    UINT extracted_result; /* what FILEEXTRACTED returns */
    UINT cabinetinfo_result;
    int calls;
} run;

static UINT CALLBACK callback(PVOID context, UINT note, UINT_PTR p1, UINT_PTR p2)
{
    run.calls++;
    if (note == SPFILENOTIFY_CABINETINFO || note == SPFILENOTIFY_NEEDNEWCABINET) {
        CABINET_INFO_A *c = (CABINET_INFO_A *)p1;
        put(" %s: path \"%s\" file \"%s\" disk \"%s\" set %u number %u, param2 %s, context %lx\r\n",
            note == SPFILENOTIFY_CABINETINFO ? "CABINETINFO" : "NEEDNEWCABINET",
            text(c->CabinetPath), text(c->CabinetFile), text(c->DiskName), c->SetId,
            c->CabinetNumber, p2 ? "set" : "0", (DWORD)context);
        return note == SPFILENOTIFY_CABINETINFO ? run.cabinetinfo_result : ERROR_FILE_NOT_FOUND;
    }
    if (note == SPFILENOTIFY_FILEINCABINET) {
        FILE_IN_CABINET_INFO_A *f = (FILE_IN_CABINET_INFO_A *)p1;
        put(" FILEINCABINET: \"%s\" size %lu error %lx date %04x time %04x attribs %04x"
            " param2 \"%s\"\r\n",
            text(f->NameInCabinet), f->FileSize, f->Win32Error, f->DosDate, f->DosTime,
            f->DosAttribs, text((const char *)p2));
        if (run.skip && !lstrcmpiA(f->NameInCabinet, run.skip))
            return FILEOP_SKIP;
        if (run.abort && !lstrcmpiA(f->NameInCabinet, run.abort)) {
            f->Win32Error = 0x1234;
            return FILEOP_ABORT;
        }
        lstrcpyA(f->FullTargetName, run.out);
        lstrcatA(f->FullTargetName, "\\");
        lstrcatA(f->FullTargetName, f->NameInCabinet);
        return FILEOP_DOIT;
    }
    if (note == SPFILENOTIFY_FILEEXTRACTED) {
        FILEPATHS_A *f = (FILEPATHS_A *)p1;
        put(" FILEEXTRACTED: target \"%s\" source \"%s\" error %lx flags %lx, param2 %lx\r\n",
            text(f->Target), text(f->Source), f->Win32Error, f->Flags, (DWORD)p2);
        return run.extracted_result;
    }
    put(" notification %x %lx %lx\r\n", note, (DWORD)p1, (DWORD)p2);
    return NO_ERROR;
}

/* A file's size, the sum of its bytes, its attributes and its time as
   the DOS date and time of the local zone. */
static void show_file(const char *path)
{
    static BYTE buf[4096];
    DWORD n, size = 0, sum = 0, i;
    FILETIME ft, local;
    WORD date = 0, time = 0;
    DWORD attrs = GetFileAttributesA(path);
    HANDLE h = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0);
    if (h == INVALID_HANDLE_VALUE) {
        put("  %s: not there\r\n", path);
        return;
    }
    while (ReadFile(h, buf, sizeof buf, &n, 0) && n) {
        for (i = 0; i < n; i++)
            sum += buf[i];
        size += n;
    }
    GetFileTime(h, 0, 0, &ft);
    FileTimeToLocalFileTime(&ft, &local);
    FileTimeToDosDateTime(&local, &date, &time);
    CloseHandle(h);
    put("  %s: size %lu sum %08lx attribs %lx date %04x time %04x\r\n", path, size, sum, attrs,
        date, time);
}

static void iterate(const char *what, const char *cab, const char *out, const char *skip,
                    const char *abort, UINT extracted_result, UINT cabinetinfo_result)
{
    BOOL ok;
    run.out = out;
    run.skip = skip;
    run.abort = abort;
    run.extracted_result = extracted_result;
    run.cabinetinfo_result = cabinetinfo_result;
    run.calls = 0;
    CreateDirectoryA(out, 0);
    put("%s: SetupIterateCabinetA(%s)\r\n", what, cab);
    SetLastError(77);
    ok = SetupIterateCabinetA(cab, 0, callback, (PVOID)0x5ACAB);
    put(" = %d, error %lx, %d calls\r\n", ok, GetLastError(), run.calls);
}

static const char info_inf[] =
    "[Version]\r\n"
    "Signature=\"$Chicago$\"\r\n"
    "Provider=%P%\r\n"
    "\r\n"
    "[Strings]\r\n"
    "P=\"Probe\"\r\n";

static const char nt_inf[] =
    "[Version]\r\n"
    "Signature=\"$Windows NT$\"\r\n"
    "\r\n"
    "[A]\r\n"
    "x=1\r\n";

static void show_info(const char *what, const void *spec, DWORD search, DWORD room)
{
    static BYTE buf[2048];
    DWORD required = 0xAAAA, i, n;
    BOOL ok;
    SP_INF_INFORMATION *info = (SP_INF_INFORMATION *)buf;
    for (i = 0; i < sizeof buf; i++)
        buf[i] = 0xCC;
    SetLastError(77);
    ok = SetupGetInfInformationA(spec, search, room == ~0UL ? 0 : info,
                                 room == ~0UL ? 0 : room, &required);
    put("%s, search %lu, room %ld: = %d, error %lx, required %lu\r\n", what, search,
        (long)room, ok, GetLastError(), required);
    if (!ok || room == ~0UL || room < 8)
        return;
    put("  style %lu count %lu\r\n  data", info->InfStyle, info->InfCount);
    n = required < room ? required : room;
    for (i = 8; i < n && i < sizeof buf; i++) {
        BYTE b = buf[i];
        if (b >= 0x20 && b < 0x7F)
            put(" %c", b);
        else
            put(" %02x", b);
    }
    put("\r\n  after:");
    for (; i < n + 4 && i < sizeof buf; i++)
        put(" %02x", buf[i]);
    put("\r\n");
}

void start(void)
{
    HINF inf, nt;
    UINT line;
    CreateDirectoryA("C:\\SACAB", 0);
    log = CreateFileA("C:\\SACAB\\SACAB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      FILE_ATTRIBUTE_NORMAL, 0);
    write_bytes("C:\\SACAB\\ZIP.CAB", zip_cab, sizeof zip_cab);
    write_bytes("C:\\SACAB\\STORED.CAB", stored_cab, sizeof stored_cab);
    write_file("C:\\SACAB\\INFO.INF", info_inf);
    write_file("C:\\SACAB\\NT.INF", nt_inf);
    put("small: size %d sum %08lx; big: size %d sum %08lx\r\n", SMALL_SIZE, SMALL_SUM, BIG_SIZE,
        BIG_SUM);

    /* 1. Every file. */
    iterate("all", "C:\\SACAB\\ZIP.CAB", "C:\\SACAB\\OUT", 0, 0, NO_ERROR, NO_ERROR);
    show_file("C:\\SACAB\\OUT\\SMALL.TXT");
    show_file("C:\\SACAB\\OUT\\BIG.TXT");
    /* 2. Skip the first. */
    iterate("skip", "C:\\SACAB\\ZIP.CAB", "C:\\SACAB\\OUT2", "SMALL.TXT", 0, NO_ERROR, NO_ERROR);
    show_file("C:\\SACAB\\OUT2\\SMALL.TXT");
    show_file("C:\\SACAB\\OUT2\\BIG.TXT");
    /* 3. Abort at the second, with an error in Win32Error. */
    iterate("abort", "C:\\SACAB\\ZIP.CAB", "C:\\SACAB\\OUT3", 0, "BIG.TXT", NO_ERROR, NO_ERROR);
    show_file("C:\\SACAB\\OUT3\\SMALL.TXT");
    show_file("C:\\SACAB\\OUT3\\BIG.TXT");
    /* 4. An error from FILEEXTRACTED isn't probed: SetupIterateCabinetA
       didn't return on Windows 98 SE when the callback gave
       ERROR_ACCESS_DENIED there (README.md). */
    /* 5. An error from CABINETINFO, if there is one. */
    iterate("cabinetinfo error", "C:\\SACAB\\ZIP.CAB", "C:\\SACAB\\OUT5", 0, 0, NO_ERROR,
            ERROR_ACCESS_DENIED);
    show_file("C:\\SACAB\\OUT5\\SMALL.TXT");
    /* 6. A stored cabinet. */
    iterate("stored", "C:\\SACAB\\STORED.CAB", "C:\\SACAB\\OUT6", 0, 0, NO_ERROR, NO_ERROR);
    show_file("C:\\SACAB\\OUT6\\SMALL.TXT");
    /* 7. A target in a folder that isn't there. */
    iterate("no folder", "C:\\SACAB\\ZIP.CAB", "C:\\SACAB\\NOPE\\DEEP", 0, 0, NO_ERROR, NO_ERROR);
    /* 8. A cabinet that isn't there, a file that isn't a cabinet, and a
       name without its folder. */
    iterate("missing", "C:\\SACAB\\MISSING.CAB", "C:\\SACAB\\OUT8", 0, 0, NO_ERROR, NO_ERROR);
    iterate("not a cabinet", "C:\\SACAB\\INFO.INF", "C:\\SACAB\\OUT8", 0, 0, NO_ERROR, NO_ERROR);
    {
        char cwd[MAX_PATH];
        GetCurrentDirectoryA(sizeof cwd, cwd);
        put("current directory: %s\r\n", cwd);
    }
    iterate("relative", "ZIP.CAB", "C:\\SACAB\\OUT8", 0, 0, NO_ERROR, NO_ERROR);

    /* SetupGetInfInformationA. */
    inf = SetupOpenInfFileA("C:\\SACAB\\INFO.INF", 0, INF_STYLE_WIN4 | INF_STYLE_OLDNT, &line);
    put("open INFO.INF: %s\r\n", inf == INVALID_HANDLE_VALUE ? "invalid" : "handle");
    show_info("handle, no buffer", inf, INFINFO_INF_SPEC_IS_HINF, ~0UL);
    show_info("handle", inf, INFINFO_INF_SPEC_IS_HINF, 2048);
    show_info("handle, room 9", inf, INFINFO_INF_SPEC_IS_HINF, 9);
    show_info("handle, room 0 with a buffer", inf, INFINFO_INF_SPEC_IS_HINF, 0);
    show_info("absolute", "C:\\SACAB\\INFO.INF", INFINFO_INF_NAME_IS_ABSOLUTE, 2048);
    show_info("absolute, missing", "C:\\SACAB\\NONE.INF", INFINFO_INF_NAME_IS_ABSOLUTE, 2048);
    show_info("default search, full path", "C:\\SACAB\\INFO.INF", INFINFO_DEFAULT_SEARCH, 2048);
    show_info("default search, name", "INFO.INF", INFINFO_DEFAULT_SEARCH, 2048);
    show_info("search 9", "C:\\SACAB\\INFO.INF", 9, 2048);
    nt = SetupOpenInfFileA("C:\\SACAB\\NT.INF", 0, INF_STYLE_WIN4 | INF_STYLE_OLDNT, &line);
    put("open NT.INF: %s\r\n", nt == INVALID_HANDLE_VALUE ? "invalid" : "handle");
    show_info("NT handle", nt, INFINFO_INF_SPEC_IS_HINF, 2048);
    put("append NT.INF: %d\r\n", SetupOpenAppendInfFileA("C:\\SACAB\\NT.INF", inf, 0));
    show_info("appended handle", inf, INFINFO_INF_SPEC_IS_HINF, 2048);
    SetupCloseInfFile(nt);
    SetupCloseInfFile(inf);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
