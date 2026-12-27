/* XLIB.DLL: a DLL that does nothing, for the copies to load. */
int __stdcall entry(void *self, unsigned long why, void *reserved)
{
    (void)self, (void)why, (void)reserved;
    return 1;
}
