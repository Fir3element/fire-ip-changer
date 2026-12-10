#pragma once

#include <QObject>

class MainWindow;
class QSystemTrayIcon;

// The notification-area icon: Apply, Show and Exit, and a short message when an action ran while the window
// was hidden.
class Tray : public QObject {
    Q_OBJECT

public:
    explicit Tray(MainWindow* window);

private:
    void ShowWindow();

    MainWindow* window_;
    QSystemTrayIcon* icon_;
};
