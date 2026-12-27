/* Opens the clips of SHELL32's and SETUPAPI's "AVI" resources in
 * animation controls and logs what ACM_OPEN returns and the control's
 * size afterwards. The window with all of them stays open for a minute
 * with "show" on the command line, to look at them. */
#include <windows.h>
#include <commctrl.h>
#include <stdio.h>

static const struct { const char *dll; int id; int x, y; } CLIPS[] = {
    { "SHELL32.DLL", 150, 0, 0 },
    { "SHELL32.DLL", 151, 100, 0 },
    { "SHELL32.DLL", 152, 160, 0 },
    { "SHELL32.DLL", 160, 0, 60 },
    { "SHELL32.DLL", 161, 0, 125 },
    { "SHELL32.DLL", 162, 0, 190 },
    { "SHELL32.DLL", 163, 0, 255 },
    { "SHELL32.DLL", 164, 0, 320 },
    { "SETUPAPI.DLL", 30, 310, 60 },
    { "SETUPAPI.DLL", 31, 310, 125 },
    { "SHELL32.DLL", 153, 310, 0 },
    { "SETUPAPI.DLL", 32, 370, 0 },
};

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR line, int show)
{
    FILE *f = fopen("C:\\SHAVI.TXT", "w");
    HWND win, c;
    RECT r;
    MSG m;
    DWORD end;
    LRESULT open;
    int i;

    InitCommonControls();
    win = CreateWindowA("STATIC", "Clips", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                        0, 0, 630, 430, NULL, NULL, inst, NULL);
    for (i = 0; i < sizeof CLIPS / sizeof CLIPS[0]; i++) {
        HINSTANCE dll = LoadLibraryA(CLIPS[i].dll);
        c = CreateWindowA(ANIMATE_CLASSA, "",
                          WS_CHILD | WS_VISIBLE | ACS_TRANSPARENT,
                          CLIPS[i].x, CLIPS[i].y, 10, 10, win, NULL, dll, NULL);
        open = SendMessageA(c, ACM_OPENA, 0, (LPARAM)CLIPS[i].id);
        GetClientRect(c, &r);
        fprintf(f, "%s %d: ACM_OPEN %ld, %ldx%ld", CLIPS[i].dll, CLIPS[i].id,
                (long)open, r.right, r.bottom);
        open = SendMessageA(c, ACM_PLAY, (WPARAM)-1, MAKELPARAM(0, -1));
        fprintf(f, ", ACM_PLAY %ld\n", (long)open);
    }
    fprintf(f, "done\n");
    fclose(f);
    end = GetTickCount() + (strstr(line, "show") ? 60000 : 3000);
    while ((long)(end - GetTickCount()) > 0) {
        while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
        Sleep(10);
    }
    return 0;
}
