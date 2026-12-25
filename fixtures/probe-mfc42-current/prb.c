#include <windows.h>
static HANDLE file;
static HMODULE mfc;
static void line(char *fmt, ...) {
  char text[512];
  DWORD wrote;
  va_list ap;

  va_start(ap, fmt);
  wvsprintfA(text, fmt, ap);
  va_end(ap);
  lstrcatA(text, "\r\n");
  WriteFile(file, text, lstrlenA(text), &wrote, NULL);
  FlushFileBuffers(file);
}
static DWORD fn(WORD ord) {
  return (DWORD)GetProcAddress(mfc, (LPCSTR)(DWORD)ord);
}
static DWORD call(WORD ord, void *self, int argc, DWORD a, DWORD b, DWORD c) {
  DWORD target = fn(ord), saved, result, after;
  __asm {
        mov saved, esp
        cmp argc, 3
        jne two
        push c
  two:  cmp argc, 2
        jl one
        push b
  one:  cmp argc, 1
        jl go
        push a
  go:
        mov ecx, self
        call target
        mov result, eax
        mov after, esp
        mov esp, saved
  }
  if (after != saved) line("unbalanced %d", ord);
  return result;
}
#define ptr(x) ((DWORD)(x))
#define zero(ord,obj) call(ord,obj,0,0,0,0)
#define one(ord,obj,x) call(ord,obj,1,ptr(x),0,0)
#define two(ord,obj,x,y) call(ord,obj,2,ptr(x),ptr(y),0)
static DWORD app[256], av[41], top[64], child[64], vt[48];
static char token, command[] = "probe argument";
static DWORD create(DWORD *self, int parent) {
  RECT box = {20,30,260,190}, result;
  DWORD target = fn(parent ? 2152 : 6442), saved, value, after;
  char *cls = "FocusTest";
  char *title = "Probe";
  HWND owner = (HWND)top[8], hwnd;
  __asm {
    mov saved,esp
    push offset token
    cmp parent,0
    jne childWindow
    push 0
    push 0
    lea eax,box
    push eax
    push 80000000h
    jmp common
  childWindow:
    push 107
    push owner
    push 40
    push 60
    push 12
    push 11
    push 40000000h
  common:
    push title
    push cls
    push 0
    mov ecx,self
    call target
    mov value,eax
    mov after,esp
    mov esp,saved
  }
  hwnd = (HWND)self[8];
  line("create=%u valid=%d balanced=%d",value,!!IsWindow(hwnd),saved==after);
  if (!IsWindow(hwnd)) return 0;
  ShowWindow(hwnd,SW_SHOWNOACTIVATE);
  return 1;
}
static MSG *first;
static void check(DWORD *self,UINT msg,WPARAM wp,LPARAM lp) {
  MSG *m=(MSG *)zero(3021,NULL);
  DWORD pos=GetMessagePos();
  line("msg=%u same=%d hwnd=%d code=%d wp=%d lp=%d time=%d pt=%d",
       msg,m==first,ptr(m->hwnd)==self[8],m->message==msg,
       m->wParam==wp,m->lParam==lp,m->time==GetMessageTime(),
       m->pt.x==(short)LOWORD(pos) && m->pt.y==(short)HIWORD(pos));
}
static DWORD __fastcall handler(DWORD *self,DWORD unused,UINT msg,
                                WPARAM wp,LPARAM lp) {
  MSG m;
  DWORD before,time,pos;
  LONG x,y;
  if(msg==WM_APP+10) {
    check(self,msg,wp,lp);
    before=first->time;
    x=first->pt.x;
    y=first->pt.y;
    Sleep(80);
    SetCursorPos(240,150);
    PostMessageA((HWND)self[8],WM_APP+11,77,91);
    if(GetMessageA(&m,(HWND)self[8],WM_APP+11,WM_APP+11))
      DispatchMessageA(&m);
    time=GetMessageTime();
    pos=GetMessagePos();
    line("retained hwnd=%d code=%d wp=%d lp=%d",
         ptr(first->hwnd)==self[8],first->message==msg,
         first->wParam==wp,first->lParam==lp);
    line("changed=%d,%d old=%d,%d new=%d,%d",time!=before,
         pos!=MAKELONG(x,y),first->time==before,
         first->pt.x==x && first->pt.y==y,first->time==time,
         first->pt.x==(short)LOWORD(pos) && first->pt.y==(short)HIWORD(pos));
    check(self,msg,wp,lp);
    return 32;
  }
  if(msg==WM_APP+11) {
    check(self,msg,wp,lp);
    return 33;
  }
  return call(6374,self,3,msg,wp,lp);
}
static DWORD __fastcall method(DWORD *self,DWORD unused,UINT msg,
                               WPARAM wp,LPARAM lp) {
  if(msg==WM_APP+10 || msg==WM_APP+11)
    return handler(self,unused,msg,wp,lp);
  if(msg==WM_APP+5) {
    HWND h=(HWND)self[8];
    MSG *m=(MSG *)zero(3021,NULL);
    BOOL ok=DestroyWindow(h);
    line("destroy=%d detached=%d retained=%d msg=%d",ok,!self[8],
         m->hwnd==h,m->message==msg && m->wParam==wp && m->lParam==lp);
    m=(MSG *)zero(3021,NULL);
    line("again=%d hwnd=%d msg=%d",m==first,m->hwnd==h,m->message==msg);
    return 17;
  }
  if(msg==WM_SYSKEYDOWN || msg==WM_APP+4 || msg==WM_KEYDOWN) {
    check(self,msg,wp,lp);
    if(msg==WM_SYSKEYDOWN) {
      SendMessageA((HWND)child[8],WM_APP+4,72,93);
      line("restored=%d",first->message==msg && first->wParam==wp);
      check(self,msg,wp,lp);
    }
    return 17;
  }
  return call(6374,self,3,msg,wp,lp);
}
static DWORD dlg[64], dv[55], control[64], cv[48];
static DWORD __fastcall exchange(DWORD *self,DWORD unused,DWORD *dx) {
  return call(2302,NULL,3,ptr(dx),1000,ptr(control));
}
static DWORD __fastcall dialog_init(DWORD *self) {
  MSG m;
  zero(4710,self);
  SetCursorPos(20,30);
  PostMessageA((HWND)control[8],WM_APP+10,22,44);
  if(GetMessageA(&m,(HWND)control[8],WM_APP+10,WM_APP+10))
    DispatchMessageA(&m);
  PostMessageA((HWND)self[8],WM_COMMAND,IDCANCEL,0);
  return TRUE;
}
static void subclass(void) {
  DWORD i;
  two(324,dlg,102,0);
  zero(567,control);
  for(i=0;i<48;i++) cv[i]=((DWORD *)control[0])[i];
  for(i=0;i<55;i++) dv[i]=((DWORD *)dlg[0])[i];
  cv[40]=ptr(handler);
  dv[35]=ptr(exchange);
  dv[49]=ptr(dialog_init);
  control[0]=ptr(cv);
  dlg[0]=ptr(dv);
  app[8]=ptr(dlg);
  line("cancelled=%d",zero(2514,dlg)==IDCANCEL);
  app[8]=0;
  zero(818,control);
  zero(641,dlg);
}
static HANDLE ready,leave;
static MSG *worker_msg;
static DWORD WINAPI worker(LPVOID arg) {
  MSG m;
  HWND h=CreateWindowA("STATIC","",WS_POPUP,0,0,10,10,
                       NULL,NULL,GetModuleHandleA(NULL),NULL);
  PostMessageA(h,WM_APP+14,11,12);
  GetMessageA(&m,h,WM_APP+14,WM_APP+14);
  worker_msg=(MSG *)zero(3021,NULL);
  SetEvent(ready);
  WaitForSingleObject(leave,15000);
  DestroyWindow(h);
  return 0;
}
static void threads(void) {
  DWORD tid;
  HANDLE h;
  ready=CreateEventA(NULL,TRUE,FALSE,NULL);
  leave=CreateEventA(NULL,TRUE,FALSE,NULL);
  h=CreateThread(NULL,0,worker,NULL,0,&tid);
  if(WaitForSingleObject(ready,15000)!=WAIT_OBJECT_0) ExitProcess(4);
  line("distinct=%d main=%d",worker_msg && worker_msg!=first,
       zero(3021,NULL)==ptr(first));
  SendMessageA((HWND)top[8],WM_APP+4,52,63);
  SetEvent(leave);
  if(WaitForSingleObject(h,15000)!=WAIT_OBJECT_0) ExitProcess(5);
  CloseHandle(h);
  CloseHandle(ready);
  CloseHandle(leave);
  line("survivor=%d",zero(3021,NULL)==ptr(first));
  SendMessageA((HWND)top[8],WM_APP+4,45,19);
}
static DWORD __fastcall init(DWORD *self) {
  DWORD i;
  MSG m;
  WNDCLASSA wc;
  for (i=0;i<sizeof wc;i++) ((BYTE *)&wc)[i]=0;
  wc.lpfnWndProc=DefWindowProcA;
  wc.hInstance=GetModuleHandleA(NULL);
  wc.lpszClassName="FocusTest";
  RegisterClassA(&wc);
  zero(567,top);
  zero(567,child);
  for (i=0;i<48;i++) vt[i]=((DWORD *)top[0])[i];
  vt[40]=ptr(method);
  top[0]=child[0]=ptr(vt);
  if (!create(top,0) || !create(child,1)) return FALSE;
  first=(MSG *)zero(3021,NULL);
  line("outside=%d",first && !first->message && !first->hwnd);
  SendMessageA((HWND)top[8],WM_SYSKEYDOWN,'T',0x140001);
  PostMessageA((HWND)top[8],WM_KEYDOWN,'A',0x1e0001);
  if (GetMessageA(&m,(HWND)top[8],WM_KEYDOWN,WM_KEYDOWN))
    DispatchMessageA(&m);
  line("after=%d",first && !first->message && !first->hwnd);
  SendMessageA((HWND)child[8],WM_APP+5,37,96);
  line("outside after destroy=%d",!first->message && !first->hwnd);
  line("attached");
  SetCursorPos(20,30);
  PostMessageA((HWND)top[8],WM_APP+10,22,44);
  if(GetMessageA(&m,(HWND)top[8],WM_APP+10,WM_APP+10))
    DispatchMessageA(&m);
  threads();
  line("control");
  subclass();
  DestroyWindow((HWND)top[8]);
  zero(818,child);
  zero(818,top);
  return FALSE;
}
static void version(void) {
  HRSRC res=FindResourceA(mfc,MAKEINTRESOURCE(1),RT_VERSION);
  DWORD size, i, *data;
  if (!res) return;
  size=SizeofResource(mfc,res);
  data=(DWORD *)LockResource(LoadResource(mfc,res));
  if (!data) return;
  for (i=0;i+sizeof(VS_FIXEDFILEINFO)/4<=size/4;i++) {
    VS_FIXEDFILEINFO *v=(VS_FIXEDFILEINFO *)&data[i];
    if (v->dwSignature==VS_FFI_SIGNATURE) {
      line("version=%u.%u.%u.%u",HIWORD(v->dwFileVersionMS),
           LOWORD(v->dwFileVersionMS),HIWORD(v->dwFileVersionLS),
           LOWORD(v->dwFileVersionLS));
      return;
    }
  }
}
void start(void) {
  DWORD i;
  HMODULE exe = GetModuleHandleA(NULL);
  file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
  if (file == INVALID_HANDLE_VALUE) ExitProcess(6);
  mfc = LoadLibraryA("MFC42.DLL");
  if (!mfc) ExitProcess(1);
  version();
  one(561,app,0);
  for (i=0;i<41;i++) av[i]=((DWORD *)app[0])[i];
  av[22]=ptr(init);
  app[0]=ptr(av);
  ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(exe, 0, command, 7);
  zero(815,app);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
