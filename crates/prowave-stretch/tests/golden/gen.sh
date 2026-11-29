#!/bin/sh
# Regenerates the golden files with the original C++ stretcher (lib-time-and-pitch in the
# Audacity source, GPL-2.0-or-later), so the Tideway port can be compared with it sample by sample.
# Usage: gen.sh /path/to/audacity-source
#
# It builds the original with ref/harness.cpp (which pulls raw float input through it as
# Audacity does) and ref/settings_stub.cpp (no developer tuning files), writes the inputs with
# make_inputs.py and runs every line of cases.txt.
set -e
SRC="$1"; HERE="$(cd "$(dirname "$0")" && pwd)"; WORK="$(mktemp -d)"
[ -n "$SRC" ] || { echo "usage: $0 /path/to/audacity" >&2; exit 2; }
L="$SRC/libraries/lib-time-and-pitch"
cc -O2 -c "$SRC/lib-src/pffft/pffft.c" -o "$WORK/pffft.o"
c++ -std=c++17 -O2 -DTIME_AND_PITCH_API= -I"$L" -I"$L/StaffPad" -I"$SRC/lib-src/pffft" \
  -I"$SRC/libraries/lib-utility" "$HERE/ref/harness.cpp" "$HERE/ref/settings_stub.cpp" \
  "$L/StaffPadTimeAndPitch.cpp" "$L/StaffPad/TimeAndPitch.cpp" "$L/StaffPad/FourierTransform_pffft.cpp" \
  "$L/FormantShifter.cpp" "$L/DummyFormantShifterLogger.cpp" "$L/FormantShifterLogger.cpp" \
  "$L/AudioContainer.cpp" "$L/TimeAndPitchInterface.cpp" "$WORK/pffft.o" -o "$WORK/original_ref"
python3 "$HERE/make_inputs.py"
grep -v '^#' "$HERE/cases.txt" | while read -r name input ch time pitch formants; do
  [ -n "$name" ] || continue
  frames=$(python3 -c "import os; n=os.path.getsize('$HERE/$input.f32')//4//$ch; print(round(n*$time))")
  "$WORK/original_ref" "$HERE/$input.f32" "$HERE/$name.f32" "$ch" 44100 "$time" "$pitch" "$formants" "$frames"
done
rm -rf "$WORK"
