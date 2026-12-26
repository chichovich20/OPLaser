@echo off
title Compilar OPLaser
cd /d "%~dp0"

set "TOOLCHAIN=%USERPROFILE%\.rustup\toolchains\stable-x86_64-pc-windows-gnu\bin"
if exist "%TOOLCHAIN%\cargo.exe" (
    set "PATH=%TOOLCHAIN%;%USERPROFILE%\.cargo\bin;%PATH%"
) else (
    set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
)

where cargo >nul 2>nul
if errorlevel 1 (
    echo No se encontro cargo.exe. Instala Rust desde https://rustup.rs
    echo cargo no encontrado > compilar.log
    pause
    exit /b 1
)

rem --- dlltool (viene en MinGW) ---
call :buscar_mingw
if defined MINGW goto compilar

echo Falta MinGW, que trae la herramienta dlltool que necesita Rust.
echo Se instala con winget: BrechtSanders.WinLibs.POSIX.MSVCRT
echo.
choice /c SN /m "Lo instalo ahora"
if errorlevel 2 exit /b 1
winget install --id BrechtSanders.WinLibs.POSIX.MSVCRT --exact --source winget
call :buscar_mingw
if defined MINGW goto compilar
echo.
echo No se pudo instalar o encontrar MinGW. El motivo esta mas arriba.
pause
exit /b 1

:buscar_mingw
set "MINGW="
for /d %%D in ("%LOCALAPPDATA%\Microsoft\WinGet\Packages\BrechtSanders.WinLibs*") do if exist "%%~D\mingw64\bin\dlltool.exe" set "MINGW=%%~D\mingw64\bin"
if not defined MINGW if exist "%ProgramFiles%\WinGet\Packages" for /d %%D in ("%ProgramFiles%\WinGet\Packages\BrechtSanders.WinLibs*") do if exist "%%~D\mingw64\bin\dlltool.exe" set "MINGW=%%~D\mingw64\bin"
exit /b 0

:compilar
set "PATH=%MINGW%;%PATH%"
echo Usando MinGW de: %MINGW%
rustc --version
echo.
echo Compilando. La primera vez puede tardar varios minutos.
echo No cierres esta ventana.
echo.
rem Evita que la carpeta del usuario de Windows quede escrita dentro del .exe
set "CARGO_ENCODED_RUSTFLAGS=--remap-path-prefix=%USERPROFILE%=."
cargo build --release --locked
if errorlevel 1 goto error

rustc --version > compilar.log
echo COMPILO BIEN >> compilar.log
findstr /m /i /l /c:"\Users\%USERNAME%" "target\release\OPLaser.exe" >nul 2>nul
if errorlevel 1 (
    echo El .exe no contiene tu usuario de Windows.
    echo SIN USUARIO >> compilar.log
) else (
    echo ATENCION: el .exe todavia contiene tu usuario de Windows.
    echo CON USUARIO >> compilar.log
)
echo.
echo LISTO. El programa esta en target\release\OPLaser.exe
explorer /select,"%~dp0target\release\OPLaser.exe"
pause
exit /b 0

:error
echo.
echo Hubo un error. Guardando el detalle en compilar.log...
rustc --version > compilar.log 2>&1
cargo build --release --locked >> compilar.log 2>&1
echo El detalle quedo guardado en compilar.log
pause
exit /b 1
