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

int main(void)
{
    const char *name = "VFP98.TMP";
    const char *app = "C:\\PRB\\APP";
    const char *win = "C:\\WINDOWS";
    HANDLE file;
    HMODULE module;
    log_file = fopen("C:\\PRB\\PRB.TXT", "w");
    if (!log_file)
        return 1;
    CreateDirectoryA(app, NULL);
    CreateDirectoryA("C:\\PRB\\OTHER", NULL);
    if (!SetCurrentDirectoryA("C:\\PRB\\OTHER"))
        return 2;

    query("shared absent", 1, name, win, app, 128, 128);
    query("private absent", 0, name, win, app, 128, 128);
    CreateDirectoryA("C:\\JANES", NULL);
    CreateDirectoryA("C:\\JANES\\F15", NULL);
    query("shared installer dir", 1, name, win, "C:\\Janes\\F15", 128, 128);
    query("shared missing app", 1, name, win, "C:\\JANES\\NOEXIST", 128, 128);
    query("private missing app", 0, name, win, "C:\\JANES\\NOEXIST", 128, 128);
    query("private slash app", 0, name, win, "C:\\PRB\\APP\\", 128, 128);
    query("shared cwd app", 1, name, win, ".", 128, 128);
    query("private cwd app", 0, name, win, ".", 128, 128);
    query("private empty app", 0, name, win, "", 128, 128);
    query("shared empty app", 1, name, win, "", 128, 128);
    query("private empty win", 0, name, "", app, 128, 128);
    query("shared empty win", 1, name, "", app, 128, 128);
    query("shared null win", 1, name, NULL, app, 128, 128);
    query("private null win", 0, name, NULL, app, 128, 128);
    query("shared null app", 1, name, win, NULL, 128, 128);
    query("private null app", 0, name, win, NULL, 128, 128);
    query("shared empty name", 1, "", win, app, 128, 128);
    query("private empty name", 0, "", win, app, 128, 128);
    query("shared null name", 1, NULL, win, app, 128, 128);
    query("private null name", 0, NULL, win, app, 128, 128);
    query("shared absent tiny", 1, name, win, app, 3, 5);
    query("shared absent zero", 1, name, win, app, 0, 0);
    query("shared default dirs", 1, name, NULL, NULL, 128, 128);
    query("private default dirs", 0, name, NULL, NULL, 128, 128);
    query("shared custom win", 1, name, app, "C:\\PRB", 128, 128);
    query("private custom win", 0, name, app, "C:\\PRB", 128, 128);

    file = create("C:\\PRB\\OTHER\\VFP98.TMP", FILE_SHARE_READ);
    if (file == INVALID_HANDLE_VALUE)
        return 3;
    CloseHandle(file);
    if (!SetCurrentDirectoryA("C:\\PRB\\OTHER"))
        return 7;
    query("shared cwd", 1, name, win, app, 128, 128);
    query("private cwd", 0, name, win, app, 128, 128);

    file = create("C:\\PRB\\APP\\VFP98.TMP", 0);
    if (file == INVALID_HANDLE_VALUE)
        return 4;
    query("shared locked app", 1, name, win, app, 128, 128);
    query("private locked app", 0, name, win, app, 128, 128);
    CloseHandle(file);
    file = CreateFileA("C:\\PRB\\APP\\VFP98.TMP", GENERIC_READ,
                       FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
                       OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file == INVALID_HANDLE_VALUE)
        return 6;
    query("shared readable app", 1, name, win, app, 128, 128);
    query("private readable app", 0, name, win, app, 128, 128);
    CloseHandle(file);
    query("shared unlocked app", 1, name, win, app, 128, 128);
    query("private unlocked app", 0, name, win, app, 128, 128);

    file = create("C:\\WINDOWS\\SYSTEM\\VFP98.TMP", 0);
    if (file == INVALID_HANDLE_VALUE)
        return 5;
    query("shared locked system", 1, name, win, app, 128, 128);
    query("private locked system", 0, name, win, app, 128, 128);
    CloseHandle(file);
    query("shared unlocked system", 1, name, win, app, 128, 128);
    query("private unlocked system", 0, name, win, app, 128, 128);
    query("shared exact", 1, name, win, app, 18, 18);
    query("shared short cur", 1, name, win, app, 17, 18);
    query("shared short dest", 1, name, win, app, 18, 17);
    query("shared short", 1, name, win, app, 17, 17);


    if (!CreateDirectoryA("C:\\PRB\\EXTRA", NULL) ||
        !SetEnvironmentVariableA("PATH", "C:\\PRB\\EXTRA"))
        return 12;
    file = create("C:\\PRB\\EXTRA\\VFFORDER.TMP", FILE_SHARE_READ);
    if (file == INVALID_HANDLE_VALUE)
        return 13;
    CloseHandle(file);
    query("shared PATH only", 1, "VFFORDER.TMP", win, app, 128, 128);
    query("private PATH only", 0, "VFFORDER.TMP", win, app, 128, 128);
    file = create("C:\\WINDOWS\\VFFORDER.TMP", FILE_SHARE_READ);
    if (file == INVALID_HANDLE_VALUE)
        return 14;
    CloseHandle(file);
    query("shared Windows and PATH", 1, "VFFORDER.TMP", win, app, 128, 128);
    file = create("C:\\PRB\\OTHER\\VFFORDER.TMP", 0);
    if (file == INVALID_HANDLE_VALUE)
        return 15;
    query("shared locked CWD and Windows", 1, "VFFORDER.TMP", win, app, 128, 128);
    query("private locked CWD and Windows", 0, "VFFORDER.TMP", win, app, 128, 128);
    CloseHandle(file);
    query("shared readable CWD and Windows", 1, "VFFORDER.TMP", win, app, 128, 128);
    file = create("C:\\PRB\\VFFORDER.TMP", 0);
    if (file == INVALID_HANDLE_VALUE)
        return 16;
    query("shared locked program dir and CWD", 1, "VFFORDER.TMP", win, app, 128, 128);
    CloseHandle(file);
    query("shared readable program dir and CWD", 1, "VFFORDER.TMP", win, app, 128, 128);
    query("shared absolute name", 1, "C:\\WINDOWS\\VFFORDER.TMP", win, app, 128, 128);
    query("private slash root", 0, "VFFABS.TMP", win, "C:\\", 128, 128);
    query("private app forward slash", 0, "VFFABS.TMP", win, "C:/PRB/APP/", 128, 128);

    file = create("C:\\PRB\\APP\\VFFORDER.TMP", FILE_SHARE_READ);
    if (file == INVALID_HANDLE_VALUE)
        return 17;
    CloseHandle(file);
    file = create("C:\\WINDOWS\\SYSTEM\\VFFORDER.TMP", FILE_SHARE_READ);
    if (file == INVALID_HANDLE_VALUE)
        return 18;
    CloseHandle(file);
    query("shared system, app and Windows", 1, "VFFORDER.TMP", win, app, 128, 128);
    query("private system, app and Windows", 0, "VFFORDER.TMP", win, app, 128, 128);
    if (!DeleteFileA("C:\\PRB\\APP\\VFFORDER.TMP"))
        return 19;
    query("private system and Windows", 0, "VFFORDER.TMP", win, app, 128, 128);
    if (!DeleteFileA("C:\\WINDOWS\\SYSTEM\\VFFORDER.TMP"))
        return 20;
    file = CreateFileA("C:\\WINDOWS\\VFFORDER.TMP", GENERIC_READ, 0,
                       NULL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file == INVALID_HANDLE_VALUE)
        return 21;
    query("shared locked Windows, readable program dir and CWD",
          1, "VFFORDER.TMP", win, app, 128, 128);
    CloseHandle(file);
    if (!DeleteFileA("C:\\WINDOWS\\VFFORDER.TMP"))
        return 22;
    query("shared program dir and CWD", 1, "VFFORDER.TMP", win, app, 128, 128);
    file = CreateFileA("C:\\PRB\\OTHER\\VFFORDER.TMP", GENERIC_READ, 0,
                       NULL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file == INVALID_HANDLE_VALUE)
        return 23;
    query("shared locked CWD and readable program dir",
          1, "VFFORDER.TMP", win, app, 128, 128);
    if (!DeleteFileA("C:\\PRB\\VFFORDER.TMP"))
        return 24;
    query("shared locked CWD and readable PATH", 1, "VFFORDER.TMP", win, app, 128, 128);
    CloseHandle(file);
    query("shared CWD and PATH", 1, "VFFORDER.TMP", win, app, 128, 128);
    file = create("C:\\VFFROOT.TMP", FILE_SHARE_READ);
    if (file == INVALID_HANDLE_VALUE)
        return 25;
    CloseHandle(file);
    query("private copy in root", 0, "VFFROOT.TMP", win, "C:\\", 128, 128);
    query("private root 3 bytes", 0, "VFFROOT.TMP", win, "C:\\", 3, 3);
    query("private slash in both", 0, name, win, "C:/PRB/APP/", 128, 128);

    if (!DeleteFileA("C:\\PRB\\OTHER\\VFFORDER.TMP"))
        return 26;
    file = create("C:\\PRB\\VFFORDER.TMP", FILE_SHARE_READ);
    if (file == INVALID_HANDLE_VALUE)
        return 27;
    CloseHandle(file);
    query("shared readable program dir and PATH", 1, "VFFORDER.TMP", win, app, 128, 128);
    if (!DeleteFileA("C:\\PRB\\EXTRA\\VFFORDER.TMP"))
        return 28;
    query("shared only readable program dir", 1, "VFFORDER.TMP", win, app, 128, 128);
    file = create("C:\\PRB\\OTHER\\VFFORDER.TMP", FILE_SHARE_READ);
    if (file == INVALID_HANDLE_VALUE)
        return 29;
    CloseHandle(file);
    file = create("C:\\WINDOWS\\SYSTEM\\VFFORDER.TMP", FILE_SHARE_READ);
    if (file == INVALID_HANDLE_VALUE)
        return 30;
    CloseHandle(file);
    query("private system and CWD", 0, "VFFORDER.TMP", win, app, 128, 128);
    file = create("C:\\PRB\\APP\\VFFORDER.TMP", FILE_SHARE_READ);
    if (file == INVALID_HANDLE_VALUE)
        return 31;
    CloseHandle(file);
    file = create("C:\\WINDOWS\\VFFORDER.TMP", FILE_SHARE_READ);
    if (file == INVALID_HANDLE_VALUE)
        return 32;
    CloseHandle(file);
    if (!DeleteFileA("C:\\WINDOWS\\SYSTEM\\VFFORDER.TMP"))
        return 33;
    query("shared app and Windows", 1, "VFFORDER.TMP", win, app, 128, 128);


    file = CreateFileA("C:\\PRB\\APP\\VFP98.TMP", GENERIC_READ,
                       FILE_SHARE_READ, NULL, OPEN_EXISTING,
                       FILE_ATTRIBUTE_NORMAL, NULL);
    if (file == INVALID_HANDLE_VALUE)
        return 8;
    query("private app no write share", 0, name, win, app, 128, 128);
    CloseHandle(file);
    file = CreateFileA("C:\\WINDOWS\\SYSTEM\\VFP98.TMP", GENERIC_READ,
                       FILE_SHARE_READ, NULL, OPEN_EXISTING,
                       FILE_ATTRIBUTE_NORMAL, NULL);
    if (file == INVALID_HANDLE_VALUE)
        return 9;
    query("shared system no write share", 1, name, win, app, 128, 128);
    CloseHandle(file);
    query("shared loaded version", 1, "VERSION.DLL", win, app, 128, 128);
    query("shared before explicit load", 1, "MSVFW32.DLL", win, app, 128, 128);
    module = LoadLibraryA("MSVFW32.DLL");
    if (!module)
        return 10;
    query("shared after explicit load", 1, "MSVFW32.DLL", win, app, 128, 128);
    FreeLibrary(module);


    file = CreateFileA("C:\\PRB\\APP\\VFP98.TMP", GENERIC_WRITE,
                       FILE_SHARE_READ, NULL, OPEN_EXISTING,
                       FILE_ATTRIBUTE_NORMAL, NULL);
    if (file == INVALID_HANDLE_VALUE)
        return 34;
    query("private app write open", 0, name, win, app, 128, 128);
    CloseHandle(file);
    file = CreateFileA("C:\\WINDOWS\\SYSTEM\\VFP98.TMP", GENERIC_WRITE,
                       FILE_SHARE_READ, NULL, OPEN_EXISTING,
                       FILE_ATTRIBUTE_NORMAL, NULL);
    if (file == INVALID_HANDLE_VALUE)
        return 35;
    query("shared system write open", 1, name, win, app, 128, 128);
    CloseHandle(file);
    query("private present dot app", 0, "VFFORDER.TMP", win, ".", 128, 128);
    query("private file as app", 0, name, win, "C:\\PRB\\APP\\VFP98.TMP", 128, 128);
    if (!SetCurrentDirectoryA("C:\\PRB"))
        return 36;
    query("private relative app and Windows", 0, "VFFORDER.TMP", win, "APP", 128, 128);
    query("private rooted app and Windows", 0, "VFFORDER.TMP", win, "\\PRB\\APP", 128, 128);
    query("private drive relative app and Windows", 0, "VFFORDER.TMP", win, "C:APP", 128, 128);
    query("private relative nested", 0, "APP\\VFP98.TMP", win, app, 128, 128);
    query("private qualified dot name", 0, ".\\APP\\VFP98.TMP", win, app, 128, 128);
    file = CreateFileA("C:\\PRB\\APP\\VFP98.TMP", GENERIC_READ,
                       0, NULL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file == INVALID_HANDLE_VALUE)
        return 37;
    query("private locked qualified name", 0, "C:\\PRB\\APP\\VFP98.TMP",
          win, app, 128, 128);
    query("private locked qualified dot name", 0, ".\\APP\\VFP98.TMP",
          win, app, 128, 128);
    CloseHandle(file);

    fputs("done\n", log_file);
    fclose(log_file);
    return 0;
}
