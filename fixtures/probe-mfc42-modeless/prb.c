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
#ifdef DDX
static DWORD button[64], button_table[48];
static HWND child;
static DWORD previous;

static void inspect(char *phase) {
  DWORD lookup=fn(3092), found, id=fn(3089), result;
  char text[160];
  __asm {
    push 1
    lea ecx,dlg
    call lookup
    mov found,eax
  }
  wsprintfA(text,"%s attached=%d mapped=%d lookup=%d saved=%d",phase,
            button[8]==(DWORD)child,from(child)==(DWORD)button,
            found==(DWORD)button,button[11]==previous);
  note(text);
  if (!button[8]) return;
  __asm {
    lea ecx,button
    call id
    mov result,eax
  }
  wsprintfA(text,"id=%u custom=%u",result,SendMessageA(child,WM_APP+2,0,0));
  note(text);
}

static DWORD __fastcall exchange(DWORD *self,DWORD unused,DWORD *dx) {
  DWORD ddx=fn(2302),before,after,context=(DWORD)dx;
  if (self!=dlg || dx[1]!=(DWORD)self || dx[0]) ExitProcess(14);
  child=GetDlgItem((HWND)self[8],IDOK);
  if (!child) ExitProcess(15);
  previous=GetWindowLongA(child,GWL_WNDPROC);
  __asm {
    mov before,esp
    lea eax,button
    push eax
    push 1
    push context
    call ddx
    mov after,esp
  }
  if (before!=after) ExitProcess(16);
  initialized++;
  inspect("exchange");
  return 0;
}

static DWORD __fastcall control_proc(DWORD *self,DWORD unused,DWORD msg,
                                     DWORD wp,DWORD lp) {
  DWORD base=fn(6374),value;
  if (msg==WM_APP+2) return self==button ? 79 : 0;
  if (msg==WM_NCDESTROY && self[8]==(DWORD)child) note("destroy attached");
  __asm {
    push lp
    push wp
    push msg
    mov ecx,self
    call base
    mov value,eax
  }
  if (msg==WM_NCDESTROY && !self[8]) note("base detached");
  return value;
}
#endif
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

#ifdef ACTIONS
static int action;
static DWORD __fastcall okay(DWORD *self) {
  note("OK");
  return 0;
}
static DWORD __fastcall cancel(DWORD *self) {
  note("Cancel");
  return 0;
}
static DWORD __fastcall proc(DWORD *self,DWORD unused,DWORD msg,
                             DWORD wp,DWORD lp) {
  DWORD base=fn(6374),value;
  if (msg==WM_APP+1) return 73;
  if (msg==WM_CLOSE) note("close");
  if (msg==WM_COMMAND && LOWORD(wp)==1) note("command OK");
  if (msg==WM_COMMAND && LOWORD(wp)==2) note("command Cancel");
  if (msg==WM_DESTROY) note("destroy");
  if (msg==WM_NCDESTROY) note("nc destroy");
  __asm {
    push lp
    push wp
    push msg
    mov ecx,self
    call base
    mov value,eax
  }
  return value;
}
static void commands(HWND h) {
  DWORD value;
  MSG msg;
  char text[128];
  HWND button=GetDlgItem(h,IDOK);
  if (!button) ExitProcess(10);
  value=SendMessageA(h,WM_APP+1,0,0);
  wsprintfA(text,"custom=%u",value);
  note(text);
  SendMessageA(button,BM_CLICK,0,0);
  SendMessageA(h,WM_CLOSE,0,0);
  note("after close");
  if (PeekMessageA(&msg,h,WM_COMMAND,WM_COMMAND,PM_REMOVE))
    DispatchMessageA(&msg);
  wsprintfA(text,"after dispatch live=%d",!!IsWindow(h));
  note(text);
}
#endif

