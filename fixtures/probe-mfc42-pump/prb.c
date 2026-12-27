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
static DWORD app[256], av[41], top[64], vt[48];
static int pumps, seen, phase;
static DWORD child[64];
static DWORD base_idle;
static DWORD __fastcall idle(DWORD *self,DWORD unused,LONG count) {
  line("idle phase=%d count=%d",phase,count);
  if (!phase) {
    DWORD saved, after, result;
    __asm {
      mov saved,esp
      push count
      mov ecx,self
      call base_idle
      mov result,eax
      mov after,esp
      mov esp,saved
    }
    line("base idle=%d balanced=%d",result,saved==after);
  }
  if (phase==0 && count==1) {
    phase=1;
    PostMessageA((HWND)top[8],WM_APP+4,0,0);
    return FALSE;
  }
  if (phase==1 && count==0) {
    phase=2;
    PostMessageA((HWND)top[8],WM_APP+5,0,0);
    return FALSE;
  }
  if (count>2) PostQuitMessage(83);
  return count==0;
}
static DWORD __fastcall wndproc(DWORD *self, DWORD unused,
                                UINT msg, WPARAM w, LPARAM l) {
  if (msg==WM_APP+4 || msg==WM_APP+5) {
    line("dispatch=%d", msg-WM_APP);
    if (msg==WM_APP+5) {
      seen=1;
      PostQuitMessage(39);
    }
    return 0;
  }
  return call(6374,self,3,msg,w,l);
}
static DWORD entries[12][6], map[2];
static DWORD WINAPI base(void) { return 0; }
static DWORD __fastcall get_map(DWORD *self) { return ptr(map); }
static DWORD __fastcall custom(DWORD *self,DWORD unused,WPARAM w,LPARAM l) {
  line("custom=%d w=%u l=%d",self==top,w,l);
  return 77;
}
static void __fastcall size(DWORD *self,DWORD unused,UINT type,int x,int y) {
  line("size=%u x=%d y=%d",type,x,y);
}
static void __fastcall key(DWORD *self,DWORD unused,UINT key,UINT n,UINT flags) {
  line("key=%u n=%u flags=%x",key,n,flags);
}
static void __fastcall point(DWORD *self,DWORD unused,UINT flags,POINT pt) {
  line("flags=%u x=%d y=%d",flags,pt.x,pt.y);
}
static void __fastcall focus(DWORD *self,DWORD unused,UINT state,DWORD *other,BOOL minimized) {
  line("active=%u peer=%d minimized=%d",state,other==top,!!minimized);
}
static void __fastcall paint(DWORD *self) {
  line("mapped paint");
}
static DWORD __fastcall erase(DWORD *self,DWORD unused,DWORD *dc) {
  line("erase=%d",dc && dc[1] && dc[1]==dc[2]);
  return 1;
}
static void __fastcall pos(DWORD *self,DWORD unused,WINDOWPOS *p) {
  line("position=%d",p->x);
}
static void __fastcall activate(DWORD *self,DWORD unused,BOOL yes,DWORD id) {
  line("application=%d id=%u",yes,id);
}
static void add(int i,UINT msg,UINT sig,DWORD func) {
  entries[i][0]=msg;
  entries[i][4]=sig;
  entries[i][5]=func;
}
static void check_map(void) {
  HWND w=(HWND)top[8];
  HDC dc=GetDC(w);
  WINDOWPOS p;
  DWORD old=vt[12];
  p.x=53;
  p.hwnd=w;
  map[0]=ptr(base);
  map[1]=ptr(entries);
  add(0,WM_APP+10,10,ptr(custom));
  add(1,WM_SIZE,17,ptr(size));
  add(2,WM_KEYDOWN,16,ptr(key));
  add(3,WM_MOUSEMOVE,49,ptr(point));
  add(4,WM_ACTIVATE,28,ptr(focus));
  add(5,WM_PAINT,12,ptr(paint));
  add(6,WM_ERASEBKGND,1,ptr(erase));
  add(7,WM_WINDOWPOSCHANGING,36,ptr(pos));
  add(8,WM_ACTIVATEAPP,14,ptr(activate));
  vt[12]=ptr(get_map);
  line("mapped=%u",SendMessageA(w,WM_APP+10,17,-23));
  line("result WM_SIZE=%d",SendMessageA(w,WM_SIZE,0,MAKELPARAM(420,311)));
  line("large size result=%d",SendMessageA(w,WM_SIZE,0,MAKELPARAM(-9,-7)));
  line("result WM_KEYDOWN=%d",SendMessageA(w,WM_KEYDOWN,65,MAKELPARAM(3,0x8102)));
  line("result WM_MOUSEMOVE=%d",SendMessageA(w,WM_MOUSEMOVE,1,MAKELPARAM(-17,43)));
  line("result WM_ACTIVATE=%d",SendMessageA(w,WM_ACTIVATE,MAKELONG(1,1),(LPARAM)w));
  line("result WM_PAINT=%d",SendMessageA(w,WM_PAINT,0,0));
  line("erase result=%u",SendMessageA(w,WM_ERASEBKGND,(WPARAM)dc,0));
  line("result WM_WINDOWPOSCHANGING=%d",SendMessageA(w,WM_WINDOWPOSCHANGING,0,(LPARAM)&p));
  line("result WM_ACTIVATEAPP=%d",SendMessageA(w,WM_ACTIVATEAPP,1,345));
  vt[12]=old;
  ReleaseDC(w,dc);
}
static DWORD __fastcall window_pre(DWORD *self,DWORD unused,MSG *msg) {
  DWORD result=one(5290,self,msg);
  if (msg->message==WM_APP+6 || msg->message==WM_APP+7) {
    line("visit=%d child=%d",msg->message-WM_APP,self==child);
    if (self==child && msg->message==WM_APP+7) return TRUE;
  }
  if (msg->message==WM_APP+5) line("window pre=%u",result);
  return result;
}
static void geometry(void) {
  DWORD target=fn(6197), saved, after, ok;
  RECT r;
  __asm {
    mov saved,esp
    push 2
    push 120
    push 140
    push 0
    push 0
    push 0
    mov ecx,offset top
    call target
    mov ok,eax
    mov after,esp
    mov esp,saved
  }
  GetWindowRect((HWND)top[8],&r);
  line("position=%d balanced=%d rect=%d,%d,%d,%d",!!ok,saved==after,
       r.left,r.top,r.right,r.bottom);
  target=fn(4299);
  __asm {
    mov saved,esp
    push 0
    push 110
    push 150
    push 43
    push 32
    mov ecx,offset top
    call target
    mov after,esp
    mov esp,saved
  }
  GetWindowRect((HWND)top[8],&r);
  line("move balanced=%d rect=%d,%d,%d,%d",saved==after,
       r.left,r.top,r.right,r.bottom);
}
static DWORD __fastcall init(DWORD *self) {
  DWORD i,target=fn(2152), saved, after, value;
  char *cls = ((char *(WINAPI *)(UINT,HCURSOR,HBRUSH,HICON))fn(1233))(3,0,0,0);
  zero(567,top);
  for (i=0;i<48;i++) vt[i]=((DWORD *)top[0])[i];
  line("window pre slot=%d",vt[38]==fn(5290));
  vt[38]=ptr(window_pre);
  vt[40]=ptr(wndproc);
  top[0]=ptr(vt);
  __asm {
    mov saved,esp
    push 0
    push 0
    push 0
    push 160
    push 210
    push 30
    push 20
    push 80000000h
    push 0
    push cls
    push 0
    mov ecx,offset top
    call target
    mov value,eax
    mov after,esp
    mov esp,saved
  }
  if (!value || saved!=after) return FALSE;
  app[8]=ptr(top);
  check_map();
  geometry();
  {
    MSG msg={0};
    HWND w=CreateWindowExA(0,"STATIC","child",WS_CHILD,0,0,50,40,
                           (HWND)top[8],(HMENU)80,GetModuleHandleA(NULL),0);
    zero(567,child);
    child[0]=ptr(vt);
    line("attach=%d",one(6242,child,w));
    msg.hwnd=w;
    msg.message=WM_APP+6;
    line("declined=%d",one(5289,self,&msg));
    msg.message=WM_APP+7;
    line("consumed=%d",one(5289,self,&msg));
    DestroyWindow(w);
    zero(818,child);
  }
  PostMessageA((HWND)top[8],WM_APP+3,0,0);
  return TRUE;
}
static DWORD __fastcall run(DWORD *self) {
  DWORD result;
  line("run");
  result=zero(5714,self);
  line("end run=%u",result);
  return result;
}
static DWORD __fastcall pump(DWORD *self) {
  DWORD result;
  if (++pumps>30) ExitProcess(3);
  result=zero(5307,self);
  if (!result) line("end pump");
  return result;
}
static DWORD __fastcall pre(DWORD *self,DWORD unused,MSG *msg) {
  if (msg->message==WM_APP+4 || msg->message==WM_APP+5) {
    line("pre=%u offset=%u",msg->message-WM_APP,ptr(msg)-ptr(self));
    if (msg->message==WM_APP+4) return TRUE;
  }
  return one(5289,self,msg);
}
static DWORD __fastcall leave(DWORD *self) {
  line("exit seen=%d base=%u",seen,zero(2725,self));
  DestroyWindow((HWND)top[8]);
  zero(692,top);
  return 71;
}
void start(void) {
  DWORD i;
  HMODULE exe = GetModuleHandleA(NULL);
  file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
  if (file == INVALID_HANDLE_VALUE) ExitProcess(6);
  mfc = LoadLibraryA("MFC42.DLL");
  if (!mfc) ExitProcess(1);
  one(561,app,0);
  for (i=0;i<41;i++) av[i]=((DWORD *)app[0])[i];
  line("run=%d pre=%d pump=%d",av[23]==fn(5714),
       av[24]==fn(5289),av[25]==fn(5307));
  if (av[23]!=fn(5714) || av[24]!=fn(5289) || av[25]!=fn(5307))
    {line("done"); ExitProcess(4);}
  av[22]=ptr(init);
  av[23]=ptr(run);
  av[24]=ptr(pre);
  av[25]=ptr(pump);
  base_idle=av[26];
  for (i=4400;i<4710;i++) if (fn((WORD)i)==base_idle) line("idle ordinal=%u",i);
  av[26]=ptr(idle);
  av[28]=ptr(leave);
  app[0]=ptr(av);
  i=((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(exe, 0, "", 1);
  line("final=%u",i);
  zero(815,app);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
