#include <windows.h>
#include <stdio.h>
#include <string.h>

static FILE *log_file;

static void query(const char *label, DWORD flags, const char *name,
                  const char *windows, const char *app,
                  UINT cur_size, UINT dest_size)
{
    char cur[128], dest[128];
    DWORD result;
    memset(cur, '.', sizeof(cur));
    memset(dest, '.', sizeof(dest));
    cur[sizeof(cur) - 1] = dest[sizeof(dest) - 1] = '\0';
    result = VerFindFileA(flags, (LPSTR)name, (LPSTR)windows, (LPSTR)app,
                          cur, &cur_size, dest, &dest_size);
    cur[36] = dest[36] = '\0';
    fprintf(log_file, "%s: flags=%lu cur=%u [%s] dest=%u [%s]\n",
            label, (unsigned long)result, cur_size, cur, dest_size, dest);
    fflush(log_file);
}

static HANDLE create(const char *path, DWORD share)
{
    return CreateFileA(path, GENERIC_WRITE, share, NULL, CREATE_NEW,
                       FILE_ATTRIBUTE_NORMAL, NULL);
}

static int touch(const char *path)
{
    HANDLE file = create(path, FILE_SHARE_READ);
    if (file == INVALID_HANDLE_VALUE)
        return 0;
    CloseHandle(file);
    return 1;
}

int main(void)
{
    const char *name = "VFFORD2.TMP";
    const char *win = "C:\\WINDOWS";
    const char *app = "C:\\PRB\\APP";
    char cwd[MAX_PATH];
    HANDLE file;

    log_file = fopen("C:\\PRB\\PRB.TXT", "w");
    if (!log_file || !CreateDirectoryA(app, NULL) ||
        !CreateDirectoryA("C:\\PRB\\CWD", NULL) ||
        !CreateDirectoryA("C:\\PRB\\EXTRA", NULL) ||
        !SetEnvironmentVariableA("PATH", "C:\\PRB\\EXTRA") ||
        !SetCurrentDirectoryA("C:\\PRB\\CWD"))
        return 1;
    if (!touch("C:\\PRB\\VFFORD2.TMP") ||
        !touch("C:\\PRB\\CWD\\VFFORD2.TMP") ||
        !touch("C:\\PRB\\EXTRA\\VFFORD2.TMP"))
        return 2;
    if (!GetCurrentDirectoryA(sizeof(cwd), cwd) || strcmp(cwd, "C:\\PRB\\CWD"))
        return 3;
    if (!touch("C:\\WINDOWS\\VFFORD2.TMP"))
        return 7;
    query("private dot copy and Windows", 0, name, win, ".", 128, 128);
    query("private dot-slash copy and Windows", 0, name, win, ".\\", 128, 128);
    query("private absolute copy and Windows", 0, name, win, "C:\\PRB\\CWD", 128, 128);
    if (!DeleteFileA("C:\\WINDOWS\\VFFORD2.TMP"))
        return 8;
    query("shared program, CWD and PATH", 1, name, win, app, 128, 128);
    file = CreateFileA("C:\\PRB\\CWD\\VFFORD2.TMP", GENERIC_READ, 0,
                       NULL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file == INVALID_HANDLE_VALUE)
        return 4;
    query("shared locked CWD and program and PATH", 1, name, win, app, 128, 128);
    if (!DeleteFileA("C:\\PRB\\VFFORD2.TMP"))
        return 5;
    query("shared locked CWD and PATH", 1, name, win, app, 128, 128);
    CloseHandle(file);
    query("shared CWD and PATH", 1, name, win, app, 128, 128);
    if (!GetCurrentDirectoryA(sizeof(cwd), cwd) || strcmp(cwd, "C:\\PRB\\CWD"))
        return 6;
    if (!touch("C:\\PRB\\APP\\VFFORD2.TMP") ||
        !touch("C:\\WINDOWS\\VFFORD2.TMP") ||
        !SetCurrentDirectoryA("C:\\PRB"))
        return 9;
    query("private relative app", 0, name, win, "APP", 128, 128);
    query("private rooted app", 0, name, win, "\\PRB\\APP", 128, 128);
    query("private drive-relative app", 0, name, win, "C:APP", 128, 128);
    if (!GetCurrentDirectoryA(sizeof(cwd), cwd) || strcmp(cwd, "C:\\PRB"))
        return 10;
    fputs("done\n", log_file);
    fclose(log_file);
    return 0;
}
