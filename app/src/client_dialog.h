#pragma once

#include <QDialog>
#include <memory>

namespace Ui {
class ClientDialog;
}

// Adds a Tibia client, or edits the executable of one (`version` set).
class ClientDialog : public QDialog {
    Q_OBJECT

public:
    explicit ClientDialog(QWidget* parent, const QString& version = {}, const QString& path = {});
    ~ClientDialog() override;

    void accept() override;

protected:
    void dragEnterEvent(QDragEnterEvent* event) override;
    void dropEvent(QDropEvent* event) override;

private:
    void Browse();
    void Inspect();
    void ShowHint(bool ok, const QString& text);

    std::unique_ptr<Ui::ClientDialog> ui_;
    bool editing_ = false;
};
