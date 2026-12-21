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

// Two ordinary ON_MESSAGE maps over CDialog. All messages and
// handlers belong to this helper. The base getter returns the same
// CDialog map a dynamically linked dialog imports.
static DWORD __fastcall derived(DWORD *self,DWORD unused,DWORD w,DWORD l) {
  note(self==dlg && w==7 && l==23 ? "derived" : "derived args differ");
  return 71;
}
static DWORD __fastcall inherited(DWORD *self,DWORD unused,DWORD w,DWORD l) {
  note(self==dlg && w==12 && l==34 ? "inherited" : "base args differ");
  return 0x12345678;
}
static DWORD __fastcall shadow(DWORD *self,DWORD unused,DWORD w,DWORD l) {
  note(self==dlg && w==16 && l==47 ? "shadow" : "shadow args differ");
  return 91;
}
static DWORD __fastcall hidden(DWORD *self,DWORD unused,DWORD w,DWORD l) {
  note("hidden");
  return 92;
}

static DWORD base_entries[][6]={
  {WM_USER+105,0,0,0,10,(DWORD)inherited},
  {WM_USER+106,0,0,0,10,(DWORD)hidden},
  {0}
};
static DWORD derived_entries[][6]={
  {WM_USER+104,0,0,0,10,(DWORD)derived},
  {WM_USER+106,0,0,0,10,(DWORD)shadow},
  {0}
};
static DWORD dialog;
static DWORD WINAPI dialog_map(void) { return dialog; }
static DWORD base_map[]={ (DWORD)dialog_map, (DWORD)base_entries };
static DWORD WINAPI parent_map(void) { return (DWORD)base_map; }
static DWORD local_map[]={ (DWORD)parent_map, (DWORD)derived_entries };
static DWORD __fastcall get_map(DWORD *self) { return (DWORD)local_map; }

static DWORD __fastcall init(DWORD *self) {
  DWORD ctor=fn(324),create=fn(2086),dtor=fn(641),destroy=fn(2446);
  DWORD before,after,i,created,a,b,c,d,closed;
  char text[160],caption[32];
  HWND h;
  if (self!=object) ExitProcess(4);
  dialog=fn(4234);
  __asm {
    mov before,esp
    push 0
    push 101
    lea ecx,dlg
    call ctor
  }
  for (i=0;i<55;i++) table[i]=((DWORD *)dlg[0])[i];
  if (table[40]!=fn(6374)) ExitProcess(5);
  table[12]=(DWORD)get_map;
  dlg[0]=(DWORD)table;
  __asm {
    push 0
    push 101
    lea ecx,dlg
    call create
    mov created,eax
  }
  h=(HWND)dlg[8];
  if (!created || !IsWindow(h)) ExitProcess(6);
  a=SendMessageA(h,WM_USER+104,7,23);
  b=SendMessageA(h,WM_USER+105,12,34);
  c=SendMessageA(h,WM_USER+106,16,47);
  caption[0]=0;
  d=SendMessageA(h,WM_GETTEXT,sizeof(caption),(LPARAM)caption);
  wsprintfA(text,"derived=%u inherited=%08X shadow=%u caption=%u/%s",
            a,b,c,d,caption);
  note(text);
  __asm {
    lea ecx,dlg
    call destroy
    mov closed,eax
    lea ecx,dlg
    call dtor
    mov after,esp
  }
  if (!closed || IsWindow(h) || before!=after) ExitProcess(7);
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
