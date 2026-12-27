#!/bin/sh
set -eu
cd "$(dirname "$0")"
wcl -bt=windows -l=windows -zW mdisend.c
wcl386 -bt=nt -l=nt_win mdipost.c
