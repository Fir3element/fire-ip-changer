#include "tray.h"

#include <QApplication>
#include <QIcon>
#include <QMenu>
#include <QSystemTrayIcon>

#include "fire_bridge_cxx/lib.h"
#include "main_window.h"
#include "rust_text.h"

Tray::Tray(MainWindow* window) : QObject(window), window_(window), icon_(new QSystemTrayIcon(this)) {
    icon_->setIcon(QIcon(QStringLiteral(":/icons/app.svg")));
    icon_->setToolTip(ToQ(fire::tray_text(0)));

    auto* menu = new QMenu(window);
    connect(menu->addAction(ToQ(fire::tray_text(1))), &QAction::triggered, window_, &MainWindow::TriggerDefault);
    connect(menu->addAction(ToQ(fire::tray_text(2))), &QAction::triggered, this, &Tray::ShowWindow);
    menu->addSeparator();
    connect(menu->addAction(ToQ(fire::tray_text(3))), &QAction::triggered, qApp, &QApplication::quit);
    icon_->setContextMenu(menu);

    connect(icon_, &QSystemTrayIcon::activated, this, [this](QSystemTrayIcon::ActivationReason reason) {
        if (reason == QSystemTrayIcon::DoubleClick || reason == QSystemTrayIcon::Trigger) {
            ShowWindow();
        }
    });
    connect(window_, &MainWindow::ActionFinished, this, [this](bool ok, const QString& text) {
        if (!window_->isVisible()) {
            icon_->showMessage(ToQ(fire::tray_text(0)), text,
                               ok ? QSystemTrayIcon::Information : QSystemTrayIcon::Warning);
        }
    });
    icon_->show();
}

void Tray::ShowWindow() {
    window_->show();
    window_->setWindowState(window_->windowState() & ~Qt::WindowMinimized);
    window_->raise();
    window_->activateWindow();
}
