@echo off
rem stand-in-cells.sh for Windows: `compile --report <zip> <data>`.
>>"%~4\compiled" echo %~n3
set "name=%~n3"
if "%name:~0,5%"=="USBAD" (
    echo cell	%name%	refused	0	Checksum			no good
) else (
    echo cell	%name%	added	0			
)
echo done
