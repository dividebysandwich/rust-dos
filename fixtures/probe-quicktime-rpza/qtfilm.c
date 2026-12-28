/* Plays C:\PRB\FILM.MOV in QuickTime 2.1.1's Movie Player on an 800x600
   desktop of 16 bits and logs where the player's large heap blocks are. */
#ifndef PAD
#define PAD 0
#endif
#include <windows.h>
#include <tlhelp32.h>
#include <stdio.h>
#include <stdlib.h>
static FILE *f;
static DWORD film;
static void heaps(DWORD pid) {
    HANDLE s = CreateToolhelp32Snapshot(TH32CS_SNAPHEAPLIST, pid);
    HEAPLIST32 l; HEAPENTRY32 e;
    l.dwSize = sizeof l;
    if (Heap32ListFirst(s, &l)) do {
        e.dwSize = sizeof e;
        if (Heap32First(&e, pid, l.th32HeapID)) do {
            if (e.dwBlockSize == 0x26408) film = e.dwAddress;
            if (e.dwBlockSize >= 0x8000)
                fprintf(f, "  heap %08lX block %08lX off %04lX size %06lX flags %lX\n", l.th32HeapID, e.dwAddress, e.dwAddress & 0xFFFF, e.dwBlockSize, e.dwFlags);
            e.dwSize = sizeof e;
        } while (Heap32Next(&e));
        l.dwSize = sizeof l;
    } while (Heap32ListNext(s, &l));
    CloseHandle(s);
}
/* The player's private regions of 128 KB or more. */
static void regions(HANDLE p) {
    BYTE *a = (BYTE *)0x400000; MEMORY_BASIC_INFORMATION m;
    while (a < (BYTE *)0xC0000000 && VirtualQueryEx(p, a, &m, sizeof m)) {
        if (m.State == MEM_COMMIT && m.RegionSize >= 0x20000)
            fprintf(f, "  region %08lX alloc %08lX size %06lX protect %lX type %lX\n", (DWORD)m.BaseAddress, (DWORD)m.AllocationBase, m.RegionSize, m.Protect, m.Type);
        a = (BYTE *)m.BaseAddress + m.RegionSize;
    }
}
/* The screen as a 24-bit BMP, C:\\PRB\\S<n>.BMP. */
static void shot(int n) {
    HDC s = GetDC(0), d = CreateCompatibleDC(s);
    int w = GetSystemMetrics(0), h = GetSystemMetrics(1);
    HBITMAP b = CreateCompatibleBitmap(s, w, h);
    BITMAPFILEHEADER fh; BITMAPINFOHEADER bi; BYTE *bits; char name[32]; FILE *o;
    HGDIOBJ old = SelectObject(d, b);
    BitBlt(d, 0, 0, w, h, s, 0, 0, SRCCOPY);
    SelectObject(d, old);
    memset(&bi, 0, sizeof bi); bi.biSize = sizeof bi; bi.biWidth = w; bi.biHeight = h; bi.biPlanes = 1; bi.biBitCount = 24;
    bits = VirtualAlloc(0, w * h * 3, MEM_COMMIT, PAGE_READWRITE);
    GetDIBits(d, b, 0, h, bits, (BITMAPINFO *)&bi, DIB_RGB_COLORS);
    memset(&fh, 0, sizeof fh); fh.bfType = 0x4D42; fh.bfOffBits = sizeof fh + sizeof bi; fh.bfSize = fh.bfOffBits + w * h * 3;
    sprintf(name, "C:\\PRB\\S%d.BMP", n);
    o = fopen(name, "wb");
    if (o) { fwrite(&fh, sizeof fh, 1, o); fwrite(&bi, sizeof bi, 1, o); fwrite(bits, w * h * 3, 1, o); fclose(o); }
    VirtualFree(bits, 0, MEM_RELEASE); DeleteObject(b); DeleteDC(d); ReleaseDC(0, s);
}
static void dci(void) {
    HMODULE m = LoadLibrary("DCIMAN32.DLL");
    HDC (WINAPI *open)(void) = (void *)GetProcAddress(m, "DCIOpenProvider");
    int (WINAPI *primary)(HDC, DWORD **) = (void *)GetProcAddress(m, "DCICreatePrimary");
    HDC h = open ? open() : 0; DWORD *s = 0; int r = 99, i;
    if (h) r = primary(h, &s);
    fprintf(f, "DCIOpenProvider %08lX DCICreatePrimary %d surface %08lX:", (DWORD)h, r, (DWORD)s);
    for (i = 0; s && i < 16; i++) fprintf(f, " %08lX", s[i]);
    fprintf(f, "\n");
}
/* The player runs as a debuggee, so that it can be given a heap block of
   PAD bytes before its own code runs: at the loader's breakpoint its main
   thread calls GlobalAlloc(GMEM_FIXED, PAD) and goes on where it was. */
