#include <windows.h>

static void record(const char *line)
{
    HANDLE file = CreateFileA("C:\\IS55.TXT", GENERIC_WRITE,
                              FILE_SHARE_READ | FILE_SHARE_WRITE,
                              NULL, OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        DWORD written;
        SetFilePointer(file, 0, NULL, FILE_END);
        WriteFile(file, line, lstrlenA(line), &written, NULL);
        WriteFile(file, "\r\n", 2, &written, NULL);
        FlushFileBuffers(file);
        CloseHandle(file);
    }
}

static void run_case(const char *label, const char *dir, const char *extra_args)
{
    static STARTUPINFOA startup = { sizeof(startup) };
    PROCESS_INFORMATION process;
    char setup[MAX_PATH];
    char command[MAX_PATH];

    record(label);
    lstrcpyA(setup, dir);
    if (setup[lstrlenA(setup) - 1] != '\\')
        lstrcatA(setup, "\\");
    lstrcatA(setup, "SETUP.EXE");
    lstrcpyA(command, "\"");
    lstrcatA(command, setup);
    lstrcatA(command, "\"");
    if (extra_args && extra_args[0]) {
        lstrcatA(command, " ");
        lstrcatA(command, extra_args);
    }
    if (!CreateProcessA(setup, command, NULL, NULL, FALSE, 0, NULL, dir,
                        &startup, &process)) {
        record("CreateProcessA failed");
        return;
    }
    WaitForSingleObject(process.hProcess, 8000);
    TerminateProcess(process.hProcess, 0);
    WaitForSingleObject(process.hProcess, 2000);
    CloseHandle(process.hProcess);
    CloseHandle(process.hThread);
}

static void copy_one(const char *dst, const char *name)
{
    char src[MAX_PATH];
    char out[MAX_PATH];
    lstrcpyA(src, "C:\\STCD\\");
    lstrcatA(src, name);
    lstrcpyA(out, dst);
    if (out[lstrlenA(out) - 1] != '\\')
        lstrcatA(out, "\\");
    lstrcatA(out, name);
    CopyFileA(src, out, FALSE);
}

static void copy_setup_files(const char *dst, BOOL with_lid)
{
    if (lstrcmpiA(dst, "C:\\") != 0)
        CreateDirectoryA(dst, NULL);
    copy_one(dst, "SETUP.EXE");
    copy_one(dst, "_INST32I.EX_");
    copy_one(dst, "SETUP.INS");
    copy_one(dst, "SETUP.INI");
    copy_one(dst, "LANG.DAT");
    copy_one(dst, "OS.DAT");
    copy_one(dst, "_SETUP.DLL");
    copy_one(dst, "LAYOUT.BIN");
    copy_one(dst, "DATA.TAG");
    copy_one(dst, "_SYS1.HDR");
    copy_one(dst, "_SYS1.CAB");
    copy_one(dst, "_USER1.HDR");
    copy_one(dst, "_USER1.CAB");
    if (with_lid)
        copy_one(dst, "SETUP.LID");
}

void start(void)
{
    DeleteFileA("C:\\IS55.TXT");

    run_case("[Subdirectory with SETUP.LID]", "C:\\STCD", "");
    Sleep(3000);

    copy_setup_files("C:\\", TRUE);
    run_case("[Drive root with SETUP.LID]", "C:\\", "");
    DeleteFileA("C:\\SETUP.EXE");
    DeleteFileA("C:\\_INST32I.EX_");
    DeleteFileA("C:\\SETUP.INS");
    DeleteFileA("C:\\SETUP.INI");
    DeleteFileA("C:\\LANG.DAT");
    DeleteFileA("C:\\OS.DAT");
    DeleteFileA("C:\\_SETUP.DLL");
    DeleteFileA("C:\\LAYOUT.BIN");
    DeleteFileA("C:\\DATA.TAG");
    DeleteFileA("C:\\_SYS1.HDR");
    DeleteFileA("C:\\_SYS1.CAB");
    DeleteFileA("C:\\_USER1.HDR");
    DeleteFileA("C:\\_USER1.CAB");
    DeleteFileA("C:\\SETUP.LID");
    Sleep(3000);

    copy_setup_files("C:\\Test Folder", TRUE);
    run_case("[Spaced directory with SETUP.LID]", "C:\\Test Folder", "");
    Sleep(3000);

    run_case("[Subdirectory with own arg]", "C:\\STCD", "1");

    record("done");
    ExitProcess(0);
}
