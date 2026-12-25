/* The Win16 program: writes C:\PRB\CAPHID16.TXT. */
#include <windows.h>

#define MOUSEEVENTF_LEFTDOWN 2
#define MOUSEEVENTF_LEFTUP 4

/* USER's mouse_event takes its arguments in registers. */
static FARPROC mouse;
static void mouse_call(unsigned flags);
#pragma aux mouse_call = \
    "push ds" "push es" "push bp" \
    "xor bx, bx" "xor cx, cx" "xor dx, dx" "xor si, si" "xor di, di" \
    "call dword ptr mouse" \
    "pop bp" "pop es" "pop ds" \
    parm [ax] modify [ax bx cx dx si di];

static HFILE out;
#define EMIT(text, n) _lwrite(out, text, n)
#define MOUSE(flags) mouse_call(flags)
#define EXPORT __export
#include "caphide.h"

int PASCAL WinMain(HINSTANCE self, HINSTANCE before, LPSTR command, int show) {
    instance = self;
    out = _lcreat("C:\\PRB\\CAPHID16.TXT", 0);
    mouse = GetProcAddress(GetModuleHandle("USER"), "mouse_event");
    if (!mouse) put("no mouse_event");
    else run();
    _lclose(out);
    return 0;
}
