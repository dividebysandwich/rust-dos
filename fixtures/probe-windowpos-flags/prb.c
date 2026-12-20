#include <windows.h>
static HANDLE file;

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
static int change,watch;
static LRESULT CALLBACK proc(HWND window, UINT msg, WPARAM w, LPARAM l) {
  if (msg==WM_WINDOWPOSCHANGING || msg==WM_WINDOWPOSCHANGED) {
    WINDOWPOS *p=(WINDOWPOS *)l;
    line("message=%u flags=%x",msg,p->flags);
    if (msg==WM_WINDOWPOSCHANGING) {
      if (change==1) p->x+=5;
      if (change==2) p->cy+=7;
      if (change==3) p->flags&=~SWP_NOREDRAW;
    }
  }
  if (watch && msg==WM_NCCALCSIZE && w) {
    line("calc flags=%x",((NCCALCSIZE_PARAMS *)l)->lppos->flags);
  }
  return DefWindowProcA(window,msg,w,l);
}
static void test(HWND window) {
  UINT base=SWP_NOZORDER|SWP_NOACTIVATE;
  line("frame");
  SetWindowPos(window,NULL,0,0,0,0,base|SWP_NOMOVE|SWP_NOSIZE|SWP_FRAMECHANGED);
  line("frame explicit");
  SetWindowPos(window,NULL,0,0,0,0,base|SWP_NOMOVE|SWP_NOSIZE|SWP_FRAMECHANGED|SWP_NOREDRAW);
  line("move");
  SetWindowPos(window,NULL,7,9,47,37,base);
}
void start(void) {
  HINSTANCE app=GetModuleHandleA(NULL);
  WNDCLASSA wc={0};
  HWND parent,child;
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  if(file==INVALID_HANDLE_VALUE) ExitProcess(3);
  wc.lpfnWndProc=proc;
  wc.lpszClassName="TestPos";
  wc.hInstance=app;
  RegisterClassA(&wc);
  parent=CreateWindowExA(0,"TestPos","top",WS_POPUP,40,30,200,100,NULL,NULL,app,NULL);
  child=CreateWindowExA(0,"TestPos","sub",WS_CHILD,10,5,50,40,parent,(HMENU)80,app,NULL);
  watch=1;
  line("hidden parent and child");
  test(child);
  for (change=1;change<=3;change++) {
    RECT r;
    UINT flags=SWP_NOZORDER|SWP_NOACTIVATE;
    if (change==3) flags|=SWP_FRAMECHANGED|SWP_NOREDRAW;
    line("change=%d",change);
    SetWindowPos(child,NULL,change==1?7:12,9,47,change==3?44:37,flags);
    GetWindowRect(child,&r);
    MapWindowPoints(NULL,parent,(POINT *)&r,2);
    line("rect=%d,%d,%d,%d",r.left,r.top,r.right,r.bottom);
  }
  change=0;
  MoveWindow(child,7,9,47,37,FALSE);
  line("hidden popup");
  test(parent);
  ShowWindow(parent,SW_SHOWNOACTIVATE);
  line("visible parent");
  test(child);
  ShowWindow(child,SW_SHOWNOACTIVATE);
  line("visible child");
  test(child);
  DestroyWindow(parent);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}