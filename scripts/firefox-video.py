"""Run a disposable local Firefox Snap video and count only decoder events."""
import argparse
from pathlib import Path
import os
import shutil
import subprocess
import tempfile


def classify(line):
    # Neither raw Firefox logs nor Wayland protocol messages are saved.
    if b"Decoder init finished for video" in line:
        for name in ("ffvpx", "ffmpeg", "libvpx"):
            if name.encode() in line.lower():
                yield name
        if b'hw: "true"' in line or b'hw: "1"' in line:
            yield "hardware"
        elif b'hw: "false"' in line or b'hw: "0"' in line:
            yield "software"
    if b"LinuxWakeLock" in line and b"DBusInhibitSucceeded" in line:
        yield "dbus_inhibit"
    if b"LinuxWakeLock" in line and b"InhibitWaylandIdle()" in line:
        yield "wayland_attempt"
    if b"wl_registry" in line and b".global(" in line and b'"zwp_linux_dmabuf_v1"' in line:
        yield "dmabuf_global"
    if b"zwp_linux_dmabuf_v1" in line and b".create_params(" in line:
        yield "dmabuf_params"
    if b"VA-API FFmpeg init successful" in line:
        yield "vaapi_init"
    if b"VA-API frame pts=" in line or b"VAAPI frame output" in line:
        yield "vaapi_frames"
    if b"Got one frame output with pts=" in line and b"V4L2" not in line:
        yield "other_frames"
    if b"zwp_idle_inhibit_manager_v1" in line and b".create_inhibitor(" in line:
        yield "inhibit"
    if b"zwp_idle_inhibitor_v1" in line and b".destroy(" in line:
        yield "release"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--wayland", action="store_true", help="use the native Wayland idle inhibitor")
    parser.add_argument("--audio", action="store_true", help="include a silent Opus track")
    parser.add_argument("--decode-test", choices=("gnome", "shm", "dmabuf"),
                        help="short local playback with a separate result for each session")
    args = parser.parse_args()
    if args.decode_test:
        args.audio = True
    target = Path(__file__).resolve().parents[1] / "target"
    video = target / ("laterstep-test-av.webm" if args.audio else "laterstep-test.webm")
    if not video.exists():
        raise SystemExit("先に bash scripts/video-check.sh を実行してください。")
    if not os.getenv("WAYLAND_DISPLAY"):
        raise SystemExit("LaterStep の通常の端末で実行してください。")
    counts = dict(hardware=0, software=0, ffvpx=0, ffmpeg=0, libvpx=0,
                  vaapi_frames=0, other_frames=0, inhibit=0, release=0,
                  wayland_attempt=0, dbus_inhibit=0, dmabuf_global=0, dmabuf_params=0, vaapi_init=0)
    root = Path.home() / "snap/firefox/common"
    with tempfile.TemporaryDirectory(prefix="laterstep-media-", dir=root) as tmp:
        profile = Path(tmp)
        shutil.copyfile(video, profile / "test.webm")
        (profile / "user.js").write_text('user_pref("browser.shell.checkDefaultBrowser", false);\n'
                                        'user_pref("browser.aboutwelcome.enabled", false);\n')
        page = profile / "test.html"
        track = "無音の音声トラックあり" if args.audio else "映像のみ"
        if args.decode_test:
            instructions = "約15秒再生を確認してから、試験窓を閉じてください。"
            playback = "muted autoplay"
        else:
            instructions = (
                "全画面で75秒再生してください。ブラウザー全画面はF11、動画全画面はEscで戻ります。"
                "一時停止し、さらに75秒待ってください。"
            )
            playback = ""
        page.write_text(f"""<!doctype html><meta charset="utf-8"><title>LaterStep 動画試験</title>
<style>body{{color:white;background:#222;font:20px sans-serif}}video{{width:80vw;max-height:75vh}}</style>
<p>VP9 720p（{track}）</p><p>{instructions}</p>
<video controls loop {playback} src="test.webm"></video>""")
        env = dict(os.environ, MOZ_LOG="MediaFormatReader:5,PlatformDecoderModule:5,FFmpegVideo:5,LinuxWakeLock:5", WAYLAND_DEBUG="client")
        env.pop("MOZ_LOG_FILE", None)
        if args.decode_test:
            env["MOZ_ENABLE_WAYLAND"] = "1"
        if args.wayland:
            env["MOZ_WAKE_LOCK_TYPE"] = "WaylandIdleInhibit"
        print("Firefox の試験窓を閉じると集計結果を表示します。", flush=True)
        with subprocess.Popen(["/snap/bin/firefox", "--no-remote", "--new-instance", "--profile",
                               tmp, page.as_uri()], env=env, stdout=subprocess.DEVNULL,
                              stderr=subprocess.PIPE) as proc:
            for line in proc.stderr:
                for key in classify(line):
                    counts[key] += 1
            result = proc.wait()
    report = " ".join(f"{k}={v}" for k, v in counts.items()) + f" exit={result}"
    print(report)
    filename = "firefox-video-wayland.txt" if args.wayland else "firefox-video-counts.txt"
    if args.audio:
        filename = "firefox-video-audio-wayland.txt" if args.wayland else "firefox-video-audio.txt"
    if args.decode_test:
        filename = f"firefox-decode-{args.decode_test}.txt"
    (target / filename).write_text(report + "\n")
    return result


if __name__ == "__main__":
    raise SystemExit(main())
