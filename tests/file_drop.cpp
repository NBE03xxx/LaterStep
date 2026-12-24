#include <QApplication>
#include <QDrag>
#include <QDropEvent>
#include <QMouseEvent>
#include <QMimeData>
#include <QWidget>
#include <iostream>

class Receiver : public QWidget {
public:
    void mouseMoveEvent(QMouseEvent *e) override {
        if (!qEnvironmentVariableIsSet("REVERSE_DROP") || !(e->buttons() & Qt::LeftButton)) return;
        QDrag drag(this);
        auto *data = new QMimeData;
        QList<QUrl> urls;
        for (const auto &path : QApplication::arguments().mid(1))
            urls.append(QUrl::fromLocalFile(path));
        data->setUrls(urls);
        drag.setMimeData(data);
        drag.exec(Qt::CopyAction);
    }
    void dragEnterEvent(QDragEnterEvent *e) override {
        if (e->mimeData()->hasUrls()) e->acceptProposedAction();
    }
    void dropEvent(QDropEvent *e) override {
        QStringList paths;
        for (const auto &url : e->mimeData()->urls()) paths.push_back(url.toLocalFile());
        if (paths != QApplication::arguments().mid(1)) return;
        e->acceptProposedAction();
        std::cout << "PASS file drop" << std::endl;
    }
};
int main(int argc, char **argv) {
    QApplication app(argc, argv);
    Receiver w;
    w.resize(350,240);
    w.setAcceptDrops(true);
    w.show();
    if (qEnvironmentVariableIsSet("REVERSE_DROP")) std::cout << "ready" << std::endl;
    return app.exec();
}
