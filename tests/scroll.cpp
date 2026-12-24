#include <QApplication>
#include <QMenu>
#include <QWheelEvent>
#include <cstdio>

class Probe : public QWidget {
    QMenu menu{this};
public:
    Probe() {
        setWindowFlag(Qt::FramelessWindowHint);
        resize(360, 260);
        menu.addAction("Select", [] { puts("SELECT"); fflush(stdout); });
    }
    void mousePressEvent(QMouseEvent *event) override {
        if (event->button() == Qt::RightButton)
            menu.popup(event->globalPosition().toPoint());
    }
    void wheelEvent(QWheelEvent *event) override {
        printf("SCROLL %d %d\n", event->angleDelta().x(), event->angleDelta().y());
        fflush(stdout);
    }
};
int main(int argc, char **argv) {
    QApplication app(argc, argv);
    Probe probe;
    probe.show();
    return app.exec();
}
