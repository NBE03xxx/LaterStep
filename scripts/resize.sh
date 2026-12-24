#!/bin/bash
set -euo pipefail
mkdir -p target/probes
if pkg-config --exists Qt6Widgets; then
    g++ -std=c++17 -fPIC tests/resize.cpp $(pkg-config --cflags --libs Qt6Widgets) -o target/probes/resize
else
    q=target/probes/usr/include/x86_64-linux-gnu/qt6
    g++ -std=c++17 -fPIC -I"$q" -I"$q/QtWidgets" -I"$q/QtCore" -I"$q/QtGui" tests/resize.cpp \
        -l:libQt6Widgets.so.6 -l:libQt6Gui.so.6 -l:libQt6Core.so.6 -o target/probes/resize
fi
LATERSTEP_START_MAXIMIZED=1 LATERSTEP_STATE_TEST=1 bash scripts/title-drag.sh qt-request
LATERSTEP_LEFT_BUTTONS=1 LATERSTEP_START_MAXIMIZED=1 LATERSTEP_STATE_TEST=1 bash scripts/title-drag.sh qt-request
export LATERSTEP_RESIZE_TEST=1
for app in editor terminal qt; do
    bash scripts/title-drag.sh "$app"
done
for toolkit in gtk qt; do
    LATERSTEP_CLIENT_RESIZE=$toolkit bash scripts/title-drag.sh "$toolkit-request"
done
