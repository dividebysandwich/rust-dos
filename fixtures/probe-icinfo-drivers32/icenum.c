/* ICENUM.EXE: the video codecs ICInfo lists on Windows 98 SE, by index,
   with ICInfo's fields, then ICInfo and ICOpen of the handler YVU9, which
   Close Combat looks for: as Windows is installed, with the line Close
   Combat's setup adds to SYSTEM.INI, whose file isn't there, and with
   that line naming a driver file that is there. The line is taken out
   again at the end. Writes C:\ICENUM\ICENUM.TXT. Built without the C
   runtime. */
#include <windows.h>
#include <vfw.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void narrow(const WCHAR *from, char *to, int size)
{
    WideCharToMultiByte(CP_ACP, 0, from, -1, to, size, 0, 0);
}

/* A FourCC's byte, or '.' for one that can't be printed, such as 0. */
static char shown(DWORD h, int shift)
{
    char c = (char)(h >> shift);
    return c >= ' ' && c <= '~' ? c : '.';
}

static void show(const char *what, ICINFO *ii)
{
    char name[32], description[160], driver[160];
    DWORD h = ii->fccHandler;
    narrow(ii->szName, name, sizeof name);
    narrow(ii->szDescription, description, sizeof description);
    narrow(ii->szDriver, driver, sizeof driver);
    put("%s: type %08X handler %08X '%c%c%c%c' flags %08X version %08X icversion %08X name '%s' "
        "description '%s' driver '%s'\r\n",
        what, ii->fccType, h, shown(h, 0), shown(h, 8), shown(h, 16), shown(h, 24),
        ii->dwFlags, ii->dwVersion, ii->dwVersionICM, name, description, driver);
}

static void clear(ICINFO *ii)
{
    BYTE *p = (BYTE *)ii;
    int i;
    for (i = 0; i < sizeof *ii; i++)
        p[i] = 0;
    ii->dwSize = sizeof *ii;
}

static void pass(void)
{
    static ICINFO ii;
    char what[32];
    DWORD i;
    HIC hic;
    for (i = 0; i < 32; i++) {
        clear(&ii);
        if (!ICInfo(ICTYPE_VIDEO, i, &ii)) {
            put("index %d: none\r\n", i);
            break;
        }
        wsprintfA(what, "index %d", i);
        show(what, &ii);
    }
    clear(&ii);
    put("ICInfo(vidc, yvu9) = %d\r\n", ICInfo(ICTYPE_VIDEO, mmioFOURCC('y', 'v', 'u', '9'), &ii));
    show("yvu9", &ii);
    hic = ICOpen(ICTYPE_VIDEO, mmioFOURCC('y', 'v', 'u', '9'), ICMODE_DECOMPRESS);
    put("ICOpen(vidc, yvu9, decompress) = %s\r\n", hic ? "a handle" : "0");
    if (hic) {
        clear(&ii);
        put("ICGetInfo = %d\r\n", ICGetInfo(hic, &ii, sizeof ii));
        show("yvu9 open", &ii);
        ICClose(hic);
    }
}

static void open_log(DWORD how)
{
    log = CreateFileA("C:\\ICENUM\\ICENUM.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, how, 0, 0);
    SetFilePointer(log, 0, 0, FILE_END);
}

/* Each pass runs in a process of its own, so a list MSVFW32 keeps from an
   earlier call can't hide a change to SYSTEM.INI. */
static void child(const char *what)
{
    static STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    char line[MAX_PATH + 8];
    put("== %s\r\n", what);
    CloseHandle(log);
    si.cb = sizeof si;
    GetModuleFileNameA(0, line, MAX_PATH);
    lstrcatA(line, " pass");
    if (CreateProcessA(0, line, 0, 0, FALSE, 0, 0, 0, &si, &pi)) {
        WaitForSingleObject(pi.hProcess, INFINITE);
        CloseHandle(pi.hProcess);
        CloseHandle(pi.hThread);
    }
    open_log(OPEN_ALWAYS);
}

static void section(void)
{
    static char text[4096];
    char *p;
    GetPrivateProfileSectionA("drivers32", text, sizeof text, "system.ini");
    put("[drivers32] of SYSTEM.INI:\r\n");
    for (p = text; *p; p += lstrlenA(p) + 1)
        put("  %s\r\n", p);
}

static void entry(const char *driver)
{
    put("VIDC.YVU9=%s written: %d\r\n", driver ? driver : "(none)",
        WritePrivateProfileStringA("drivers32", "VIDC.YVU9", driver, "system.ini"));
}

void start(void)
{
    const char *line = GetCommandLineA();
    int n = lstrlenA(line);
    if (n > 5 && lstrcmpA(line + n - 5, " pass") == 0) {
        open_log(OPEN_ALWAYS);
        pass();
        CloseHandle(log);
        ExitProcess(0);
    }
    CreateDirectoryA("C:\\ICENUM", 0);
    open_log(CREATE_ALWAYS);
    section();
    child("as installed");
    /* The line Close Combat's setup adds; its driver file isn't on this
       machine. */
    entry("iyvu9_32.dll");
    child("with VIDC.YVU9 naming a file that isn't there");
    /* A driver file that is there, Indeo 3's. */
    entry("ir32_32.dll");
    child("with VIDC.YVU9 naming a file that is there");
    entry(0);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
