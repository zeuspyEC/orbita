@echo off
rem El cerebro de Orbita, con doble clic: como va hoy, que aprendio y que le falta. No envia nada a nadie.
rem Trabaja solo todo el dia y estudia de madrugada: esto es para mirarlo, o para pedirle que estudie ahora.
setlocal EnableExtensions
chcp 65001 >nul
title Órbita: el cerebro
set "RAIZ=%LOCALAPPDATA%\Orbita"
if defined ORBITA_DATOS set "RAIZ=%ORBITA_DATOS%"
set "PROGRAMA=%RAIZ%\bin\orbita-servidor.exe"
if not exist "%PROGRAMA%" goto falta
if not exist "%RAIZ%\base.clave" goto falta
set /p CLAVE=<"%RAIZ%\base.clave"
set "PUERTO=55440"
if defined ORBITA_PG_PUERTO set "PUERTO=%ORBITA_PG_PUERTO%"
set "ORBITA_BASE=postgres://orbita:%CLAVE%@127.0.0.1:%PUERTO%/postgres"
set "ORBITA_ARCHIVOS=%RAIZ%\archivos"
set "CLAVE="
set "EMPRESA=%~1"
if not defined EMPRESA set "EMPRESA=1"

:inicio
cls
"%PROGRAMA%" cerebro %EMPRESA%
if errorlevel 1 echo. & echo No pude leerlo. Revisa que Órbita esté encendida (el icono junto al reloj).
echo.
echo   A  Estudiar ahora los chats (uno o dos minutos; no molesta a lo demás)
echo   V  Ver en vivo lo que va haciendo
echo   R  Volver a leer
echo   S  Salir
echo.
choice /c AVRS /n /m "Elige una letra: "
if errorlevel 4 exit /b 0
if errorlevel 3 goto inicio
if errorlevel 2 goto vivo
echo Estudiando...
start "" /b /wait /low "%PROGRAMA%" entrenar-red %EMPRESA%
echo.
pause
goto inicio

:vivo
echo Para dejar de mirar, cierra esta ventana. Órbita sigue trabajando.
"%PROGRAMA%" vigilar %EMPRESA%
goto inicio

:falta
echo No encuentro Órbita instalada en esta PC (%RAIZ%).
pause
exit /b 1
