@echo off
REM Lanzador Windows para portwarden (corre dentro de WSL/Ubuntu).
REM Doble clic o ejecuta desde CMD/PowerShell.
title portwarden
wsl.exe -e bash -lic "sudo /home/pyr/code/portwarden/target/release/portwarden"
echo.
echo (portwarden cerrado) Pulsa una tecla para salir...
pause >nul
