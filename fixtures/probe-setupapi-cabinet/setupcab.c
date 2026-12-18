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
    int mode;              /* one of the MODE_ values */
    UINT last;             /* the last notification */
} run;

/* Answers to FILEINCABINET other than a target in `out`: no target (the
   name buffer as Windows gave it, whose first bytes are logged), a
   return value that is no FILEOP_ value, FILEOP_ABORT with Win32Error
   left at 0; and FILEEXTRACTED answered with an error once only. */
enum { MODE_NORMAL, MODE_NO_TARGET, MODE_RETURN_5, MODE_ABORT_0, MODE_EXTRACTED_ONCE };

static UINT CALLBACK callback(PVOID context, UINT note, UINT_PTR p1, UINT_PTR p2)
{
    run.calls++;
    run.last = note;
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
        if (run.mode == MODE_NO_TARGET) {
            BYTE *t = (BYTE *)f->FullTargetName;
            put("  target buffer %02x %02x %02x %02x\r\n", t[0], t[1], t[2], t[3]);
            return FILEOP_DOIT;
        }
        if (run.mode == MODE_RETURN_5)
            return 5;
        if (run.mode == MODE_ABORT_0)
            return FILEOP_ABORT;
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
        if (run.mode == MODE_EXTRACTED_ONCE) {
            UINT r = run.extracted_result;
            run.extracted_result = NO_ERROR;
            return r;
        }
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
    run.last = 0;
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

/* [Version] lines of other kinds: several fields with spaces and
   quotes, a line without a key, a folder's number, a string that no
   [Strings] gives, and one that only INFO.INF's gives. */
static const char ver_inf[] =
    "[Version]\r\n"
    "Signature=\"$Chicago$\"\r\n"
    "DriverVer = 07/01/2001, 5.1.0\r\n"
    "\"no key\", two\r\n"
    "Dir=%10%\\X\r\n"
    "Undef=%X%\r\n"
    "Other=%P%\r\n";

/* An INF for the searches of Windows' INF folders. */
static const char search_inf[] =
    "[Version]\r\n"
    "Signature=\"$Chicago$\"\r\n";

static DWORD WINAPI watchdog(LPVOID unused)
{
    Sleep(60000);
    put(" no return after 60 s: %d calls, the last notification %x\r\n", run.calls, run.last);
    put("done\r\n");
    ExitProcess(0);
    return 0;
}

/* A copy of `cab` with the byte at `at` set to `value`, or cut to
   `at` bytes when `value` is -1, written to `path`. */
static void patched_cab(const char *path, const unsigned char *cab, DWORD size, DWORD at,
                        int value)
{
    static unsigned char buf[16384];
    DWORD i;
    for (i = 0; i < size && i < sizeof buf; i++)
        buf[i] = cab[i];
    if (value < 0) {
        write_bytes(path, buf, at);
        return;
    }
    buf[at] = (unsigned char)value;
    write_bytes(path, buf, size);
}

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
    /* 4. An error from FILEEXTRACTED: run 15, last. */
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

    /* Round 2. */
    {
        /* CFHEADER's coffFiles, and the first CFFILE's attributes;
           CFFOLDER's coffCabStart, the first CFDATA's checksum. */
        DWORD files = *(const DWORD *)(zip_cab + 16);
        DWORD data = *(const DWORD *)(zip_cab + 36);
        patched_cab("C:\\SACAB\\ATTR.CAB", zip_cab, sizeof zip_cab, files + 14, 0x21);
        patched_cab("C:\\SACAB\\CHECK.CAB", zip_cab, sizeof zip_cab, data,
                    zip_cab[data] ^ 0x5A);
        patched_cab("C:\\SACAB\\SHORT.CAB", zip_cab, sizeof zip_cab, 20, -1);
    }
    write_bytes("C:\\SACAB\\LZX.CAB", lzx_cab, sizeof lzx_cab);
    /* 9. A file's attributes from the cabinet: SMALL.TXT read-only. */
    iterate("attributes", "C:\\SACAB\\ATTR.CAB", "C:\\SACAB\\OUT9", 0, 0, NO_ERROR, NO_ERROR);
    show_file("C:\\SACAB\\OUT9\\SMALL.TXT");
    /* 10. Over the files of run 1, then over a read-only one. */
    iterate("overwrite", "C:\\SACAB\\STORED.CAB", "C:\\SACAB\\OUT", 0, 0, NO_ERROR, NO_ERROR);
    show_file("C:\\SACAB\\OUT\\SMALL.TXT");
    SetFileAttributesA("C:\\SACAB\\OUT\\SMALL.TXT", FILE_ATTRIBUTE_READONLY);
    iterate("read-only target", "C:\\SACAB\\STORED.CAB", "C:\\SACAB\\OUT", 0, 0, NO_ERROR,
            NO_ERROR);
    show_file("C:\\SACAB\\OUT\\SMALL.TXT");
    /* 11. Other answers to FILEINCABINET. */
    run.mode = MODE_NO_TARGET;
    iterate("no target", "C:\\SACAB\\STORED.CAB", "C:\\SACAB\\OUT11", 0, 0, NO_ERROR,
            NO_ERROR);
    run.mode = MODE_RETURN_5;
    iterate("return 5", "C:\\SACAB\\STORED.CAB", "C:\\SACAB\\OUT11", 0, 0, NO_ERROR,
            NO_ERROR);
    run.mode = MODE_ABORT_0;
    iterate("abort, no error", "C:\\SACAB\\STORED.CAB", "C:\\SACAB\\OUT11", 0, 0, NO_ERROR,
            NO_ERROR);
    run.mode = MODE_NORMAL;
    /* 12. Other cabinets: LZX, a bad checksum, cut short, in a folder
       that isn't there. */
    iterate("lzx", "C:\\SACAB\\LZX.CAB", "C:\\SACAB\\OUT12", 0, 0, NO_ERROR, NO_ERROR);
    show_file("C:\\SACAB\\OUT12\\SMALL.TXT");
    show_file("C:\\SACAB\\OUT12\\BIG.TXT");
    iterate("checksum", "C:\\SACAB\\CHECK.CAB", "C:\\SACAB\\OUT12B", 0, 0, NO_ERROR, NO_ERROR);
    show_file("C:\\SACAB\\OUT12B\\SMALL.TXT");
    iterate("cut short", "C:\\SACAB\\SHORT.CAB", "C:\\SACAB\\OUT12C", 0, 0, NO_ERROR, NO_ERROR);
    iterate("no such folder", "C:\\NOPE\\ZIP.CAB", "C:\\SACAB\\OUT12C", 0, 0, NO_ERROR,
            NO_ERROR);
    /* 13. More [Version] lines, alone and with INFO.INF appended. */
    write_file("C:\\SACAB\\VER.INF", ver_inf);
    inf = SetupOpenInfFileA("C:\\SACAB\\VER.INF", 0, INF_STYLE_WIN4 | INF_STYLE_OLDNT, &line);
    put("open VER.INF: %s\r\n", inf == INVALID_HANDLE_VALUE ? "invalid" : "handle");
    show_info("VER handle", inf, INFINFO_INF_SPEC_IS_HINF, 2048);
    put("append INFO.INF: %d\r\n", SetupOpenAppendInfFileA("C:\\SACAB\\INFO.INF", inf, 0));
    show_info("VER appended handle", inf, INFINFO_INF_SPEC_IS_HINF, 2048);
    SetupCloseInfFile(inf);
    /* 14. The searches, for INFs in Windows' INF and system folders. */
    write_file("C:\\WINDOWS\\INF\\SAPROBE.INF", search_inf);
    write_file("C:\\WINDOWS\\SYSTEM\\SAPROBE2.INF", search_inf);
    show_info("default search, INF folder", "SAPROBE.INF", INFINFO_DEFAULT_SEARCH, 2048);
    show_info("default search, INF folder's path", "C:\\WINDOWS\\INF\\SAPROBE.INF",
              INFINFO_DEFAULT_SEARCH, 2048);
    show_info("default search, system folder", "SAPROBE2.INF", INFINFO_DEFAULT_SEARCH, 2048);
    show_info("reverse search, INF folder", "SAPROBE.INF", INFINFO_REVERSE_DEFAULT_SEARCH, 2048);
    show_info("reverse search, system folder", "SAPROBE2.INF", INFINFO_REVERSE_DEFAULT_SEARCH,
              2048);
    show_info("path list search, INF folder", "SAPROBE.INF", INFINFO_INF_PATH_LIST_SEARCH, 2048);
    show_info("path list search, system folder", "SAPROBE2.INF", INFINFO_INF_PATH_LIST_SEARCH,
              2048);
    DeleteFileA("C:\\WINDOWS\\INF\\SAPROBE.INF");
    DeleteFileA("C:\\WINDOWS\\SYSTEM\\SAPROBE2.INF");
    /* 15. FILEEXTRACTED answered with an error once, last, with a
       watchdog: Windows 98 SE didn't return from this in an earlier
       run. */
    {
        DWORD id;
        CreateThread(0, 0, watchdog, 0, 0, &id);
    }
    run.mode = MODE_EXTRACTED_ONCE;
    iterate("extracted error", "C:\\SACAB\\ZIP.CAB", "C:\\SACAB\\OUT15", 0, 0,
            ERROR_ACCESS_DENIED, NO_ERROR);
    show_file("C:\\SACAB\\OUT15\\SMALL.TXT");
    show_file("C:\\SACAB\\OUT15\\BIG.TXT");
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
