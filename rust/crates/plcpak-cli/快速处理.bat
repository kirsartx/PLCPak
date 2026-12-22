@echo off
setlocal EnableExtensions
rem Drag folders onto this bat, or run: quick.bat "D:\path with spaces" "D:\other"
rem Keep %* as is. %~1 strips quotes and splits paths that contain spaces.
set "EXE=%~dp0plcpak-cli.exe"
if not exist "%EXE%" set "EXE=%~dp0..\..\target\release\plcpak-cli.exe"
if not exist "%EXE%" (
  echo plcpak-cli.exe was not found.
  echo %~dp0plcpak-cli.exe
  echo %~dp0..\..\target\release\plcpak-cli.exe
  exit /b 1
)
"%EXE%" %*
set "ERR=%ERRORLEVEL%"
if not "%ERR%"=="0" pause
exit /b %ERR%