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
static LRESULT CALLBACK proc(HWND window, UINT msg, WPARAM w, LPARAM l) {
  if (msg==WM_WINDOWPOSCHANGING || msg==WM_WINDOWPOSCHANGED) {
    WINDOWPOS *p=(WINDOWPOS *)l;
    line("message=%u flags=%x",msg,p->flags);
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
  line("hidden parent and child");
  test(child);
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