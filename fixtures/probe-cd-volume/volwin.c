/* VOLWIN.EXE: what Windows says of the volumes in C: and D:, and of
 * each file in the root of D:. Then it runs VOLDOS.EXE in a DOS box, which adds to the log. */
#include <windows.h>
#include <stdarg.h>

static HANDLE out;

static void say(const char *format, ...)
{
    char line[512];
    DWORD done;
    va_list args;
    va_start(args, format);
    wvsprintfA(line, format, args);
    va_end(args);
    WriteFile(out, line, lstrlenA(line), &done, NULL);
}

int main(void)
{
    char label[64] = "?", fs[32] = "?", path[MAX_PATH];
    DWORD serial = 0xDEADBEEF, longest = 0, flags = 0;
    BOOL ok;
    int drive;
    WIN32_FIND_DATAA found;
    HANDLE find, file;
    STARTUPINFOA start = { sizeof start };
    PROCESS_INFORMATION box;

    out = CreateFileA("C:\\VOL.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
    for (drive = 'C'; drive <= 'D'; drive++) {
        wsprintfA(path, "%c:\\", drive);
        ok = GetVolumeInformationA(path, label, sizeof label, &serial, &longest, &flags, fs, sizeof fs);
        say("volume %s %d error %lu [%s] %08lX longest %lu flags %lX [%s]\r\n",
            path, ok, GetLastError(), label, serial, longest, flags, fs);
    }
    find = FindFirstFileA("D:\\*.*", &found);
    while (find != INVALID_HANDLE_VALUE) {
        BY_HANDLE_FILE_INFORMATION info;
        ZeroMemory(&info, sizeof info);
        wsprintfA(path, "D:\\%s", found.cFileName);
        file = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
        ok = GetFileInformationByHandle(file, &info);
        say("file [%s] [%s]: %d serial %08lX\r\n",
            found.cFileName, found.cAlternateFileName, ok, info.dwVolumeSerialNumber);
        CloseHandle(file);
        if (!FindNextFileA(find, &found)) break;
    }
    CloseHandle(out);
    start.dwFlags = STARTF_USESHOWWINDOW;
    start.wShowWindow = SW_SHOWMINNOACTIVE;
    if (CreateProcessA(NULL, "C:\\VOLDOS.EXE", NULL, NULL, FALSE, 0, NULL, "C:\\", &start, &box))
        WaitForSingleObject(box.hProcess, 60000);
    out = CreateFileA("C:\\VOL.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, OPEN_ALWAYS, 0, NULL);
    SetFilePointer(out, 0, NULL, FILE_END);
    say("done\r\n");
    CloseHandle(out);
    return 0;
}
