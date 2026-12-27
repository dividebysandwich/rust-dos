@echo off
cl /nologo /c /Od /GS- "%~dp0res.c" || exit /b 1
for %%a in (APP ONE TWO SYS SYSB DATA) do (
  rc.exe /nologo /d %%a /fo %%a.res "%~dp0test.rc" || exit /b 1
)
link /nologo /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /SAFESEH:NO res.obj app.res kernel32.lib user32.lib /OUT:res.exe || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" res.exe || exit /b 1
for %%a in (ONE TWO SYS SYSB DATA) do (
  link /nologo /NODEFAULTLIB /ENTRY:entry /DLL /SUBSYSTEM:WINDOWS /SAFESEH:NO res.obj %%a.res kernel32.lib user32.lib /OUT:%%a.dll || exit /b 1
  python "%~dp0..\probe-kernel32-win98\subsys.py" %%a.dll || exit /b 1
)
