@echo off
setlocal
cd /d "%~dp0"
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"

echo [DragonScript] Verifica build Release...
cargo build --release --bin dragonscript-demo
if errorlevel 1 (
    echo [ERRORE] Compilazione fallita.
    pause
    exit /b 1
)

echo [DragonScript] Avvio DragonScript & Blueprint 2.0 Playground (Vulkan 1.3)...
start "" "target\release\dragonscript-demo.exe"
endlocal
