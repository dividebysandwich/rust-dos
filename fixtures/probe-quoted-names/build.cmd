@rem Builds the probe with OpenWatcom, from this directory.
wcl -q -ml -bcl=dos -k8192 -fe=run.exe run.c
