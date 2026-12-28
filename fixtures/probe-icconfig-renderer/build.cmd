@echo off
rem Run from a prompt that has loaded MSVC's x86 environment (vcvars32.bat).
for %%p in (icdbg setup) do (
    cl /nologo /Od /GS- "%~dp0%%p.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:%%p.exe || exit /b 1
    python "%~dp0..\probe-kernel32-win98\subsys.py" %%p.exe || exit /b 1
)
