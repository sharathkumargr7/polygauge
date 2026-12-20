@echo off
setlocal
cd /d "%~dp0"

echo ============================================================
echo   PolyGauge — Build ^& Launch Helper
echo ============================================================
echo.

where cargo >nul 2>nul
if errorlevel 1 (
    echo [!] Rust / Cargo not found in PATH.
    if exist "%USERPROFILE%\.cargo\bin\cargo.exe" (
        echo [*] Found Cargo in %USERPROFILE%\.cargo\bin — adding to session PATH.
        set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
    ) else (
        echo [*] Installing Rust via winget...
        where winget >nul 2>nul
        if errorlevel 1 (
            echo [X] Neither Cargo nor winget was found.
            echo     Please install Rust from https://rustup.rs and run this script again.
            pause
            exit /b 1
        )
        winget install -e --id Rustlang.Rustup
        if exist "%USERPROFILE%\.cargo\bin\cargo.exe" (
            set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
        ) else (
            echo [!] Rust installation finished. Please close and re-run run.bat so PATH refreshes.
            pause
            exit /b 0
        )
    )
)

echo [*] Building PolyGauge (release mode)...
cargo build --release
if errorlevel 1 (
    echo.
    echo [X] Build failed. See compiler output above.
    pause
    exit /b 1
)

echo.
echo [*] Detecting installed languages...
".\target\release\polygauge.exe" langs

echo.
echo [*] Opening http://127.0.0.1:8787 and starting PolyGauge Studio...
start "" http://127.0.0.1:8787
".\target\release\polygauge.exe" serve --port 8787
pause
