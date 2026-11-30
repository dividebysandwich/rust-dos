/* The DLL that hashprb.c looks its functions up in (issue 2540). build.sh
 * exports ANON6 as ordinal 6 with no name, and NAMED7 as ordinal 7 with
 * its name. The functions are never called.
 */
#include <windows.h>

int FAR PASCAL ANON6(void)
{
    return 6;
}

int FAR PASCAL NAMED7(void)
{
    return 7;
}

int FAR PASCAL LibMain(HINSTANCE instance, WORD data, WORD heap,
                       LPSTR command)
{
    (void)instance;
    (void)data;
    (void)heap;
    (void)command;
    return 1;
}
