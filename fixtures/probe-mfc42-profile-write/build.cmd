@echo off
rc /nologo /fo titled.res "%~dp0titled.rc" || exit /b 1
cl /nologo /c /Od /GS- /arch:IA32 "%~dp0profile.c" || exit /b 1
link /nologo profile.obj /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib advapi32.lib /OUT:profile.exe || exit /b 1
link /nologo profile.obj titled.res /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib advapi32.lib /OUT:titled.exe || exit /b 1
for %%a in (profile titled) do python "%~dp0..\probe-kernel32-win98\subsys.py" %%a.exe || exit /b 1
