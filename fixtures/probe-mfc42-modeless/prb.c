#include <windows.h>
static HMODULE mfc, app;
static HANDLE file;
static DWORD object[256], methods[41], dlg[256], table[55];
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

static HWND parent;
static DWORD target, initialized, initial_error;
static DWORD from(HWND h) {
  return ((DWORD (WINAPI *)(HWND))fn(2864))(h);
}
static DWORD __fastcall on_init(DWORD *self) {
  HWND h=(HWND)self[8];
  char text[256];
  initial_error=GetLastError();
  if (self!=dlg || !IsWindow(h)) ExitProcess(4);
  initialized++;
  wsprintfA(text,"init mapped=%d error=%u id=%u template=%d savedParentNull=%d",
            from(h)==(DWORD)self,initial_error,self[16],self[17]==target,
            !self[21]);
  note(text);
  return TRUE;
}

static void check(DWORD id,DWORD original,DWORD owner) {
  DWORD ctor=fn(324),create=fn(2086),dtor=fn(641),destroy=fn(2446);
  DWORD i,result,last,before,after,closed;
  char text[256];
  HWND h;
  initialized=0;
  target=id;
  for (i=0;i<256;i++) dlg[i]=0;
  __asm {
    mov before,esp
    push 0
    push original
    lea ecx,dlg
    call ctor
  }
  for (i=0;i<55;i++) table[i]=((DWORD *)dlg[0])[i];
  if (table[49]!=fn(4710)) ExitProcess(6);
  table[49]=(DWORD)on_init;
  dlg[0]=(DWORD)table;
  SetLastError(4242);
  __asm {
    push owner
    push id
    lea ecx,dlg
    call create
    mov result,eax
  }
  last=GetLastError();
  h=(HWND)dlg[8];
  wsprintfA(text,"result=%u last=%u count=%u live=%d id=%u "
            "template=%d savedParentNull=%d",
            result,last,initialized,!!IsWindow(h),dlg[16],dlg[17]==id,
            !dlg[21]);
  note(text);
  if (h) {
    char caption[64];
    if (!GetWindowTextA(h,caption,sizeof(caption))) ExitProcess(5);
    wsprintfA(text,"%s app=%d parent=%d mapped=%d visible=%d",
              caption,(HMODULE)GetWindowLongA(h,GWL_HINSTANCE)==app,
              GetParent(h)==((owner || object[8])?parent:NULL),from(h)==(DWORD)dlg,
              IsWindowVisible(h));
    note(text);
    __asm {
      lea ecx,dlg
      call destroy
      mov closed,eax
    }
    wsprintfA(text,"destroy=%u live=%d detached=%d",closed,IsWindow(h),!dlg[8]);
    note(text);
  }
  __asm {
    lea ecx,dlg
    call dtor
    mov after,esp
  }
  if (before!=after) ExitProcess(7);
}

static DWORD __fastcall init(DWORD *self) {
  DWORD owner;
  if (self!=object || !LoadLibraryA("ONE.DLL")) ExitProcess(8);
  parent=CreateWindowA("STATIC","parent",WS_OVERLAPPEDWINDOW,
                       80,80,240,240,NULL,NULL,app,NULL);
  if (!parent || !(owner=from(parent))) ExitProcess(9);
  note("app");
  check(101,101,0);
  note("extension");
  check(102,101,0);
  note("named");
  check((DWORD)"NAMED",101,0);
  note("main");
  object[8]=owner;
  check(101,101,0);
  object[8]=0;
  note("owned");
  check(101,101,owner);
  note("child");
  check(110,110,owner);
  if (GetFileAttributesA("C:\\MFC42.DLL")!=INVALID_FILE_ATTRIBUTES) {
    note("missing");
    check(111,101,0);
  }
  DestroyWindow(parent);
  note("done");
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
