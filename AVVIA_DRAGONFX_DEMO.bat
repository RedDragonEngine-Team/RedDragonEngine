@echo off
setlocal
cd /d "%~dp0"
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"

if not exist "target\release\dragonfx-demo.exe" (
    echo [DragonFX] Compilazione prima esecuzione in modalita Release...
    cargo build --release --bin dragonfx-demo
    if errorlevel 1 (
        echo [ERRORE] Compilazione fallita.
        pause
        exit /b 1
    )
)

echo [DragonFX] Avvio DragonFX 3D Interactive Showcase (Vulkan 1.3)...
start "" "target\release\dragonfx-demo.exe"
endlocal
