#include <windows.h>
static HMODULE mfc, app;
static HANDLE file;
static DWORD object[256], methods[41], dlg[256], table[55];
static char caption[64], menu_text[64];
static DWORD initial_error;
static HMODULE instance;

static void note(char *text) {
  DWORD n;
  WriteFile(file,text,lstrlenA(text),&n,NULL);
  WriteFile(file,"\r\n",2,&n,NULL);
  FlushFileBuffers(file);
}
static DWORD fn(WORD n) {
  DWORD p=(DWORD)GetProcAddress(mfc,MAKEINTRESOURCEA(n));
  if (!p) ExitProcess(3);
  return p;
}

static DWORD __fastcall on_init(DWORD *self) {
  HWND h=(HWND)self[8];
  initial_error=GetLastError();
  instance=(HMODULE)GetWindowLongA(h,GWL_HINSTANCE);
  if (GetMenu(h))
    GetMenuStringA(GetMenu(h),0,menu_text,sizeof(menu_text),MF_BYPOSITION);
  note("in dialog");
  if (self!=dlg || !GetWindowTextA(h,caption,sizeof(caption))) ExitProcess(4);
  if (!PostMessageA(h,WM_COMMAND,IDCANCEL,0)) ExitProcess(5);
  return TRUE;
}

static void check(DWORD id) {
  char line[256];
  char *source[]={"","ONE","TWO","ONE","SYS","DATA","DATA"};
  HMODULE resource,registration;
  DWORD last;
  DWORD n,i,ctor=fn(324),modal=fn(2514),dtor=fn(641),result,before,after;
  note("calling ctor");
  caption[0]=menu_text[0]=0;
  for (i=0;i<256;i++) dlg[i]=0;
  __asm {
    mov before,esp
    push 0
    push id
    lea ecx,dlg
    call ctor
  }
  for (i=0;i<55;i++) table[i]=((DWORD *)dlg[0])[i];
  if (table[48]!=modal || table[49]!=fn(4710)) ExitProcess(6);
  if (id!=107) {
    table[49]=(DWORD)on_init;
    dlg[0]=(DWORD)table;
  }
  note("showing");
  if (id!=107) object[8]=(DWORD)dlg;
  resource=id==101?app:GetModuleHandleA(source[id-101]);
  registration=id>=106?GetModuleHandleA("SYSB"):resource;
  if (!resource || !registration) ExitProcess(10);
  initial_error=0xffffffff;
  instance=NULL;
  SetLastError(4242);
  __asm {
    lea ecx,dlg
    call modal
    mov result,eax
  }
  last=GetLastError();
  __asm {
    lea ecx,dlg
    call dtor
    mov after,esp
  }
  if (before!=after) ExitProcess(7);
  object[8]=0;
  if (id==106) note(menu_text[0]?menu_text:"no menu");
  wsprintfA(line,"id=%u caption=%s result=%d init=%u last=%u "
            "app=%d resource=%d registration=%d\r\n",
            id,caption,result,initial_error,last,instance==app,
            instance==resource,instance==registration);
  WriteFile(file,line,lstrlenA(line),&n,NULL);
  FlushFileBuffers(file);
}

static DWORD __fastcall init(DWORD *self) {
  DWORD i,n;
  note("in init");
  if (self!=object || !LoadLibraryA("ONE.DLL") || !LoadLibraryA("TWO.DLL")
      || !LoadLibraryA("SYS.DLL") || !LoadLibraryA("DATA.DLL")
      || !LoadLibraryA("SYSB.DLL")) ExitProcess(8);
  note("loaded");
  for (i=101;i<=107;i++) check(i);
  WriteFile(file,"done\r\n",6,&n,NULL);
  FlushFileBuffers(file);
  return FALSE;
}

void start(void) {
  DWORD i,n,ctor;
  char cmd[]="prb",path[MAX_PATH];
  mfc=LoadLibraryA("MFC42.DLL");
  app=GetModuleHandleA(NULL);
  if (!mfc || !GetModuleFileNameA(mfc,path,MAX_PATH)) ExitProcess(1);
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  if (file==INVALID_HANDLE_VALUE) ExitProcess(2);
  WriteFile(file,path,lstrlenA(path),&n,NULL);
  WriteFile(file,"\r\n",2,&n,NULL);
  FlushFileBuffers(file);
  ctor=fn(561);
  __asm {
    push 0
    lea ecx,object
    call ctor
  }
  for (i=0;i<41;i++) methods[i]=((DWORD *)object[0])[i];
  methods[22]=(DWORD)init;
  object[0]=(DWORD)methods;
  ((DWORD(WINAPI *)(HMODULE,DWORD,char *,DWORD))fn(1576))(app,0,cmd,7);
  CloseHandle(file);
  ExitProcess(0);
}
