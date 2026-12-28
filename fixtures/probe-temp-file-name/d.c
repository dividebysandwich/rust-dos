/* D.DLL: a DLL for TMPNAM.EXE to load, so that its file is in use. */
int __stdcall start(void *module, unsigned reason, void *reserved)
{
    return 1;
}
