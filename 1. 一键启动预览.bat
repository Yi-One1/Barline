@echo off
title 曲栏 Barline - 预览启动
rem Barline dev launcher: close the running instance, build latest code, then run it.
rem Usage: double-click me anytime to check the newest changes (incremental build, fast if unchanged).
rem
rem v1.11.0 preview flow notes:
rem  - The exe is BUILT, not packaged: nothing is copied into dist\ here.
rem  - Version stays at the previous release number during acceptance; the bump and
rem    the packaged exe happen once, after you accept the result.
rem  - Always release profile, never debug: D2D + per-pixel transparency + 1s sampling
rem    are an order of magnitude slower in debug and would fake (or hide) stutter.
rem 最早一行留痕：只要 cmd 真的执行了这个文件，%TEMP% 里就一定有记录。
set "BOOTTRACE=%TEMP%\barline-launch.log"
echo [%date% %time%] bat entered> "%BOOTTRACE%"
setlocal
cd /d "%~dp0"
set "TRACE=%~dp0target\preview-launch.log"
if not exist "target" mkdir "target"
echo [%date% %time%] launcher start> "%TRACE%"

where pwsh >nul 2>&1
if errorlevel 1 (
  echo [FAIL] 找不到 PowerShell 7（pwsh）。请确认 pwsh 在 PATH 中。
  echo [%date% %time%] FAIL pwsh missing>> "%TRACE%"
  pause
  exit /b 1
)

rem A running instance owns the single-instance mutex, so a freshly built exe would
rem exit silently and you would keep looking at the OLD process. Close it first.
echo [1/4] Closing running barline.exe (if any) ...
echo [%date% %time%] step1 kill old>> "%TRACE%"
tasklist /fi "imagename eq barline.exe" 2>nul | find /i "barline.exe" >nul
if not errorlevel 1 (
  taskkill /F /IM barline.exe >nul 2>&1
  rem Give the process / single-instance mutex a moment to disappear.
  timeout /t 2 /nobreak >nul
  tasklist /fi "imagename eq barline.exe" 2>nul | find /i "barline.exe" >nul
  if not errorlevel 1 (
    echo [WARN] barline.exe is still running - it may be elevated.
    echo        Quit it from the tray, then double-click me again.
    echo.
    pause
    exit /b 1
  )
)

echo [2/4] Building latest code ...
echo [%date% %time%] step2 build>> "%TRACE%"
echo      首次或改动后通常需要 10-40 秒，请勿关闭本窗口。
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts\build.ps1 -Task build
if errorlevel 1 (
  echo.
  echo [FAIL] Build failed. Check errors above.
  echo [%date% %time%] FAIL build>> "%TRACE%"
  echo       详情记录在 "%TRACE%"
  pause
  exit /b 1
)
echo [%date% %time%] build ok>> "%TRACE%"
if not exist "%~dp0target\release\barline.exe" (
  echo [FAIL] 构建结束但没有找到 target\release\barline.exe。
  echo [%date% %time%] FAIL exe missing>> "%TRACE%"
  pause
  exit /b 1
)

echo.
echo [3/4] Artifact that will be started:
for %%F in ("target\release\barline.exe") do echo        %%~fF
for %%F in ("target\release\barline.exe") do echo        modified: %%~tF   size: %%~zF bytes
git rev-parse --short HEAD
echo.

echo [4/4] Starting barline.exe (debug log on) ...
echo [%date% %time%] step4 start exe>> "%TRACE%"
rem 预览模式：把日志级别提到 debug，设置变更 / 动作 / 媒体事件都会写进日志。
rem BARLINE_PREVIEW=1 让程序附着到本控制台：关闭这个窗口时程序一起退出。
set "BARLINE_LOG=debug"
set "BARLINE_PREVIEW=1"
start "" "%~dp0target\release\barline.exe"
timeout /t 3 /nobreak >nul
tasklist /fi "imagename eq barline.exe" 2>nul | find /i "barline.exe" >nul
if errorlevel 1 (
  echo.
  echo [FAIL] barline.exe 没有启动成功（3 秒内未检测到进程）。
  echo [%date% %time%] FAIL exe not running>> "%TRACE%"
  echo       请查看 "%TRACE%" 以及上面的构建输出。
  pause
  exit /b 1
)
echo [%date% %time%] exe running>> "%TRACE%"
echo Started. If the widget does not show up, check the tray icon.
echo.
echo ---------------- live log (closing this window also closes Barline) ----------------
rem 日志在「当前数据目录」；默认 %LOCALAPPDATA%\Barline，用户改过数据目录则读 config.json。
rem 这里实时跟踪日志，所以本窗口能直接看到软件正在做什么，而不是只停在构建输出。
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts\preview-log.ps1
echo [%date% %time%] preview-log exited code=%ERRORLEVEL% >> "%TRACE%"
echo.
echo 日志跟随已结束（窗口保持打开；关闭窗口会一并退出曲栏）。
pause
exit /b 0
