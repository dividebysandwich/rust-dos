/* What GetCommandLineA gives a Windows program that DOS starts, on Windows
 * 98 SE. The program copies itself under several names, writes a batch
 * file with the lines below, and runs it with COMMAND.COM /C. Each copy
 * logs its command line and its GetModuleFileNameA in brackets, with a
 * character beyond ASCII as \xNN; with "modules" for its argument also its
 * subsystem, the path of a DLL beside it and Toolhelp's name for it.
 * TAIL.COM logs the command tail and the path that a DOS program gets,
 * W16.EXE those of a Windows 3.1 program, and DEXEC.COM starts a program
 * with EXEC, as a DOS program does. Built twice: doscmd.exe for the GUI
 * subsystem and doscon.exe for a console, which COMMAND.COM waits for. */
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

/* Lines for both subsystems. */
static const char *const both[] = {
    "CHILD",
    "CHILD -a b",
    "child.exe   -a  b",
    "CHILD   ",
    "CHILD/x",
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
    "\"C:\\PRB\\A B\\CHILD.EXE\" modules",
    "AB~1\\CHILD.EXE modules",
    "\"Caf\202.exe\" modules",
    "\"A&B.EXE\" -a",
    "\"T(1).EXE\" -a",
    "\220T\\CHILD.EXE -a",
    "\201.EXE -a",
    "5\370.EXE -a",
    "CHILD \202 \220",
    "CHILD 0123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789",
    "CHILD=a",
    "CHILD,a",
    "CHILD\011a",
    "COPY CHILD.EXE \"\340\343 x.exe\">NUL",
    "\"\340\343 x.exe\" /x",
    "DEXEC C:\\PRB\\CHILD.EXE!   -a  b ",
    "DEXEC C:\\PRB\\MYTOOL~1.EXE! -a",
    "DEXEC child.exe!",
    "DEXEC child.exe!-a",
    "DEXEC child.exe! \202 \220",
    "DEXEC C:\\PRB\\AB~1\\CHILD.EXE! -a",
    "DEXEC AB~1\\child.exe! -a",
    "DEXEC ..\\PRB\\child.exe! -a",
    "DEXEC .\\child.exe! -a",
    "DEXEC \\PRB\\child.exe! -a",
    "DEXEC C:child.exe! -a",
    "DEXEC C:/PRB/child.exe! -a",
    "DEXEC c:\\prb\\..\\prb\\child.exe! -a",
    "DEXEC C:\\PRB\\A B\\CHILD.EXE! -a",
    "DEXEC CAF\220.EXE! -a",
    "DEXEC C:\\PRB\\CAF\220.EXE! -a",
    "DEXEC \220T\\CHILD.EXE! -a",
    "DEXEC A&B.EXE! -a",
    "DEXEC T(1).EXE! -a",
    "CD \220T",
    "C:\\PRB\\DEXEC child.exe! -a",
    "CD ..",
    "CD \"Long Folder\"",
    "CHILD modules",
    "C:\\PRB\\DEXEC child.exe! -a",
    "CD ..",
    "CD LONGFO~1",
    "CHILD modules",
    "C:\\PRB\\DEXEC child.exe! -a",
    "CD ..",
    "CD \"long folder\"",
    "C:\\PRB\\DEXEC child.exe! -a",
    "CD ..",
    "CD \"A B\"",
    "CHILD -a b",
    "\"My Tool (1).exe\" /x",
    "C:\\PRB\\DEXEC CHILD.EXE! -a",
    "CD ..",
    "PATH C:\\PRB\\A B;C:\\WINDOWS;C:\\WINDOWS\\COMMAND",
    "ONPATH -a b",
    "PATH C:\\PRB\\AB~1;C:\\WINDOWS;C:\\WINDOWS\\COMMAND",
    "ONPATH -a b",
};

