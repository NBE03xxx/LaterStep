// Test-only client. Exchange a nonce through a private format or XWayland text.
#include <QApplication>
#include <QClipboard>
#include <QFont>
#include <QFile>
#include <QIcon>
#include <QMimeData>
#include <QPalette>
#include <QTimer>
#include <QWidget>
#include <iostream>

int main(int argc, char **argv) {
    QApplication app(argc, argv);
    QWidget window;
    window.resize(320, 200);
    window.show();
    const auto mode = qgetenv("PROBE");
    const auto nonce = qgetenv("PROBE_TOKEN");
    const bool x11 = !qgetenv("PROBE_X11").isEmpty();
    const bool file = qEnvironmentVariableIsSet("PROBE_FILE");
    const bool text = !file && qEnvironmentVariableIsSet("PROBE_TEXT");
    const auto format = file ? qgetenv("PROBE_MIME") : "application/x-laterstep-" + nonce;
    QByteArray bytes = nonce + u8" 日本語";
    if (file) {
        QFile input(qgetenv("PROBE_FILE"));
        if (!input.open(QIODevice::ReadOnly)) return 7;
        bytes = input.readAll();
    }
    const bool plain = text || format.startsWith("text/plain");
    QTimer::singleShot(400, [&] {
        const int outputs = qEnvironmentVariableIntValue("LATERSTEP_OUTPUTS");
        std::cout << "Qt outputs=" << app.screens().size() << std::endl;
        if (!x11 && outputs > 0 && app.screens().size() != outputs) { app.exit(6); return; }
        const auto expected = qRound(qgetenv("LATERSTEP_SCALE").toDouble() * 120) / 120.;
        if (!x11 && expected > 0 && qAbs(window.devicePixelRatioF() - expected) > 0.001) {
            app.exit(5);
            return;
        }
        std::cout << "Qt scale=" << window.devicePixelRatioF() << std::endl;
        if (!nonce.isEmpty()) {
            if (!qgetenv("WAYLAND_DISPLAY").startsWith("laterstep-") ||
                app.platformName() != (x11 ? "xcb" : "wayland") ||
                (x11 && qgetenv("PROBE_X11") != qgetenv("DISPLAY")) || !window.isActiveWindow()) {
                app.exit(2);
                return;
            }
            if (mode == "send") {
                auto data = new QMimeData;
                if (plain) data->setText(QString::fromUtf8(bytes));
                else data->setData(format, bytes);
                app.clipboard()->setMimeData(data);
                std::cout << "ready" << std::endl;
                return;
            }
            const auto data = app.clipboard()->mimeData();
            if (!data || (!plain && !data->hasFormat(format))) { app.exit(3); return; }
            const auto received = plain ? data->text().toUtf8() : data->data(format);
            if (received != bytes) { app.exit(3); return; }
            const auto path = qgetenv("PROBE_SAVE");
            if (!path.isEmpty()) {
                QFile output(QString::fromUtf8(path));
                if (!output.open(QIODevice::WriteOnly | QIODevice::NewOnly)
                    || output.write(received) != received.size() || !output.flush()) {
                    app.exit(8);
                    return;
                }
            }
            app.exit(0);
            return;
        }
        const auto palette = app.palette();
        std::cout << "Qt " << palette.window().color().name().toStdString()
                  << " " << palette.highlight().color().name().toStdString()
                  << " " << app.font().family().toStdString()
                  << " " << app.font().pointSize()
                  << " " << QIcon::themeName().toStdString() << std::endl;
        app.exit((palette.window().color().lightness() < 128) == (mode == "dark")
            && app.font().family() == "DejaVu Sans" && app.font().pointSize() == 13
            && QIcon::themeName() == "Yaru" ? 0 : 4);
    });
    return app.exec();
}
