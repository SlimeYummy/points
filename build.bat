@echo off

if "%1"=="--u3d" (
    cd "%~dp0\critical-point\core"
    cargo build --features "csharp,wasm"

    cd "%~dp0\critical-point\c-apis"
    cargo build %2
    cd ..\..
    xcopy .\critical-point\target\debug\critical_point_c_apis.dll .\critical-point-cs\tests\bin\Debug\net8.0\ /Y
    xcopy .\critical-point\target\debug\critical_point_c_apis.dll ..\G1\ /Y
    xcopy .\critical-point-cs\bridge\*.cs ..\G1\Assets\Scripts\CriticalPoint\ /Y

) else if "%1"=="--debug" (
    cd "%~dp0\critical-point"
    cargo build
    cd ..
    xcopy .\critical-point\target\debug\critical_point_c_apis.dll .\critical-point-cs\tests\bin\Debug\net8.0\ /Y

) else if "%1"=="--release" (
    cd "%~dp0\critical-point"
    cargo build --release
    cd ..
    xcopy .\critical-point\target\release\critical_point_c_apis.dll .\critical-point-cs\tests\bin\Release\net8.0\ /Y

) else (
    echo Usage:
    echo   build.bat --debug
    echo   build.bat --release
    echo   build.bat --gd --release
    echo   build.bat --u3d --release
)
