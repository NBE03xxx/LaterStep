# LaterStep 0.2.0

[English](#english) · [変更履歴 / Changelog](../CHANGELOG.md)

**未公開の配布候補です。** Ubuntu 26.04 LTS（amd64）と GDM を対象にしています。

## 使い方の変更点

- **新しいアプリを探す**　インストール後にアプリ一覧を開きます。すでに開いている場合は「更新」または F5 で読み直せます。
- **ピンを整える**　Dock や Clip で別のピンに重ねると、2個だけが入れ替わります。直前の配置変更は1回取り消せます。
- **同じアプリの窓をまとめる**　グループ化を有効にすると、アイコンをクリックするたびに最小化した窓が1つずつ戻ります。すべて戻った後は窓を順に手前に出します。
- **外観を選ぶ**　背景メニューをモダンとクラシックから選べます。配色は自分で指定するか、壁紙から端末内で作った候補を選べます。
- **窓を3列に並べる**　窓をドラッグしながら上辺中央へ押し込み、配置先を選びます。Ctrl を使った配置も引き続き利用できます。
- **DockApp を追加する**　アナログ時計、日めくり、タイマー、CPU メーター、スポイトを使えます。[外部 DockApp](dockapp-api.md) は自分の権限で動くため、提供元を信頼できるものだけを登録してください。

## 導入と更新

[配布物の確認と導入](install-0.2.0.md)では、ビルド済み deb とソースからの導入を選べます。更新前に作業を保存し、旧版の deb と設定を[退避](update.md)してください。[既知の問題](known-issues.md)もご覧ください。

## English

**Unreleased candidate for Ubuntu 26.04 LTS (amd64) with GDM.**

- Open the app list after installing an application, or press F5 to refresh an open list.
- Swap two Dock or Clip pins and undo the last layout change.
- Optionally group windows by application. Click to restore one window at a time, then cycle through open windows.
- Choose a modern or classic desktop menu and custom colors, or generate suggestions locally from your wallpaper.
- Drag a window against the top center to choose a column in a three-column layout. Ctrl-drag remains available.
- Add an analog clock, calendar, timer, CPU meter or color picker. Only install trusted [external DockApps](dockapp-api.md), which run with your user privileges.

[Verify and install the deb or source](install-0.2.0.md#english). Save your work and [back up your previous package and settings](update.md#english) before upgrading. See [known issues](known-issues.md#english).
