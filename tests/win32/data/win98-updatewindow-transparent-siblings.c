#include <windows.h>
#include <stdio.h>

static HWND parent, foreground, sibling, descendant;
static FILE *log_file;
static int recording;

static LRESULT CALLBACK wnd(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    PAINTSTRUCT paint;
    if (msg == WM_PAINT) {
        if (recording) {
            const char *name = w == foreground ? "foreground" :
                w == sibling ? "sibling" : w == descendant ? "descendant" : "parent";
            fprintf(log_file, "paint %s\n", name);
        }
        BeginPaint(w, &paint);
        EndPaint(w, &paint);
        return 0;
    }
    return DefWindowProcA(w, msg, wp, lp);
}

static void run(HINSTANCE inst, unsigned mode, unsigned op)
{
    parent = CreateWindowA("UPNTEST", "Parent", WS_OVERLAPPEDWINDOW,
                          20, 20, 300, 240, NULL, NULL, inst, NULL);
    foreground = CreateWindowExA(WS_EX_TRANSPARENT,
                     "UPNTEST", "Foreground", WS_CHILD | WS_VISIBLE,
                     10, 10, 100, 90, parent, NULL, inst, NULL);
    sibling = CreateWindowExA(mode == 0 ? WS_EX_TRANSPARENT : 0,
                     "UPNTEST", "Sibling", WS_CHILD | WS_VISIBLE,
                     110, 10, 60, 90, parent, NULL, inst, NULL);
    descendant = mode == 1 ? CreateWindowA("UPNTEST", "Descendant", WS_CHILD | WS_VISIBLE,
                     0, 0, 30, 40, sibling, NULL, inst, NULL) : NULL;
    SetWindowPos(sibling, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
    ShowWindow(parent, SW_SHOW);
    UpdateWindow(parent);
    ValidateRect(parent, NULL);
    ValidateRect(foreground, NULL);
    ValidateRect(sibling, NULL);
    if (descendant) ValidateRect(descendant, NULL);
    InvalidateRect(parent, NULL, FALSE);
    InvalidateRect(foreground, NULL, FALSE);
    ValidateRect(sibling, NULL);
    if (mode == 0) InvalidateRect(sibling, NULL, FALSE);
    if (mode == 1) InvalidateRect(descendant, NULL, FALSE);
    if (mode == 2) RedrawWindow(sibling, NULL, NULL, RDW_INTERNALPAINT | RDW_NOCHILDREN);
    fprintf(log_file, "mode=%u op=%u lower=%u descendant=%u\n", mode, op,
            GetUpdateRect(sibling, NULL, FALSE) != 0,
            descendant && GetUpdateRect(descendant, NULL, FALSE));
    recording = 1;
    if (op == 0) UpdateWindow(parent);
    else if (op == 1) RedrawWindow(parent, NULL, NULL, RDW_UPDATENOW | RDW_ALLCHILDREN);
    else UpdateWindow(foreground);
    fprintf(log_file, "pending foreground=%u lower=%u descendant=%u\n",
            GetUpdateRect(foreground, NULL, FALSE) != 0,
            GetUpdateRect(sibling, NULL, FALSE) != 0,
            descendant && GetUpdateRect(descendant, NULL, FALSE));
    recording = 0;
    DestroyWindow(parent);
}

int main(void)
{
    unsigned mode, op;
    WNDCLASSA wc = {0};
    HINSTANCE inst = GetModuleHandleA(NULL);
    log_file = fopen("C:\\PRB\\UPN.TXT", "w");
    if (!log_file) return 1;
    wc.lpfnWndProc = wnd;
    wc.hInstance = inst;
    wc.lpszClassName = "UPNTEST";
    if (!RegisterClassA(&wc)) return 2;
    for (mode = 0; mode < 3; ++mode)
        for (op = 0; op < 3; ++op)
            run(inst, mode, op);
    fputs("done\n", log_file);
    fclose(log_file);
    return 0;
}
