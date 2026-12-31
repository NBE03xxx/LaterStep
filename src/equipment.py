"""Direct output tests are confirmed by the compositor, independently of GTK timers."""


def spin(low, high, step, value):
    widget = Gtk.SpinButton.new_with_range(low, high, step)
    widget.set_value(value)
    return widget


class Equipment:
    def __init__(self, view):
        self.view = view
        self.saved = sys.argv[12]
        self.pending = None
        self.confirm = None
        self.controls = []
        self.status = None

    def build_power(self, page):
        self.power_saved = sys.argv[15]
        values = list(map(int, self.power_saved.split(",")))
        self.timers = []
        page.append(label(tr("無操作時の動作"), "heading"))
        page.append(label(tr("最後の操作からの時間を分単位で指定します。0 は無効です。"), "detail"))
        grid = Gtk.Grid(column_spacing=16, row_spacing=6)
        page.append(grid)
        for i, name in enumerate(["画面を消灯", "画面をロック", "スリープ"]):
            grid.attach(label(tr(name)), 0, i+1, 1, 1)
        for col, source in enumerate(["AC 電源", "バッテリー"]):
            grid.attach(label(tr(source)), col+1, 0, 1, 1)
            for i in range(3):
                field = spin(0, 240, 1, values[len(self.timers)])
                self.timers.append(field)
                grid.attach(field, col+1, i+1, 1, 1)
        page.append(Gtk.Separator())
        self.timers.append(spin(0, 100, 1, values[6]))
        row(page, tr("残量警告"), self.timers[-1]).append(label(tr("%（0 で無効）")))
        for field in self.timers:
            field.connect("value-changed", lambda *_: self.view.refresh())
        page.append(label(tr("LaterStep へのログイン時に有効です。消灯だけではロックされません。スリープ前には必ずロックします。"), "detail"))
        page.append(label(tr("画面共有中や動画アプリなどが抑制を要求している間は、無操作の計測を休止します。"), "detail"))

    def power_wire(self):
        return ",".join(str(w.get_value_as_int()) for w in self.timers)

    def load_power(self, data):
        for w, value in zip(self.timers, data.split(",")):
            w.set_value(int(value))

    def build_input(self, mouse, keyboard):
        for page, title in [(mouse, tr("マウスとウィンドウ")), (keyboard, "キーボード")]:
            page.append(label(tr(title), "heading"))

        def number(page, title, low, high, step, unit):
            w = spin(low, high, step, low)
            row(page, title, w).append(label(unit))
            self.controls.append(w)

        def check(page, title):
            w = Gtk.CheckButton(label=title)
            page.append(w)
            self.controls.append(w)

        def select(title, options):
            w = combo(options)
            row(keyboard, title, w)
            self.controls.append(w)

        number(mouse, tr("移動速度"), 25, 300, 5, "%")
        check(mouse, tr("ポインターの加速を使う"))
        check(mouse, tr("左右のボタンを入れ替える"))
        number(mouse, tr("スクロール量"), 25, 300, 5, "%")
        check(mouse, tr("ホイールの方向を反転する"))
        number(mouse, tr("ダブルクリック間隔"), 150, 1000, 25, "ms")

        number(keyboard, tr("リピート速度"), 0, 80, 1, tr("回/秒（0 で停止）"))
        number(keyboard, tr("開始まで"), 150, 1500, 25, "ms")
        select(tr("配列"), {"auto":tr("システム既定"), "jp":tr("日本語"), "us":tr("英語（米国）"),
                       "gb":tr("英語（英国）"), "de":tr("ドイツ語"), "fr":tr("フランス語")})
        keyboard.append(Gtk.Separator())
        keyboard.append(label(tr("ショートカット　Super ＋ 文字キー"), "heading"))
        letters = {"0":tr("割り当てなし")}
        for start, keys in [(24,"QWERTYUIOP"), (38,"ASDFGHJKL"), (52,"ZXCVBNM")]:
            letters.update({str(start+i): "Super ＋ "+key for i,key in enumerate(keys)})
        for action in (tr("デスクトップ表示"), tr("パネル表示"), tr("最大化・復元"), tr("最小化")):
            select(action, letters)
        keyboard.append(label(tr("文字キーは日本語・米国配列の位置です。従来の Alt 系の操作も使えます。"), "detail"))
        capability = os.environ.get("LATERSTEP_STICK", "none")
        self.stick = None
        if capability in ("middle", "motion"):
            self.stick = Gtk.Expander(label=tr("トラックポイント"))
            self.stick.set_margin_top(8)
            self.stick.set_margin_bottom(8)
            mouse.append(self.stick)
        mouse.append(Gtk.Separator())
        check(mouse, tr("画面端と四隅でウィンドウをスナップする"))
        mouse.append(label(tr("上端中央からさらに上へ押し込むと、3列の配置を選べます。Ctrl を押しながら上端か下端へドラッグしても配置できます。"), "detail"))
        check(mouse, tr("タイトルバーのダブルクリックでシェードする"))
        mouse.append(label(tr("オフのときは最大化・復元します。LaterStep のタイトルバーが対象です。"), "detail"))
        check(mouse, tr("窓を移動するときに他の窓の辺に吸着する"))
        mouse.append(label(tr("Shift を押しながら移動すると、一時的に吸着を解除できます。"), "detail"))
        check(mouse, tr("ポインターを重ねた窓を手前に出して入力する"))
        mouse.append(label(tr("オフのときはクリックした窓に入力します。"), "detail"))
        self.common_count = len(self.controls)
        if self.stick:
            from gi.repository import GObject
            panel = box(True, 8)
            panel.set_margin_start(18)
            panel.set_margin_top(8)
            self.stick.set_child(panel)
            self.custom = Gtk.CheckButton(label=tr("マウスとは別に調整する"))
            panel.append(self.custom)
            fields = box(True, 8)
            panel.append(fields)
            self.custom.bind_property("active", fields, "sensitive", GObject.BindingFlags.SYNC_CREATE)
            self.custom.connect("toggled", lambda *_: self.view.refresh() if hasattr(self.view, "save") else None)
            number(fields, tr("移動速度"), 25, 300, 5, "%")
            check(fields, tr("ポインターの加速を使う"))
            number(fields, tr("軽く押したときの感度"), 50, 150, 5, "%")
            fields.append(label(tr("100% が標準です。強く押したときの速さは変わりません。"), "detail"))
            scrolling = box(True, 6)
            number(scrolling, tr("スクロール量"), 25, 300, 5, "%")
            check(scrolling, tr("スクロールの方向を反転する"))
            check(fields, tr("中央ボタンを押しながらスクロールする"))
            fields.append(scrolling)
            middle = self.controls[-1]
            middle.set_visible(capability == "middle")
            middle.bind_property("active", scrolling, "sensitive", GObject.BindingFlags.SYNC_CREATE)
            scrolling.set_visible(capability == "middle")
            self.stick_fields = self.controls[self.common_count:]
            panel.append(label(tr("共通設定に戻すには「マウスとは別に調整する」をオフにして保存します。"), "detail"))
            self.stick.set_expanded(len(self.saved.split(",")) > self.common_count)
        self.load_input(self.saved)

    def load_input(self, data):
        parts = data.split(",")
        self.hidden_stick = parts[self.common_count:]
        if self.stick:
            self.custom.set_active(bool(self.hidden_stick))
            if not self.hidden_stick:
                parts.extend([parts[0], parts[1], "100", "100", "false", "true"])
        for w, value in zip(self.controls, parts):
            if isinstance(w, Gtk.SpinButton):
                w.set_value(int(value))
            elif isinstance(w, Gtk.CheckButton):
                w.set_active(value == "true")
            else:
                w.set_active_id(value)

    def input_wire(self):
        def field(w):
            if isinstance(w, Gtk.SpinButton):
                return str(w.get_value_as_int())
            if isinstance(w, Gtk.CheckButton):
                return str(w.get_active()).lower()
            return w.get_active_id()
        values = list(map(field, self.controls[:self.common_count]))
        if self.stick is None:
            values.extend(self.hidden_stick)
        elif self.custom.get_active():
            values.extend(map(field, self.stick_fields))
        return ",".join(values)

    def request(self, cmd):
        if self.pending is not None:
            return
        self.pending = cmd
        self.view.busy = True
        self.view.win.get_child().set_sensitive(False)
        print("hardware", cmd, flush=True)

    def build_display(self, page):
        self.page = page
        page.append(label(tr("ディスプレイ"), "heading"))
        self.output = combo({})
        self.output.connect("changed", self.show_output)
        row(page, tr("対象画面"), self.output)
        self.form = box(True)
        page.append(self.form)
        self.mode = combo({})
        self.rate = combo({})
        self.scale = spin(100, 300, 5, 100)
        self.scale.set_digits(2)
        self.scale.set_width_chars(7)
        self.turn = combo({"0":tr("横"), "1":tr("縦（90°）"), "2":tr("横（180°）"), "3":tr("縦（270°）")})
        row(self.form, tr("解像度"), self.mode)
        row(self.form, tr("更新頻度"), self.rate)
        row(self.form, tr("表示倍率"), self.scale).append(label("%"))
        row(self.form, tr("向き"), self.turn)
        self.mode.connect("changed", self.rates)
        self.order = box()
        self.map = Gtk.DrawingArea(content_height=110, hexpand=True)
        self.map.set_draw_func(self.draw_map)
        drag = Gtk.GestureDrag(button=1)
        drag.connect("drag-begin", self.begin_map)
        drag.connect("drag-end", self.end_map)
        self.map.add_controller(drag)
        self.map.set_tooltip_text(tr("複数画面では左右にドラッグして並べ替えられます"))
        self.form.prepend(self.map)
        self.form.append(self.order)
        for w in (self.rate, self.turn, self.scale):
            w.connect("value-changed" if w is self.scale else "changed", lambda *_: self.map.queue_draw())
        for step, title in [(-1,tr("左へ移動")), (1,tr("右へ移動"))]:
            b = Gtk.Button(label=title)
            b.connect("clicked", self.move_output, step)
            self.order.append(b)
        self.summary = label("", "detail")
        self.form.append(self.summary)
        self.form.append(label(tr("変更は15秒間試せます。確認しなければ元の設定に戻ります。"), "detail"))
        actions = box()
        self.test = Gtk.Button(label=tr("変更を試す"))
        self.test.add_css_class("save")
        self.test.connect("clicked", self.try_output)
        actions.append(self.test)
        refresh = Gtk.Button(label=tr("画面を再検出"))
        refresh.connect("clicked", lambda *_: self.request("query"))
        actions.append(refresh)
        page.append(actions)
        self.status = label("", "detail")
        page.append(self.status)
        self.catalog(sys.argv[14])

    def catalog(self, data):
        self.current = None
        self.monitors = {}
        for entry in data.split():
            name, mode, scale, turn, preferred, modes = entry.split(":")
            self.monitors[name] = [mode, scale, turn, preferred, list(dict.fromkeys(modes.split(",")))]
        self.names = list(self.monitors)
        self.map.queue_draw()
        self.form.set_visible(bool(self.names))
        self.test.set_sensitive(bool(self.names))
        if not self.names:
            self.status.set_text(tr("直接出力の LaterStep セッションで利用できます。"))
        self.output.replace_options({name: name for name in self.names})

    def store_output(self):
        if self.current and self.rate.get_active_id():
            self.monitors[self.current][:3] = [self.rate.get_active_id(),
                str(round(self.scale.get_value()*1.2)), self.turn.get_active_id()]

    def show_output(self, *_):
        self.store_output()
        self.current = self.output.get_active_id()
        if not self.current:
            return
        mode, scale, turn, preferred, modes = self.monitors[self.current]
        sizes = {}
        for size in dict.fromkeys(m.split("@")[0] for m in modes):
            suffix = tr("（推奨）") if preferred.startswith(size+"@") else ""
            sizes[size] = size.replace("x"," × ")+suffix
        self.mode.replace_options(sizes, mode.split("@")[0])
        self.rate.set_active_id(mode)
        self.scale.set_value(int(scale)/1.2)
        self.turn.set_active_id(turn)
        self.move_output(None, 0)

    def rates(self, *_):
        size = self.mode.get_active_id()
        if not size:
            return
        rates = {}
        preferred, modes = self.monitors[self.current][3:]
        for m in modes:
            if m.startswith(size+"@"):
                hz = int(m.split("@")[1])/1000
                rates[m] = f"{hz:.3f} Hz" + (tr("（推奨）") if m == preferred else "")
        self.rate.replace_options(rates, preferred)

    def move_output(self, _, step):
        i = self.names.index(self.current)
        j = i+step
        if 0 <= j < len(self.names):
            self.names[i], self.names[j] = self.names[j], self.names[i]
        self.map.queue_draw()
        self.order.set_visible(len(self.names)>1)
        order = "　→　".join(self.names)
        self.summary.set_text(tr("左から　{displays}").format(displays=order) if len(self.names) > 1 else "")

    def draw_map(self, area, cr, width, height):
        from gi.repository import PangoCairo
        if not self.names:
            return
        self.store_output()
        sizes = []
        for name in self.names:
            mode, scale, turn = self.monitors[name][:3]
            w, h = [int(n)*120/int(scale) for n in mode.split("@")[0].split("x")]
            sizes.append((h, w) if int(turn)%2 else (w, h))
        gap = 5
        ratio = min((height-12)/max(h for w,h in sizes),
                    max(1,width-gap*len(sizes))/sum(w for w,h in sizes))
        x = (width-sum(w*ratio+gap for w,h in sizes)+gap)/2
        self.boxes = []
        for name, (w, h) in zip(self.names, sizes):
            w, h = w*ratio, h*ratio
            self.boxes.append((x, x+w, name))
            cr.set_source_rgb(.11,.18,.25)
            cr.rectangle(x, 5, w, h)
            cr.fill()
            cr.set_source_rgb(*((.08,.4,.46) if name == self.current else (.33,.41,.49)))
            cr.rectangle(x+3, 8, max(1,w-6), max(1,h-6))
            cr.fill()
            layout = PangoCairo.create_layout(cr)
            layout.set_text(name, -1)
            layout.set_width(max(1,int(w-8))*Pango.SCALE)
            layout.set_alignment(Pango.Alignment.CENTER)
            layout.set_ellipsize(Pango.EllipsizeMode.END)
            cr.set_source_rgb(1,1,1)
            cr.move_to(x+4,5+(h-layout.get_pixel_size()[1])/2)
            PangoCairo.show_layout(cr,layout)
            x += w+gap

    def begin_map(self, drag, x, y):
        self.grab = None
        for left, right, name in getattr(self, "boxes", []):
            if left <= x <= right and name in self.names:
                self.grab = (x, self.names.index(name))
                self.output.set_active_id(name)
                break

    def end_map(self, drag, dx, dy):
        if self.grab and abs(dx)>5:
            x, i = self.grab
            j = min(range(len(self.boxes)), key=lambda k: abs(sum(self.boxes[k][:2])/2-x-dx))
            self.names.insert(j, self.names.pop(i))
            self.move_output(None, 0)
        self.grab = None

    def try_output(self, *_):
        self.store_output()
        self.request("test "+" ".join(":".join([n,*self.monitors[n][:3]]) for n in self.names))

    def ask(self):
        dialog = Gtk.Window(title=tr("表示の確認"), transient_for=self.view.win, modal=True)
        self.confirm = dialog
        body = box(True, 12)
        for side in ("top","bottom","start","end"):
            getattr(body, "set_margin_"+side)(14)
        dialog.set_child(body)
        body.append(label(tr("この表示を維持しますか？"), "heading"))
        countdown = label("")
        body.append(countdown)
        actions = box()
        body.append(actions)
        def finish(cmd):
            if self.confirm is dialog:
                self.confirm = None
                dialog.destroy()
                self.request(cmd)
            return True
        for cmd, title in [("cancel","元に戻す"),("keep",tr("変更を維持"))]:
            button = Gtk.Button(label=tr(title))
            button.connect("clicked", lambda *_, c=cmd: finish(c))
            actions.append(button)
        dialog.connect("close-request", lambda *_: finish("cancel"))
        end = GLib.get_monotonic_time()+15000000
        def tick():
            if self.confirm is not dialog:
                return False
            remaining = (end-GLib.get_monotonic_time()+999999)//1000000
            if remaining <= 0:
                finish("cancel")
                return False
            countdown.set_text(tr("あと {seconds} 秒で元に戻ります。").format(seconds=remaining))
            return True
        tick()
        GLib.timeout_add(200, tick)
        dialog.present()

    def receive(self, result):
        cmd, self.pending = self.pending, None
        self.view.busy = False
        self.view.win.get_child().set_sensitive(True)
        if result == "test":
            self.ask()
        elif result.startswith("list"):
            self.catalog(result[4:])
        elif cmd.startswith("idle "):
            if result == "idle":
                self.power_saved = cmd.split()[1]
                self.view.refresh()
                self.view.status.set_text(tr("電源設定を保存しました"))
            else:
                self.view.status.set_text(tr("電源設定を保存できませんでした"))
        elif result == "input":
            self.saved = cmd.split()[1]
            self.view.refresh()
            self.view.status.set_text(tr("入力設定を保存しました"))
        elif cmd.startswith("input "):
            self.view.status.set_text(tr("入力設定を保存できませんでした"))
        else:
            self.status.set_text({"keep":tr("表示を保存しました"), "cancel":tr("元に戻しました")}.get(result, tr("適用できませんでした。画面共有や接続状態をご確認ください。")))
            if result != "keep":
                self.request("query")
