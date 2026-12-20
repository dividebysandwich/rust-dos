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
static DWORD focus_in,focus_out,destroyed,original,read_text,read_size;
static LRESULT CALLBACK base(HWND wnd,UINT msg,WPARAM wp,LPARAM lp) {
  if (msg==WM_DESTROY) original++;
  return DefWindowProcA(wnd,msg,wp,lp);
}
static DWORD __fastcall wndproc(DWORD *self, DWORD unused,
                                UINT msg, WPARAM w, LPARAM l) {
  if (msg==WM_SETFOCUS) focus_in++;
  if (msg==WM_KILLFOCUS) focus_out++;
  if (msg==WM_GETTEXT) read_text++;
  if (msg==WM_GETTEXTLENGTH) read_size++;
  if (msg==WM_DESTROY) {
    destroyed++;
    zero(6453,self);
    line("base destroy=%u attached=%d",original,self[8]!=0);
    return 0;
  }
  return call(6374,self,3,msg,w,l);
}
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
static void caption(DWORD *obj,char *name) {
  DWORD str;
  HWND wnd=(HWND)obj[8];
  SetWindowTextA(wnd,name);
  one(537,&str,"old text");
  read_text=read_size=0;
  one(3874,obj,&str);
  line("caption=%d length=%d queries=%d text=%d",
       !lstrcmpA((char *)str,name),((DWORD *)str)[-2],read_size,read_text);
  zero(800,&str);
}
static DWORD __fastcall init(DWORD *self) {
  DWORD i,r,old;
  HWND parent,sub,button;
  WNDCLASSA wc;
  for (i=0;i<sizeof wc;i++) ((BYTE *)&wc)[i]=0;
  wc.lpfnWndProc=base;
  wc.hInstance=GetModuleHandleA(NULL);
  wc.lpszClassName="FocusTest";
  RegisterClassA(&wc);
  zero(567,top);
  zero(567,child);
  for (i=0;i<48;i++) vt[i]=((DWORD *)top[0])[i];
  vt[40]=ptr(wndproc);
  top[0]=child[0]=ptr(vt);
  if (!create(top,0) || !create(child,1)) return FALSE;
  parent=(HWND)top[8];
  sub=(HWND)child[8];
  line("styles=%d,%d",zero(3797,top)==GetWindowLongA(parent,GWL_STYLE),
       zero(3797,child)==GetWindowLongA(sub,GWL_STYLE));
  caption(child,"text");
  caption(child,"");
  SetFocus(NULL);
  focus_in=focus_out=0;
  r=ptr(SetFocus(parent));
  line("activation parent=%d return parent=%d in=%u out=%u",
       GetFocus()==parent,r==ptr(parent),focus_in,focus_out);
  SetFocus(NULL);
  old=one(2864,NULL,GetFocus());
  focus_in=focus_out=0;
  r=zero(5981,top);
  line("previous=%d old null=%d parent=%d in=%u out=%u",
       old==r,!old,GetFocus()==parent,focus_in,focus_out);
  focus_in=focus_out=0;
  r=zero(5981,child);
  line("old parent=%d child=%d",r==ptr(top),GetFocus()==sub);
  line("switch in=%u out=%u",focus_in,focus_out);
  focus_in=focus_out=0;
  r=zero(5981,child);
  line("unchanged=%d in=%u out=%u",r==ptr(child),focus_in,focus_out);
  button=CreateWindowA("BUTTON","OK",WS_CHILD|WS_VISIBLE,1,1,32,20,
                       parent,(HMENU)12,wc.hInstance,NULL);
  SetFocus(button);
  r=zero(5981,top);
  line("temporary=%d parent=%d",r==one(2864,NULL,button),GetFocus()==parent);
  EnableWindow(sub,FALSE);
  r=zero(5981,child);
  line("disabled null=%d parent=%d",!r,GetFocus()==parent);
  DestroyWindow(sub);
  DestroyWindow(parent);
  line("destroyed=%u original=%u cleared=%d",destroyed,original,
       !top[8] && !child[8]);
  zero(818,child);
  zero(818,top);
  return FALSE;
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
  av[22]=ptr(init);
  app[0]=ptr(av);
  ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(exe, 0, command, 7);
  zero(815,app);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