static DWORD wanted;
static HANDLE thread_, process_;
static void pump(DWORD ms) {
    DWORD end = GetTickCount() + ms; DEBUG_EVENT e;
    while ((LONG)(end - GetTickCount()) > 0) {
        DWORD how = DBG_CONTINUE;
        if (!WaitForDebugEvent(&e, 50)) continue;
        if (e.dwDebugEventCode == EXCEPTION_DEBUG_EVENT) {
            if (e.u.Exception.ExceptionRecord.ExceptionCode != EXCEPTION_BREAKPOINT) how = DBG_EXCEPTION_NOT_HANDLED;
            else if (wanted) {
                CONTEXT c; DWORD st[3], n;
                c.ContextFlags = CONTEXT_CONTROL | CONTEXT_INTEGER;
                GetThreadContext(thread_, &c);
                st[0] = c.Eip; st[1] = 0; st[2] = wanted;
                c.Esp -= 12;
                WriteProcessMemory(process_, (void *)c.Esp, st, 12, &n);
                c.Eip = (DWORD)GetProcAddress(GetModuleHandle("KERNEL32.DLL"), "GlobalAlloc");
                fprintf(f, "pad %lX set %d\n", wanted, SetThreadContext(thread_, &c));
                wanted = 0;
            }
        }
        ContinueDebugEvent(e.dwProcessId, e.dwThreadId, how);
    }
}
int main(void) {
    DEVMODE m; STARTUPINFO si; PROCESS_INFORMATION pi; int i;
    f = fopen("C:\\PRB\\QTFILM.TXT", "w");
    memset(&m, 0, sizeof m); m.dmSize = sizeof m;
    m.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL;
    m.dmPelsWidth = 800; m.dmPelsHeight = 600; m.dmBitsPerPel = 16;
    fprintf(f, "ChangeDisplaySettings %ld\n", ChangeDisplaySettings(&m, 0));
    fprintf(f, "screen %dx%dx%d\n", GetSystemMetrics(0), GetSystemMetrics(1), GetDeviceCaps(GetDC(0), BITSPIXEL));
    dci(); fflush(f);
    memset(&si, 0, sizeof si); si.cb = sizeof si;
    i = CreateProcess(0, "C:\\WINDOWS\\PLAY32.EXE C:\\PRB\\FILM.MOV", 0, 0, 0, DEBUG_ONLY_THIS_PROCESS, 0, "C:\\WINDOWS", &si, &pi);
    wanted = PAD; thread_ = pi.hThread; process_ = pi.hProcess;
    fprintf(f, "CreateProcess %d error %ld\n", i, GetLastError()); fflush(f);
    pump(12000);
    keybd_event(VK_RETURN, 0x1C, 0, 0); keybd_event(VK_RETURN, 0x1C, KEYEVENTF_KEYUP, 0);
    for (i = 0; i < 5; i++) {
        pump(1200); shot(i);
        fprintf(f, "after %d\n", i);
        if (i == 1) { heaps(pi.dwProcessId); regions(pi.hProcess); }
        if (i >= 1 && film) {
            static BYTE b[0x26408]; DWORD n = 0; char name[32]; FILE *o;
            ReadProcessMemory(process_, (void *)film, b, sizeof b, &n);
            sprintf(name, "C:\\PRB\\B%d.BIN", i);
            o = fopen(name, "wb"); fwrite(b, n, 1, o); fclose(o);
            fprintf(f, "  read %lX\n", n);
        }
        fflush(f);
    }
    { FILE *q = fopen("C:\\WINDOWS\\QTW.INI", "r"); char l[200];
      while (q && fgets(l, sizeof l, q)) fprintf(f, "QTW.INI: %s", l); }
    fprintf(f, "\n");
    fprintf(f, "done\n"); fclose(f);
    pump(600000);
    return 0;
}
