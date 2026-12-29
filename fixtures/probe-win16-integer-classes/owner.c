#include <windows.h>

static HINSTANCE owner;

int FAR PASCAL LibMain(HINSTANCE instance, WORD segment, WORD heap, LPSTR cmd)
{
    owner = instance;
    (void)segment;
    (void)heap;
    (void)cmd;
    return 1;
}

int FAR PASCAL _export WEP(int reason)
{
    (void)reason;
    return 1;
}

ATOM FAR PASCAL _export OwnerRegister(WORD id)
{
    static WNDCLASS wc;
    wc.hInstance = owner;
    wc.lpfnWndProc = DefWindowProc;
    wc.lpszClassName = (LPCSTR)MAKELONG(id, 0);
    wc.lpszMenuName = "OwnerMenu";
    return RegisterClass(&wc);
}
