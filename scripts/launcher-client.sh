#!/bin/bash
# Use a disposable Electron fixture without loading the installed app or its profile.
set -euo pipefail
cd "$(dirname "$0")/.."
case ${1:-x11} in x11|wayland) ;; *) exit 2 ;; esac
work=$(mktemp -d)
trap 'sleep 0.4; rm -rf -- "$work"' EXIT
export HOME=$work XDG_RUNTIME_DIR=$work/run XDG_CONFIG_HOME=$work/config XDG_CACHE_HOME=$work/cache
export XDG_DATA_HOME=$work/data XDG_STATE_HOME=$work/state XAUTHORITY=$work/auth
unset WAYLAND_DISPLAY WAYLAND_SOCKET LATERSTEP_SESSION IBUS_ADDRESS IBUS_ADDRESS_FILE
mkdir -m700 "$work/run"
mkdir -p "$work/bin/resources/app" "$work/config/laterstep" "$work/data/applications"
runtime=${ELECTRON_RUNTIME:-/usr/share/code/code}
cp --reflink=auto "$runtime" "$work/bin/electron"
for f in "$(dirname "$runtime")"/*; do
    [[ ${f##*/} == resources ]] || ln -s "$f" "$work/bin/"
done
printf '{"name":"launcher-client","version":"1.0.0","main":"main.js"}' >"$work/bin/resources/app/package.json"
cat >"$work/bin/resources/app/main.js" <<'JS'
const {app,BrowserWindow}=require('electron');
const fs=require('fs');
const marker=name=>require('path').join(process.env.HOME,name);
let win;
app.whenReady().then(async()=>{
    win=new BrowserWindow({width:720,height:480,minWidth:400,minHeight:320,frame:false});
    await win.loadURL('data:text/html,'+encodeURIComponent(`<body style="margin:0"><div style="height:44px;-webkit-app-region:drag"></div><button style="-webkit-app-region:no-drag;position:absolute;right:8px;top:8px;width:60px;height:28px" onclick="document.title='maximize'">+</button><button style="-webkit-app-region:no-drag;position:absolute;right:76px;top:8px;width:60px;height:28px" onclick="document.title='minimize'">-</button><textarea autofocus></textarea>
    <script>
    let count=0;
    document.querySelector("textarea").onkeydown=e=>{
        if(e.key==="Enter" && !e.shiftKey && !e.metaKey && !e.ctrlKey && !e.altKey && !e.isComposing) document.title="ok"+(++count);
    };
    </script>`));
    win.on('page-title-updated',(_,s)=>{if(s==="minimize")win.minimize();if(s==="maximize")win.maximize();if(/^ok[0-9]+$/.test(s)) fs.writeFileSync(marker(s),'');});
    fs.writeFileSync(marker('ready'),'');
    setInterval(()=>{
        for(const action of ['unmaximize']){
            if(fs.existsSync(marker(action))){fs.unlinkSync(marker(action));win[action]();}
        }
    },50);
});
JS
printf '[Desktop Entry]\nType=Application\nName=Launcher Client\nExec="%s/bin/electron" --ozone-platform=%s --disable-gpu\n' "$work" "${1:-x11}" >"$work/data/applications/ls-client.desktop"
printf '[Input]\nMethod=mozc\n' >"$work/config/laterstep/appearance.ini"
if [[ -n ${LATERSTEP_BRAVE_FIRST:-} ]]; then
    case $LATERSTEP_BRAVE_FIRST in x11|wayland) ;; *) exit 2 ;; esac
    command -v brave-browser >/dev/null
    cat >"$work/data/applications/ls-browser.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Test Brave
Exec=brave-browser --user-data-dir="$work/brave" --password-store=basic --no-first-run --disable-sync --disable-background-networking --disable-component-update --disable-gpu --ozone-platform=$LATERSTEP_BRAVE_FIRST about:blank
EOF
fi
export LATERSTEP_CLIENT_BACKEND=${1:-x11} XKB_DEFAULT_LAYOUT=jp XDG_CURRENT_DESKTOP=LaterStep LATERSTEP_SMOKE=1 LATERSTEP_LAUNCHER_TEST=client GSK_RENDERER=cairo
xvfb-run -a -s '-screen 0 1600x1000x24' dbus-run-session -- timeout -k 2 30 "${LATERSTEP_TEST_BINARY:-target/laterstep-smoke}"
