#include "main_window.h"

#include <QAbstractButton>
#include <QAbstractItemView>
#include <QApplication>
#include <QCloseEvent>
#include <QEvent>
#include <QFont>
#include <QGuiApplication>
#include <QIcon>
#include <QKeyEvent>
#include <QLineEdit>
#include <QMenu>
#include <QMouseEvent>
#include <QPainter>
#include <QPen>
#include <QScreen>
#include <QShortcut>
#include <QStyleOptionViewItem>
#include <QStyledItemDelegate>
#include <QtConcurrent/QtConcurrentRun>
#include <string>

#include "fire_bridge_cxx/lib.h"
#include "rust_text.h"
#include "ui_mainwindow.h"

namespace {

const QIcon& StarIcon() {
    static const QIcon icon(QStringLiteral(":/icons/star.svg"));
    return icon;
}

// The star in a list row. A row's icon is drawn in Selected mode while the row is highlighted, and the style
// tints an icon that has no image of its own for that mode; the star keeps its colour instead.
const QIcon& ListStarIcon() {
    static const QIcon icon = [] {
        QIcon star(QStringLiteral(":/icons/star.svg"));
        star.addFile(QStringLiteral(":/icons/star.svg"), QSize(), QIcon::Selected);
        return star;
    }();
    return icon;
}

constexpr int kFavoriteRole = Qt::UserRole + 1;

// Draws the rows of a combo box list. Separators become a line (the Windows 11 style leaves them blank) and a
// favorite gets its star at the end of the row, where the style keeps room for it and shortens a long
// address. The star is not the item's own icon because a combo box also shows the current item's icon in its
// edit field.
class ComboListDelegate final : public QStyledItemDelegate {
public:
    using QStyledItemDelegate::QStyledItemDelegate;

    void paint(QPainter* painter, const QStyleOptionViewItem& option,
               const QModelIndex& index) const override {
        if (!IsSeparator(index)) {
            QStyledItemDelegate::paint(painter, option, index);
            return;
        }

        // A faint line in the text colour reads the same on light and dark themes.
        QColor line = option.palette.color(QPalette::Text);
        line.setAlphaF(0.2F);
        const int y = option.rect.center().y();
        painter->save();
        painter->setPen(QPen(line, 0));
        painter->drawLine(option.rect.left() + 8, y, option.rect.right() - 8, y);
        painter->restore();
    }

    QSize sizeHint(const QStyleOptionViewItem& option, const QModelIndex& index) const override {
        const QSize size = QStyledItemDelegate::sizeHint(option, index);
        return IsSeparator(index) ? QSize(size.width(), 9) : size;
    }

protected:
    void initStyleOption(QStyleOptionViewItem* option, const QModelIndex& index) const override {
        QStyledItemDelegate::initStyleOption(option, index);
        if (index.data(kFavoriteRole).toBool()) {
            option->features |= QStyleOptionViewItem::HasDecoration;
            option->icon = ListStarIcon();
            option->decorationSize = QSize(16, 16);
            option->decorationPosition = QStyleOptionViewItem::Right;
        }
    }

private:
    // How QComboBox::insertSeparator() marks its rows.
    static bool IsSeparator(const QModelIndex& index) {
        return index.data(Qt::AccessibleDescriptionRole).toString() == QLatin1String("separator");
    }
};

}  // namespace

