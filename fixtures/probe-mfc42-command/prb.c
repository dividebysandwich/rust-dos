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
static DWORD top_map[2],base_map[2],handled,original,notify;
static DWORD __fastcall get_map(DWORD *self) { return ptr(top_map); }
static DWORD WINAPI get_base(void) { return ptr(base_map); }
static DWORD WINAPI no_base(void) { return 0; }
static void __fastcall click(DWORD *self) { if (self==top) handled++; }
static void __fastcall twice(DWORD *self) { if (self==top) notify++; }
static void __fastcall by_id(DWORD *self,DWORD unused,UINT id) {
  if (self==top) handled++;
  line("range=%u",id);
}
static DWORD primary[][6]={
  {WM_COMMAND,BN_CLICKED,12,12,12,ptr(click)},
  {WM_COMMAND,BN_DOUBLECLICKED,12,12,12,ptr(twice)},
  {0}};
static DWORD extra[][6]={
  {WM_COMMAND,BN_CLICKED,21,23,12,ptr(click)},
  {WM_COMMAND,BN_CLICKED,30,37,13,ptr(by_id)},
  {0}};
static LRESULT CALLBACK base(HWND wnd,UINT msg,WPARAM wp,LPARAM lp) {
  if (msg==WM_COMMAND) {
    original++;
    return 17;
  }
  return DefWindowProcA(wnd,msg,wp,lp);
}
static DWORD dispatch(UINT id,UINT code, HWND from) {
  LRESULT result;
  handled=notify=original=0;
  result=SendMessageA((HWND)top[8],WM_COMMAND,MAKEWPARAM(id,code),ptr(from));
  line("id=%u code=%u child=%d result=%u called=%d,%d original=%d",
       id,code,!!from,result,handled,notify,original);
  return result;
}
static DWORD four(WORD ord, void *self, DWORD a, DWORD b, DWORD c, DWORD d) {
  DWORD target=fn(ord),saved,after,result;
  __asm {
    mov saved,esp
    push d
    push c
    push b
    push a
    mov ecx,self
    call target
    mov after,esp
    mov result,eax
    mov esp,saved
  }
  if (saved!=after) line("unbalanced %d",ord);
  return result;
}
static void target(UINT id,UINT code,int check) {
  DWORD query[2]={0,0},result;
  handled=notify=original=0;
  result=four(4424,top,id,code,0,check ? ptr(query) : 0);
  line("target=%u code=%u result=%u called=%u,%u query=%d,%d",
       id,code,result,handled,notify,query[0]==ptr(top),
       query[1]==(id==33 ? ptr(by_id) : ptr(click)));
}
static DWORD __fastcall route(DWORD *self,DWORD unused,DWORD id,DWORD code,
                              DWORD arg,DWORD info) {
  line("route=%u code=%x arg=%d info=%d",id,code,!!arg,!!info);
  if (code==(DWORD)-1 && arg) {
    DWORD *ui=(DWORD *)arg;
    line("update id=%d index=%u max=%u menu=%d other=%d",
         ui[1]==id,ui[2],ui[3],!!ui[4],!!ui[7]);
  }
  if (code==0 && id==25) return 7;
  return four(4424,self,id,code,arg,info);
}
static DWORD __fastcall init(DWORD *self) {
  DWORD i;
  HWND button,owner;
  WNDCLASSA wc;
  for (i=0;i<sizeof wc;i++) ((BYTE *)&wc)[i]=0;
  wc.lpfnWndProc=base;
  wc.hInstance=GetModuleHandleA(NULL);
  wc.lpszClassName="FocusTest";
  RegisterClassA(&wc);
  zero(567,top);
  top_map[0]=ptr(get_base);
  top_map[1]=ptr(primary);
  base_map[0]=ptr(no_base);
  base_map[1]=ptr(extra);
  for (i=0;i<48;i++) {
    vt[i]=((DWORD *)top[0])[i];
    if (vt[i]==fn(4424)) line("slot=%d",i);
  }
  vt[5]=ptr(route);
  vt[12]=ptr(get_map);
  top[0]=ptr(vt);
  if (!create(top,0)) return FALSE;
  button=CreateWindowA("BUTTON","OK",WS_CHILD|WS_VISIBLE,1,1,32,20,
                       (HWND)top[8],(HMENU)12,wc.hInstance,NULL);
  target(12,0,0);
  target(12,0,1);
  target(22,0,1);
  target(12,BN_DOUBLECLICKED,0);
  target(33,0,1);
  target(33,0,0);
  target(24,0,0);
  target(24,0,1);
  target(12,MAKELONG(5,WM_COMMAND),0);
  target(12,MAKELONG(0,WM_NOTIFY),0);
  dispatch(12,BN_CLICKED,button);
  dispatch(12,BN_DOUBLECLICKED,button);
  dispatch(12,BN_SETFOCUS,button);
  dispatch(12,0,NULL);
  dispatch(12,1,NULL);
  dispatch(12,5,NULL);
  dispatch(24,0,NULL);
  dispatch(0,0,NULL);
  dispatch(30,0,button);
  dispatch(37,0,button);
  dispatch(38,0,button);
  dispatch(21,0,button);
  dispatch(23,0,button);
  dispatch(24,0,button);
  dispatch(25,0,button);
  dispatch(0,0,button);
  DestroyWindow((HWND)top[8]);
  owner=CreateWindowA("FocusTest","owner",WS_POPUP,10,10,80,40,NULL,NULL,
                      wc.hInstance,NULL);
  line("subclass=%d",one(6242,top,owner));
  button=CreateWindowA("BUTTON","OK",WS_CHILD|WS_VISIBLE,1,1,32,20,
                       owner,(HMENU)12,wc.hInstance,NULL);
  dispatch(12,0,button);
  dispatch(12,5,button);
  dispatch(32,0,button);
  dispatch(22,0,button);
  dispatch(24,0,button);
  dispatch(25,0,button);
  line("release=%d",zero(6320,top)==ptr(owner));
  DestroyWindow(owner);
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
