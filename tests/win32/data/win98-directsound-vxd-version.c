/* Windows 98 SE in 86Box 6.0 (AX6BC, Pentium II, 128 MB) ran this
 * probe from WIN.INI's run= line. The output is in the matching .txt.
 *
 * Copy DSOUND.VXD from each Microsoft redistributable to C:\ANAKPROB:
 * DX7.VXD: DirectX 7 from Anakin's Speedway's DirectX.cab.
 * DX8.VXD: Win9x DX80en.exe on Max Payne's CD (DXVER.INF 4.08.00.0400,
 * the file version also used by the built-in Windows 95's DirectX 8.0a).
 * DX9.VXD: 9.0c DirectX.cab (DXVER.INF 4.09.00.0904).
 * The drivers are data inputs to VERSION.DLL.
 *
 * Visual Studio 2019 x86:
 *   cl /O1 /GS- /Zl win98-directsound-vxd-version.c /link /NODEFAULTLIB
 *      /ENTRY:entry /SUBSYSTEM:WINDOWS kernel32.lib user32.lib version.lib
 * Set the two little-endian subsystem version words at offsets 48 and
 * 50 of the PE optional header to 4 and 0, then run as PROBE.EXE. */
#include <windows.h>

static void line(HANDLE output, const char *text)
{
    DWORD written;
    WriteFile(output, text, lstrlenA(text), &written, NULL);
}

static void file_version(HANDLE output, const char *name)
{
    char text[160];
    BYTE buffer[2048];
    DWORD ignored;
    UINT length;
    VS_FIXEDFILEINFO *fixed;
    DWORD size = GetFileVersionInfoSizeA(name, &ignored);
    if (size && size <= sizeof(buffer) &&
        GetFileVersionInfoA(name, 0, size, buffer) &&
        VerQueryValueA(buffer, "\\", (void **)&fixed, &length) &&
        length >= sizeof(*fixed)) {
        wsprintfA(text, "%s %08lX %08lX type=%lx subtype=%lx\r\n",
            name, fixed->dwFileVersionMS, fixed->dwFileVersionLS,
            fixed->dwFileType, fixed->dwFileSubtype);
    } else {
        wsprintfA(text, "%s version unavailable\r\n", name);
    }
    line(output, text);
}

void WINAPI entry(void)
{
    char text[64];
    HANDLE output = CreateFileA(
        "C:\\ANAKPROB\\RESULT.TXT", GENERIC_WRITE, FILE_SHARE_READ,
        NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (output == INVALID_HANDLE_VALUE)
        ExitProcess(1);
    wsprintfA(text, "GetVersion: %08lX\r\n", GetVersion());
    line(output, text);
    file_version(output, "C:\\WINDOWS\\SYSTEM\\DSOUND.VXD");
    file_version(output, "C:\\ANAKPROB\\DX7.VXD");
    file_version(output, "C:\\ANAKPROB\\DX8.VXD");
    file_version(output, "C:\\ANAKPROB\\DX9.VXD");
    line(output, "done\r\n");
    FlushFileBuffers(output);
    CloseHandle(output);
    ExitProcess(0);
}
