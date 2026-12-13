@echo off
setlocal DisableDelayedExpansion
pushd "%~dp0" || exit /b 1
if not exist "target\debug\me-editor.exe" (
    echo No Debug editor found. Run start-dev.bat to build and launch it.
    popd
    exit /b 1
)
rem Keep the running editor separate from the executable Cargo replaces on rebuild.
rem Robocopy skips the file when size and last-write time already match.
robocopy "target\debug" "target\editor-quick" me-editor.exe /R:0 /W:0 /NP /NJH /NJS /NDL /NFL
if errorlevel 8 (
    echo Could not refresh target\editor-quick\me-editor.exe. Close the previous quick-start instance or check write access and free space.
    popd
    exit /b 1
)
"target\editor-quick\me-editor.exe" %*
set "editor_exit=%errorlevel%"
popd
exit /b %editor_exit%
