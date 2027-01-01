@echo off
rem Builds "Claudefied Buddies.exe" with MSYS2's GCC (only for this build; your PATH is not changed).
setlocal
set "PATH=C:\msys64\ucrt64\bin;%PATH%"
rem Keeps your Windows user name out of the exe.
set "CARGO_ENCODED_RUSTFLAGS=--remap-path-prefix=%USERPROFILE%=home"
cd /d "%~dp0src-tauri" && cargo build --release || exit /b 1
cd /d "%~dp0launcher" && cargo build --release || exit /b 1
copy /y target\release\launcher.exe "%~dp0Claudefied Buddies.exe" >nul
