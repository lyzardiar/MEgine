@echo off
setlocal DisableDelayedExpansion
pushd "%~dp0" || exit /b 1
rem Match the native editor's quick Debug profile and keep the Cargo cache between runs.
rem Only the native editor is needed. Do not start an older binary after a failed build.
set "CARGO_PROFILE_DEV_DEBUG=0"
if not defined CARGO_BUILD_JOBS set "CARGO_BUILD_JOBS=3"
cargo build --locked --target-dir target -p me-editor
set "build_exit=%errorlevel%"
popd
if not "%build_exit%"=="0" exit /b %build_exit%
"%~dp0start-fast.bat" %*
