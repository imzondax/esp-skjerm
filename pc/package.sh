#!/bin/sh
# Builds the firmware and the program, and makes dist/esp-skjerm-windows.zip. Run in Git Bash.
set -e
cd "$(dirname "$0")"

(cd ../esp-view && python -m platformio run -s)
mkdir -p firmware
cp ../esp-view/.pio/build/esp-view/bootloader.bin ../esp-view/.pio/build/esp-view/partitions.bin \
   ../esp-view/.pio/build/esp-view/firmware.bin \
   ~/.platformio/packages/framework-arduinoespressif32/tools/partitions/boot_app0.bin firmware/

# crt-static: runs without the Visual C++ runtime. Remap: no user name in the exe.
home=$(cygpath -w ~)
export RUSTFLAGS="-C target-feature=+crt-static --remap-path-prefix=$home=~"
cargo build --release --target-dir target/dist

# Built outside dist/, because someone may run the program (and keep their own pages) in dist/esp-skjerm.
out=target/package/esp-skjerm
rm -rf target/package
mkdir -p "$out" dist
cp target/dist/release/esp-skjerm.exe LES-MEG.txt README.txt PLUGINS.md "$out/"
cp ../esp-view/LICENSE-NiceMCU.txt "$out/"
cp -r plugins "$out/"
rm -rf "$out/plugins/50-apper" "$out/plugins/60-plex" # addresses and a key on the owner's own network
rm -f "$out"/plugins/50-sports/*.png # logos that are not ours to share

user=$(basename ~)
if grep -raiq "[/\\\\]$user[/\\\\]" "$out"; then
  echo "FEIL: brukernavnet ditt ligger i pakken" >&2
  exit 1
fi
(cd target/package && python -m zipfile -c ../../dist/esp-skjerm-windows.zip esp-skjerm)
ls -l dist/esp-skjerm-windows.zip
