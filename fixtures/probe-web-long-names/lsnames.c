/* List a directory tree with FindFirstFileA, each entry's long name
 * (cFileName) and DOS name (cAlternateFileName), for the browser page's
 * copies to C: (#4890). Usage: lsnames DIR. Shows DIR's own names,
 * then lists what it holds, two directories deep.
 *
 * It has no C runtime, whose start-up code in MinGW-w64 uses CMOV, which
 * the page's 486 doesn't have:
 *
 *   i686-w64-mingw32-gcc-win32 -march=i386 -Os -s -nostdlib \
 *       -e _start -o lsnames.exe lsnames.c -lkernel32 -luser32
 */
#include <windows.h>

static HANDLE out;

static void print(const char *text)
{
    DWORD written;
    WriteFile(out, text, lstrlenA(text), &written, NULL);
}

static void list(const char *dir, int depth)
{
    char pattern[MAX_PATH + 4];
    char line[MAX_PATH * 2 + 64];
    WIN32_FIND_DATAA found;
    HANDLE find;
    int i;

    wsprintfA(pattern, "%s\\*", dir);
    find = FindFirstFileA(pattern, &found);
    if (find == INVALID_HANDLE_VALUE) {
        wsprintfA(line, "(FindFirstFileA %s: error %lu)\r\n", pattern,
                  GetLastError());
        print(line);
        return;
    }
    do {
        int is_dir = (found.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) != 0;
        if (!lstrcmpA(found.cFileName, ".") || !lstrcmpA(found.cFileName, ".."))
            continue;
        for (i = 0; i < depth; i++)
            print("  ");
        wsprintfA(line, "%s%s  [%s]\r\n", found.cFileName, is_dir ? "\\" : "",
                  found.cAlternateFileName);
        print(line);
        if (is_dir && depth < 2) {
            char sub[MAX_PATH + 4];
            wsprintfA(sub, "%s\\%s", dir, found.cFileName);
            list(sub, depth + 1);
        }
    } while (FindNextFileA(find, &found));
    FindClose(find);
}

/* The command line's first argument, or NULL. */
static char *argument(void)
{
    char *p = GetCommandLineA();
    if (*p == '"') {
        for (p++; *p && *p != '"'; p++)
            ;
        if (*p)
            p++;
    } else {
        while (*p && *p != ' ')
            p++;
    }
    while (*p == ' ')
        p++;
    return *p ? p : NULL;
}

void start(void)
{
    char line[MAX_PATH * 2 + 64];
    WIN32_FIND_DATAA found;
    HANDLE find;
    char *dir = argument();

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    if (!dir) {
        print("Usage: lsnames DIR\r\n");
        ExitProcess(1);
    }
    /* The directory's own names, then what it holds. */
    find = FindFirstFileA(dir, &found);
    if (find == INVALID_HANDLE_VALUE) {
        wsprintfA(line, "(FindFirstFileA %s: error %lu)\r\n", dir,
                  GetLastError());
        print(line);
        ExitProcess(1);
    }
    FindClose(find);
    wsprintfA(line, "FindFirstFileA, long name  [DOS name]:\r\n%s\\  [%s]\r\n",
              found.cFileName, found.cAlternateFileName);
    print(line);
    list(dir, 1);
    ExitProcess(0);
}
