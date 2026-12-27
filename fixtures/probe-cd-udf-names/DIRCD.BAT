@echo off
rem Lists the UDF names Windows 98 shows for a UDF bridge disc in D:.
dir D:\INSTALL\DATA\B* > C:\PRB\DIRCD.TXT
if exist D:\INSTALL\DATA\B&WU.BMP echo long name opens >> C:\PRB\DIRCD.TXT
if exist D:\INSTALL\DATA\B_WU.BMP echo ISO 9660 name opens >> C:\PRB\DIRCD.TXT
echo done >> C:\PRB\DIRCD.TXT