static void check(DWORD id,DWORD original,DWORD owner) {
  DWORD ctor=fn(324),create=fn(2086),dtor=fn(641),destroy=fn(2446);
  DWORD i,result,last,before,after,closed;
  char text[256];
  HWND h;
  initialized=0;
  target=id;
  for (i=0;i<256;i++) dlg[i]=0;
#ifdef DEFAULTS
  DWORD empty=(DWORD)GetProcAddress(mfc,MAKEINTRESOURCEA(326));
  if (empty) {
    note("default ctor 326");
    __asm {
      mov before,esp
      lea ecx,dlg
      call empty
    }
  } else {
    note("zero id ctor 324");
#endif
  __asm {
    mov before,esp
    push 0
    push original
    lea ecx,dlg
    call ctor
  }
#ifdef DEFAULTS
  }
  if (dlg[16] || dlg[17] || dlg[21]) ExitProcess(12);
#endif
  for (i=0;i<55;i++) table[i]=((DWORD *)dlg[0])[i];
  if (table[49]!=fn(4710)) ExitProcess(6);
#ifdef DDX
  table[35]=(DWORD)exchange;
#else
  table[49]=(DWORD)on_init;
#endif
#ifdef ACTIONS
  wsprintfA(text,"base window=%d commands=%d",
            table[40]==fn(6374),table[5]==fn(4424));
  note(text);
  table[40]=(DWORD)proc;
  table[51]=(DWORD)okay;
  table[52]=(DWORD)cancel;
#endif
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
#ifdef DDX
    inspect("created");
#endif
    if (!GetWindowTextA(h,caption,sizeof(caption))) ExitProcess(5);
    wsprintfA(text,"%s app=%d parent=%d mapped=%d visible=%d",
              caption,(HMODULE)GetWindowLongA(h,GWL_HINSTANCE)==app,
              GetParent(h)==((owner || object[8])?parent:NULL),from(h)==(DWORD)dlg,
              IsWindowVisible(h));
    note(text);
#ifdef ACTIONS
    if (action) goto destruct;
    commands(h);
#elif defined(DEFAULTS)
    ShowWindow(h,SW_SHOW);
    if (!IsWindowVisible(h)) ExitProcess(13);
    if (id==101) {
      HWND button=GetDlgItem(h,IDOK);
      if (!button) ExitProcess(10);
      SendMessageA(button,BM_CLICK,0,0);
    } else {
      SendMessageA(h,WM_COMMAND,IDCANCEL,0);
    }
    wsprintfA(text,"after command live=%d visible=%d attached=%d",
              !!IsWindow(h),!!IsWindowVisible(h),dlg[8]==(DWORD)h);
    note(text);
    if (!IsWindow(h)) goto destruct;
#endif
    __asm {
      lea ecx,dlg
      call destroy
      mov closed,eax
    }
    wsprintfA(text,"destroy=%u live=%d detached=%d",closed,IsWindow(h),!dlg[8]);
    note(text);
  }
#if defined(ACTIONS) || defined(DEFAULTS)
destruct:
#endif
  __asm {
    lea ecx,dlg
    call dtor
    mov after,esp
  }
  if (before!=after) ExitProcess(7);
#ifdef ACTIONS
  wsprintfA(text,"dtor live=%d detached=%d",!!IsWindow(h),!dlg[8]);
  note(text);
#endif
}

static DWORD __fastcall init(DWORD *self) {
  DWORD owner;
  if (self!=object || !LoadLibraryA("ONE.DLL")) ExitProcess(8);
  parent=CreateWindowA("STATIC","parent",WS_OVERLAPPEDWINDOW,
                       80,80,240,240,NULL,NULL,app,NULL);
  if (!parent || !(owner=from(parent))) ExitProcess(9);
  note("app");
#ifdef DDX
  {
    DWORD ctor=fn(567),dtor=fn(692),i;
    char text[128];
    __asm {
      lea ecx,button
      call ctor
    }
    for (i=0;i<48;i++) button_table[i]=((DWORD *)button[0])[i];
    if (button_table[40]!=fn(6374)) ExitProcess(17);
    button_table[40]=(DWORD)control_proc;
    button[0]=(DWORD)button_table;
    check(101,101,0);
    wsprintfA(text,"after live=%d detached=%d saved=%d",!!IsWindow(child),
              !button[8],button[11]==previous);
    note(text);
    __asm {
      lea ecx,button
      call dtor
    }
  }
#elif defined(DEFAULTS)
  check(101,0,0);
  note("named");
  check((DWORD)"NAMED",0,0);
#else
  check(101,101,0);
#ifdef ACTIONS
  note("live destruction");
  action=1;
  check(101,101,0);
#else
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
#endif
#endif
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
