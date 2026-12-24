#include <QApplication>
#include <QLineEdit>
#include <QTimer>
#include <iostream>

int main(int argc, char **argv) {
    QApplication app(argc, argv);
    QLineEdit field;
    field.resize(360, 48);
    QObject::connect(&field, &QLineEdit::returnPressed, [&] {
        if (field.text() == QString::fromUtf8("日本語"))
            std::cout << "日本語" << std::endl;
        app.quit();
    });
    QTimer::singleShot(12000, &app, &QApplication::quit);
    field.show();
    field.setFocus();
    return app.exec();
}
