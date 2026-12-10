#include "client_dialog.h"

#include <QDragEnterEvent>
#include <QDropEvent>
#include <QFileDialog>
#include <QFileInfo>
#include <QIcon>
#include <QMimeData>
#include <QPushButton>

#include "fire_bridge_cxx/lib.h"
#include "rust_text.h"
#include "ui_clientdialog.h"

namespace {

QString ExeFrom(const QMimeData* data) {
    if (data == nullptr || data->urls().size() != 1) {
        return {};
    }

    const QString path = data->urls().first().toLocalFile();
    return path.endsWith(QStringLiteral(".exe"), Qt::CaseInsensitive) ? path : QString();
}

}  // namespace

ClientDialog::ClientDialog(QWidget* parent, const QString& version, const QString& path)
    : QDialog(parent), ui_(std::make_unique<Ui::ClientDialog>()), editing_(!version.isEmpty()) {
    ui_->setupUi(this);
    setWindowFlag(Qt::MSWindowsFixedSizeDialogHint, true);
    QPushButton* ok = ui_->buttonBox->button(QDialogButtonBox::Ok);
    ok->setText(property(editing_ ? "saveText" : "addText").toString());
    if (editing_) {
        setWindowTitle(property("editTitle").toString());
        ui_->versionText->setText(version);
        ui_->versionText->setReadOnly(true);
        ui_->pathText->setText(path);
    }

    ui_->editCaption->setVisible(editing_);
    connect(ui_->browseButton, &QPushButton::clicked, this, &ClientDialog::Browse);
    connect(ui_->pathText, &QLineEdit::textChanged, this, &ClientDialog::Inspect);
    Inspect();
}

ClientDialog::~ClientDialog() = default;

void ClientDialog::Browse() {
    const QString start = QFileInfo(ui_->pathText->text()).absolutePath();
    const QString chosen = QFileDialog::getOpenFileName(this, property("browseTitle").toString(), start,
                                                        property("browseFilter").toString());
    if (!chosen.isEmpty()) {
        ui_->pathText->setText(QDir::toNativeSeparators(chosen));
    }
}

void ClientDialog::Inspect() {
    const QString path = ui_->pathText->text().trimmed();
    if (path.isEmpty()) {
        ShowHint(true, QString());
        return;
    }

    const fire::ClientInspection info = fire::inspect_client(ToRust(path));
    ShowHint(info.ok, ToQ(info.hint));
    if (info.ok && !editing_ && !info.version.empty()) {
        ui_->versionText->setText(ToQ(info.version));
    }
}

void ClientDialog::ShowHint(bool ok, const QString& text) {
    ui_->versionHint->setText(text);
    ui_->versionHintIcon->setVisible(!text.isEmpty());
    const char* icon = ok ? ":/icons/checkmark-circle.svg" : ":/icons/warning.svg";
    ui_->versionHintIcon->setPixmap(QIcon(QString::fromLatin1(icon)).pixmap(16, 16));
}

void ClientDialog::accept() {
    const std::string version = ToRust(ui_->versionText->text());
    const std::string path = ToRust(ui_->pathText->text());
    const QString error = ToQ(editing_ ? fire::update_client(version, path) : fire::add_client(version, path));
    if (!error.isEmpty()) {
        ShowHint(false, error);
        return;
    }

    if (!editing_) {
        fire::select_version(version);
    }
    QDialog::accept();
}

void ClientDialog::dragEnterEvent(QDragEnterEvent* event) {
    if (!ExeFrom(event->mimeData()).isEmpty()) {
        event->acceptProposedAction();
    }
}

void ClientDialog::dropEvent(QDropEvent* event) {
    const QString path = ExeFrom(event->mimeData());
    if (!path.isEmpty()) {
        ui_->pathText->setText(QDir::toNativeSeparators(path));
        event->acceptProposedAction();
    }
}
