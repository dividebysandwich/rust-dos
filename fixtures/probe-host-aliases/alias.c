/* What Windows 98 SE names files whose long names need an alias: each
 * folder's files are made in the order given, and GetShortPathNameA
 * says each one's alias. rust-dos numbers a host folder's names in
 * their sorted order, so each list here is sorted as it sorts them
 * (names that start with a dot last). */
#include <windows.h>
#include <stdarg.h>

static HANDLE out;

static void say(const char *t, ...)
{
    char l[512];
    va_list a;
    DWORD n;
    va_start(a, t);
    n = wvsprintfA(l, t, a);
    va_end(a);
    l[n++] = '\r';
    l[n++] = '\n';
    WriteFile(out, l, n, &n, NULL);
    FlushFileBuffers(out);
}

static void folder(const char *dir, const char **names)
{
    char path[300], s[300];
    int i;
    wsprintfA(path, "C:\\PRB\\%s", dir);
    CreateDirectoryA(path, NULL);
    say("%s:", dir);
    for (i = 0; names[i]; i++) {
        HANDLE h;
        wsprintfA(path, "C:\\PRB\\%s\\%s", dir, names[i]);
        h = CreateFileA(path, GENERIC_WRITE, 0, NULL, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, NULL);
        if (h == INVALID_HANDLE_VALUE) {
            say("  %s: not made, error %lu", names[i], GetLastError());
            continue;
        }
        CloseHandle(h);
        if (!GetShortPathNameA(path, s, sizeof(s)))
            say("  %s: no short name, error %lu", names[i], GetLastError());
        else
            say("  %s -> %s", names[i], s + lstrlenA("C:\\PRB\\") + lstrlenA(dir) + 1);
    }
}

static const char *demise[] = { "DEMISE Internet Server.exe", "DemiseAnim.ocx",
    "DemiseBmp.dll", "DemisePatch.exe", "DemiseSec.dll", 0 };
static const char *mixed[] = { "ABCDEF~1.TXT", "Cargo.toml", "Day Of The Tentacle.BIN",
    "Day Of The Tentacle.cue", "abcdefghij.txt", "readme.txt", "two.dots.txt", 0 };
static const char *conflict[] = { "Abcdef a.dat", "Abcdef b.txt", "Abcdef c.txt", 0 };
static const char *dots[] = { "256", "gitignore old.txt", ".256", "..foo", ".a.b",
    ".gitignore", ".gitignore2", 0 };

void start(void)
{
    CreateDirectoryA("C:\\PRB", NULL);
    out = CreateFileA("C:\\PRB\\ALIAS.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    folder("DEMISE", demise);
    folder("MIXED", mixed);
    folder("CONFLICT", conflict);
    folder("DOTS", dots);
    say("done");
    CloseHandle(out);
    ExitProcess(0);
}
