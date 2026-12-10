#pragma once

#include <QFutureWatcher>
#include <QString>
#include <QWidget>
#include <cstdint>
#include <memory>

class QMenu;

namespace Ui {
class MainWindow;
}

class MainWindow : public QWidget {
    Q_OBJECT

public:
    explicit MainWindow(QWidget* parent = nullptr);
    ~MainWindow() override;

    // Same as pressing Apply (or Launch new when no client of the version is open).
    void TriggerDefault();

signals:
    void SettingsRequested();
    void AddClientRequested();
    // A Launch or Apply finished; the tray shows it when the window is hidden.
    void ActionFinished(bool ok, const QString& text);

public slots:
    // Re-reads servers, clients and running windows, e.g. after the settings changed.
    void Reload();

protected:
    void changeEvent(QEvent* event) override;
    void closeEvent(QCloseEvent* event) override;
    bool eventFilter(QObject* watched, QEvent* event) override;
    void keyPressEvent(QKeyEvent* event) override;

private:
    struct ActionOutcome {
        bool ok = false;
        QString text;
    };
    struct StatusLine {
        std::uint8_t kind = 0;
        QString text;
        QString label;
    };

    // Shows a pending settings problem (e.g. a save that failed) in the status line.
    void PullNotice();
    void ReloadServers(const QString& keep);
    void ReloadVersions();
    void Refresh();
    void ShowStatus(const StatusLine& status);
    void StartAction(bool launching, std::uint32_t pid);
    void FillApplyMenu();
    void OnVersionActivated(int index);
    QString Server() const;
    QString Version() const;

    std::unique_ptr<Ui::MainWindow> ui_;
    QMenu* apply_menu_ = nullptr;
    QFutureWatcher<ActionOutcome> watcher_;
    QString add_client_text_;
    StatusLine last_result_;
    bool busy_ = false;
    bool add_client_picked_ = false;
};