MainWindow::MainWindow(QWidget* parent) : QWidget(parent), ui_(std::make_unique<Ui::MainWindow>()) {
    ui_->setupUi(this);
    setWindowFlag(Qt::WindowMaximizeButtonHint, false);
    // QComboBox does not draw its placeholder when it is editable; its line edit does.
    ui_->serverBox->lineEdit()->setPlaceholderText(ui_->serverBox->placeholderText());
    add_client_text_ = ui_->versionBox->itemText(ui_->versionBox->count() - 1);

    // The menu is opened by hand rather than attached with setMenu(): an attached menu makes the style draw
    // its own menu indicator next to the arrow. It opens under the arrow, right edges aligned, so it stays
    // over the window, or above the arrow when there is no room below.
    apply_menu_ = new QMenu(this);
    apply_menu_->installEventFilter(this);
    connect(ui_->applyMenuButton, &QToolButton::clicked, this, [this] {
        FillApplyMenu();
        if (apply_menu_->isEmpty()) {
            // The client closed since the buttons were last updated.
            Refresh();
            return;
        }

        QToolButton* arrow = ui_->applyMenuButton;
        const QSize menu = apply_menu_->sizeHint();
        const QPoint below = arrow->mapToGlobal(QPoint(arrow->width() - menu.width(), arrow->height()));
        // The screen under the arrow, which is not the window's when the window spans two monitors.
        const QScreen* screen = QGuiApplication::screenAt(arrow->mapToGlobal(arrow->rect().center()));
        const QRect area = (screen != nullptr ? screen : arrow->screen())->availableGeometry();
        const bool fits_below = below.y() + menu.height() - 1 <= area.bottom();
        apply_menu_->popup(fits_below ? below : below - QPoint(0, arrow->height() + menu.height()));
    });
    // Alt+Down and F4 open the menu from Apply or the arrow, as they open the list of a combo box.
    QWidget* const menu_buttons[] = {ui_->applyButton, ui_->applyMenuButton};
    for (QWidget* button : menu_buttons) {
        for (const QKeySequence& keys : {QKeySequence(Qt::ALT | Qt::Key_Down), QKeySequence(Qt::Key_F4)}) {
            auto* open_menu = new QShortcut(keys, button, nullptr, nullptr, Qt::WidgetShortcut);
            connect(open_menu, &QShortcut::activated, ui_->applyMenuButton, &QToolButton::click);
        }
    }

    connect(ui_->serverBox->lineEdit(), &QLineEdit::textChanged, this, [this] {
        last_result_ = {};
        Refresh();
    });
    connect(ui_->serverBox->lineEdit(), &QLineEdit::returnPressed, this, &MainWindow::TriggerDefault);
    ui_->serverBox->view()->installEventFilter(this);
    for (QComboBox* box : {ui_->serverBox, ui_->versionBox}) {
        box->setItemDelegate(new ComboListDelegate(box));
    }
    ui_->versionBox->view()->installEventFilter(this);
    ui_->versionBox->view()->viewport()->installEventFilter(this);
    connect(ui_->favoriteButton, &QToolButton::clicked, this, [this] {
        fire::toggle_favorite(ToRust(Server()));
        PullNotice();
        ReloadServers(Server());
        Refresh();
    });
    connect(ui_->versionBox, &QComboBox::activated, this, &MainWindow::OnVersionActivated);
    connect(ui_->launchButton, &QPushButton::clicked, this, [this] { StartAction(true, 0); });
    connect(ui_->applyButton, &QPushButton::clicked, this, [this] { StartAction(false, 0); });
    connect(ui_->settingsButton, &QToolButton::clicked, this, &MainWindow::SettingsRequested);
    connect(&watcher_, &QFutureWatcher<ActionOutcome>::finished, this, [this] {
        const ActionOutcome outcome = watcher_.result();
        busy_ = false;
        const fire::StatusData status = fire::notice_status(ToRust(outcome.text), outcome.ok);
        last_result_ = {status.kind, ToQ(status.text), ToQ(status.label)};
        PullNotice();
        ReloadServers(Server());
        Refresh();
        emit ActionFinished(outcome.ok, outcome.text);
    });

    PullNotice();
    const rust::Vec<fire::ServerItem> servers = fire::servers();
    ReloadServers(servers.empty() ? QString() : ToQ(servers[0].address));
    ReloadVersions();
    Refresh();
}

MainWindow::~MainWindow() = default;

void MainWindow::PullNotice() {
    const QString notice = ToQ(fire::take_notice());
    if (!notice.isEmpty()) {
        const fire::StatusData status = fire::notice_status(ToRust(notice), false);
        last_result_ = {status.kind, ToQ(status.text), ToQ(status.label)};
    }
}

void MainWindow::Reload() {
    last_result_ = {};
    PullNotice();
    ReloadServers(Server());
    ReloadVersions();
    Refresh();
}

void MainWindow::TriggerDefault() {
    // The tray calls this while the window may have been hidden since startup, so the button states could
    // describe clients that have opened or closed since.
    Refresh();
    if (ui_->applyButton->isEnabled()) {
        StartAction(false, 0);
    } else if (ui_->launchButton->isEnabled()) {
        StartAction(true, 0);
    } else {
        emit ActionFinished(false, ui_->statusLabel->text());
    }
}

void MainWindow::changeEvent(QEvent* event) {
    // Clients may have started or closed while the window was in the background.
    if (event->type() == QEvent::ActivationChange && isActiveWindow()) {
        Refresh();
    }
    QWidget::changeEvent(event);
}