/* Lines that start no copy of this program. */
static const char *const dos[] = {
    "TAIL",
    "TAIL -a b",
    "TAIL   -a  b  ",
    "\"TAIL\"  -a",
    "TAIL/x",
    "TAIL=a",
    "TAIL,a",
    "TAIL;a",
    "TAIL\011a",
    "TAIL   ",
    "TAIL 0123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789",
    "TAIL >X",
    "TAIL >X -b",
    "TAIL -a >X -b",
    "TAIL -a>X",
    "TAIL -a <NUL >X",
    "TAIL|TAIL",
    "TAIL -a|TAIL -b",
    "TAIL -a | TAIL -b | TAIL -c",
    "CALL PARM",
    "CALL PARM p",
    "CALL TAIL  -a  ",
    "CALL TAIL/x",
    "LH TAIL /x",
    "LH TAIL/x",
    "LH TAIL   -a  ",
    "LH TAIL",
    "IF EXIST TAIL.COM TAIL  -a  ",
    "FOR %%V IN (q) DO TAIL  -%%V  ",
    "%COMSPEC% /C TAIL  -a  ",
    "%COMSPEC% /C TAIL/x",
    "%COMSPEC% /C TAIL   ",
    "DEXEC tail.com! -a",
    "DEXEC ab~1\\longtail.com! -a",
    "DEXEC C:\\COMMAND.COM! /C TAIL -a",
    "DEXEC C:\\COMMAND.COM! /C TAIL -a~",
    "DEXEC C:\\COMMAND.COM! /C TAIL~",
    "DEXEC C:\\COMMAND.COM! /C TAIL -a@",
    "DEXEC C:\\COMMAND.COM! /C TAIL -a~b",
    "DEXEC C:\\COMMAND.COM! /E:512 /C TAIL -a <BYE.TXT",
    "DEXEC C:\\COMMAND.COM! /E:512/C TAIL -a <BYE.TXT",
    "DEXEC C:\\COMMAND.COM! /E:512~/C TAIL -a <BYE.TXT",
    "DEXEC C:\\COMMAND.COM! /E:512 ~/C TAIL -a <BYE.TXT",
    "TAIL > X -b",
    "TAIL 01234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901",
    "TAIL 0123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890",
    "\"A B\\LONGTAIL\" -a",
    "AB~1\\longtail.com -a",
    "W16",
    "W16 -a b",
    "W16   -a  b  ",
    "W16   ",
    "W16/x",
    "\"C:\\PRB\\A B\\W16.EXE\" -a",
    "DEXEC C:\\PRB\\W16.EXE!   -a  b ",
    "DEXEC w16.exe!-a",
    "DEXEC w16.exe!",
    "DEXEC C:\\PRB\\AB~1\\W16.EXE! -a",
    "DEXEC ab~1\\w16.exe! -a",
    "CD \"A B\"",
    "C:\\PRB\\DEXEC w16.exe! -a",
    "CD ..",
};

/* The line as its label in the log: no pipes, redirections or percent
 * signs, and a "?" for each character beyond ASCII. */
static void label(char *to, const char *line)
{
    for (; *line; ++line) {
        char c = *line;
        if (c == '%')
            continue;
        *to++ = c == '>' ? '}' : c == '<' ? '{' : c == '|' ? '!' : c == '\t' ? '^' : c < 0 ? '?' : c;
    }
    *to = 0;
}

static void add_lines(char *batch, const char *const *lines, DWORD count)
{
    static char name[300], buf[1000];
    DWORD i;
    for (i = 0; i < count; ++i) {
        label(name, lines[i]);
        wsprintfA(buf, "ECHO %s>>%s\r\n%s\r\nC:\\PRB\\WAIT.EXE\r\n", name, file, lines[i]);
        lstrcatA(batch, buf);
    }
}

/* Log `text`, in brackets after `what`. */
static void report(const char *what, const char *text)
{
    static char buf[3000];
    char *to = buf + wsprintfA(buf, "  %s [", what);
    for (; *text; ++text) {
        if (*text > 0)
            *to++ = *text;
        else
            to += wsprintfA(to, "\\x%02X", (unsigned char)*text);
    }
    lstrcpyA(to, "]\r\n");
    put(file, OPEN_ALWAYS, buf);
}

/* The path of XLIB.DLL, which is beside the copies in "A B" and "Long
 * Folder", and the name that Toolhelp has for this process. */
