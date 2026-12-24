"""Serve a local-only media test. Never serve arbitrary files or receive video."""
import base64
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

video = Path(__file__).resolve().parents[1] / "target/laterstep-test-av.webm"
if not video.exists():
    raise SystemExit("先に bash scripts/video-check.sh を実行してください。")

page = """<!doctype html>
<html lang="ja"><meta charset="utf-8"><title>LaterStep 動作確認</title>
<meta name="viewport" content="width=device-width">
<style>
body{max-width:54rem;margin:auto;padding:1rem;font:1rem/1.6 sans-serif;color-scheme:light dark}
video{width:46%;vertical-align:top;background:#202830}button,input{font:inherit;padding:.4em}
</style>
<h1>LaterStep 動作確認</h1>
<h2>日本語入力と再変換</h2>
<p>ひらがなモードで「にほんご」を変換・確定し、「日本語」を選択してください。まず変換キーだけを押してください。Firefoxで候補が出ない場合は、ひらがなモードで選択し直し、Ctrl＋C を押して離してから5秒以内に変換キーを押してください（クリップボードが上書きされます）。</p>
<input lang="ja" autocomplete="off" aria-label="変換テスト">
<h2>画面共有</h2>
<p>映像はこのページにだけ表示します。画面全体が対象です。個人情報を閉じてから試してください。</p>
<button id="start">共有を要求</button> <button id="stop" disabled>停止</button>
<output id="status">待機中</output>
<p><video id="preview" autoplay muted playsinline></video></p>
<h2>動画再生</h2>
<video controls loop src="data:video/webm;base64,VIDEO"></video>
<script>
const start=document.querySelector('#start'), stop=document.querySelector('#stop');
const preview=document.querySelector('#preview'), state=document.querySelector('#status');
function end(){
  preview.srcObject?.getTracks().forEach(t=>t.stop());
  preview.srcObject=null; start.disabled=false; stop.disabled=true; state.value='停止';
}
stop.onclick=end;
window.addEventListener('pagehide',end);
start.onclick=async()=>{
  start.disabled=true; state.value='許可待ち';
  try {
    const stream=await navigator.mediaDevices.getDisplayMedia({video:true,audio:false});
    stream.getVideoTracks()[0].onended=end;
    preview.srcObject=stream; stop.disabled=false; state.value='共有中';
  } catch(e) {end(); state.value='開始せず '+e.name;}
};
</script></html>""".replace("VIDEO", base64.b64encode(video.read_bytes()).decode("ascii")).encode()


class Check(BaseHTTPRequestHandler):
    # A speculative connection may open without sending a request.
    timeout = 5

    def log_message(self, *args):
        pass

    def do_GET(self):
        if self.path != "/" or self.headers.get("Host") != "127.0.0.1:8765":
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Security-Policy", "default-src 'none'; style-src 'unsafe-inline'; "
                         "script-src 'unsafe-inline'; media-src data: blob:; frame-ancestors 'none'")
        self.send_header("Content-Length", str(len(page)))
        self.end_headers()
        self.wfile.write(page)


if __name__ == "__main__":
    with ThreadingHTTPServer(("127.0.0.1", 8765), Check) as server:
        print("http://127.0.0.1:8765/  Ctrl+C で終了", flush=True)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass
