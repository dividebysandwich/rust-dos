/* Run under Windows 98 SE with the DirectSound driver from each
 * Microsoft redistributable beside the probe in C:\ANAKPROB. The
 * Windows drivers are data inputs to VERSION.DLL. */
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
