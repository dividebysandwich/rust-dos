/* Logs, every 5 s for 5 minutes, what MechCommander 2 (Mc2Rel.exe
   00,1,6,2522, at 400000h) made of the card: C:\FLAGS.TXT. Reads only. */
#include <windows.h>
static DWORD get(HANDLE p, DWORD at)
{
    DWORD v = 0xEEEEEEEE, n;
    ReadProcessMemory(p, (void *)at, &v, 4, &n);
    return v;
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d)
{
    HANDLE out = CreateFileA("C:\\FLAGS.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                             NULL, CREATE_ALWAYS, 0, NULL);
    int i;
    for (i = 0; i < 60; i++) {
        HWND w = FindWindowA(NULL, "MechCommander2\\1.0");
        DWORD pid = 0, n;
        char t[400];
        HANDLE p;
        if (w) GetWindowThreadProcessId(w, &pid);
        p = pid ? OpenProcess(PROCESS_VM_READ, FALSE, pid) : NULL;
        if (p) {
            DWORD list = get(p, 0x76191C);
            wsprintfA(t, "%3d s: card %04X:%04X place %d, list %08X of %u, "
                "before it %08X, flags %08X, Direct3D device %08X, "
                "low-end check %08X\r\n", i * 5, get(p, 0x75BD60), get(p, 0x75BD64),
                get(p, 0x75C514), list, get(p, 0x6B20F0),
                list ? get(p, list - 4) : 0, get(p, 0x761828),
                get(p, 0x74BDA8), get(p, 0x74AC28));
            WriteFile(out, t, lstrlenA(t), &n, NULL);
            FlushFileBuffers(out);
            CloseHandle(p);
        }
        Sleep(5000);
    }
    CloseHandle(out);
    return 0;
}
