/* DXINST.EXE: installs a DirectX redistributable on Windows 98 SE
   without input, for the images the probe's runs use (see the README).
   Started from WIN.INI's run= line, with the package's files in
   C:\DX9\X, or a self-extracting package at C:\DX9\DXREDIST.EXE.
   First start: unpacks DXREDIST.EXE, if there is one, into C:\DX9\X
   (/Q /T:), runs DXSETUP.EXE /silent there, and restarts Windows, so
   the files that were in use are replaced. Second start: waits until
   DXDLLREG.EXE, which registers the setup's DLLs from RunOnce, has
   ended, deletes C:\DX9\X and DXREDIST.EXE, empties WIN.INI's run= and
   load= and AUTOEXEC.BAT (which set the Windows files' folder, see the
   README), writes C:\DX9\DXINST.TXT and shuts Windows down. Built like
   DPNHPRB.EXE (build.cmd). */
#include <windows.h>
#include <tlhelp32.h>

#pragma function(memset)
void *memset(void *p, int c, size_t n)
{
    volatile char *b = (volatile char *)p;
    while (n--)
        *b++ = (char)c;
    return p;
}

static void append(const char *path, const char *text)
{
    DWORD w;
    HANDLE f = CreateFileA(path, GENERIC_WRITE, 0, 0, OPEN_ALWAYS, 0, 0);
    if (f == INVALID_HANDLE_VALUE)
        return;
    SetFilePointer(f, 0, 0, FILE_END);
    WriteFile(f, text, lstrlenA(text), &w, 0);
    FlushFileBuffers(f);
    CloseHandle(f);
}

static void hex8(char *out, DWORD v)
{
    int i;
    for (i = 7; i >= 0; i--, v >>= 4)
        out[i] = "0123456789ABCDEF"[v & 15];
    out[8] = 0;
}

#define NOTES "C:\\DX9\\NOTES.TXT"

/* Runs a command line, waits for it, and notes its exit code. */
static void run(char *cmd)
{
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    DWORD code = 0xFFFFFFFF;
    char line[512], h[9];

    memset(&si, 0, sizeof si);
    si.cb = sizeof si;
    if (CreateProcessA(0, cmd, 0, 0, FALSE, 0, 0, "C:\\DX9", &si, &pi)) {
        WaitForSingleObject(pi.hProcess, INFINITE);
        GetExitCodeProcess(pi.hProcess, &code);
        CloseHandle(pi.hProcess);
        CloseHandle(pi.hThread);
        hex8(h, code);
    } else {
        hex8(h, GetLastError());
        lstrcpyA(line, "CreateProcess failed ");
        lstrcatA(line, h);
        lstrcatA(line, ": ");
        lstrcatA(line, cmd);
        lstrcatA(line, "\r\n");
        append(NOTES, line);
        return;
    }
    lstrcpyA(line, cmd);
    lstrcatA(line, ": exit code ");
    lstrcatA(line, h);
    lstrcatA(line, "\r\n");
    append(NOTES, line);
}

static void delete_tree(const char *dir)
{
    WIN32_FIND_DATAA fd;
    char pat[MAX_PATH], path[MAX_PATH];
    HANDLE h;

    lstrcpyA(pat, dir);
    lstrcatA(pat, "\\*");
    h = FindFirstFileA(pat, &fd);
    if (h != INVALID_HANDLE_VALUE) {
        do {
            if (!lstrcmpA(fd.cFileName, ".") || !lstrcmpA(fd.cFileName, ".."))
                continue;
            lstrcpyA(path, dir);
            lstrcatA(path, "\\");
            lstrcatA(path, fd.cFileName);
            if (fd.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY)
                delete_tree(path);
            else {
                SetFileAttributesA(path, FILE_ATTRIBUTE_NORMAL);
                DeleteFileA(path);
            }
        } while (FindNextFileA(h, &fd));
        FindClose(h);
    }
    RemoveDirectoryA(dir);
}

/* Whether a process whose program's name contains `part` runs. */
static int running(const char *part)
{
    PROCESSENTRY32 pe;
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    int found = 0;
    if (snap == INVALID_HANDLE_VALUE)
        return 0;
    pe.dwSize = sizeof pe;
    if (Process32First(snap, &pe)) {
        do {
            char *p = pe.szExeFile;
            CharUpperA(p);
            for (; *p; p++) {
                int i = 0;
                while (part[i] && p[i] == part[i])
                    i++;
                if (!part[i]) {
                    found = 1;
                    break;
                }
            }
        } while (!found && Process32Next(snap, &pe));
    }
    CloseHandle(snap);
    return found;
}

void start(void)
{
    char cmd1[] = "C:\\DX9\\DXREDIST.EXE /Q /T:C:\\DX9\\X";
    char cmd2[] = "C:\\DX9\\X\\DXSETUP.EXE /silent";
    static char buf[4096];
    char dx[64], line[256];
    DWORD type, len, r;
    HKEY k;
    HANDLE f;

    if (GetFileAttributesA("C:\\DX9\\PHASE1.TXT") == 0xFFFFFFFF) {
        /* Before the setup runs, so that a setup that restarts Windows
           itself doesn't run it twice. */
        append("C:\\DX9\\PHASE1.TXT", "setup started\r\n");
        if (GetFileAttributesA("C:\\DX9\\DXREDIST.EXE") != 0xFFFFFFFF)
            run(cmd1);
        run(cmd2);
        Sleep(10000);
        append(NOTES, "restarting\r\n");
        ExitWindowsEx(EWX_REBOOT | EWX_FORCE, 0);
        ExitProcess(0);
    }
    /* The setup registers its DLLs with DXDLLREG.EXE from RunOnce at
       this start, which may still run beside this program: wait until it
       has ended, for 10 minutes at most. */
    Sleep(30000);
    for (r = 0; r < 120 && (running("DXDLLREG") || running("RUNONCE")); r++)
        Sleep(5000);
    Sleep(10000);
    delete_tree("C:\\DX9\\X");
    DeleteFileA("C:\\DX9\\DXREDIST.EXE");
    WriteProfileStringA("windows", "run", "");
    WriteProfileStringA("windows", "load", "");
    f = CreateFileA("C:\\AUTOEXEC.BAT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    if (f != INVALID_HANDLE_VALUE)
        CloseHandle(f);
    dx[0] = 0;
    if (RegOpenKeyExA(HKEY_LOCAL_MACHINE, "Software\\Microsoft\\DirectX", 0, KEY_READ, &k) ==
        ERROR_SUCCESS) {
        len = sizeof dx - 1;
        if (RegQueryValueExA(k, "Version", 0, &type, (BYTE *)dx, &len) == ERROR_SUCCESS)
            dx[len] = 0;
        RegCloseKey(k);
    }
    /* The log: the first start's notes, then the DirectX version. */
    f = CreateFileA(NOTES, GENERIC_READ, 0, 0, OPEN_EXISTING, 0, 0);
    if (f != INVALID_HANDLE_VALUE) {
        if (ReadFile(f, buf, sizeof buf - 1, &r, 0)) {
            buf[r] = 0;
            append("C:\\DX9\\DXINST.TXT", buf);
        }
        CloseHandle(f);
    }
    lstrcpyA(line, "DirectX after the restart: ");
    lstrcatA(line, dx);
    lstrcatA(line, "\r\ndone\r\n");
    append("C:\\DX9\\DXINST.TXT", line);
    Sleep(5000);
    ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
    ExitProcess(0);
}
