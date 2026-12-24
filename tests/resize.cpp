#include <QApplication>
#include <QWidget>
#include <QWindow>

class Probe : public QWidget {
    void mousePressEvent(QMouseEvent *) override {
        windowHandle()->startSystemResize(Qt::RightEdge | Qt::BottomEdge);
    }
};

int main(int argc, char **argv) {
    QApplication app(argc, argv);
    Probe probe;
    if (qEnvironmentVariableIsSet("LATERSTEP_START_MAXIMIZED")) {
        probe.resize(800, 520);
        probe.showMaximized();
        return app.exec();
    }
    probe.setWindowFlag(Qt::FramelessWindowHint);
    probe.setMinimumSize(320, 240);
    probe.setMaximumSize(440, 340);
    probe.resize(400, 300);
    probe.show();
    return app.exec();
}
