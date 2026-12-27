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
static DWORD dtor_msg, cls_calls, parent_calls, root_calls, get_calls;
static DWORD root[6], parent[6], leaf[6], other[6];
static DWORD __cdecl base_leaf(void) {
  cls_calls++;
  return ptr(parent);
}
static DWORD __cdecl base_parent(void) {
  parent_calls++;
  return ptr(root);
}
static DWORD __cdecl base_root(void) {
  root_calls++;
  return 0;
}
static DWORD __fastcall runtime(DWORD *obj) {
  if (obj==child) get_calls++;
  return ptr(leaf);
}
static void check(DWORD *what) {
  DWORD result;
  get_calls=cls_calls=parent_calls=root_calls=0;
  result=one(4083,child,what);
  line("class %s result=%d calls=%d,%d,%d,%d",
       (char *)what[0],result,get_calls,cls_calls,parent_calls,root_calls);
}
static DWORD __fastcall proc(DWORD *self, DWORD unused, DWORD m,
                             DWORD wp, DWORD lp) {
  if (m==WM_NCDESTROY) dtor_msg++;
  return call(6374,self,3,m,wp,lp);
}
static void button(HWND owner, DWORD detach) {
  DWORD i;
  HWND h=CreateWindowA("BUTTON","Test",WS_CHILD|WS_VISIBLE,
                       1,1,24,20,owner,(HMENU)12,GetModuleHandleA(NULL),NULL);
  zero(567,child);
  for (i=0;i<48;i++) vt[i]=((DWORD *)child[0])[i];
  vt[0]=ptr(runtime);
  vt[40]=ptr(proc);
  child[0]=ptr(vt);
  line("subclass=%d",one(6242,child,h));
  if (detach) line("detach=%d",zero(6320,child)==ptr(h));
  dtor_msg=0;
  zero(609,child);
  line("button exists=%d nc=%d",!!IsWindow(h),dtor_msg);
  if (IsWindow(h)) DestroyWindow(h);
}
static DWORD message_map(DWORD *obj) {
  DWORD target=((DWORD *)obj[0])[12],result;
  __asm {
    mov ecx,obj
    call target
    mov result,eax
  }
  return result;
}
static void inspect(DWORD *obj) {
  DWORD *map=(DWORD *)message_map(obj);
  DWORD i;
  for (i=0;i<6 && map;i++) {
    DWORD *entry=(DWORD *)map[1],j,cmd=0;
    for (j=0;entry && j<512 && entry[4];j++,entry+=6)
      if (entry[0]==WM_COMMAND) cmd++;
    line("depth=%d wnd=%d parent=%d entries=%d command=%d",
         i,ptr(map)==fn(4275),!!map[0],!!map[1],cmd);
    if (!map[0]) break;
    map=((DWORD *(__cdecl *)(void))map[0])();
  }
}

static DWORD __fastcall init(DWORD *self) {
  HWND owner;
  zero(567,top);
  inspect(top);
  zero(818,top);

  root[0]=ptr("Root"); root[4]=ptr(base_root);
  parent[0]=ptr("Parent"); parent[4]=ptr(base_parent);
  leaf[0]=ptr("Leaf"); leaf[4]=ptr(base_leaf);
  other[0]=ptr("Other"); other[4]=ptr(base_root);
  leaf[1]=parent[1]=root[1]=other[1]=sizeof child;
  leaf[2]=parent[2]=root[2]=other[2]=0xffff;
  vt[0]=ptr(runtime);
  child[0]=ptr(vt);
  check(leaf);
  check(parent);
  check(root);
  check(other);
  owner=CreateWindowA("STATIC","Owner",WS_POPUP,10,10,80,40,NULL,NULL,
                      GetModuleHandleA(NULL),NULL);
  button(owner,1);
  button(owner,0);
  DestroyWindow(owner);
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
