#include <windows.h>

#include <QApplication>
#include <QMessageBox>
#include <QStringList>
#include <string>
#include <string_view>

#include "client_dialog.h"
#include "fire_bridge_cxx/lib.h"
#include "main_window.h"
#include "rust_text.h"
#include "settings_dialog.h"
#include "single_instance.h"
#include "tray.h"

namespace {

// The app is built for the GUI subsystem, so it has no console of its own. Under a pipe (ctest, scripts)
// the inherited handle works as is; started from a terminal, it attaches to the parent's console.
void PrintLine(const std::string& text) {
    HANDLE out = GetStdHandle(STD_OUTPUT_HANDLE);
    if (out == nullptr || out == INVALID_HANDLE_VALUE) {
        if (!AttachConsole(ATTACH_PARENT_PROCESS)) {
            return;
        }

        out = CreateFileW(L"CONOUT$", GENERIC_WRITE, FILE_SHARE_WRITE, nullptr, OPEN_EXISTING, 0, nullptr);
        if (out == INVALID_HANDLE_VALUE) {
            return;
        }
    }

    const std::string line = text + "\n";
    DWORD written = 0;
    WriteFile(out, line.data(), static_cast<DWORD>(line.size()), &written, nullptr);
}

bool HasArgument(int argc, char* argv[], std::string_view name) {
    for (int i = 1; i < argc; ++i) {
        if (name == argv[i]) {
            return true;
        }
    }

    return false;
}

// `--link <url>` (how the otserv:// registration starts the app), or a bare otserv:// argument.
QString LinkArgument(const QStringList& arguments) {
    for (qsizetype i = 1; i < arguments.size(); ++i) {
        if (arguments[i] == QStringLiteral("--link") && i + 1 < arguments.size()) {
            return arguments[i + 1];
        }

        if (arguments[i].startsWith(QStringLiteral("otserv://"), Qt::CaseInsensitive)) {
            return arguments[i];
        }
    }

    return {};
}

// Opens a link without any window of its own, like a protocol handler should.
int OpenLink(const QString& url) {
    const fire::ActionResult result = fire::open_link(ToRust(url));
    if (!result.ok) {
        QMessageBox::warning(nullptr, ToQ(fire::tray_text(0)), ToQ(result.text));
    }
    return result.ok ? 0 : 1;
}

}  // namespace

int main(int argc, char* argv[]) {
    if (HasArgument(argc, argv, "--version")) {
        PrintLine("Fire IP Changer " + std::string(fire::app_version()));
        return 0;
    }

    QApplication app(argc, argv);
    QApplication::setStyle(QStringLiteral("windows11"));
    fire::session_open();

    const QStringList arguments = QApplication::arguments();
    if (const QString link = LinkArgument(arguments); !link.isEmpty()) {
        return OpenLink(link);
    }

    SingleInstance instance;
    if (!instance.Claim()) {
        return 0;
    }

    fire::first_run_setup();
    // The window may hide to the notification area; Exit in the tray menu ends the app.
    QApplication::setQuitOnLastWindowClosed(false);

    MainWindow window;
    QObject::connect(&window, &MainWindow::SettingsRequested, &window, [&window] {
        SettingsDialog(&window).exec();
        window.Reload();
    });
    QObject::connect(&window, &MainWindow::AddClientRequested, &window, [&window] {
        ClientDialog(&window).exec();
        window.Reload();
    });
    Tray tray(&window);
    QObject::connect(&instance, &SingleInstance::ShowRequested, &window, [&window] {
        window.show();
        window.setWindowState(window.windowState() & ~Qt::WindowMinimized);
        window.raise();
        window.activateWindow();
    });
    if (!arguments.contains(QStringLiteral("--tray"))) {
        window.show();
    }
    return QApplication::exec();
}
