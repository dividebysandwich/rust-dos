/* ICENUM.EXE: the video codecs ICInfo lists on Windows 98 SE, by index,
   with ICInfo's fields, then ICInfo and ICOpen of the handler YVU9, which
   Close Combat looks for: first as Windows is installed, then with the
   line Close Combat's setup adds to SYSTEM.INI, which is taken out again
   at the end. Writes C:\ICENUM\ICENUM.TXT. Built without the C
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

static void show(const char *what, ICINFO *ii)
{
    char name[32], description[160], driver[160];
    DWORD h = ii->fccHandler;
    narrow(ii->szName, name, sizeof name);
    narrow(ii->szDescription, description, sizeof description);
    narrow(ii->szDriver, driver, sizeof driver);
    put("%s: type %08X handler %08X '%c%c%c%c' flags %08X version %08X icversion %08X name '%s' "
        "description '%s' driver '%s'\r\n",
        what, ii->fccType, h, (char)h, (char)(h >> 8), (char)(h >> 16), (char)(h >> 24),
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

void start(void)
{
    CreateDirectoryA("C:\\ICENUM", 0);
    log = CreateFileA("C:\\ICENUM\\ICENUM.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      0, 0);
    put("== as installed\r\n");
    pass();
    /* What Close Combat's setup adds to SYSTEM.INI [drivers32]; its
       driver file isn't on this machine. */
    put("== with VIDC.YVU9=iyvu9_32.dll in SYSTEM.INI: %d\r\n",
        WritePrivateProfileStringA("drivers32", "VIDC.YVU9", "iyvu9_32.dll", "system.ini"));
    pass();
    WritePrivateProfileStringA("drivers32", "VIDC.YVU9", 0, "system.ini");
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
