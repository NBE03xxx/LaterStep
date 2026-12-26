#!/bin/bash
# Ubuntu amd64. All modesetting and connector changes happen in a diskless VM.
set -euo pipefail
backend=${1:-vkms}
[[ $backend == vkms || $backend == virgl ]] || { echo "usage: $0 [vkms|virgl]" >&2; exit 1; }
machine=${LATERSTEP_VM_MACHINE:-q35}
[[ $machine == q35 || $machine == pc ]] || exit 2
cycles=${LATERSTEP_VM_SLEEP_CYCLES:-1}
[[ $cycles =~ ^[1-3]$ ]] || exit 2
if [[ $cycles != 1 && ( $backend != vkms || ${LATERSTEP_VM_SESSION:-0} != 1 ) ]]; then
    echo 'Repeated S3 currently requires the diskless VKMS session test.'
    exit 2
fi
deps=$PWD/target/kms-deps
kernel=${KERNEL:-$deps/boot/vmlinuz-$(uname -r)}
[[ -r $kernel ]] || { echo "Set KERNEL to a readable image matching $(uname -r)" >&2; exit 1; }
if [[ -d $deps/usr/lib/x86_64-linux-gnu/pkgconfig ]]; then
    export LIBRARY_PATH="$deps/usr/lib/x86_64-linux-gnu"
    export LD_LIBRARY_PATH="$LIBRARY_PATH"
    export PKG_CONFIG_PATH="$LIBRARY_PATH/pkgconfig"
