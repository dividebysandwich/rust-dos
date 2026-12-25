/* The video codecs of a Windows 98 SE as programs look for them: the
 * registry's MediaResources branch, SYSTEM.INI's codec sections, the
 * codecs' files in the system directory with their versions, and what
 * ICInfo gives. Writes C:\PRB\CODECS.TXT. */
#include <windows.h>
#include <vfw.h>
#include <stdio.h>
#include <string.h>

static FILE *out;

static void branch(HKEY parent, const char *name, int depth)
{
    char text[300], value[300];
    BYTE data[600];
    DWORD i, n, m, kind;
    HKEY k;

    fprintf(out, "%*s[%s]\n", 2 * depth, "", name);
    if (RegOpenKeyExA(parent, name, 0, KEY_READ, &k))
        return;
    for (i = 0; n = sizeof value, m = sizeof data - 1,
         !RegEnumValueA(k, i, value, &n, NULL, &kind, data, &m); i++) {
        data[m] = 0;
        if (kind == REG_SZ)
            fprintf(out, "%*s%s = \"%s\"\n", 2 * depth + 2, "", value, data);
        else
            fprintf(out, "%*s%s = type %lu, %lu bytes, %08lX\n", 2 * depth + 2,
                    "", value, kind, m, *(DWORD *)data);
    }
    for (i = 0; !RegEnumKeyA(k, i, text, sizeof text); i++)
        branch(k, text, depth + 1);
    RegCloseKey(k);
}

static void section(const char *name)
{
    static char text[4000];
    char *p;

    fprintf(out, "SYSTEM.INI [%s]\n", name);
    GetPrivateProfileSectionA(name, text, sizeof text, "SYSTEM.INI");
    for (p = text; *p; p += strlen(p) + 1)
        fprintf(out, "  %s\n", p);
}

static void files(const char *pattern)
{
    char path[MAX_PATH];
    WIN32_FIND_DATAA f;
    HANDLE h;

    GetSystemDirectoryA(path, sizeof path);
    strcat(path, "\\");
    strcat(path, pattern);
    h = FindFirstFileA(path, &f);
    if (h == INVALID_HANDLE_VALUE) {
        fprintf(out, "%s: none\n", pattern);
        return;
    }
    do {
        static BYTE info[8000];
        VS_FIXEDFILEINFO *v = NULL;
        DWORD zero;
        UINT len;
        char *e = strrchr(path, '\\') + 1;
        strcpy(e, f.cFileName);
        if (GetFileVersionInfoA(path, 0, sizeof info, info))
            VerQueryValueA(info, "\\", (void **)&v, &len);
        zero = GetFileVersionInfoSizeA(path, &zero);
        fprintf(out, "%s (%s): %lu bytes, attributes %02lX, version %08lX %08lX\n",
                f.cFileName, f.cAlternateFileName, f.nFileSizeLow,
                f.dwFileAttributes, v ? v->dwFileVersionMS : 0,
                v ? v->dwFileVersionLS : 0);
    } while (FindNextFileA(h, &f));
    FindClose(h);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static const char *patterns[] = {"IR*.*", "ICC*.*", "IV*.*", "MS*32.AX",
                                     "MSVIDC32.*", "MSRLE32.*", "*.AX",
                                     "MSH*32.*", "IYVU*.*", "*.ACM"};
    ICINFO ic;
    int i;

    out = fopen("C:\\PRB\\CODECS.TXT", "w");
    branch(HKEY_LOCAL_MACHINE,
           "System\\CurrentControlSet\\Control\\MediaResources", 0);
    section("drivers32");
    section("drivers");
    section("Installable Compressors");
    for (i = 0; i < sizeof patterns / sizeof *patterns; i++) {
        fprintf(out, "-- %s\n", patterns[i]);
        files(patterns[i]);
    }
    for (i = 0; memset(&ic, 0, sizeof ic), ic.dwSize = sizeof ic,
         ICInfo(ICTYPE_VIDEO, i, &ic); i++)
        fprintf(out, "ICInfo %d: %.4s version %08lX driver %ls\n", i,
                (char *)&ic.fccHandler, ic.dwVersion, ic.szDriver);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
