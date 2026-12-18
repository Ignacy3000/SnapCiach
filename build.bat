@echo off
echo Budowanie SnapCiach...
cargo build --release
if errorlevel 1 (
  echo.
  echo Blad budowania. Czy Rust jest zainstalowany? https://rustup.rs
  pause
  exit /b 1
)
echo.
echo Gotowe: target\release\snapciach.exe
start "" "target\release"
pause
