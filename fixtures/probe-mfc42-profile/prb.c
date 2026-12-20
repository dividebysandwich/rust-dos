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
static DWORD app[256], av[41];
static DWORD __fastcall init(DWORD *self) {
  HKEY key;
  DWORD value = 42, result;
  BYTE sample[] = {7, 6, 5, 4, 3};
  char *cls, *again;
  WNDCLASSA wc;
  HINSTANCE exe = GetModuleHandleA(NULL);
  char vendor[] = "Historical Probe";
  char path[] = "Software\\Historical Probe\\PRB\\Example";
  char label[32];
  int i;
  one(6117, self, vendor);
  vendor[0] = 'Z';
  result = call(3521,self,3,ptr("Example"),ptr("Score"),71);
  line("missing=%u",result);
  if (!RegOpenKeyA(HKEY_CURRENT_USER,path,&key)) {
    line("created=1");
    RegSetValueExA(key,"Score",0,REG_DWORD,(BYTE *)&value,4);
    RegSetValueExA(key,"Text",0,REG_SZ,(BYTE *)"37",3);
    RegSetValueExA(key,"Data",0,REG_BINARY,(BYTE *)&value,4);
    for (i=1;i<=5;i++) {
      RegSetValueExA(key,"size",0,REG_BINARY,sample,i);
      line("bytes=%u value=%08x",i,
           call(3521,self,3,ptr("Example"),ptr("size"),79) &
           (i<4 ? (1u << (8*i))-1 : ~0u));
    }
    RegCloseKey(key);
    line("present=%u",call(3521,self,3,ptr("example"),ptr("score"),71));
    line("text=%u binary=%u",call(3521,self,3,ptr("Example"),ptr("Text"),72),
         call(3521,self,3,ptr("Example"),ptr("Data"),73));
  } else {
    line("created=0");
    if (!RegOpenKeyA(HKEY_CURRENT_USER,"Software\\Historical Probe",&key)) {
      for (i=0;i<5 && !RegEnumKeyA(key,i,label,sizeof label);i++)
        line("subkey=%s",label);
      RegCloseKey(key);
    }
  }
  cls = ((char *(WINAPI *)(UINT,HCURSOR,HBRUSH,HICON))fn(1233))(3,0,0,0);
  line("class name=%s",cls);
  if (GetClassInfoA(exe,cls,&wc)) {
    line("style=%u cursor=%d brush=%d icon=%d defproc=%d",
         wc.style,!!wc.hCursor,!!wc.hbrBackground,!!wc.hIcon,
         wc.lpfnWndProc==DefWindowProcA);
  }
  again = ((char *(WINAPI *)(UINT,HCURSOR,HBRUSH,HICON))fn(1233))(8,0,0,0);
  line("reuse=%d name=%s",cls==again,again);
  {
    HICON icon = LoadIconA(NULL,IDI_APPLICATION);
    HCURSOR cur = LoadCursorA(NULL,IDC_ARROW);
    HBRUSH bg = (HBRUSH)(COLOR_WINDOW+1);
    char expect[80];
    wsprintfA(expect,"Afx:%x:%x:%x:%x:%x",exe,11,cur,bg,icon);
    cls = ((char *(WINAPI *)(UINT,HCURSOR,HBRUSH,HICON))fn(1233))(11,cur,bg,icon);
    line("full name=%d",!lstrcmpA(cls,expect));
    if (GetClassInfoA(exe,cls,&wc)) {
      line("full style=%u cursor=%d brush=%d icon=%d",wc.style,
           wc.hCursor==cur,wc.hbrBackground==bg,wc.hIcon==icon);
    }
    again = ((char *(WINAPI *)(UINT,HCURSOR,HBRUSH,HICON))fn(1233))(3,0,0,0);
    line("repeated=%d",GetClassInfoA(exe,again,&wc) && wc.style==3);
  }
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
  ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(exe, 0, "", 1);
  zero(815,app);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
