"""Measure local audio/video decoder scheduling against a shared GStreamer clock."""
import argparse
from pathlib import Path
from statistics import median
import time

import gi

gi.require_version("Gst", "1.0")
from gi.repository import Gst


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("media", type=Path)
    options = parser.parse_args()
    Gst.init(None)
    pipeline = Gst.ElementFactory.make("playbin")
    if pipeline is None:
        raise SystemExit("GStreamer playbin is unavailable")
    pipeline.props.uri = options.media.resolve(strict=True).as_uri()
    observations = {"audio": [], "video": []}

    def handoff(_sink, buffer, pad, stream):
        if buffer.pts == Gst.CLOCK_TIME_NONE:
            return
        event = pad.get_sticky_event(Gst.EventType.SEGMENT, 0)
        clock = pipeline.get_clock()
        if event is None or clock is None:
            return
        pts = event.parse_segment().to_running_time(Gst.Format.TIME, buffer.pts)
        if pts != Gst.CLOCK_TIME_NONE:
            now = clock.get_time() - pipeline.get_base_time()
            observations[stream].append((pts, now - pts))

    for stream in observations:
        sink = Gst.ElementFactory.make("fakesink", f"{stream}-clock-sink")
        sink.props.sync = True
        sink.props.signal_handoffs = True
        sink.connect("handoff", handoff, stream)
        pipeline.set_property(f"{stream}-sink", sink)

    try:
        pipeline.set_state(Gst.State.PLAYING)
        start = time.monotonic()
        message = pipeline.get_bus().timed_pop_filtered(
            20 * Gst.SECOND, Gst.MessageType.EOS | Gst.MessageType.ERROR
        )
        if message is None:
            raise SystemExit("Timed out waiting for local playback")
        if message.type == Gst.MessageType.ERROR:
            raise SystemExit(str(message.parse_error()[0]))
        duration = time.monotonic() - start
    finally:
        pipeline.set_state(Gst.State.NULL)
    offsets = {}
    for stream, data in observations.items():
        if len(data) < 2 or data[-1][0] - data[0][0] < 3 * Gst.SECOND:
            raise SystemExit(f"Insufficient timestamps for {stream}")
        offsets[stream] = median(offset for _, offset in data) / Gst.MSECOND
        print(f"{stream}_buffers={len(data)} median_schedule_offset_ms={offsets[stream]:.3f}")
    print(f"av_median_offset_difference_ms={offsets['video'] - offsets['audio']:.3f} elapsed_s={duration:.3f}")


if __name__ == "__main__":
    main()
