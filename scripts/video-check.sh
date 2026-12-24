#!/bin/bash
# Decode an original local test pattern through a VA-API decoder. No capture.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target
work=$(mktemp -d "$PWD/target/media.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
timeout 30 gst-launch-1.0 -q videotestsrc num-buffers=120 pattern=ball ! \
    video/x-raw,format=I420,width=1280,height=720,framerate=30/1 ! \
    vp9enc deadline=1 threads=4 ! webmmux ! filesink location="$work/test.webm"
timeout 20 gst-launch-1.0 -v filesrc location="$work/test.webm" ! matroskademux ! 'video/x-vp9,alignment=frame,profile=(string)0' ! \
    vavp9dec ! identity silent=false ! fakesink sync=false >"$work/video.log"
[[ $(grep -c 'chain ' "$work/video.log") == 120 ]]
# Same encoded frames plus four seconds of silent audio for Firefox wake locks.
timeout 20 gst-launch-1.0 -q webmmux name=mux ! filesink location="$work/test-av.webm" \
    filesrc location="$work/test.webm" ! matroskademux ! video/x-vp9 ! queue ! mux.video_0 \
    audiotestsrc wave=silence num-buffers=200 samplesperbuffer=960 ! \
    audio/x-raw,rate=48000 ! opusenc ! queue ! mux.audio_0
mv "$work/test-av.webm" target/laterstep-test-av.webm
mv "$work/test.webm" target/laterstep-test.webm
echo 'PASS VA-API VP9 1280x720 120 frames'