void MainWindow::closeEvent(QCloseEvent* event) {
    // Started with Windows, the app keeps running in the notification area; otherwise closing quits.
    if (fire::options().run_at_startup) {
        hide();
        event->ignore();
        return;
    }

    QApplication::quit();
}

bool MainWindow::eventFilter(QObject* watched, QEvent* event) {
    // "Add client…" must be picked in the open list; the wheel or arrow keys only pass over it.
    const bool picked_in_list =
        (watched == ui_->versionBox->view()->viewport() && event->type() == QEvent::MouseButtonRelease) ||
        (watched == ui_->versionBox->view() && event->type() == QEvent::KeyPress &&
         (static_cast<QKeyEvent*>(event)->key() == Qt::Key_Return ||
          static_cast<QKeyEvent*>(event)->key() == Qt::Key_Enter));
    if (picked_in_list) {
        add_client_picked_ = true;
    }
    if (watched == ui_->serverBox->view() && event->type() == QEvent::KeyPress &&
        static_cast<QKeyEvent*>(event)->key() == Qt::Key_Delete) {
        const QModelIndex index = ui_->serverBox->view()->currentIndex();
        if (index.isValid()) {
            const QString text = index.data().toString();
            ui_->serverBox->hidePopup();
            fire::remove_server(ToRust(text));
            PullNotice();
            ReloadServers(Server());
            Refresh();
            return true;
        }
    }

    // A click on the arrow while its menu is open only closes the menu. Without this, Qt replays the press
    // to the arrow once the menu closes, and the menu opens again (setMenu() would have handled it).
    if (watched == apply_menu_ && event->type() == QEvent::MouseButtonPress) {
        const QToolButton* arrow = ui_->applyMenuButton;
        const QRect arrow_area(arrow->mapToGlobal(QPoint(0, 0)), arrow->size());
        apply_menu_->setAttribute(Qt::WA_NoMouseReplay,
                                  arrow_area.contains(static_cast<QMouseEvent*>(event)->globalPosition().toPoint()));
    }

    return QWidget::eventFilter(watched, event);
}

void MainWindow::keyPressEvent(QKeyEvent* event) {
    // The window is not a dialog, so its default button does not take Enter by itself. The server field
    // handles Enter on its own, and a focused button keeps Enter for itself.
    const QWidget* focus = focusWidget();
    const bool enter = event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter;
    if (enter && event->modifiers() == Qt::NoModifier && focus != ui_->serverBox->lineEdit() &&
        qobject_cast<const QAbstractButton*>(focus) == nullptr) {
        TriggerDefault();
        return;
    }

    QWidget::keyPressEvent(event);
}

void MainWindow::ReloadServers(const QString& keep) {
    // Rebuilding the list rewrites the edit text; that is not the user typing.
    const QSignalBlocker block(ui_->serverBox);
    const QSignalBlocker block_edit(ui_->serverBox->lineEdit());
    const QString text = keep;
    ui_->serverBox->clear();
    const rust::Vec<fire::ServerItem> servers = fire::servers();
    bool had_favorite = false;
    for (const fire::ServerItem& server : servers) {
        if (!server.favorite && had_favorite) {
            ui_->serverBox->insertSeparator(ui_->serverBox->count());
            had_favorite = false;
        }

        had_favorite = had_favorite || server.favorite;
        ui_->serverBox->addItem(ToQ(server.address));
        ui_->serverBox->setItemData(ui_->serverBox->count() - 1, server.favorite, kFavoriteRole);
        // The list shortens long addresses; the tooltip shows the whole one.
        ui_->serverBox->setItemData(ui_->serverBox->count() - 1, ToQ(server.address), Qt::ToolTipRole);
    }

    ui_->serverBox->setCurrentIndex(-1);
    ui_->serverBox->setEditText(text);
}

void MainWindow::ReloadVersions() {
    const QSignalBlocker block(ui_->versionBox);
    ui_->versionBox->clear();
    for (const fire::ClientItem& client : fire::clients()) {
        ui_->versionBox->addItem(ToQ(client.version));
    }
    if (ui_->versionBox->count() > 0) {
        ui_->versionBox->insertSeparator(ui_->versionBox->count());
    }
    ui_->versionBox->addItem(add_client_text_);
    const int selected = ui_->versionBox->findText(ToQ(fire::selected_version()));
    ui_->versionBox->setCurrentIndex(selected >= 0 ? selected : 0);
}

