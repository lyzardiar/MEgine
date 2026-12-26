@echo off
chcp 65001 >nul
cd /d "%~dp0"
dotnet build ExileDesk.csproj -c Release --nologo
if errorlevel 1 (
    echo Build failed. Check .NET 8 SDK and NuGet connectivity.
    pause
    exit /b 1
)
start "" "bin\Release\net8.0-windows10.0.19041.0\ExileDesk.exe"
