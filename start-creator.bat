@echo off
setlocal DisableDelayedExpansion
node "%~dp0tools\creator-link\launch-project.cjs" %*
exit /b %errorlevel%
