@echo off
rem Builds lumen and the installer (installer\Output\lumen-setup-*.exe).
rem Needs Inno Setup 6: https://jrsoftware.org/isdl.php
setlocal
cd /d "%~dp0"

echo [1/2] Building lumen...
cargo build --release
if errorlevel 1 (
    echo.
    echo Build failed, no installer was created.
    pause
    exit /b 1
)

set "ISCC=%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe"
if not exist "%ISCC%" set "ISCC=%ProgramFiles%\Inno Setup 6\ISCC.exe"
if not exist "%ISCC%" set "ISCC=%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe"
if not exist "%ISCC%" (
    echo.
    echo Inno Setup 6 not found.
    echo Install it from https://jrsoftware.org/isdl.php
    echo or run:  winget install JRSoftware.InnoSetup
    pause
    exit /b 1
)

echo [2/2] Building installer...
"%ISCC%" "installer\lumen.iss"
if errorlevel 1 (
    echo.
    echo Building the installer failed.
    pause
    exit /b 1
)

echo.
echo Done. The installer is in installer\Output\
explorer "installer\Output"
pause
