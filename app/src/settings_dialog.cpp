#include "settings_dialog.h"

#include <QIcon>
#include <QKeyEvent>
#include <QMessageBox>
#include <QPushButton>

#include "client_dialog.h"
#include "fire_bridge_cxx/lib.h"
#include "rust_text.h"
#include "ui_settingsdialog.h"

SettingsDialog::SettingsDialog(QWidget* parent) : QDialog(parent), ui_(std::make_unique<Ui::SettingsDialog>()) {
    ui_->setupUi(this);
    setWindowFlag(Qt::MSWindowsFixedSizeDialogHint, true);
    ui_->clientsTable->installEventFilter(this);

    connect(ui_->addClientButton, &QPushButton::clicked, this, &SettingsDialog::AddClient);
    connect(ui_->editClientButton, &QPushButton::clicked, this, &SettingsDialog::EditClient);
    connect(ui_->removeClientButton, &QPushButton::clicked, this, &SettingsDialog::RemoveClient);
    connect(ui_->clientsTable, &QTableWidget::cellDoubleClicked, this, &SettingsDialog::EditClient);
    connect(ui_->clientsTable, &QTableWidget::itemSelectionChanged, this, [this] {
        const bool selected = !SelectedVersion().isEmpty();
        ui_->editClientButton->setEnabled(selected);
        ui_->removeClientButton->setEnabled(selected);
    });

    LoadClients();
    LoadOptions();
    LoadOtserv();

    for (QCheckBox* box : {ui_->storeClientConfigSeparateCheckbox, ui_->forceGraphicsEngineCheckbox}) {
        connect(box, &QCheckBox::toggled, this, &SettingsDialog::SaveOptions);
    }
    connect(ui_->graphicsEnginesComboBox, &QComboBox::currentIndexChanged, this, &SettingsDialog::SaveOptions);
    connect(ui_->startWithWindowsCheckbox, &QCheckBox::toggled, this, [this](bool on) {
        const QString error = ToQ(fire::set_run_at_startup(on));
        if (!error.isEmpty()) {
            QMessageBox::warning(this, windowTitle(), error);
        }
        LoadOptions();
    });
    connect(ui_->otservLinksCheckbox, &QCheckBox::toggled, this, [this](bool on) {
        const QString error = ToQ(fire::set_otserv(on));
        if (!error.isEmpty()) {
            QMessageBox::warning(this, windowTitle(), error);
        }
        LoadOtserv();
    });
    connect(ui_->useForOtservButton, &QPushButton::clicked, this, [this] {
        const QString error = ToQ(fire::set_otserv(true));
        if (!error.isEmpty()) {
            QMessageBox::warning(this, windowTitle(), error);
        }
        LoadOtserv();
    });
}

SettingsDialog::~SettingsDialog() = default;

bool SettingsDialog::eventFilter(QObject* watched, QEvent* event) {
    if (watched == ui_->clientsTable && event->type() == QEvent::KeyPress &&
        static_cast<QKeyEvent*>(event)->key() == Qt::Key_Delete) {
        RemoveClient();
        return true;
    }

    return QDialog::eventFilter(watched, event);
}

void SettingsDialog::LoadClients() {
    const rust::Vec<fire::ClientItem> clients = fire::clients();
    QTableWidget* table = ui_->clientsTable;
    table->setRowCount(static_cast<int>(clients.size()));
    const QIcon warning(QStringLiteral(":/icons/warning.svg"));
    int row = 0;
    for (const fire::ClientItem& client : clients) {
        auto* path = new QTableWidgetItem(ToQ(client.label));
        path->setData(Qt::UserRole, ToQ(client.path));
        // The column may elide the path; the tooltip shows all of it.
        path->setToolTip(ToQ(client.path));
        if (!client.exists) {
            path->setIcon(warning);
            path->setToolTip(ToQ(client.problem) + QLatin1Char('\n') + ToQ(client.path));
        }

        table->setItem(row, 0, new QTableWidgetItem(ToQ(client.version)));
        table->setItem(row, 1, path);
        ++row;
    }

    ui_->emptyClientsLabel->setVisible(clients.empty());
    ui_->editClientButton->setEnabled(false);
    ui_->removeClientButton->setEnabled(false);
}

void SettingsDialog::LoadOptions() {
    const fire::OptionsData options = fire::options();
    const QSignalBlocker block_startup(ui_->startWithWindowsCheckbox);
    const QSignalBlocker block_separate(ui_->storeClientConfigSeparateCheckbox);
    const QSignalBlocker block_force(ui_->forceGraphicsEngineCheckbox);
    const QSignalBlocker block_engine(ui_->graphicsEnginesComboBox);
    ui_->startWithWindowsCheckbox->setChecked(options.run_at_startup);
    ui_->storeClientConfigSeparateCheckbox->setChecked(options.separate_settings_folder);
    ui_->forceGraphicsEngineCheckbox->setChecked(options.force_graphics_engine);
    ui_->graphicsEnginesComboBox->setCurrentIndex(options.graphics_engine);
    ui_->graphicsEnginesComboBox->setEnabled(options.force_graphics_engine);
}

void SettingsDialog::LoadOtserv() {
    const fire::OtservData otserv = fire::otserv();
    const QSignalBlocker block(ui_->otservLinksCheckbox);
    ui_->otservLinksCheckbox->setChecked(otserv.state == 1);
    ui_->otservLinksCheckbox->setVisible(otserv.show_checkbox);
    ui_->otservCaption->setText(property("otservOtherText").toString().arg(ToQ(otserv.other)));
    ui_->otservCaption->setVisible(otserv.show_other);
    ui_->useForOtservButton->setVisible(otserv.show_other);
}

void SettingsDialog::SaveOptions() {
    fire::OptionsData options = fire::options();
    options.separate_settings_folder = ui_->storeClientConfigSeparateCheckbox->isChecked();
    options.force_graphics_engine = ui_->forceGraphicsEngineCheckbox->isChecked();
    options.graphics_engine = static_cast<std::uint8_t>(ui_->graphicsEnginesComboBox->currentIndex());
    fire::set_options(options);
}

void SettingsDialog::AddClient() {
    ClientDialog dialog(this);
    if (dialog.exec() == QDialog::Accepted) {
        LoadClients();
    }
}

void SettingsDialog::EditClient() {
    const QString version = SelectedVersion();
    if (version.isEmpty()) {
        return;
    }

    ClientDialog dialog(this, version, SelectedPath());
    if (dialog.exec() == QDialog::Accepted) {
        LoadClients();
    }
}

void SettingsDialog::RemoveClient() {
    const QString version = SelectedVersion();
    if (!version.isEmpty()) {
        fire::remove_client(ToRust(version));
        LoadClients();
    }
}

QString SettingsDialog::SelectedVersion() const {
    const QList<QTableWidgetItem*> selected = ui_->clientsTable->selectedItems();
    return selected.isEmpty() ? QString() : ui_->clientsTable->item(selected.first()->row(), 0)->text();
}

QString SettingsDialog::SelectedPath() const {
    const QList<QTableWidgetItem*> selected = ui_->clientsTable->selectedItems();
    return selected.isEmpty()
               ? QString()
               : ui_->clientsTable->item(selected.first()->row(), 1)->data(Qt::UserRole).toString();
}
