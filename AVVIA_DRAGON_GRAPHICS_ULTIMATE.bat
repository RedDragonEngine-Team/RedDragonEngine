@echo off
setlocal
cd /d "%~dp0"
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
if not exist "target\release\dragon_graphics_ultimate.exe" (
    echo [DragonGraphics Ultimate] Compilazione Release in corso...
    cargo build -p dragon_graphics_ultimate --release
    if errorlevel 1 (
        echo [ERRORE] Compilazione fallita.
        pause
        exit /b 1
    )
)
echo [DragonGraphics Ultimate] Avvio showcase Vulkan 1.3...
start "" "%~dp0target\release\dragon_graphics_ultimate.exe" %*
