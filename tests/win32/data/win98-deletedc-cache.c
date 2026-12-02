/* DCPROBE: what DeleteDC and DeleteObject do to a DC of USER's cache,
 * one GetDC gives for a window of a class without CS_OWNDC or
 * CS_CLASSDC: after ReleaseDC gave it back, and while it is still out;
 * and DeleteDC on the screen's DC, GetDC(0). After each, the DC's
 * object type, whether CreateCompatibleDC takes it, and whether the
 * next GetDC hands out the same handle. The results go to dcprobe.txt
 * in the current folder.
 *
 * win98-deletedc-cache.txt has what it wrote on Windows 98 SE, booted
 * in rust-dos. Type 3 is OBJ_DC. The error is cleared just before
 * CreateCompatibleDC, so its error 87 is one Windows 98 SE's
 * CreateCompatibleDC set although it worked.
 *
 * Built with MinGW: i686-w64-mingw32-gcc -O1 -o dcprobe.exe dcprobe.c
 * -lgdi32 -luser32 */
#include <windows.h>
#include <stdio.h>

static FILE *out;

static HWND make_window(int x)
{
    return CreateWindowA("dcprobe_class", NULL, WS_OVERLAPPED | WS_VISIBLE, x, 0, 100, 100,
                         0, 0, GetModuleHandleA(0), NULL);
}

static void state(const char *what, HWND hwnd, HDC hdc)
{
    HDC mem, again;
    DWORD type = GetObjectType(hdc);
    SetLastError(0);
    mem = CreateCompatibleDC(hdc);
    fprintf(out, "  %s: type %lu, CreateCompatibleDC %s (error %lu)\n", what, type,
            mem ? "ok" : "fails", GetLastError());
    if (mem) DeleteDC(mem);
    again = GetDC(hwnd);
    fprintf(out, "  %s: next GetDC %s the handle\n", what, again == hdc ? "gives" : "doesn't give");
    ReleaseDC(hwnd, again);
}

static void delete_released(const char *name, BOOL (WINAPI *del)(HDC), HWND hwnd)
{
    HDC hdc = GetDC(hwnd);
    BOOL r;
    ReleaseDC(hwnd, hdc);
    SetLastError(0);
    r = del(hdc);
    fprintf(out, "%s on a released cache DC: %d, error %lu\n", name, r, GetLastError());
    state(name, hwnd, hdc);
}

static void delete_out(const char *name, BOOL (WINAPI *del)(HDC), HWND hwnd)
{
    HDC hdc = GetDC(hwnd);
    BOOL r;
    int rel;
    SetLastError(0);
    r = del(hdc);
    fprintf(out, "%s on a cache DC still out: %d, error %lu\n", name, r, GetLastError());
    fprintf(out, "  type after: %lu\n", GetObjectType(hdc));
    rel = ReleaseDC(hwnd, hdc);
    fprintf(out, "  ReleaseDC after: %d\n", rel);
    state(name, hwnd, hdc);
}

static BOOL WINAPI delete_object(HDC hdc) { return DeleteObject(hdc); }
static BOOL WINAPI delete_dc(HDC hdc) { return DeleteDC(hdc); }

int main(void)
{
    WNDCLASSA cls;
    HWND hwnd;
    OSVERSIONINFOA v;

    out = fopen("dcprobe.txt", "w");
    if (!out) return 1;
    v.dwOSVersionInfoSize = sizeof(v);
    GetVersionExA(&v);
    fprintf(out, "Windows %lu.%lu.%lu %s\n", v.dwMajorVersion, v.dwMinorVersion,
            v.dwBuildNumber & 0xFFFF, v.szCSDVersion);
    memset(&cls, 0, sizeof(cls));
    cls.style = CS_DBLCLKS;
    cls.lpfnWndProc = DefWindowProcA;
    cls.hInstance = GetModuleHandleA(0);
    cls.hCursor = LoadCursorA(0, IDC_ARROW);
    cls.hbrBackground = GetStockObject(WHITE_BRUSH);
    cls.lpszClassName = "dcprobe_class";
    RegisterClassA(&cls);
    hwnd = make_window(0);

    delete_released("DeleteObject", delete_object, hwnd);
    delete_released("DeleteDC", delete_dc, hwnd);
    delete_out("DeleteObject", delete_object, hwnd);
    delete_out("DeleteDC", delete_dc, hwnd);
    {
        HDC screen = GetDC(0);
        BOOL r;
        SetLastError(0);
        r = DeleteDC(screen);
        fprintf(out, "DeleteDC on GetDC(0) still out: %d, error %lu, type after %lu\n", r,
                GetLastError(), GetObjectType(screen));
        fprintf(out, "  ReleaseDC after: %d\n", ReleaseDC(0, screen));
    }
    DestroyWindow(hwnd);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
