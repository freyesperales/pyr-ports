@echo off
REM Lanzador Windows para pyr-ports (corre dentro de WSL/Ubuntu).
REM Doble clic o ejecuta desde CMD/PowerShell.
title pyr-ports
wsl.exe -e bash -lic "sudo /home/pyr/code/pyr-ports/target/release/pyr-ports"
echo.
echo (pyr-ports cerrado) Pulsa una tecla para salir...
pause >nul
