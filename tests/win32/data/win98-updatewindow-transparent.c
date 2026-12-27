#include <windows.h>
#include <stdio.h>
static HWND parent, foreground, sibling;
static FILE *log_file;
static int recording;
static LRESULT CALLBACK wnd(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    PAINTSTRUCT ps;
    if (msg == WM_PAINT) {
        if (recording) fprintf(log_file, "paint %s\n", w == foreground ? "foreground" : w == sibling ? "sibling" : "parent");
        BeginPaint(w, &ps);
        EndPaint(w, &ps);
        return 0;
    }
    return DefWindowProcA(w, msg, wp, lp);
}
static void scenario(HINSTANCE inst, unsigned transparent, unsigned below, unsigned dirty, unsigned overlap, unsigned op)
{
    parent = CreateWindowA("UPTTEST", "Parent", WS_OVERLAPPEDWINDOW,
                           20, 20, 300, 240, NULL, NULL, inst, NULL);
    foreground = CreateWindowExA(transparent ? WS_EX_TRANSPARENT : 0,
                     "UPTTEST", "Foreground", WS_CHILD | WS_VISIBLE,
                     10, 10, 100, 90, parent, NULL, inst, NULL);
    sibling = CreateWindowA("UPTTEST", "Sibling", WS_CHILD | WS_VISIBLE,
                     overlap ? 90 : 110, 10, 50, 90, parent, NULL, inst, NULL);
    SetWindowPos(sibling, below ? HWND_BOTTOM : HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
    ShowWindow(parent, SW_SHOW);
    UpdateWindow(parent);
    ValidateRect(parent, NULL);
    ValidateRect(foreground, NULL);
    ValidateRect(sibling, NULL);
    InvalidateRect(parent, NULL, TRUE);
    InvalidateRect(foreground, NULL, FALSE);
    if (dirty) InvalidateRect(sibling, NULL, FALSE);
    else ValidateRect(sibling, NULL);
    fprintf(log_file, "transparent=%u below=%u dirty=%u overlap=%u\n", transparent, below, dirty, overlap);
    fprintf(log_file, "op=%u first=%s\n", op, GetWindow(parent, GW_CHILD) == foreground ? "foreground" : "sibling");
    recording = 1;
    if (op == 1) RedrawWindow(parent, NULL, NULL, RDW_UPDATENOW | RDW_ALLCHILDREN);
    else if (op == 2) UpdateWindow(foreground);
    else UpdateWindow(parent);
    fprintf(log_file, "pending foreground=%u sibling=%u\n", GetUpdateRect(foreground, NULL, 0) != 0, GetUpdateRect(sibling, NULL, 0) != 0);
    recording = 0;
    DestroyWindow(parent);
}
int main(void)
{
    WNDCLASSA wc = {0};
    HINSTANCE inst = GetModuleHandleA(NULL);
    log_file = fopen("C:\\PRB\\UPT.TXT", "w");
    if (!log_file) return 1;
    wc.lpfnWndProc = wnd;
    wc.hInstance = inst;
    wc.lpszClassName = "UPTTEST";
    if (!RegisterClassA(&wc)) return 2;
    scenario(inst, 1, 0, 1, 0, 0);
    scenario(inst, 1, 1, 1, 0, 0);
    scenario(inst, 1, 0, 0, 0, 0);
    scenario(inst, 1, 1, 0, 0, 0);
    scenario(inst, 1, 0, 1, 1, 0);
    scenario(inst, 1, 1, 1, 1, 0);
    scenario(inst, 0, 0, 1, 0, 0);
    scenario(inst, 0, 1, 1, 0, 0);
    scenario(inst, 1, 1, 1, 0, 1);
    scenario(inst, 1, 0, 1, 0, 1);
    scenario(inst, 1, 1, 1, 0, 2);
    fputs("done\n", log_file);
    fclose(log_file);
    return 0;
}
