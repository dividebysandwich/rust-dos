/* Log lines go to disk at once, and a fault in a guarded call is
   logged and skipped, so one bad call doesn't end the run. */
#include <setjmp.h>
#include <stdarg.h>
#include <stdio.h>
static const char *log_name;
static FILE *out;
static void out_flush(void) {
  fclose(out);
  out = fopen(log_name, "a");
}
static void line(const char *f, ...) {
  va_list ap;
  va_start(ap, f);
  vfprintf(out, f, ap);
  va_end(ap);
  fputc('\n', out);
  out_flush();
}
static jmp_buf guard;
static volatile int armed;
static void escape(void) { longjmp(guard, 1); }
static LONG WINAPI fault(EXCEPTION_POINTERS *e) {
  if (!armed) {
    line("unguarded fault=%08lx", e->ExceptionRecord->ExceptionCode);
    line("done");
    ExitProcess(9);
  }
  e->ContextRecord->Eip = (DWORD)escape;
  e->ContextRecord->Esp = (e->ContextRecord->Esp & ~15u) - 128;
  e->ContextRecord->EFlags &= ~0x500u;
  return EXCEPTION_CONTINUE_EXECUTION;
}
#define TRY(tag, ...) do { \
    jmp_buf outer; \
    int was = armed; \
    memcpy(outer, guard, sizeof outer); \
    if (!setjmp(guard)) { armed = 1; __VA_ARGS__; } \
    else line("%s faults", tag); \
    memcpy(guard, outer, sizeof outer); \
    armed = was; \
  } while (0)
/* Logs 32-bit values that are calls themselves, made from left to
   right. As plain arguments GCC would make the last one first. */
static void words(const char *f, DWORD *v) {
  vfprintf(out, f, (va_list)v);
  fputc('\n', out);
  out_flush();
}
#define LOG(f, ...) do { DWORD v_[] = {__VA_ARGS__}; words(f, v_); } while (0)
static void guard_start(const char *name) {
  log_name = name;
  out = fopen(name, "w");
  SetUnhandledExceptionFilter(fault);
}
