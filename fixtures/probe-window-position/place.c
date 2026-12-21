#include <windows.h>
static HANDLE file;
static void line(const char *msg, int x, int y, int w, int h) {
    char buf[128];
    DWORD n;
    int len = wsprintfA(buf, "%s %d %d %d %d\r\n", msg, x,y,w,h);
    WriteFile(file, buf, len, &n, NULL);
}
static LRESULT CALLBACK proc(HWND window, UINT msg, WPARAM w, LPARAM l) {
    if (msg == WM_NCCREATE || msg == WM_CREATE) {
        CREATESTRUCTA *p = (CREATESTRUCTA *) l;
        line(msg == WM_NCCREATE ? "nccreate" : "create", p->x,p->y,p->cx,p->cy);
    } else if (msg == WM_WINDOWPOSCHANGING || msg == WM_WINDOWPOSCHANGED) {
        WINDOWPOS *p = (WINDOWPOS *) l;
        line(msg == WM_WINDOWPOSCHANGING ? "changing" : "changed", p->x,p->y,p->cx,p->cy);
    }
    return DefWindowProcA(window,msg,w,l);
}
static void rect(HWND wnd, const char *name) {
    RECT r;
    if (GetWindowRect(wnd,&r)) line(name,r.left,r.top,r.right-r.left,r.bottom-r.top);
}
static void trial(int x, int y, HWND parent) {
    HWND h;
    line("request",x,y,648,506);
    h = CreateWindowExA(0,"Place", "Place", parent ? WS_CHILD : 0xce0000, x,y,648,506,parent,0,GetModuleHandleA(NULL),0);
    if (!h) return;
    rect(h,"initial");
    SetWindowPos(h,0,x,y,4000,3000,0x43);
    rect(h,"shown");
    SetWindowPos(h,0,50,60,648,506,0x14);
    rect(h,"reset");
    SetWindowPos(h,0,x,y,648,506,0x16);
    rect(h,"no-move");
    SetWindowPos(h,0,x,y,648,506,0x14);
    rect(h,"move");
    SetWindowPos(h,0,50,60,648,506,0x14);
    rect(h,"reset-again");
    MoveWindow(h,x,y,648,506,FALSE);
    rect(h,"moved");
    if (!parent && x == 65531) {
        WINDOWPLACEMENT wp;
        wp.length = sizeof(wp);
        ShowWindow(h,SW_HIDE);
        ShowWindow(h,SW_SHOW);
        rect(h,"reshown");
        if (GetWindowPlacement(h,&wp)) {
            SetRect(&wp.rcNormalPosition,65531,65515,66179,66021);
            wp.showCmd = SW_SHOWNORMAL;
            if (SetWindowPlacement(h,&wp)) rect(h,"placement");
        }
    }
    DestroyWindow(h);
}
void start(void) {
    static WNDCLASSA wc;
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.lpszClassName = "Place";
    RegisterClassA(&wc);
    file = CreateFileA("C:\\PLACE.TXT",GENERIC_WRITE,FILE_SHARE_READ,NULL,CREATE_ALWAYS,0,NULL);
    line("screen",GetSystemMetrics(0),GetSystemMetrics(1),0,0);
    trial(65531,-21,0);
    trial(-5,-21,0);
    trial(75,47,0);
    trial(25,65515,0);
    trial(65540,65545,0);
    trial(-65541,-65557,0);
    trial(CW_USEDEFAULT,1,0);
    trial(75,CW_USEDEFAULT,0);
    trial(25,32768,0);
    trial(25,-32768,0);
    trial(25,98304,0);
    trial(32768,1,0);
    trial(98304,1,0);
    trial(32768,32767,0);
    trial(-32768,-32767,0);
    {
        HWND h = CreateWindowExA(0,"Place","Parent",WS_POPUP,40,50,400,300,0,0,GetModuleHandleA(NULL),0);
        if (h) {
            trial(65531,65515,h);
            trial(CW_USEDEFAULT,0,h);
            trial(32768,47,h);
            trial(CW_USEDEFAULT,65515,h);
            trial(75,CW_USEDEFAULT,h);
            DestroyWindow(h);
        }
    }
    line("done",0,0,0,0);
    CloseHandle(file);
    ExitProcess(0);
}