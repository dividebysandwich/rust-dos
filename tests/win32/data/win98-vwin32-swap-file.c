#include <windows.h>

struct regs {
    DWORD ebx, edx, ecx, eax, edi, esi, flags;
};

static void emit(HANDLE log, DWORD value)
{
    static const char digits[] = "0123456789ABCDEF";
    char text[9];
    DWORD written;
    int i;
    for (i = 0; i < 8; ++i)
        text[i] = digits[(value >> (28 - i * 4)) & 15];
    text[8] = ' ';
    WriteFile(log, text, sizeof(text), &written, NULL);
}

static void query(HANDLE device, HANDLE log, DWORD code, DWORD ax, DWORD cx,
                  DWORD bx, DWORD flags)
{
    BYTE buffer[260];
    struct regs r;
    DWORD returned = 0xDEADBEEF;
    DWORD result, error, changed = 0;
    DWORD written;
    unsigned i;

    for (i = 0; i < sizeof(buffer); ++i)
        buffer[i] = 0xA5;
    if (cx == 0x086F)
        buffer[0] = 16;
    r.ebx = bx;
    r.edx = (DWORD)buffer;
    r.ecx = cx;
    r.eax = ax;
    r.edi = 0;
    r.esi = 0;
    r.flags = flags;
    SetLastError(0x5A5A);
    result = DeviceIoControl(device, code, &r, sizeof(r), &r, sizeof(r),
                             &returned, NULL);
    error = GetLastError();
    for (i = 0; i < sizeof(buffer); ++i)
        if (buffer[i] != (i == 0 && cx == 0x086F ? 16 : 0xA5))
            changed = i + 1;
    emit(log, code);
    emit(log, ax);
    emit(log, cx);
    emit(log, bx);
    emit(log, flags);
    emit(log, result);
    emit(log, error);
    emit(log, returned);
    emit(log, r.eax);
    emit(log, r.ebx);
    emit(log, r.ecx);
    emit(log, r.edx == (DWORD)buffer);
    emit(log, r.edi);
    emit(log, r.esi);
    emit(log, r.flags);
    emit(log, changed);
    if ((cx == 0x086E || cx == 0x486E) && changed && !buffer[changed - 1])
        WriteFile(log, buffer, changed - 1, &written, NULL);
    WriteFile(log, "\r\n", 2, &written, NULL);
}

void start(void)
{
    DWORD written;
    HANDLE log = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, 0, NULL,
                             CREATE_ALWAYS, 0, NULL);
    HANDLE device = CreateFileA("\\\\.\\VWIN32", GENERIC_READ,
                                FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
                                OPEN_EXISTING, 0, NULL);
    if (log == INVALID_HANDLE_VALUE || device == INVALID_HANDLE_VALUE)
        ExitProcess(1);
    WriteFile(log, "GetVersion ", 11, &written, NULL);
    emit(log, GetVersion());
    WriteFile(log, "\r\n", 2, &written, NULL);
    query(device, log, 1, 0x440D, 0x086E, 0, 0x8000);
    query(device, log, 1, 0x440D, 0x086E, 3, 0x8000);
    query(device, log, 1, 0x440D, 0x086E, 0xF118, 0x8000);
    query(device, log, 1, 0x440D, 0x086E, 3, 0);
    query(device, log, 1, 0x440D, 0x486E, 3, 0x8000);
    query(device, log, 1, 0x440D, 0x086F, 3, 0x8000);
    query(device, log, 1, 0x440D, 0x086F, 0xF118, 0x8000);
    WriteFile(log, "done\r\n", 6, &written, NULL);
    CloseHandle(device);
    CloseHandle(log);
    ExitProcess(0);
}