fi
features=kms
if [[ ${LATERSTEP_VM_IDLE:-0} == 1 || ${LATERSTEP_VM_DISPLAY:-0} == 1 ]]; then features=kms,smoke-test; fi
cargo build --locked --features "$features"
work=$(mktemp -d "$PWD/target/kms-vm.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
root=$work/root
mkdir -p "$root"/{dev,run,tmp,proc,sys,bin,etc,lib,usr/share/fonts,usr/lib/udev/rules.d}
if [[ ${LATERSTEP_VM_BACKGROUND:-0} == 1 ]]; then
    mkdir -p "$root/root/.config/laterstep"
    printf '[Background]\nDefault=diagonal|213653|82bbc2|\n' >"$root/root/.config/laterstep/appearance.ini"
fi
protocols=${PROTOCOLS:-/usr/share/wayland-protocols}
if [[ ! -e $protocols/staging/fractional-scale/fractional-scale-v1.xml ]]; then
    paths=("${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/wayland-protocols-0.32.*/protocols)
    protocols=${paths[0]}
fi
for xml in "$protocols"/{stable/xdg-shell/xdg-shell,staging/fractional-scale/fractional-scale-v1,unstable/idle-inhibit/idle-inhibit-unstable-v1}.xml; do
    name=$(basename "$xml" .xml)
    wayland-scanner client-header "$xml" "$work/$name.h"
    wayland-scanner private-code "$xml" "$work/$name.c"
done
cc tests/kms_touchpad.c -o "$root/bin/touchpad-test"
cc tests/kms_pointer.c -o "$root/bin/pointer-test"
cc -I"$work" tests/kms_probe.c "$work"/*.c -lwayland-client -o "$root/bin/probe"
strip -o "$root/bin/laterstep" target/debug/laterstep
cp -L /usr/bin/{busybox,udevadm} "$root/bin/"
seatd=$deps/usr/sbin/seatd
[[ -x $seatd ]] || seatd=/usr/sbin/seatd
cp -L "$seatd" "$root/bin/"
ln -s udevadm "$root/bin/systemd-udevd"
ln -s busybox "$root/bin/sh"
ldd "$root"/bin/{laterstep,probe,seatd,udevadm} 2>/dev/null |
    awk '/=> \// {print $3}' | sort -u | xargs -r cp -L -t "$root/lib"
cp --parents -L /lib64/ld-linux-x86-64.so.2 "$root"
cp /usr/lib/udev/rules.d/{60-input-id,60-drm,71-seat}.rules "$root/usr/lib/udev/rules.d/"
cp -rL /usr/share/X11/xkb "$root/usr/share/xkb-files"
# Test theme loading on virgl and the built-in fallback on the minimal vkms image.
icons=(/usr/share/icons/Yaru/cursors/{left_ptr,n-resize,ne-resize,e-resize,se-resize,s-resize,sw-resize,w-resize,nw-resize,move})
expected=0
if [[ $backend == virgl ]]; then
    for icon in "${icons[@]}"; do
        if [[ -f $icon ]]; then
            mkdir -p "$root/usr/share/icons/Yaru/cursors"
            cp -L "$icon" "$root/usr/share/icons/Yaru/cursors/"
            expected=$((expected+1))
        fi
    done
fi
cp -r /usr/share/libinput "$root/usr/share/"
cp /usr/share/fonts/truetype/dejavu/DejaVuSans*.ttf "$root/usr/share/fonts/"
echo '<fontconfig><dir>/usr/share/fonts</dir><cachedir>/tmp</cachedir></fontconfig>' > "$root/etc/fonts.conf"
echo 'root:x:0:0:root:/root:/bin/sh' > "$root/etc/passwd"
echo 'root:x:0:' > "$root/etc/group"
memory=1024
if [[ $backend == virgl ]]; then
    memory=4096
    video=(-display "egl-headless,rendernode=${LATERSTEP_RENDER_NODE:-/dev/dri/renderD128}" -device virtio-gpu-gl-pci)
    for module in virtio_dma_buf virtio_gpu; do
        zstd -dq "$(modinfo -n "$module")" -o "$root/$module.ko"
    done
    lib=/usr/lib/x86_64-linux-gnu
    mkdir -p "$root/$lib/dri" "$root/usr/share/glvnd/egl_vendor.d"
    mkdir -p "$root/$lib/gbm"
    cp -L "$lib"/gbm/dri_gbm.so "$root/$lib/gbm/"
    cp /usr/share/glvnd/egl_vendor.d/*mesa* "$root/usr/share/glvnd/egl_vendor.d/"
    cp -L "$lib"/dri/virtio_gpu_dri.so "$root/$lib/dri/"
    files=("$lib"/lib{EGL,EGL_mesa,GLESv2}.so.* "$lib"/libgallium-*.so)
    cp -L "${files[@]}" "$root/lib/"
    ldd "$lib"/gbm/dri_gbm.so "${files[@]}" "$lib/dri/virtio_gpu_dri.so" | awk '/=> \//{print $3}' | sort -u | xargs -r cp -L -t "$root/lib"
else
    video=(-display none)
    zstd -dq "$(modinfo -n vkms)" -o "$root/vkms.ko"
fi
if [[ ${LATERSTEP_VM_SESSION:-0} == 1 || ${LATERSTEP_VM_IDLE:-0} == 1 ]]; then
    lib=/usr/lib/x86_64-linux-gnu
    gst=$lib/gstreamer-1.0
    xml="$protocols/staging/ext-session-lock/ext-session-lock-v1.xml"
    wayland-scanner client-header "$xml" "$work/ext-session-lock-v1.h"
    wayland-scanner private-code "$xml" "$work/ext-session-lock-v1.c"
    mkdir -p "$root/usr/bin"
    cc -I"$work" tests/lock_probe.c "$work/ext-session-lock-v1.c" -lwayland-client -o "$root/usr/bin/swaylock"
    if [[ $backend == vkms ]]; then
        cc -I/usr/include/libdrm tests/vkms_frame.c -ldrm -o "$root/bin/check-frame"
    fi
    cp /usr/bin/{pipewire,pw-link,gst-launch-1.0} "$root/bin/"
    cp -r /usr/share/pipewire "$root/usr/share/"
    mkdir -p "$root/$lib" "$root/$gst"
    cp -rL "$lib"/{spa-0.2,pipewire-0.3} "$root/$lib/"
    cp -L "$gst"/libgst{coreelements,rawparse,pipewire}.so "$root/$gst/"
    ldd "$root"/bin/{pipewire,pw-link,gst-launch-1.0} "$root/$gst/"*.so "$lib"/pipewire-0.3/*.so "$lib"/spa-0.2/{support,videoconvert,audioconvert}/*.so |
        awk '/=> \// {print $3}' |sort -u |xargs -r cp -L -t "$root/lib"
    memory=4096
fi
cat > "$root/init" <<'GUEST'
#!/bin/sh
export PATH=/bin
/bin/busybox --install -s /bin
mount -t devtmpfs dev /dev
mount -t sysfs sys /sys
mount -t proc proc /proc
mount -t configfs config /sys/kernel/config
export XKB_CONFIG_ROOT=/usr/share/xkb-files LATERSTEP_LATENCY=1 LATERSTEP_STATS=1 HOME=/root XDG_RUNTIME_DIR=/run/test FONTCONFIG_FILE=/etc/fonts.conf XDG_VTNR=1 SEATD_VTBOUND=1 LIBSEAT_BACKEND=seatd LATERSTEP_SCALES=Virtual-1=1.25,Virtual-2=1.5
mkdir -p /root /run/test /run/udev
chmod 700 /run/test
systemd-udevd --daemon
if [ -f /virtio_gpu.ko ]; then
    insmod /virtio_dma_buf.ko
    insmod /virtio_gpu.ko
    export LATERSTEP_RENDERER=gpu
else
    insmod /vkms.ko create_default_dev=0
    cd /sys/kernel/config/vkms
    mkdir test
    cd test
    for n in 1 2; do
     mkdir crtcs/c$n planes/p$n encoders/e$n connectors/o$n
     echo 1 >planes/p$n/type
     # Exercise clearing the cursor plane inherited from a login screen.
     mkdir planes/cursor$n
     echo 2 >planes/cursor$n/type
     ln -s "$PWD/crtcs/c$n" planes/cursor$n/possible_crtcs/c$n
     ln -s "$PWD/crtcs/c$n" planes/p$n/possible_crtcs/c$n
     ln -s "$PWD/crtcs/c$n" encoders/e$n/possible_crtcs/c$n
     ln -s "$PWD/encoders/e$n" connectors/o$n/possible_encoders/e$n
    done
    echo 1 >connectors/o1/status; echo 1 >connectors/o2/status
    echo 1 >enabled
fi
udevadm trigger
udevadm settle --timeout=4
ls /dev/dri /sys/class/drm
seatd >/run/seatd.log 2>&1 &
sleep 1
if [ -f /idle-test ]; then
    mkdir -p /root/.config/laterstep
    echo 1,2,3,1,2,3,15 >/root/.config/laterstep/idle.conf
    LATERSTEP_SMOKE=1 LATERSTEP_VM_IDLE=1 timeout 40 laterstep --drm &
    for i in $(seq 1 100); do [ -S /run/test/laterstep-0 ] && break; sleep .1; done
    WAYLAND_DISPLAY=laterstep-0 timeout 12 probe inhibit && echo inhibitor-released
    for i in $(seq 1 100); do [ -f /run/test-lock-ready ] && break; sleep .25; done
    [ -f /run/test-lock-ready ] && echo guest-locked
    sleep 5
    pointer-test && echo guest-wake
    touch /run/test-lock-release
    sleep 2
    poweroff -f
fi
if [ -f /display-test ]; then
    LATERSTEP_SMOKE=1 LATERSTEP_VM_DISPLAY=1 timeout 50 laterstep --drm
    echo exit=$?
    poweroff -f
fi
if [ -x /bin/pipewire ]; then
    export GST_REGISTRY_FORK=no GST_PLUGIN_SYSTEM_PATH=/usr/lib/x86_64-linux-gnu/gstreamer-1.0
    pipewire >/run/pw.log 2>&1 &
    sleep 1
    laterstep --drm --share Virtual-1 &
    pid=$!
    for i in $(seq 1 60); do
        port=$(pw-link -o |grep LaterStep)
        [ -n "$port" ] && break
        sleep .25
    done
    echo "capture-port=$port"
    if [ -n "$port" ]; then
        timeout 12 gst-launch-1.0 -q pipewiresrc autoconnect=false num-buffers=2 ! video/x-raw,format=RGBx ! filesink location=/run/frame &
        receiver=$!
        for i in $(seq 1 30); do
            sink=$(pw-link -i |grep gst-launch)
            [ -n "$sink" ] && break
            sleep .2
        done
        pw-link "$port" "$sink"
        wait "$receiver" && echo && echo "capture-bytes=$(wc -c </run/frame)"
    else
        tail /run/pw.log
    fi
else
    laterstep --drm &
    pid=$!
fi
if [ -f /virtio_gpu.ko ]; then sleep 5; else sleep 1; fi
touchpad-test || echo "touchpad test failed"
pointer-test screenshot
for i in $(seq 1 30); do
    if test -s /root/Pictures/Screenshots/LaterStep-*.png; then echo "guest-screenshot"; break; fi
    sleep .1
done
WAYLAND_DISPLAY=laterstep-0 timeout 5 probe paste &&
    cmp /run/pasted.png /root/Pictures/Screenshots/LaterStep-*.png && echo guest-paste
pointer-test || echo "pointer test failed"
# Switch away while the guest is processing another burst of pointer motion.
pointer-test &
mouse=$!
sleep 1.5
for cycle in 1 2 3; do
    chvt 2 </dev/tty1
    sleep 1
    echo "away=$(cat /sys/class/tty/tty0/active)"
    chvt 1 </dev/tty2
    sleep 1
    echo "back=$(cat /sys/class/tty/tty0/active)"
done
wait "$mouse" || echo "pointer test failed"
if [ -x /bin/pipewire ]; then
    session_sample() {
        pss=$(awk '/^Pss:/ {print $2}' "/proc/$pid/smaps_rollup")
        threads=$(awk '/^Threads:/ {print $2}' "/proc/$pid/status")
        fds=$(ls "/proc/$pid/fd" | wc -l)
        echo "session-sample=$1 pss_kib=$pss fds=$fds threads=$threads"
    }
    if ! pw-link -o |grep LaterStep; then echo "capture-ended"; fi
    session_sample desktop
    WAYLAND_DISPLAY=laterstep-0 /usr/bin/swaylock && echo "lock-global-private"
    kill -USR2 "$pid"
    for i in $(seq 1 50); do [ -f /run/test-lock-ready ] && break; sleep .1; done
    [ -f /run/test-lock-ready ] && echo "guest-locked"
    if [ -x /bin/check-frame ]; then
        sleep 1
        check-frame before 3 && echo verified-before
    fi
    session_sample locked
    echo "sleep-modes=$(cat /sys/power/state)"
    echo deep >/sys/power/mem_sleep && echo mem >/sys/power/state && echo "guest-resumed"
    session_sample resumed
    if [ -x /bin/check-frame ]; then
        check-frame resumed 3 && echo verified-resumed
        echo LOCK_UNPLUG
        echo 2 >connectors/o2/status
        sleep 2
        check-frame single 1 && echo verified-single
        echo LOCK_REPLUG
        echo 1 >connectors/o2/status
        sleep 2
        check-frame replug 3 && echo verified-replug
    fi
    touch /run/test-lock-release
    sleep .5
    if [ -x /bin/check-frame ]; then
        check-frame unlocked 3 && echo verified-unlocked
    fi
    pointer-test && echo "after-resume-input"
    session_sample unlocked
    cycles=$(cat /sleep-cycles)
    for cycle in $(seq 2 "$cycles"); do
        echo "s3-repeat-start=$cycle"
        rm -f /run/test-lock-ready /run/test-lock-release
        kill -USR2 "$pid"
        for i in $(seq 1 50); do [ -f /run/test-lock-ready ] && break; sleep .1; done
        [ -f /run/test-lock-ready ] || { echo "repeat-lock-timeout=$cycle"; poweroff -f; }
        check-frame "repeat-$cycle-before" 3 || { echo "repeat-frame-failed=$cycle"; poweroff -f; }
        echo "s3-repeat-before=$cycle"
        echo deep >/sys/power/mem_sleep && echo mem >/sys/power/state && echo "s3-repeat-resumed=$cycle"
        check-frame "repeat-$cycle-resumed" 3 || { echo "repeat-frame-failed=$cycle"; poweroff -f; }
        touch /run/test-lock-release
        sleep .5
        check-frame "repeat-$cycle-unlocked" 3 && pointer-test && echo "s3-repeat-unlocked=$cycle"
    done
fi
WAYLAND_DISPLAY=laterstep-0 probe &
sleep 3
mount -t debugfs debugfs /sys/kernel/debug
grep -E "active=|fb=|crtc=" /sys/kernel/debug/dri/0/state
if [ -f /vkms.ko ]; then
    echo DISCONNECT
    echo 2 >connectors/o1/status
    sleep 2
    echo ALL_OFF
    echo 2 >connectors/o2/status
    sleep 2
    echo RECONNECT
    echo 1 >connectors/o1/status
    sleep 2
    echo 1 >connectors/o2/status
    sleep 2
fi
kill -TERM $pid
wait $pid
echo exit=$?
cat /run/seatd.log
poweroff -f
GUEST
if [[ ${LATERSTEP_VM_DISPLAY:-0} == 1 ]]; then touch "$root/display-test"; fi
if [[ ${LATERSTEP_VM_IDLE:-0} == 1 ]]; then touch "$root/idle-test"; fi
printf "%s\n" "$cycles" >"$root/sleep-cycles"
chmod +x "$root/init"
(cd "$root"; find . -print0 | cpio --null -o -H newc --quiet) >"$work/initrd"
log=${LATERSTEP_VM_LOG:-$PWD/target/kms-vm.log}
if [[ $backend == virgl ]]; then log=$PWD/target/kms-virgl.log; fi
qmp=()
extra=""
if [[ ${LATERSTEP_VM_SESSION:-0} == 1 ]]; then
    # The guest fbcon can block seatd restoring a stale virtio framebuffer after S3.
    if [[ $backend == virgl ]]; then extra="drm_kms_helper.fbdev_emulation=0"; fi
    qmp=(-qmp "unix:$work/wake,server=on,wait=off")
    python3 tests/vm_wake.py "$work/wake" "$log" >"$work/events" &
    wake=$!
fi
timeout 150 qemu-system-x86_64 "${qmp[@]}" -no-reboot -machine "$machine" -accel tcg -cpu max -smp 2 -m "$memory" \
    -nodefaults -nic none "${video[@]}" -serial stdio -kernel "$kernel" -initrd "$work/initrd" \
    -append "rootfstype=ramfs console=ttyS0 quiet panic=-1 random.trust_cpu=on $extra" | tr -d '\r' | tee "$log"
if [[ ${LATERSTEP_VM_IDLE:-0} == 1 ]]; then
    awk '/^inhibitor-held$/{held=1} /^inhibitor-released$/{released=held}
         /^idle=off /{if (!released) early=1; off=1} END{exit early || !off || !released}' "$log"
    echo "PASS visible idle inhibitor and release"
    grep -qx guest-locked "$log"
    grep -qx 'power-test=suspend' "$log"
    grep -qx guest-wake "$log"
    grep -qx repeat-restored "$log"
    awk '/^power-test=suspend/{s=1} /^idle=on /{if (!s) early=1; ok=1} END{exit early || !ok}' "$log"
    echo "PASS blank, automatic lock, simulated suspend and input wake"
    exit 0
fi
if [[ ${LATERSTEP_VM_DISPLAY:-0} == 1 ]]; then
    grep -qx "PASS display confirmation and persistence" "$log"
    grep -qx "PASS display timeout and rollback" "$log"
    grep -qx "exit=0" "$log"
    exit 0
fi
if [[ ${LATERSTEP_VM_SESSION:-0} == 1 ]]; then
    wake_result=0
    wait "$wake" || wake_result=$?
    cat "$work/events"
    (( wake_result == 0 ))
    grep -qx guest-suspended "$work/events"
    [[ $(grep -xc guest-wakeup "$work/events") == "$cycles" ]]
    [[ $(grep -xc guest-suspended "$work/events") == "$cycles" ]]
    for ((cycle=2; cycle<=cycles; cycle++)); do
        for marker in before resumed unlocked; do
            grep -qx "s3-repeat-$marker=$cycle" "$log"
        done
    done
    dimensions=$(awk '/DRM connected Virtual-1 / {print $4;exit}' "$log")
    [[ $dimensions =~ ^([0-9]+)x([0-9]+)$ ]]
    expected_bytes=$((BASH_REMATCH[1]*BASH_REMATCH[2]*8))
    grep -q "capture-bytes=$expected_bytes" "$log"
    grep -qx 'capture-ended' "$log"
    for stage in desktop locked resumed unlocked; do
        grep -Ex "session-sample=$stage pss_kib=[1-9][0-9]* fds=[1-9][0-9]* threads=[1-9][0-9]*" "$log"
    done
    for marker in lock-global-private guest-locked lock=presented lock=unlocked repeat-restored after-resume-input; do
        grep -qx "$marker" "$log"
    done
    awk '/^s3-repeat-start=/{exit} /^lock=presented$/ { if (state) bad=1; state=1 }
         /^guest-resumed$/ { if (state!=1) bad=1; state=2 }
         /^lock=unlocked$/ { if (state!=2) bad=1; state=3 }
         END { exit bad || state!=3 }' "$log"
    awk '/^guest-resumed/ { resumed=1 } /^input=motion/ && resumed {ok=1} END {exit !ok}' "$log"
    if [[ $backend == vkms ]]; then
        for stage in before resumed single replug unlocked; do
            grep -qx "verified-$stage" "$log"
        done
        grep -qx 'lock-output=1 logical=819x614' "$log"
        grep -qx 'lock-output=2 logical=683x512' "$log"
        awk '/^lock-focus=/ {focus=$0}
             /^LOCK_UNPLUG$/ {if (focus!="lock-focus=2") exit 1}
             /^verified-single$/ {if (focus!="lock-focus=1") exit 1}
             /^scanout=before / {before[$2]=$5}
             /^scanout=(resumed|single|replug) / {if (before[$2]!=$5) exit 1; seen++}
             END {if (seen!=5) exit 1}' "$log"
        echo 'PASS two VKMS lock surfaces before and after S3, unplug, replug and unlock'
    fi
    echo 'PASS PipeWire receive, pause, guest sleep and resume'
fi
grep -q "^cursor theme=Yaru size=24 loaded=$expected/10$" "$log"
for axis in wheel finger stop; do
    grep -q "^scroll=$axis$" "$log"
done
echo 'PASS libinput wheel, two-finger scroll and stop'
grep -q '^guest-screenshot$' "$log"
grep -q '^guest-paste$' "$log"
grep -q '^exit=0$' "$log"
if [[ ${LATERSTEP_VM_BACKGROUND:-0} == 1 ]]; then
    grep -q '^background-ready diagonal$' "$log"
    echo 'PASS gradient background'
fi
if grep -q "^pointer test failed" "$log"; then exit 1; fi
[[ $(grep -c "^flip=Virtual-1 " "$log") -ge 2 ]]
[[ $(grep -c "^input=motion output=Virtual-1 " "$log") -ge 5 ]]
grep -q "^input=button output=Virtual-1 " "$log"
grep -q "^button=open output=Virtual-1 " "$log"
python3 scripts/kms-latency.py "$log"
# Count the three manual switches separately from logind/seatd sleep transitions.
sed '/^guest-locked$/,$d' "$log" >"$work/vt.log"
for event in session=pause away=tty2 session=resume back=tty1; do
    [[ $(grep -cx "$event" "$work/vt.log") -eq 3 ]]
done
if grep -Eq 'Permission denied|DRM restore:|libinput resume failed|hiding hardware cursor:' "$log"; then exit 1; fi
# The synthetic mouse stops while the first VT is inactive.
awk '/^session=pause$/ { paused=1 } /^session=resume$/ { paused=0 }
     /^input=/ && paused { exit 1 }' "$log"
awk '/^session=resume$/ { waiting=1 }
     /^flip=Virtual-1 / && waiting { ++shown; waiting=0 }
     END { exit shown!=3 }' "$work/vt.log"
grep -q '^front_buffer=240x160$' "$log"
if [[ $backend == virgl ]]; then
    grep -q '^GL_RENDERER=virgl' "$log"
    grep -q '^output=Virtual-1 renderer=gpu' "$log"
    grep -q '^[[:space:]]*active=1$' "$log"
    echo 'PASS virtual GPU scanout'
    exit 0
fi
grep -q '^output=Virtual-1 renderer=pixman' "$log"
[[ $(grep -c '^DRM connected Virtual-1 .*scale=1.25$' "$log") == 2 ]]
[[ $(grep -c '^[[:space:]]*active=1$' "$log") == 2 ]]
grep -q '^client scale 150/120$' "$log"
grep -q '^DRM disconnected Virtual-1$' "$log"
grep -q '^global removed ' "$log"
grep -q '^client scale 180/120$' "$log"
grep -q '^DRM waiting for a connected output$' "$log"
connections=2
if [[ ${LATERSTEP_VM_SESSION:-0} == 1 ]]; then connections=3; fi
[[ $(grep -c '^DRM connected Virtual-2 .*scale=1.5$' "$log") == "$connections" ]]
[[ $(grep -c '^client scale 150/120$' "$log") == 2 ]]
echo 'PASS KMS hotplug and client scale'
