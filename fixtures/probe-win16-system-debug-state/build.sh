#!/bin/sh
set -eu
cd "$(dirname "$0")"
wcl -bt=windows -l=windows -zW dbg231.c
wcl -bt=windows -l=windows -zW dbgcrs.c
wcl -bt=windows -l=windows -zW dbghelp.c
wcl -bt=windows -l=windows -zW dbgmore.c
wcl -bt=windows -l=windows -zW dbgact.c
