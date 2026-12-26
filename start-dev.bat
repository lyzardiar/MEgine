@echo off
setlocal DisableDelayedExpansion
pushd "%~dp0" || exit /b 1
rem Share the workspace dev profile and its source line tables with cargo run.
rem Only the native editor is needed. Do not start an older binary after a failed build.
if not defined CARGO_BUILD_JOBS set "CARGO_BUILD_JOBS=3"
cargo build --locked --target-dir target -p me-editor
set "build_exit=%errorlevel%"
popd
if not "%build_exit%"=="0" exit /b %build_exit%
"%~dp0start-fast.bat" %*
