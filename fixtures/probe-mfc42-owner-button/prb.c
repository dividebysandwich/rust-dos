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

static HWND child;
static DWORD button[64],vt[49],mode,notified,drawn;
static DRAWITEMSTRUCT dis;
static DWORD __fastcall notify(DWORD *self,DWORD unused,UINT message,
                               WPARAM w,LPARAM l,LRESULT *result) {
  char text[120];
  if (message!=WM_DRAWITEM) return FALSE;
  notified++;
  wsprintfA(text,"notify self=%d id=%u same=%d result=%d",
            self==button,w,l==(LPARAM)&dis,result!=NULL);
  note(text);
  if (result) *result=73;
  SetLastError(731);
  return mode;
}
static void __fastcall draw(DWORD *self,DWORD unused,DRAWITEMSTRUCT *p) {
  char text[120];
  drawn++;
  wsprintfA(text,"draw self=%d same=%d child=%d dc=%d",
            self==button,p==&dis,p->hwndItem==child,p->hDC==dis.hDC);
  note(text);
  SetLastError(732);
}
static DWORD calls;
static INT_PTR CALLBACK fallback(HWND h,UINT msg,WPARAM wp,LPARAM lp) {
  if (msg!=WM_DRAWITEM) return FALSE;
  char text[100];
  wsprintfA(text,"fallback id=%u child=%d",wp,
            ((DRAWITEMSTRUCT *)lp)->hwndItem==child);
  note(text);
  calls++;
  SetWindowLongA(h,DWL_MSGRESULT,117);
  SetLastError(733);
  return TRUE;
}
static void check(HWND h,char *name) {
  DWORD answer;
  char text[100];
  calls=notified=drawn=0;
  SetLastError(4242);
  answer=SendMessageA(h,WM_DRAWITEM,107,(LPARAM)&dis);
  wsprintfA(text,"%s return=%u notify=%u draw=%u fallback=%u last=%u",name,
            answer,notified,drawn,calls,GetLastError());
  note(text);
}
static DWORD __fastcall init(DWORD *self) {
  DWORD ctor=fn(324),create=fn(2086),dtor=fn(641),destroy=fn(2446);
  DWORD wctor=fn(567),wdtor=fn(818),subclass=fn(6242),unsub=fn(6320);
  DWORD before,after,created,attached,i,original;
  char text[120];
  HWND h;
  if (self!=object) ExitProcess(4);
  __asm {
    mov before,esp
    push 0
    push 101
    lea ecx,dlg
    call ctor
    push 0
    push 101
    lea ecx,dlg
    call create
    mov created,eax
  }
  h=(HWND)dlg[8];
  if (!created || !IsWindow(h)) ExitProcess(5);
  child=CreateWindowA("BUTTON","Test",WS_CHILD|BS_OWNERDRAW,
                      2,2,70,20,h,(HMENU)107,app,NULL);
  if (!child) ExitProcess(6);
  dis.CtlType=ODT_BUTTON;
  dis.CtlID=107;
  dis.itemAction=ODA_DRAWENTIRE;
  dis.hwndItem=child;
  dis.hDC=GetDC(child);
  if (!dis.hDC || !GetClientRect(child,&dis.rcItem)) ExitProcess(7);
  wsprintfA(text,"dialog notify=%d",((DWORD *)dlg[0])[44]==fn(4407));
  note(text);
  check(h,"unmapped");
  original=SetWindowLongA(h,DWL_DLGPROC,(LONG)fallback);
  if (!original) ExitProcess(11);
  check(h,"replacement");
  __asm {
    lea ecx,button
    call wctor
  }
  for (i=0;i<48;i++) vt[i]=((DWORD *)button[0])[i];
  wsprintfA(text,"base proc=%d notify=%d",vt[40]==fn(6374),
            vt[44]==fn(4407));
  note(text);
  button[0]=(DWORD)vt;
  __asm {
    push child
    lea ecx,button
    call subclass
    mov attached,eax
  }
  if (!attached) ExitProcess(8);
  check(h,"window");
  vt[44]=(DWORD)notify;
  check(h,"decline");
  mode=1;
  check(h,"accept");
  // Match the owner-drawn button dispatch slots used by SIMSUI.
  // Only the parent sends the notification to the button.
  vt[48]=(DWORD)draw;
  vt[44]=fn(4396);
  check(h,"button");
  vt[44]=fn(4407);
  if (!SetWindowLongA(h,DWL_DLGPROC,original)) ExitProcess(12);
  ReleaseDC(child,dis.hDC);
  __asm {
    lea ecx,button
    call unsub
    lea ecx,button
    call wdtor
    lea ecx,dlg
    call destroy
    lea ecx,dlg
    call dtor
    mov after,esp
  }
  if (before!=after || IsWindow(h)) ExitProcess(9);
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
