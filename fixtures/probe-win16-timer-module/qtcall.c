#include <windows.h>

static WORD caller_cs(void);
#pragma aux caller_cs = "mov ax,cs" value [ax]

int FAR PASCAL LibMain(HINSTANCE instance, WORD data, WORD heap, LPSTR cmd)
{
    return 1;
}

DWORD FAR PASCAL __export QueryTimer(void)
{
    return MAKELONG(GetModuleHandle("TIMER"), caller_cs());
}
