# AttachThreadInput on Windows 98 SE

`attach.c` is a Win32 program that tries USER32's AttachThreadInput
between its main thread and a second thread that makes a window and
runs its messages, and logs what the calls return and what GetFocus,
GetActiveWindow and GetForegroundWindow give the main thread after
each step. Disney's Magic Artist Studio calls AttachThreadInput as it
starts, with its own thread and the thread of a window, and stopped on
main, where the built-in Windows had no AttachThreadInput.

`build.cmd` builds `attach.exe` with Visual Studio 2019's x86 tools.
`tools/guest_probe.py` ran it on Windows 98 SE in 86Box and on
rust-dos, with `C:\ATI\ATTACH.EXE` and its log `C:\ATI\ATI.TXT`:
`results-win98se-86box.txt` is Windows 98 SE's log and
`results-rust-dos-branch.txt` the change's, which is the same. Main
(83c8abc2c) writes no log: the program stops at its first
AttachThreadInput, which main's built-in Windows doesn't have.

What Windows 98 SE does:

- **It returns 0, with no error set,** for a thread attached to
  itself, for a thread ID that no thread has, as either argument, and
  for a detach before any attach.
- **Attaches count.** The main thread attached twice, and the two
  detaches after that both returned 1.
- **While attached, the threads share the active window and the
  focus.** The second thread's window was active and focused; after
  the attach GetFocus and GetActiveWindow on the main thread gave it,
  SetFocus on it worked from the main thread, and SetActiveWindow on
  the main thread's window made that one active, focused and the
  foreground window.
- **After the detach the main thread keeps its own window** as its
  active window and focus.
- **An attach from the thread that has the foreground keeps it.** Its
  window stays the active window, the focus and the foreground window
  while attached and after the detach.
- Before the attach, SetFocus on the second thread's window from the
  main thread returned 0.
