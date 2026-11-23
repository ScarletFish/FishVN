@echo off
chcp 65001 >nul
setlocal enabledelayedexpansion
title FishVN
cd /d "%~dp0"

:CHECK_PORT
echo Checking for leftover dev process on port 4545...
set "STALE_PIDS="
for /f "tokens=5" %%p in ('netstat -ano ^| findstr "LISTENING" ^| findstr /C:":4545 "') do (
    echo !STALE_PIDS! | findstr /c:" %%p " >nul || set "STALE_PIDS=!STALE_PIDS! %%p"
)
if defined STALE_PIDS (
    echo.
    echo WARNING: Port 4545 is in use by PIDs:!STALE_PIDS!
    set /p KILL_STALE="Kill them now to free the port? (Y/N): "
    if /i "!KILL_STALE!"=="Y" (
        for %%p in (!STALE_PIDS!) do taskkill /PID %%p /F >nul 2>&1
        echo Cleaned. Port freed.
    ) else (
        echo Leaving them as-is. Port may conflict on startup.
    )
    echo.
)
set "STALE_PIDS="

:MENU
cls
echo ========================================
echo   FishVN - Launcher
echo ========================================
echo.
echo  1.  Dev Mode             (tauri dev)
echo  2.  Backend check        (clippy + test)
echo  3.  Package              (发版档: 签名, 出 NSIS 安装包)
echo.
echo  Q.  Quit
echo ========================================
echo.
set /p choice="Choice (1-3, Q): "
if "%choice%"=="1" goto DEV
if "%choice%"=="2" goto CHECK
if "%choice%"=="3" goto BUILD
if /i "%choice%"=="Q" goto EOF
echo.
echo Invalid choice
timeout /t 2 /nobreak >nul
goto MENU

:DEV
cls
echo ========================================
echo   Dev Mode
echo ========================================
echo.
echo  Vite:http://127.0.0.1:4545
echo  Window opens on its own; to debug in a browser
echo  open http://127.0.0.1:4545/?dev-http
echo.
echo  Press Ctrl+C to stop
echo ========================================
echo.
call npm run dev
echo.
echo Dev stopped.
pause
goto MENU

:CHECK
cls
echo ========================================
echo   Backend check
echo ========================================
echo.
call npm run check:rust
call npm test
echo.
pause
goto MENU

:BUILD
cls
echo ========================================
echo   Package
echo ========================================
echo.
echo  Output: src-tauri\target\release\bundle\nsis\
echo  Profile: release defaults (size-first + LTO)
echo  Requires Rust toolchain, ~5-10 min
echo ========================================
echo.
tasklist /fi "imagename eq fishvn.exe" 2>nul | findstr /i "fishvn.exe" >nul
if not errorlevel 1 (
    echo WARNING: fishvn.exe is running and may lock target\release.
    echo Close the app window first.
    echo.
    pause
)
echo Refreshing build resources...
if exist "src-tauri\target\release\build" (
    for /d %%d in ("src-tauri\target\release\build\fishvn-*") do rd /s /q "%%d" 2>nul
)
echo.
set "SIGN_KEY=%USERPROFILE%\.tauri\fishvn.key"
set "TAURI_SIGNING_PRIVATE_KEY="
if exist "%SIGN_KEY%" (
    set /p TAURI_SIGNING_PRIVATE_KEY=<"%SIGN_KEY%"
    echo Signing key loaded: %SIGN_KEY%
) else (
    echo Signing key not found: %SIGN_KEY%
    echo Update artifacts will not be signed.
    set /p UNSIGNED="Continue without signing? (Y/N): "
    if /i not "!UNSIGNED!"=="Y" goto MENU
)
echo.
echo Press any key to start build, or close window to cancel...
pause >nul
call npx tauri build
set "BUILD_RC=%errorlevel%"
set "TAURI_SIGNING_PRIVATE_KEY="
if %BUILD_RC% equ 0 (
    echo.
    echo ========================================
    echo  Build successful!
    echo ========================================
    if exist "src-tauri\target\release\bundle\nsis\" (
        start "" "src-tauri\target\release\bundle\nsis\"
    )
) else (
    echo.
    echo Build failed, error code: %BUILD_RC%
)
echo.
pause
goto MENU

:EOF
endlocal
