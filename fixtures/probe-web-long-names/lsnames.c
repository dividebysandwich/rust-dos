/* List a directory tree with FindFirstFileA, each entry's long name
 * (cFileName) and DOS name (cAlternateFileName), for the browser page's
 * copies to C: (#4890). Usage: lsnames [DIR], C:\ if none given. Goes
 * three directories deep.
 *
 * Build: i686-w64-mingw32-gcc-win32 -O2 -s -o lsnames.exe lsnames.c
 */
#include <stdio.h>
#include <string.h>
#include <windows.h>

static void list(const char *dir, int depth)
{
    char pattern[MAX_PATH];
    WIN32_FIND_DATAA found;
    HANDLE find;

    snprintf(pattern, sizeof pattern, "%s\\*", dir);
    find = FindFirstFileA(pattern, &found);
    if (find == INVALID_HANDLE_VALUE) {
        printf("%*s(FindFirstFileA %s: error %lu)\n", depth * 2, "", pattern,
               (unsigned long)GetLastError());
        return;
    }
    do {
        int is_dir = (found.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) != 0;
        if (!strcmp(found.cFileName, ".") || !strcmp(found.cFileName, ".."))
            continue;
        printf("%*s%s%s  [%s]\n", depth * 2, "", found.cFileName,
               is_dir ? "\\" : "", found.cAlternateFileName);
        if (is_dir && depth < 2) {
            char sub[MAX_PATH];
            snprintf(sub, sizeof sub, "%s\\%s", dir, found.cFileName);
            list(sub, depth + 1);
        }
    } while (FindNextFileA(find, &found));
    FindClose(find);
}

int main(int argc, char **argv)
{
    const char *dir = argc > 1 ? argv[1] : "C:";
    printf("FindFirstFileA under %s\\ (long name  [DOS name]):\n", dir);
    list(dir, 0);
    return 0;
}
