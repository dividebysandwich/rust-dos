#include <windows.h>
#ifdef TAG
int FAR PASCAL __export TAG(void) { return 1; }
int FAR PASCAL __export Child(void) { return 7; }
#elif defined(PARENT)
extern int FAR PASCAL Child(void);
int FAR PASCAL __export Parent(void) { return Child(); }
#else
int FAR PASCAL __export Child(void) { return 7; }
#endif
int FAR PASCAL LibMain(HINSTANCE h, WORD ds, WORD heap, LPSTR args)
{
    return 1;
}
int FAR PASCAL __export WEP(int reserved) { return 1; }
