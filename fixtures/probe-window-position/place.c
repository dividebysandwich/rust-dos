#include <windows.h>
static HANDLE file;
static int edit;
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
        if (edit == 4 && msg == WM_WINDOWPOSCHANGING) {
            edit = 0;
            p->x = 65531;
            p->y = 65515;
            line("rewritten",p->x,p->y,p->cx,p->cy);
        }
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
        SetWindowPos(h,0,50,60,648,506,0x14);
        rect(h,"before-placement");
        if (GetWindowPlacement(h,&wp)) {
            SetRect(&wp.rcNormalPosition,65531,65515,66179,66021);
            wp.showCmd = SW_SHOWNORMAL;
            if (SetWindowPlacement(h,&wp)) rect(h,"placement");
        }
    }
    DestroyWindow(h);
}
static HHOOK hook;
static LRESULT CALLBACK observe(int code, WPARAM w, LPARAM l) {
    if (code == HCBT_CREATEWND) {
        CREATESTRUCTA *p = ((CBT_CREATEWNDA *)l)->lpcs;
        line("cbt",p->x,p->y,p->cx,p->cy);
        if (edit) {
            p->x = edit == 1 ? CW_USEDEFAULT : edit == 2 ? 75 : 65531;
            p->y = edit == 3 ? 65515 : 47;
            line("edited",p->x,p->y,p->cx,p->cy);
            edit = 0;
        }
    }
    return CallNextHookEx(hook,code,w,l);
}
static void sizecase(int x,int y,int cx,int cy,DWORD style) {
    HWND h;
    line(style == WS_POPUP ? "popup" : "size",x,y,cx,cy);
    h = CreateWindowExA(0,"Place","Size",style,x,y,cx,cy,0,0,GetModuleHandleA(NULL),0);
    if (h) {
        rect(h,"actual");
        DestroyWindow(h);
    }
}
static void edge(HWND parent, DWORD style, int x, int y) {
    HWND h;
    RECT c;
    line(parent ? "child-edge" : "edge",x,y,200,100);
    h = CreateWindowExA(0,"Place","Edge",style,20,20,200,100,parent,0,GetModuleHandleA(NULL),0);
    if (!h) return;
    SetWindowPos(h,0,x,y,200,100,0x14);
    rect(h,"edge-set");
    if (GetClientRect(h,&c)) line("inside",c.left,c.top,c.right,c.bottom);
    MoveWindow(h,20,20,200,100,FALSE);
    MoveWindow(h,x,y,200,100,FALSE);
    rect(h,"edge-move");
    if (GetClientRect(h,&c)) line("inside",c.left,c.top,c.right,c.bottom);
    DestroyWindow(h);
}
static void more(void) {
    int i,j;
    static int sizes[][2]={{320,180},{648,180},{320,506},{648,506},
        {600,410},{640,480},{620,420},{640,452},{590,390}};
    HWND p,client,child;
    CLIENTCREATESTRUCT cc = {0,500};
    for (i=0;i<9;i++)
        for (j=0;j<5;j++)
            sizecase(CW_USEDEFAULT,0,sizes[i][0],sizes[i][1],0xce0000);
    sizecase(65531,65515,320,180,WS_POPUP);
    sizecase(CW_USEDEFAULT,47,320,180,WS_POPUP);
    sizecase(32768,47,320,180,WS_POPUP);
    sizecase(25,32768,320,180,WS_POPUP);
    sizecase(CW_USEDEFAULT,0,CW_USEDEFAULT,0,0xce0000);
    sizecase(32768,0,CW_USEDEFAULT,0,0xce0000);
    sizecase(CW_USEDEFAULT,0,CW_USEDEFAULT,0,WS_POPUP);
    sizecase(CW_USEDEFAULT,1,CW_USEDEFAULT,47,0xce0000);
    sizecase(75,47,CW_USEDEFAULT,51,0xce0000);
    sizecase(75,47,CW_USEDEFAULT,51,WS_POPUP);
    sizecase(75,47,320,CW_USEDEFAULT,0xce0000);
    edge(0,0xce0000,32767,32767);
    edge(0,WS_POPUP,32767,32767);
    edge(0,WS_POPUP,32567,32667);
    trial(32767,1,0);
    trial(32766,32766,0);
    p = CreateWindowA("Place","Frame",WS_OVERLAPPEDWINDOW,10,20,500,350,0,0,GetModuleHandleA(NULL),0);
    if (p) {
        edge(p,WS_CHILD,32767,32767);
        edge(p,WS_CHILD|WS_BORDER,32750,32750);
    }
    client = CreateWindowA("MDICLIENT","",WS_CHILD|WS_VISIBLE,0,0,420,290,p,0,GetModuleHandleA(NULL),&cc);
    if (client) {
        child = CreateMDIWindowA("Place","Child",WS_CHILD,10,20,200,100,client,GetModuleHandleA(NULL),0);
        if (child) {
            line("mdi",65531,65515,200,100);
            rect(client,"client");
            SetWindowPos(child,0,65531,65515,200,100,0x14);
            rect(child,"mdi-set");
            SetWindowPos(child,0,50,60,200,100,0x14);
            MoveWindow(child,65531,65515,200,100,FALSE);
            rect(child,"mdi-move");
        }
    }
    if (p) DestroyWindow(p);
}
void start(void) {
    static WNDCLASSA wc;
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.lpszClassName = "Place";
    RegisterClassA(&wc);
    file = CreateFileA("C:\\PLACE.TXT",GENERIC_WRITE,FILE_SHARE_READ,NULL,CREATE_ALWAYS,0,NULL);
    line("screen",GetSystemMetrics(0),GetSystemMetrics(1),0,0);
    hook = SetWindowsHookExA(WH_CBT,observe,0,GetCurrentThreadId());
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
    more();
    if (hook) {
        HWND h;
        int i;
        for (i=0;i<2;i++) {
            sizecase(CW_USEDEFAULT,0,320,180,0xce0000);
            edit = 1;
            sizecase(75,47,320,180,0xce0000);
            edit = 2;
            sizecase(CW_USEDEFAULT,0,320,180,0xce0000);
            sizecase(CW_USEDEFAULT,0,320,180,0xce0000);
        }
        edit = 3;
        sizecase(75,47,320,180,0xce0000);
        UnhookWindowsHookEx(hook);
        h = CreateWindowA("Place","Move",0xce0000,75,47,320,180,0,0,GetModuleHandleA(NULL),0);
        if (h) {
            edit = 4;
            SetWindowPos(h,0,50,60,320,180,0x14);
            rect(h,"after-edit");
            DestroyWindow(h);
        }
    }
    line("done",0,0,0,0);
    CloseHandle(file);
    ExitProcess(0);
}