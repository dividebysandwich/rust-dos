/* Probe for Win98 SE INI creation by the ANSI profile write APIs.
 * The probe uses its own files in the guest's C: root, writes the
 * results to RD3512.TXT and displays them in a dialog. Check the
 * created file sizes with DIR C:\RD3512?.INI.
 *
 * With an x86 MSVC developer prompt:
 *   cl /W4 /WX /O1 /GS- /c win98-profile-file-creation.c
 *   link /nodefaultlib /entry:start /subsystem:windows /safeseh:no
 *     /dynamicbase:no /nxcompat:no win98-profile-file-creation.obj
 *     kernel32.lib user32.lib /out:PROFILE.EXE
 * Set the PE optional header's OS and subsystem versions to 4.0 to
 * run an executable produced by current MSVC on Windows 98 SE.
 *
 * The .txt beside this source records the native probe's results.
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static char out[768];

static void check(const char *label, BOOL ok, DWORD error, const char *path)
{
    DWORD after = GetFileAttributesA(path);
    wsprintfA(out + lstrlenA(out), "%s: ok=%lu err=%lu exists=%d\r\n",
              label, (DWORD)ok, error, after != INVALID_FILE_ATTRIBUTES);
}

void start(void)
{
    const char *section = "C:\\RD3512S.INI";
    const char *key = "C:\\RD3512K.INI";
    const char *profile = "C:\\RD3512P.INI";
    const char *stored = "C:\\RD3512W.INI";
    const DWORD marker = 0x1234;
    DWORD error, written;
    BOOL ok;
    HANDLE file;
    DeleteFileA(section);
    DeleteFileA(key);
    DeleteFileA(profile);
    DeleteFileA(stored);

    SetLastError(marker);
    ok = WritePrivateProfileStringA("Test", NULL, NULL, section);
    error = GetLastError();
    check("delete missing section", ok, error, section);

    SetLastError(marker);
    ok = WritePrivateProfileStringA("Test", "Key", NULL, key);
    error = GetLastError();
    check("delete missing key", ok, error, key);

    SetLastError(marker);
    ok = WritePrivateProfileSectionA("Test", NULL, profile);
    error = GetLastError();
    check("delete section API", ok, error, profile);

    SetLastError(marker);
    ok = WritePrivateProfileStringA("Test", "Key", "Value", stored);
    error = GetLastError();
    check("write missing file", ok, error, stored);

    SetLastError(marker);
    ok = WritePrivateProfileStringA(NULL, NULL, NULL, "C:\\RD3512F.INI");
    error = GetLastError();
    check("flush missing file", ok, error, "C:\\RD3512F.INI");

    SetLastError(marker);
    ok = WritePrivateProfileStringA("Test", NULL, NULL, "C:\\RD3512Z\\NO.INI");
    error = GetLastError();
    check("delete missing parent", ok, error, "C:\\RD3512Z\\NO.INI");

    SetLastError(marker);
    ok = WritePrivateProfileStringA(NULL, NULL, NULL, stored);
    error = GetLastError();
    check("flush existing file", ok, error, stored);

    SetLastError(marker);
    ok = WritePrivateProfileStringA(NULL, NULL, NULL, NULL);
    error = GetLastError();
    check("flush all NULL private", ok, error, "C:\\RD3512F.INI");

    SetLastError(marker);
    ok = WriteProfileStringA(NULL, NULL, NULL);
    error = GetLastError();
    check("flush all NULL global", ok, error, "C:\\RD3512F.INI");

    SetLastError(marker);
    ok = WritePrivateProfileStringA(NULL, NULL, NULL, "");
    error = GetLastError();
    check("flush empty filename", ok, error, "C:\\RD3512F.INI");

    {
        const char *path = GetDriveTypeA("D:\\") == DRIVE_FIXED
            ? "D:\\RD3512Z\\NO.INI" : "C:\\RD3512Z\\NO.INI";
        SetLastError(marker);
        ok = WritePrivateProfileStringA("Test", "Key", "Value", path);
        error = GetLastError();
        check(path, ok, error, path);
    }

    file = CreateFileA("C:\\RD3512.TXT", GENERIC_WRITE, 0, NULL,
                       CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        WriteFile(file, out, lstrlenA(out), &written, NULL);
        CloseHandle(file);
    }
    MessageBoxA(NULL, out, "Profile file probe", MB_OK);
    ExitProcess(0);
}
