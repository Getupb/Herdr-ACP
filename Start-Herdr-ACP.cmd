@echo off
setlocal
set "BASE=%~dp0"
set "XDG_CONFIG_HOME=%BASE%.local-herdr-config"
rem Use the installed ACP profile even when the patched Herdr binary was built in debug mode.
set "HERDR_ACP_USE_STABLE_PROFILE=1"
set "HERDR=%BASE%target\release\herdr.exe"
if not exist "%HERDR%" set "HERDR=%BASE%target\debug\herdr.exe"
set "HERDR_UI_LOCALE_FILE=%BASE%.local-herdr-config\terminal-settings.json"
if defined HERDR_ACP_TERMINAL_SETTINGS set "HERDR_UI_LOCALE_FILE=%HERDR_ACP_TERMINAL_SETTINGS%"
set "HERDR_ACP_SETTINGS_HELPER=%BASE%extensions\acp-team\native-settings.mjs"
set "HERDR_ACP_NATIVE_TABS=1"
if not exist "%HERDR%" set "HERDR=%BASE%.local-runtime-v0.9.5\herdr-acp.exe"
if /I "%~1"=="console" (
 if not defined ACP_TEAM_CWD set "ACP_TEAM_CWD=%BASE%."
 node "%BASE%extensions\acp-team\cli.mjs"
 exit /b
)
if not exist "%HERDR%" (
 echo Build this checkout first with just build. See extensions\acp-team\README.zh-CN.md.
 exit /b 1
)
if /I "%~1"=="tui" (
 set "HERDR_ACP_NATIVE_TABS="
 "%HERDR%" --session acp-team-lab
 exit /b
)
if /I "%~1"=="team" (
 node "%BASE%extensions\acp-team\start-terminal.mjs" "%HERDR%" acp-team-lab --pane
 exit /b
)
if /I "%~1"=="pane" (
 node "%BASE%extensions\acp-team\start-terminal.mjs" "%HERDR%" acp-team-lab --pane
 exit /b
)
node "%BASE%extensions\acp-team\start-terminal.mjs" "%HERDR%" acp-team-lab
