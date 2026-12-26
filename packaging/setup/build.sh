#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
out=dist/windows-x64
msi="$out/VelaDock-x64.msi"
tool=${CROSS:-x86_64-w64-mingw32-}
tmp=$(mktemp -d)
trap 'rm -f "$tmp/assets.rc" "$tmp/assets.o" "$tmp/props"; rmdir "$tmp"' EXIT
msiinfo export "$msi" Property | tr -d '\r' >"$tmp/props"
code=$(awk -F '\t' '$1=="ProductCode"{print $2}' "$tmp/props")
version=$(awk -F '\t' '$1=="ProductVersion"{print $2}' "$tmp/props")
test -n "$code" && test -n "$version"
cat >"$tmp/assets.rc" <<RC
1 ICON "$PWD/packaging/VelaDock.ico"
1 24 "$PWD/packaging/VelaDock.manifest"
2 RCDATA "$PWD/$msi"
1 VERSIONINFO
FILEVERSION $(echo "$version"|tr . ,),0
PRODUCTVERSION $(echo "$version"|tr . ,),0
FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904b0"
  BEGIN
   VALUE "FileDescription", "VelaDock Setup"
   VALUE "ProductName", "VelaDock"
   VALUE "FileVersion", "$version"
   VALUE "ProductVersion", "$version"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x0409, 1200
 END
END
RC
"${tool}windres" -i "$tmp/assets.rc" -O coff -o "$tmp/assets.o"
"${tool}g++" -std=c++17 -Oz -ffunction-sections -fdata-sections -Wl,--gc-sections -municode -mwindows -static -s -Wall -Wextra -Werror \
 '-DPRODUCT_CODE=L"'"$code"'"' '-DVERSION_TEXT=L"'"$version"'"' \
 packaging/setup/main.cpp "$tmp/assets.o" -o "$out/VelaDock-Setup.exe" \
 -lgdiplus -lmsi -lole32 -lshell32 -lgdi32 -lcomctl32 -ldwmapi -luuid
