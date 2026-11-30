@echo off
setlocal
pushd "%~dp0.." || exit /b 1
cargo run --locked -p me-editor -- %*
set "editor_exit=%errorlevel%"
popd
exit /b %editor_exit%
