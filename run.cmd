@echo off
rem Builds (if needed) and starts The Cursed Sea. Double-click it, or run it
rem from a terminal with an option:
rem
rem   run          optimized build with developer tools (F1 inspector, F2 render path)
rem   run debug    debug build: quicker to compile after changes, slower to run
rem   run ship     shipping build: optimized, no developer tools
rem   run testbed  the engine testbed (a small second project, no TCS code)
rem   run safe     safe mode: software renderer, 30 ticks per second, lowest settings
rem
rem The first build takes a few minutes; later ones only rebuild what changed.
rem Logs and crash logs: %LOCALAPPDATA%\TCS

setlocal
cd /d "%~dp0"

where cargo >nul 2>nul
if errorlevel 1 (
    echo Rust is not installed. Install it from https://rustup.rs and try again.
    pause
    exit /b 1
)

set "ARGS=-p tcs-game --release"
if /i "%~1"=="debug" set "ARGS=-p tcs-game"
if /i "%~1"=="ship" set "ARGS=-p tcs-game --release --no-default-features"
if /i "%~1"=="testbed" set "ARGS=-p testbed --release"
if /i "%~1"=="safe" set "ARGS=-p tcs-game --release -- --safe-mode"

echo Starting: cargo run %ARGS%
cargo run %ARGS%
if errorlevel 1 (
    echo.
    echo The game stopped with an error. Logs are in %LOCALAPPDATA%\TCS\logs
    pause
    exit /b 1
)
