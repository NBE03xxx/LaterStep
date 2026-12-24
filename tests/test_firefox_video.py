"""Diagnostic parsing tests without a display, user profile or live Firefox."""
from pathlib import Path
import runpy
import unittest

classify = runpy.run_path(str(Path(__file__).resolve().parents[1] /
                              "scripts/firefox-video.py"))["classify"]


class FirefoxVideo(unittest.TestCase):
    def test_initialization_is_not_a_decoded_frame(self):
        self.assertEqual(list(classify(b'FFVPX: VA-API FFmpeg init successful')), ["vaapi_init"])
        self.assertEqual(list(classify(b'FFMPEG: VA-API frame pts=0 dts=0')), ["vaapi_frames"])
        self.assertEqual(list(classify(b'FFVPX: Got one frame output with pts=10')), ["other_frames"])

    def test_dmabuf_advertisement_and_buffer_creation(self):
        self.assertEqual(list(classify(
            b'wl_registry#4.global(18, "zwp_linux_dmabuf_v1", 5)')), ["dmabuf_global"])
        self.assertEqual(list(classify(
            b'-> zwp_linux_dmabuf_v1#20.create_params(new id)')), ["dmabuf_params"])

    def test_video_decoder(self):
        self.assertEqual(list(classify(
            b'Decoder init finished for video codec: "vp9", description: "ffvpx video decoder", '
            b'process: "RDD", hw: "false", needs conversion: "0"')), ["ffvpx", "software"])
        self.assertEqual(list(classify(
            b'Decoder init finished for video description: "ffmpeg video decoder", hw: "1"')),
            ["ffmpeg", "hardware"])
        self.assertEqual(list(classify(b'Decoder init finished for audio hw: "1"')), [])

    def test_extended_decoder_description(self):
        self.assertEqual(list(classify(
            b'Decoder init finished for video description: "FFVPX VP9 decoder", hw: "0"')),
            ["ffvpx", "software"])

    def test_inhibitor_request_and_release(self):
        self.assertEqual(list(classify(b'-> zwp_idle_inhibit_manager_v1#12.create_inhibitor(')),
                         ["inhibit"])
        self.assertEqual(list(classify(b'-> zwp_idle_inhibitor_v1@13.destroy()')), ["release"])
        self.assertEqual(list(classify(b'-> zwp_idle_inhibit_manager_v1#12.destroy()')), [])
        self.assertEqual(list(classify(b'LinuxWakeLock InhibitWaylandIdle()')), ["wayland_attempt"])
        self.assertEqual(list(classify(b'LinuxWakeLock DBusInhibitSucceeded()')), ["dbus_inhibit"])
        self.assertEqual(list(classify(b'LinuxWakeLock DBusInhibitFailed()')), [])


if __name__ == "__main__":
    unittest.main()
