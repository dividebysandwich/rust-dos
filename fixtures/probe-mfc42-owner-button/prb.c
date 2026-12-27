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
static DWORD incoming,keep,decline,id=107,modal;
static DWORD dialog;
static DWORD __fastcall parent(DWORD *self,DWORD unused,DWORD w,DWORD l) {
  note(self==dlg && w==107 && l==(DWORD)&dis ? "parent" : "parent differs");
  return 71;
}
static DWORD entries[][6]={{WM_DRAWITEM,0,0,0,10,(DWORD)parent},{0}};
static DWORD WINAPI base(void) { return dialog; }
static DWORD map[]={ (DWORD)base, (DWORD)entries };
static DWORD __fastcall get_map(DWORD *self) { return (DWORD)map; }
static DWORD __fastcall notify(DWORD *self,DWORD unused,UINT message,
                               WPARAM w,LPARAM l,LRESULT *result) {
  char text[120];
  if (message!=WM_DRAWITEM) return FALSE;
  incoming=GetLastError();
  notified++;
  wsprintfA(text,"notify self=%d id=%u same=%d result=%d",
            self==button,w,l==(LPARAM)&dis,result!=NULL);
  note(text);
  if (result) *result=73;
  SetLastError(keep ? incoming : 731);
  return mode;
}
static void __fastcall draw(DWORD *self,DWORD unused,DRAWITEMSTRUCT *p) {
  char text[120];
  incoming=GetLastError();
  drawn++;
  wsprintfA(text,"draw self=%d same=%d child=%d dc=%d",
            self==button,p==&dis,p->hwndItem==child,p->hDC==dis.hDC);
  note(text);
  SetLastError(keep ? incoming : 732);
}
static DWORD calls;
static INT_PTR CALLBACK fallback(HWND h,UINT msg,WPARAM wp,LPARAM lp) {
  if (msg!=WM_DRAWITEM) return FALSE;
  char text[100];
  incoming=GetLastError();
  wsprintfA(text,"fallback id=%u child=%d",wp,
            ((DRAWITEMSTRUCT *)lp)->hwndItem==child);
  note(text);
  calls++;
  SetWindowLongA(h,DWL_MSGRESULT,117);
  SetLastError(keep ? incoming : 733);
  return !decline;
}
static void check(HWND h,char *name) {
  DWORD answer,last,result;
  char text[140];
  calls=notified=drawn=0;
  incoming=9999;
  SetWindowLongA(h,DWL_MSGRESULT,61);
  SetLastError(4242);
  answer=SendMessageA(h,WM_DRAWITEM,id,(LPARAM)&dis);
  last=GetLastError();
  result=GetWindowLongA(h,DWL_MSGRESULT);
  wsprintfA(text,"%s return=%u notify=%u draw=%u fallback=%u "
            "in=%u last=%u result=%u",name,
            answer,notified,drawn,calls,incoming,last,result);
  note(text);
}
static void direct(DWORD n,DWORD message,DWORD lp) {
  DWORD method=fn((WORD)n),result=83,answer,before,after,last;
  char text[120];
  incoming=9999;
  drawn=0;
  SetLastError(4242);
  __asm {
    mov before,esp
    lea eax,result
    push eax
    push lp
    push 107
    push message
    lea ecx,button
    call method
    mov answer,eax
    mov after,esp
  }
  last=GetLastError();
  if (before!=after) ExitProcess(14);
  wsprintfA(text,"direct %u msg=%u return=%u result=%u draw=%u in=%u last=%u",
            n,message,answer,result,drawn,incoming,last);
  note(text);
}
static DWORD __fastcall modal_init(DWORD *self) {
  HWND h=(HWND)self[8];
  DWORD ctor=fn(567),subclass=fn(6242),unsub=fn(6320),dtor=fn(818);
  DWORD i,attached;
  child=CreateWindowA("BUTTON","Test",WS_CHILD|BS_OWNERDRAW,
                      2,2,70,20,h,(HMENU)107,app,NULL);
  dis.hwndItem=child;
  dis.hDC=GetDC(child);
  if (!child || !dis.hDC) ExitProcess(15);
  check(h,"modal-absent");
  __asm {
    lea ecx,button
    call ctor
  }
  for (i=0;i<48;i++) vt[i]=((DWORD *)button[0])[i];
  vt[44]=fn(4396);
  vt[48]=(DWORD)draw;
  button[0]=(DWORD)vt;
  __asm {
    push child
    lea ecx,button
    call subclass
    mov attached,eax
  }
  if (!attached) ExitProcess(16);
  vt[44]=(DWORD)notify;
  mode=0;
  check(h,"modal-decline");
  vt[44]=fn(4396);
  check(h,"modal");
  i=table[12];
  table[12]=(DWORD)get_map;
  check(h,"modal-map");
  table[12]=i;
  ReleaseDC(child,dis.hDC);
  __asm {
    lea ecx,button
    call unsub
    lea ecx,button
    call dtor
  }
  if (!PostMessageA(h,WM_COMMAND,IDCANCEL,0)) ExitProcess(17);
  return TRUE;
}
static DWORD __fastcall init(DWORD *self) {
  DWORD ctor=fn(324),create=fn(2086),dtor=fn(641),destroy=fn(2446);
  DWORD wctor=fn(567),wdtor=fn(818),subclass=fn(6242),unsub=fn(6320);
  DWORD before,after,created,attached,i,original;
  char text[120];
  HWND h;
  MEASUREITEMSTRUCT ms={ODT_BUTTON,107};
  HWND other;
  DWORD old;
  modal=fn(2514);
  dialog=fn(4234);
  wsprintfA(text,"named button=%d window=%d",
      GetProcAddress(mfc,"?OnChildNotify@CButton@@MAEHIIJPAJ@Z")!=NULL,
      GetProcAddress(mfc,"?OnChildNotify@CWnd@@MAEHIIJPAJ@Z")!=NULL);
  note(text);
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
  keep=1;
  check(h,"keep");
  keep=0;
  id=109;
  dis.CtlID=111;
  check(h,"different");
  id=107;
  dis.CtlID=107;
  other=GetDlgItem(h,1);
  if (!other) ExitProcess(18);
  dis.hwndItem=other;
  check(h,"sibling");
  dis.hwndItem=child;
  decline=1;
  mode=0;
  check(h,"declines");
  decline=0;
  mode=1;
  // Match the owner-drawn button dispatch slots used by SIMSUI.
  // The dialog sends the notification before the direct checks.
  vt[48]=(DWORD)draw;
  vt[44]=fn(4396);
  check(h,"button");
  keep=1;
  check(h,"draw-keep");
  keep=0;
  direct(4396,WM_DRAWITEM,(DWORD)&dis);
  direct(4407,WM_DRAWITEM,(DWORD)&dis);
  direct(4396,WM_MEASUREITEM,(DWORD)&ms);
  direct(4407,WM_MEASUREITEM,(DWORD)&ms);
  old=dlg[0];
  for (i=0;i<55;i++) table[i]=((DWORD *)old)[i];
  table[12]=(DWORD)get_map;
  dlg[0]=(DWORD)table;
  check(h,"mapped");
  dlg[0]=old;
  vt[44]=fn(4407);
  if (!SetWindowLongA(h,DWL_DLGPROC,original)) ExitProcess(12);
  ReleaseDC(child,dis.hDC);
  __asm {
    lea ecx,button
    call unsub
  }
  child=CreateWindowA("STATIC","",WS_CHILD|SS_OWNERDRAW,
                      2,2,70,20,h,(HMENU)107,app,NULL);
  dis.CtlType=ODT_STATIC;
  dis.hwndItem=child;
  dis.hDC=GetDC(child);
  if (!child || !dis.hDC) ExitProcess(19);
  vt[44]=(DWORD)notify;
  __asm {
    push child
    lea ecx,button
    call subclass
    mov attached,eax
  }
  if (!attached) ExitProcess(20);
  check(h,"static");
  ReleaseDC(child,dis.hDC);
  dis.CtlType=ODT_BUTTON;
  vt[44]=fn(4407);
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
  __asm {
    push 0
    push 101
    lea ecx,dlg
    call ctor
  }
  for (i=0;i<55;i++) table[i]=((DWORD *)dlg[0])[i];
  table[49]=(DWORD)modal_init;
  dlg[0]=(DWORD)table;
  __asm {
    lea ecx,dlg
    call modal
    lea ecx,dlg
    call dtor
  }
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
