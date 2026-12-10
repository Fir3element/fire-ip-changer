#pragma once

#include <QDialog>
#include <memory>

namespace Ui {
class SettingsDialog;
}

// Client list and options. Every change is saved as it is made.
class SettingsDialog : public QDialog {
    Q_OBJECT

public:
    explicit SettingsDialog(QWidget* parent);
    ~SettingsDialog() override;

protected:
    bool eventFilter(QObject* watched, QEvent* event) override;

private:
    void LoadClients();
    void LoadOptions();
    void LoadOtserv();
    void SaveOptions();
    void AddClient();
    void EditClient();
    void RemoveClient();
    QString SelectedVersion() const;
    QString SelectedPath() const;

    std::unique_ptr<Ui::SettingsDialog> ui_;
};
