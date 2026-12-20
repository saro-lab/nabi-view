@echo off
setlocal EnableExtensions DisableDelayedExpansion
call "%~dp0build\windows-env.bat"
if errorlevel 1 exit /b %errorlevel%
set "NABI_LAUNCH="
if "%~1"=="" set "NABI_LAUNCH=--launch"

where rustc >nul 2>nul
if errorlevel 1 goto shell
set "NABI_HOST="
pushd "%~dp0"
for /f "tokens=2" %%H in ('rustc -vV ^| findstr /b /c:"host:"') do set "NABI_HOST=%%H"
popd
if not defined NABI_HOST goto shell

set "NABI_ACTION="
set "NABI_DRY_RUN="
:parse
if "%~1"=="" goto native
if /i "%~1"=="native" goto next
if /i "%~1"=="%NABI_HOST%" goto next
if /i "%~1"=="--target" goto parse_target
if /i "%~1"=="--full" goto action_full
if /i "%~1"=="--dmg" goto action_full
if /i "%~1"=="--binary" goto action_binary
if /i "%~1"=="--package" goto action_package
if /i "%~1"=="--package-only" goto action_package_only
if /i "%~1"=="--dry-run" (set "NABI_DRY_RUN=1" & goto next)
if /i "%~1"=="-y" goto next
if /i "%~1"=="--yes" goto next
goto shell
:parse_target
if /i "%~2"=="native" (shift & goto next)
if /i "%~2"=="%NABI_HOST%" (shift & goto next)
goto shell
:action_full
set "NABI_NEXT=full"
goto set_action
:action_binary
set "NABI_NEXT=binary"
goto set_action
:action_package
set "NABI_NEXT=full"
goto set_action
:action_package_only
set "NABI_NEXT=package-only"
:set_action
if defined NABI_ACTION goto shell
set "NABI_ACTION=%NABI_NEXT%"
:next
shift
goto parse

:native
if not defined NABI_ACTION set "NABI_ACTION=full"
set "NABI_MSVC_ARCH="
if /i "%NABI_HOST%"=="x86_64-pc-windows-msvc" set "NABI_MSVC_ARCH=x64"
if /i "%NABI_HOST%"=="aarch64-pc-windows-msvc" set "NABI_MSVC_ARCH=arm64"
pushd "%~dp0"
echo Host: %NABI_HOST%
echo Target: %NABI_HOST%
echo Action: %NABI_ACTION%
echo Builder: cargo (direct)
if defined NABI_DRY_RUN goto dry_run

call :need cargo || goto failed
if "%NABI_ACTION%"=="package-only" goto check_python
call :need cmake || goto failed
call :need perl || goto failed
if "%NABI_HOST:~0,7%"=="x86_64-" call :need nasm || goto failed
if "%NABI_ACTION%"=="binary" goto compile
:check_python
call :find_python || goto failed
echo Python: %NABI_PYTHON%
cargo fetch --locked || goto failed
if "%NABI_ACTION%"=="package-only" goto package
:compile
if defined NABI_MSVC_ARCH if not defined RUSTFLAGS if not defined CARGO_ENCODED_RUSTFLAGS if not defined CMAKE_TOOLCHAIN_FILE (
    set "RUSTFLAGS=-C target-feature=+crt-static"
    set "CMAKE_TOOLCHAIN_FILE=%~dp0build\windows-static-crt.cmake"
)
cargo build --locked --release --bin nabi-view --target %NABI_HOST% || goto failed
if "%NABI_ACTION%"=="binary" goto binary_done
if defined NABI_MSVC_ARCH (
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File build\windows-previews.ps1 -Architecture %NABI_MSVC_ARCH% || goto failed
)
:package
%NABI_PYTHON% build\notices.py || goto failed
%NABI_PYTHON% build\package-portable.py --target %NABI_HOST% %NABI_LAUNCH% || goto failed
echo Build complete.
set "NABI_RESULT=0"
goto done
:binary_done
echo Build complete. Binary: ^<Cargo target directory^>/%NABI_HOST%/release/nabi-view.exe
set "NABI_RESULT=0"
goto done

:dry_run
if not "%NABI_ACTION%"=="binary" echo   cargo fetch --locked
if "%NABI_ACTION%"=="package-only" goto dry_package
echo   cargo build --locked --release --bin nabi-view --target %NABI_HOST%
if "%NABI_ACTION%"=="binary" goto dry_run_done
if defined NABI_MSVC_ARCH echo   powershell.exe -NoProfile -ExecutionPolicy Bypass -File build\windows-previews.ps1 -Architecture %NABI_MSVC_ARCH%
:dry_package
echo   python build\notices.py
echo   python build\package-portable.py --target %NABI_HOST%
echo Output: ^<Cargo target directory^>/package/%NABI_HOST%/
:dry_run_done
set "NABI_RESULT=0"
goto done

:failed
set "NABI_RESULT=1"
:done
popd
goto finish

:shell
if not defined PYTHON call :local_python
set "NABI_SH=%ProgramFiles%\Git\bin\sh.exe"
if exist "%NABI_SH%" goto run_shell
set "NABI_SH=%LocalAppData%\Programs\Git\bin\sh.exe"
if exist "%NABI_SH%" goto run_shell
where sh.exe >nul 2>nul
if errorlevel 1 (
    echo Git Bash was not found. Install Git for Windows. 1>&2
    set "NABI_RESULT=1"
    goto finish
)
set "NABI_SH=sh.exe"
:run_shell
"%NABI_SH%" "%~dp0build.sh" %*
set "NABI_RESULT=%errorlevel%"

:finish
if defined NABI_LAUNCH if not "%NABI_RESULT%"=="0" pause
exit /b %NABI_RESULT%

:need
where %1 >nul 2>nul
if not errorlevel 1 exit /b 0
echo Error: %1 was not found. Install it and add its executable directory to PATH. 1>&2
exit /b 1

:find_python
if defined PYTHON (set NABI_PYTHON="%PYTHON%"& goto check_version)
call :local_python && exit /b 0
set "NABI_PYTHON=python"
call :python_ok && exit /b 0
set "NABI_PYTHON=py -3"
call :python_ok && exit /b 0
echo Error: Python 3.9+ is required for packaging. Set PYTHON to its executable path. 1>&2
exit /b 1
:check_version
call :python_ok && exit /b 0
echo Error: Python 3.9+ is required. 1>&2
exit /b 1

:local_python
for /d %%D in ("%~dp0ai\runtime\python-*") do if exist "%%~fD\python.exe" (
    set NABI_PYTHON="%%~fD\python.exe"
    call :python_ok && (
        set "PYTHON=%%~fD\python.exe"
        exit /b 0
    )
)
exit /b 1

:python_ok
%NABI_PYTHON% -c "import sys; sys.exit(sys.version_info < (3, 9))" >nul 2>nul
exit /b %errorlevel%
