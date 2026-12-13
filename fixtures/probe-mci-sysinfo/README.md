# MCI_SYSINFO on Windows 98 SE

This probe is for #3860. F1 Racing Simulation opens MCI's cdaudio
device, then asks MCI_SYSINFO with MCI_SYSINFO_INSTALLNAME for that
device's ID, and plays no CD music when the call fails. rust-dos took
INSTALLNAME as NAME, looked up `dwNumber` among the installed devices,
and answered MCIERR_OUTOFRANGE (282).

`sysinfo.c` opens cdaudio as the game does (MCI_OPEN_TYPE,
MCI_OPEN_TYPE_ID, MCI_OPEN_SHAREABLE, MCI_DEVTYPE_CD_AUDIO), and
waveaudio and sequencer by name. For each open device, for
MCI_ALL_DEVICE_ID and for an ID that isn't open (77), it asks
MCI_SYSINFO with MCI_SYSINFO_INSTALLNAME, with `dwNumber` 0, 1 and 5
and a buffer of 64 characters, and with `dwNumber` 0 and a buffer of 2;
then MCI_SYSINFO_NAME with `dwNumber` 0 and 1, and
MCI_SYSINFO_QUANTITY, each with `wDeviceType` 0. It logs each return
code, the text and `dwNumber` afterwards, then makes the same kind of
calls through mciSendStringA. The log is `C:\SYSINFO\SYSINFO.TXT`.
`build.sh` builds `SYSINFO.EXE` with Open Watcom (`WATCOM` set to its
folder).

## The runs

`tools/guest_probe.py` ran it on Windows 98 SE (GetVersion C0000A04)
in 86Box, and on the built-in Windows 98 SE of rust-dos:

    python tools/guest_probe.py --kind windows --image W98SE.IMG \
        --put fixtures/probe-mci-sysinfo/SYSINFO.EXE='C:\SYSINFO\SYSINFO.EXE' \
        --run 'C:\SYSINFO\SYSINFO.EXE' --log 'C:\SYSINFO\SYSINFO.TXT' \
        --done done --timeout 600 --cd DISC.CUE --work WORK \
        --out fixtures/probe-mci-sysinfo/results-win98se-86box.txt \
        --rust-dos RUST-DOS \
        --rust-dos-out fixtures/probe-mci-sysinfo/results-rust-dos-main.txt

`results-win98se-86box.txt` is Windows 98 SE's log,
`results-rust-dos-main.txt` rust-dos's on main e40e9acec, and
`results-rust-dos-branch.txt` rust-dos's on the pull request's build
(`--no-86box`), where every MCI_SYSINFO_INSTALLNAME line matches
Windows'. The cdaudio device didn't open on either (266,
MCIERR_CANNOT_LOAD_DRIVER: the CD wasn't in a drive the probe's machine
had), so the rules come from the waveaudio and sequencer devices. In a
probe run the script then left `--cd` out of both machines (#4087).
Since #4088 it puts the disc in both, so leave `--cd` out to repeat
these logs.

## Results

- **MCI_SYSINFO_INSTALLNAME with an open device's ID gives that
  device's install name,** `waveaudio` or `sequencer`, whatever
  `dwNumber` holds (0, 1 or 5), and leaves `dwNumber` as it was. A
  buffer of 2 characters gives MCIERR_PARAM_OVERFLOW (268).
- **With MCI_ALL_DEVICE_ID it gives MCIERR_CANNOT_USE_ALL** (279),
  and **with an ID that isn't open MCIERR_INVALID_DEVICE_NAME** (263).
- **The string form answers the same:** "sysinfo waveaudio
  installname" gives `waveaudio` with waveaudio open, "sysinfo cdaudio
  installname" with cdaudio not open gives 263, and "sysinfo all
  installname" 279.

The log also shows MCI_SYSINFO_NAME and MCI_SYSINFO_QUANTITY with a
device's ID and `wDeviceType` 0, and the order of the installed
devices, where rust-dos answers otherwise too. With `wDeviceType` 0
alone the log can't tell whether Windows ignores an open device's ID
for those, and it asks only for the first installed device, so #3863
waits for a probe that sets `wDeviceType`.
