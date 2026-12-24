/* What GetCommandLineA gives a Windows program that COMMAND.COM starts,
 * for names with and without quotes, on Windows 98 SE. The program copies
 * itself under several names, writes a batch file that starts the copies,
 * and runs it with COMMAND.COM /C. Each copy logs its command line and its
 * GetModuleFileNameA in brackets. TAIL.COM logs the command tail that a
 * DOS program gets, and DEXEC.COM starts the copies as a DOS program does,
 * with EXEC. Built twice: doscmd.exe for the GUI subsystem and
 * doscon.exe for a console, which COMMAND.COM waits for. */
#include <windows.h>

static const char file[] = "C:\\PRB\\DOSCMD.TXT";

static void put(const char *path, DWORD how, const char *text)
{
    DWORD n;
    HANDLE h = CreateFileA(path, GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
        how, 0, NULL);
    SetFilePointer(h, 0, NULL, FILE_END);
    WriteFile(h, text, lstrlenA(text), &n, NULL);
    CloseHandle(h);
}

static const char *const lines[] = {
    "CHILD",
    "CHILD -a b",
    "child.exe   -a  b",
    "\"CHILD\" -a b",
    "\"CHILD.EXE\" -a b",
    "C:\\PRB\\CHILD.EXE -a b",
    "\"C:\\PRB\\CHILD.EXE\" -a b",
    "..\\PRB\\CHILD -a b",
    "\"My Tool (1).exe\"",
    "\"My Tool (1).exe\" /x",
    "\"my tool (1)\" /x",
    "MYTOOL~1.EXE /x",
    "\"MYTOOL~1.EXE\" /x",
    "LongProgramName.exe /x",
    "\"C:\\PRB\\A B\\CHILD.EXE\" -a \"b c\"",
    "\"C:\\PRB\\A B\"\\CHILD.EXE -a b",
    "CD \"A B\"",
    "CHILD -a b",
    "\"My Tool (1).exe\" /x",
    "CD ..",
    "PATH C:\\PRB\\A B;C:\\WINDOWS;C:\\WINDOWS\\COMMAND",
    "ONPATH -a b",
    "TAIL",
    "TAIL -a b",
    "TAIL   -a  b  ",
    "\"TAIL\"  -a",
    "TAIL/x",
    "DEXEC A",
    "DEXEC B",
    "DEXEC C",
    "DEXEC D",
};

void start(void)
{
    static const char *const copies[] = {
        "CHILD.EXE", "My Tool (1).exe", "LongProgramName.exe",
        "A B\\CHILD.EXE", "A B\\My Tool (1).exe", "A B\\ONPATH.EXE",
    };
    static char self[MAX_PATH], buf[1200], batch[8192], command[64];
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    DWORD i, code;
    GetModuleFileNameA(NULL, self, sizeof(self));
    if (lstrcmpiA(self, "C:\\PRB\\WAIT.EXE") == 0) {
        Sleep(1500);
        ExitProcess(0);
    }
    if (lstrcmpiA(self, "C:\\PRB\\DOSCMD.EXE") != 0) {
        wsprintfA(buf, "  gives [%s]\r\n  from [%s]\r\n", GetCommandLineA(), self);
        put(file, OPEN_ALWAYS, buf);
        ExitProcess(0);
    }
    SetCurrentDirectoryA("C:\\PRB");
    CreateDirectoryA("A B", NULL);
    /* The console copy waits, so that the next line finds the log done. */
    CopyFileA("DOSCON.EXE", "WAIT.EXE", FALSE);
    for (code = 0; code < 2; ++code) {
        for (i = 0; i < sizeof(copies) / sizeof(copies[0]); ++i)
            CopyFileA(code ? "DOSCON.EXE" : "DOSCMD.EXE", copies[i], FALSE);
        lstrcpyA(batch, "@ECHO OFF\r\nC:\r\nCD \\PRB\r\n");
        for (i = 0; i < sizeof(lines) / sizeof(lines[0]); ++i) {
            wsprintfA(buf, "ECHO %s>>%s\r\n%s\r\nC:\\PRB\\WAIT.EXE\r\n", lines[i], file, lines[i]);
            lstrcatA(batch, buf);
        }
        put("RUN.BAT", CREATE_ALWAYS, batch);
        put(file, OPEN_ALWAYS, code ? "== a console program\r\n" : "== a GUI program\r\n");
        for (i = 0; i < sizeof(si); ++i)
            ((volatile char *)&si)[i] = 0;
        si.cb = sizeof(si);
        lstrcpyA(command, "C:\\COMMAND.COM /C C:\\PRB\\RUN.BAT");
        if (!CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
            put(file, OPEN_ALWAYS, "COMMAND.COM didn't start\r\n");
            continue;
        }
        WaitForSingleObject(pi.hProcess, 300000);
        Sleep(3000);
    }
    put(file, OPEN_ALWAYS, "done\r\n");
    ExitProcess(0);
}
