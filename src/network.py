"""On-demand NetworkManager controls. Embedded after settings_i18n.py."""
import sys
import unicodedata
import gi

gi.require_version("Gtk", "4.0")
gi.require_version("NM", "1.0")
from gi.repository import Gio, GLib, GObject, Gtk, NM

Security = getattr(NM, "80211ApSecurityFlags")
Flags = getattr(NM, "80211ApFlags")
State = NM.DeviceState


def display(text):
    return "".join("�" if unicodedata.category(c) in ("Cc", "Cf") else c for c in text)


def ssid(ap):
    return bytes(ap.get_ssid().get_data()) if ap and ap.get_ssid() else b""


def security(ap):
    flags = ap.get_rsn_flags() | ap.get_wpa_flags()
    if flags & Security.KEY_MGMT_SAE:
        return "sae"
    if flags & Security.KEY_MGMT_PSK:
        return "wpa-psk"
    if flags or ap.get_flags() & Flags.PRIVACY:
        return "other"
    return "open"


def choices(device):
    active = device.get_active_access_point()
    groups = {}
    for ap in device.get_access_points():
        if not ssid(ap):
            continue
        key = ssid(ap), security(ap)
        prev = groups.get(key)
        if not prev or ap == active or (prev != active and ap.get_strength() > prev.get_strength()):
            groups[key] = ap
    return sorted(groups.values(), key=lambda a: (a != active, -a.get_strength(), ssid(a)))


def valid_key(kind, value):
    size = len(value.encode())
    if kind == "sae":
        return 1 <= size <= 63
    return 8 <= size <= 63 or (len(value) == 64 and all(c in "0123456789abcdefABCDEF" for c in value))


def new_wifi(ap, password):
    kind = security(ap)
    if kind == "other" or (kind != "open" and not valid_key(kind, password)):
        raise ValueError
    profile = NM.SimpleConnection.new()
    base = NM.SettingConnection.new()
    base.props.id = display(ssid(ap).decode(errors="replace"))
    base.props.type = "802-11-wireless"
    base.add_permission("user", GLib.get_user_name(), None)
    profile.add_setting(base)
    wifi = NM.SettingWireless.new()
    wifi.props.ssid = ap.get_ssid()
    profile.add_setting(wifi)
    if kind != "open":
        sec = NM.SettingWirelessSecurity.new()
        sec.props.key_mgmt = kind
        sec.props.psk = password
        profile.add_setting(sec)
    return profile


def button(text, action):
    widget = Gtk.Button(label=text)
    widget.connect("clicked", lambda _: action())
    return widget


def label(text):
    return Gtk.Label(label=text, wrap=True, xalign=0, max_width_chars=48)


def ap_name(ap):
    return display(ssid(ap).decode(errors="replace")) + f"   {ap.get_strength()}%"