static void modules(void)
{
    typedef HANDLE(WINAPI * Snapshot)(DWORD, DWORD);
    typedef BOOL(WINAPI * Next)(HANDLE, void *);
    static struct {
        DWORD size, usage, id, heap, module, threads, parent;
        LONG priority;
        DWORD flags;
        char name[MAX_PATH];
    } entry;
    static char path[MAX_PATH];
    HMODULE kernel = GetModuleHandleA("KERNEL32.DLL"), dll = LoadLibraryA("XLIB.DLL");
    HANDLE all = ((Snapshot)GetProcAddress(kernel, "CreateToolhelp32Snapshot"))(2, 0);
    BOOL more;
    const BYTE *image = (const BYTE *)GetModuleHandleA(NULL);
    const IMAGE_NT_HEADERS *headers =
        (const IMAGE_NT_HEADERS *)(image + ((const IMAGE_DOS_HEADER *)image)->e_lfanew);
    report("subsystem", headers->OptionalHeader.Subsystem == 2 ? "GUI" : "console");
    if (dll)
        GetModuleFileNameA(dll, path, sizeof(path));
    report("dll from", path);
    entry.size = sizeof(entry);
    more = ((Next)GetProcAddress(kernel, "Process32First"))(all, &entry);
    while (more && entry.id != GetCurrentProcessId())
        more = ((Next)GetProcAddress(kernel, "Process32Next"))(all, &entry);
    report("toolhelp", more ? entry.name : "");
}

void start(void)
{
    static const char *const copies[] = {
        "CHILD.EXE", "My Tool (1).exe", "LongProgramName.exe", "Caf\351.exe",
        "A&B.EXE", "T(1).EXE", "\311T\\CHILD.EXE", "\374.EXE", "5\260.EXE",
        "A B\\CHILD.EXE", "A B\\My Tool (1).exe", "A B\\ONPATH.EXE",
        "Long Folder\\CHILD.EXE",
    };
    static char self[MAX_PATH], batch[40960], command[64];
    const char *line = GetCommandLineA();
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    DWORD i, code;
    GetModuleFileNameA(NULL, self, sizeof(self));
    if (lstrcmpiA(self, "C:\\PRB\\WAIT.EXE") == 0) {
        Sleep(1000);
        ExitProcess(0);
    }
    if (lstrcmpiA(self, "C:\\PRB\\DOSCMD.EXE") != 0) {
        report("gives", line);
        report("from", self);
        i = lstrlenA(line);
        if (i > 7 && lstrcmpA(line + i - 7, "modules") == 0)
            modules();
        ExitProcess(0);
    }
    SetCurrentDirectoryA("C:\\PRB");
    CreateDirectoryA("A B", NULL);
    CreateDirectoryA("Long Folder", NULL);
    CreateDirectoryA("\311T", NULL);
    CopyFileA("XLIB.DLL", "Long Folder\\XLIB.DLL", FALSE);
    CopyFileA("TAIL.COM", "A B\\LONGTAIL.COM", FALSE);
    CopyFileA("XLIB.DLL", "A B\\XLIB.DLL", FALSE);
    CopyFileA("W16.EXE", "A B\\W16.EXE", FALSE);
    DeleteFileA("XLIB.DLL");
    put("PARM.BAT", CREATE_ALWAYS, "TAIL %1 %2 %3\r\n");
    /* What a COMMAND.COM that finds no /C reads. */
    put("BYE.TXT", CREATE_ALWAYS, "TAIL -i\r\nEXIT\r\n");
    /* The console copy waits, so that the next line finds the log done. */
    CopyFileA("DOSCON.EXE", "WAIT.EXE", FALSE);
    for (code = 0; code < 2; ++code) {
        for (i = 0; i < sizeof(copies) / sizeof(copies[0]); ++i)
            if (!CopyFileA(code ? "DOSCON.EXE" : "DOSCMD.EXE", copies[i], FALSE))
                report("no copy of", copies[i]);
        lstrcpyA(batch, "@ECHO OFF\r\nC:\r\nCD \\PRB\r\n");
        add_lines(batch, both, sizeof(both) / sizeof(both[0]));
        if (code)
            add_lines(batch, dos, sizeof(dos) / sizeof(dos[0]));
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
        WaitForSingleObject(pi.hProcess, 600000);
        Sleep(3000);
    }
    put(file, OPEN_ALWAYS, "done\r\n");
    ExitProcess(0);
}
