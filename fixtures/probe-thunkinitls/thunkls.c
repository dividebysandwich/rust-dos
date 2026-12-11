/* What Windows 98's KERNEL32 ThunkInitLS (ordinal 43) returns when the
 * 16-bit DLL or its thunk data isn't there. A 32-bit DLL made by the
 * thunk compiler calls it from its entry point, and fails to load when
 * it returns 0. */
#include <windows.h>
#include <stdio.h>

DWORD WINAPI ThunkInitLS(LPDWORD thunk, LPCSTR thkbuf, DWORD len, LPCSTR dll16,
                         LPCSTR thkbuf16);

int main(void)
{
    FILE *out = fopen("C:\\PRB\\THUNKLS.TXT", "w");
    char buf[64];
    DWORD thunk, r;

    memset(buf, 0, sizeof buf);
    lstrcpyA(buf, "LS01");

    thunk = 0x12345678;
    SetLastError(0xABCD);
    r = ThunkInitLS(&thunk, buf, sizeof buf, "NOSUCH16.DLL", "X_ThunkData16");
    fprintf(out, "no such 16-bit DLL: returns %lu, thunk %08lX, last error %lu\n", r, thunk,
            GetLastError());

    thunk = 0x12345678;
    SetLastError(0xABCD);
    r = ThunkInitLS(&thunk, buf, sizeof buf, "COMMDLG.DLL", "NOSUCH_ThunkData16");
    fprintf(out, "COMMDLG.DLL without that name: returns %lu, thunk %08lX, last error %lu\n",
            r, thunk, GetLastError());
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