class NetworkWindow(Gtk.ApplicationWindow):
    def __init__(self, app, wifi, client):
        super().__init__(application=app, title=tr("Wi-Fi の接続") if wifi else tr("有線の接続"),
                         default_width=460, default_height=470)
        use_settings_frame(self)
        self.client, self.wifi = client, wifi
        self.read_only = os.getenv("LATERSTEP_NETWORK_READ_ONLY") == "1"
        self.device = self.secret = None
        self.busy = self.asking = False
        self.watches = []
        self.box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10,
                           margin_top=16, margin_bottom=16, margin_start=16, margin_end=16)
        scroll = Gtk.ScrolledWindow(hscrollbar_policy=Gtk.PolicyType.NEVER)
        scroll.set_child(self.box)
        self.set_child(scroll)
        self.scroll = scroll
        self.connect("close-request", self.closing)
        if client:
            for prop in ("devices", "nm-running", "wireless-enabled", "wireless-hardware-enabled"):
                client.connect("notify::" + prop, self.changed)
        self.render()

    def clear_secret(self):
        if self.secret is not None:
            self.secret.set_text("")
            self.secret = None

    def closing(self, *_):
        self.clear_secret()
        return False

    def changed(self, *_):
        if not self.asking and not self.busy:
            self.render()

    def clear(self):
        self.clear_secret()
        while self.box.get_first_child():
            self.box.remove(self.box.get_first_child())

    def devices(self):
        cls = NM.DeviceWifi if self.wifi else NM.DeviceEthernet
        return [d for d in self.client.get_devices() if isinstance(d, cls)]

    def select(self, device):
        if device != self.device:
            self.device = device
            self.render()

    def render(self, notice=""):
        self.asking = False
        self.clear()
        for obj, ident in self.watches:
            GObject.signal_handler_disconnect(obj, ident)
        self.watches.clear()
        add = self.box.append
        c = self.client
        if not c or not c.get_nm_running():
            add(label(tr("NetworkManager を利用できません。")))
            return
        if notice:
            add(label(notice))
        if self.read_only:
            add(label(tr("表示のみ")))
        devices = self.devices()
        if not devices:
            add(label(tr("対象の機器がありません。")))
            return
        if self.device not in devices:
            self.device = devices[0]
        d = self.device
        if len(devices) > 1:
            selector = Gtk.DropDown.new_from_strings([item.get_iface() for item in devices])
            selector.set_selected(devices.index(d))
            selector.connect("notify::selected", lambda w, _: self.select(devices[w.get_selected()]))
            add(selector)
        else:
            add(label(d.get_iface()))
        properties = ["state", "active-connection", "available-connections"]
        properties += ["last-scan", "active-access-point"] if self.wifi else ["carrier"]
        for prop in properties:
            self.watches.append((d, d.connect("notify::" + prop, self.changed)))
        if self.wifi:
            if not c.wireless_hardware_get_enabled():
                add(label(tr("Wi-Fi は機器側で無効です。")))
                return
            enabled = c.wireless_get_enabled()
            text = tr("Wi-Fi をオフにする") if enabled else tr("Wi-Fi をオンにする")
            add(button(text, lambda: self.confirm("radio", text)))
            if not enabled:
                return
        state = d.get_state()
        if state in (State.UNMANAGED, State.UNKNOWN):
            add(label(tr("NetworkManager の管理対象外です。")))
            return
        if not self.wifi and not d.get_carrier():
            add(label(tr("ケーブルが接続されていません。")))
            return
        active = d.get_active_connection()
        if state == State.ACTIVATED and active:
            ap = d.get_active_access_point() if self.wifi else None
            name = ap_name(ap) if ap else display(active.get_id())
            current = label(tr("接続中") + "   " + name)
            add(current)
            if ap:
                def signal_changed(source, _):
                    current.set_text(tr("接続中") + "   " + ap_name(source))
                self.watches.append((ap, ap.connect("notify::strength", signal_changed)))
            add(button(tr("一時切断"), lambda: self.confirm("disconnect", ap_name(ap) if ap else name)))
        elif state == State.FAILED:
            add(label(tr("接続に失敗しました。設定を確認してください。")))
        elif state == State.DISCONNECTED:
            add(label(tr("未接続")))
        else:
            add(label(tr("機器の準備中です。")))
            return
        profiles = d.get_available_connections()
        if not self.wifi:
            for p in profiles:
                if not active or p.get_uuid() != active.get_uuid():
                    name = display(p.get_id())
                    add(button(name, lambda p=p, name=name: self.confirm("connect", name, p)))
            if not profiles and not active:
                text = tr("自動設定で接続")
                add(button(text, lambda: self.confirm("connect", text)))
            return
        scan = button(tr("周辺の Wi-Fi を再検索"), lambda: self.request(d, "request_scan"))
        scan.set_sensitive(not self.read_only)
        add(scan)
        add(Gtk.Separator())
        for ap in choices(d):
            if ap == d.get_active_access_point():
                continue
            saved = [p for p in profiles if ap.connection_valid(p)]
            kind = security(ap)
            detail = {"sae": "WPA3", "wpa-psk": "WPA", "open": tr("暗号化なし"),
                      "other": tr("詳細設定が必要")}[kind]
            for p in saved or [None]:
                info = tr("登録済み") + " · " + display(p.get_id()) if p else detail
                title = ap_name(ap) + "   ·   " + info
                row = button(title, lambda a=ap, p=p, t=title: self.confirm("connect", t, p, a))
                row.get_child().set_wrap(True)
                row.get_child().set_xalign(0)
                row.set_sensitive(bool(p) or kind != "other")
                add(row)
        add(label(tr("企業向け認証や非公開の Wi-Fi は「ネットワークの詳細設定…」で設定できます。")))

    def confirm(self, action, name, profile=None, ap=None):
        c, d = self.client, self.device
        active = d.get_active_connection()
        enabled = c.wireless_get_enabled()
        kind = security(ap) if ap else None
        key = ssid(ap)
        self.asking = True
        self.clear()
        self.scroll.get_vadjustment().set_value(0)
        add = self.box.append
        add(label(name))
        if action == "radio":
            text = name
            if enabled:
                add(label(tr("すべての Wi-Fi 接続が切断されます。")))
        elif action == "disconnect":
            text = tr("一時切断")
            add(label(tr("通信が途切れます。接続設定は残ります。")))
        else:
            text = tr("接続する")
            if active:
                add(label(tr("接続を切り替えると通信が一時的に途切れます。")))
            if ap and not profile:
                add(label(tr("新しい接続は NetworkManager に保存されます。")))
                if kind in ("wpa-psk", "sae"):
                    add(label(tr("Wi-Fi パスワード")))
                    self.secret = Gtk.PasswordEntry()
                    add(self.secret)
                    self.secret.grab_focus()
        error = label("")
        add(error)

        def submit():
            if self.busy or not self.asking:
                return
            if (not c.get_nm_running() or d not in self.devices() or active != d.get_active_connection()
                    or (self.wifi and enabled != c.wireless_get_enabled())
                    or (ap and (ap not in d.get_access_points() or ssid(ap) != key or security(ap) != kind))
                    or (profile and (profile not in d.get_available_connections()
                                     or (ap and not ap.connection_valid(profile))))):
                self.render(tr("接続状態が変わりました。もう一度選んでください。"))
                return
            if action == "radio":
                self.request(c, "dbus_set_property", NM.DBUS_PATH, NM.DBUS_INTERFACE,
                             "WirelessEnabled", GLib.Variant("b", not enabled), 10000)
            elif action == "disconnect":
                self.request(d, "disconnect")
            else:
                path = ap.get_path() if ap else None
                if profile:
                    self.request(c, "activate_connection", profile, d, path)
                else:
                    try:
                        partial = new_wifi(ap, self.secret.get_text() if self.secret else "") if ap else None
                    except ValueError:
                        error.set_text(tr("パスワードの形式を確認してください。"))
                        return
                    self.request(c, "add_and_activate_connection", partial, d, path)

        add(button(tr("キャンセル"), self.render))
        apply = button(text, submit)
        apply.set_sensitive(not self.read_only)
        add(apply)

    def request(self, obj, method, *args):
        if self.read_only or self.busy:
            return
        self.busy = True
        self.clear()
        self.box.append(label(tr("処理中…")))

        def done(source, result):
            try:
                getattr(source, method + "_finish")(result)
                notice = ""
            except GLib.Error:
                notice = tr("操作に失敗しました。機器の状態と権限を確認してください。")
            self.busy = False
            self.render(notice)

        start = "dbus_set_property" if method == "dbus_set_property" else method + "_async"
        getattr(obj, start)(*args, None, done)


def show_network(app):
    try:
        client = NM.Client.new(None)
    except GLib.Error:
        client = None
    NetworkWindow(app, sys.argv[1] == "wifi", client).present()


if __name__ == "__main__":
    application = Gtk.Application(application_id="org.laterstep.Network", flags=Gio.ApplicationFlags.NON_UNIQUE)
    application.connect("activate", show_network)
    sys.exit(application.run([]))