void MainWindow::OnVersionActivated(int index) {
    const bool picked = add_client_picked_;
    add_client_picked_ = false;
    if (index == ui_->versionBox->count() - 1) {
        // "Add client…" is an action, not a version: go back to the selected one, and open the dialog only
        // when the user chose it.
        ReloadVersions();
        if (picked) {
            emit AddClientRequested();
        }
        return;
    }

    fire::select_version(ToRust(Version()));
    last_result_ = {};
    Refresh();
}

QString MainWindow::Server() const { return ui_->serverBox->currentText().trimmed(); }

QString MainWindow::Version() const {
    const int index = ui_->versionBox->currentIndex();
    return index >= 0 && index < ui_->versionBox->count() - 1 ? ui_->versionBox->currentText() : QString();
}

void MainWindow::Refresh() {
    const QString server = Server();
    const QString version = Version();

    bool favorite = false;
    for (const fire::ServerItem& item : fire::servers()) {
        favorite = favorite || (item.favorite && ToQ(item.address) == server);
    }
    // Only a server can be starred; a favorite can always be unstarred.
    ui_->favoriteButton->setEnabled(favorite || fire::is_server_address(ToRust(server)));
    ui_->favoriteButton->setIcon(favorite ? StarIcon()
                                          : QIcon(StarIcon().pixmap(16, 16, QIcon::Disabled)));
    const QString favorite_label = ToQ(fire::favorite_label(favorite));
    ui_->favoriteButton->setToolTip(favorite_label);
    ui_->favoriteButton->setAccessibleName(favorite_label);

    const QString error = ToQ(fire::server_error(ToRust(server), ToRust(version)));
    const bool has_client = !version.isEmpty();
    const bool modern = has_client && fire::is_modern(ToRust(version));
    const bool running = has_client && !modern && !fire::running(ToRust(version)).empty();
    const bool can_launch = !busy_ && has_client && error.isEmpty();
    const bool can_apply = can_launch && running;
    ui_->launchButton->setEnabled(can_launch);
    ui_->applyButton->setEnabled(can_apply);
    ui_->applyMenuButton->setEnabled(can_apply);
    ui_->applyButton->setDefault(can_apply);
    ui_->launchButton->setDefault(!can_apply);

    if (busy_) {
        return;
    }

    if (!error.isEmpty() && has_client) {
        const fire::StatusData status = fire::notice_status(ToRust(error), false);
        ShowStatus({status.kind, ToQ(status.text), ToQ(status.label)});
    } else if (!last_result_.text.isEmpty()) {
        ShowStatus(last_result_);
    } else {
        const fire::StatusData status = fire::main_status(ToRust(version));
        ShowStatus({status.kind, ToQ(status.text), ToQ(status.label)});
    }
}

void MainWindow::ShowStatus(const StatusLine& status) {
    ui_->statusLabel->setText(status.text);
    const char* icon = status.kind == 1 ? ":/icons/checkmark-circle.svg"
                       : status.kind == 2 ? ":/icons/warning.svg"
                                          : nullptr;
    ui_->statusIcon->setVisible(icon != nullptr);
    if (icon != nullptr) {
        ui_->statusIcon->setPixmap(QIcon(QString::fromLatin1(icon)).pixmap(16, 16));
        ui_->statusIcon->setAccessibleName(status.label);
    }
}

void MainWindow::FillApplyMenu() {
    apply_menu_->clear();
    for (const fire::RunningItem& item : fire::running(ToRust(Version()))) {
        QAction* action = apply_menu_->addAction(ToQ(item.label));
        const std::uint32_t pid = item.pid;
        connect(action, &QAction::triggered, this, [this, pid] { StartAction(false, pid); });
        if (item.is_default) {
            apply_menu_->setDefaultAction(action);
        }
    }
}

void MainWindow::StartAction(bool launching, std::uint32_t pid) {
    if (busy_ || Version().isEmpty()) {
        return;
    }

    busy_ = true;
    const std::string version = Version().toStdString();
    const std::string server = Server().toStdString();
    ShowStatus({3, ToQ(fire::progress_text(launching, version)), QString()});
    Refresh();
    watcher_.setFuture(QtConcurrent::run([launching, pid, version, server] {
        const fire::ActionResult result =
            launching ? fire::launch(version, server) : fire::apply(pid, version, server);
        return ActionOutcome{result.ok, ToQ(result.text)};
    }));
}
