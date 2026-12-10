#include "single_instance.h"

#include <windows.h>

#include <QCryptographicHash>
#include <QLocalServer>
#include <QLocalSocket>
#include <QThread>

namespace {

constexpr int kTimeoutMs = 500;
constexpr int kAttempts = 6;
const QByteArray kShow = QByteArrayLiteral("show");

}  // namespace

SingleInstance::SingleInstance(QObject* parent) : QObject(parent) {
    // Pipe names are machine-wide, so the name is tied to the user.
    const QByteArray user =
        qEnvironmentVariable("USERDOMAIN").toUtf8() + '\\' + qEnvironmentVariable("USERNAME").toUtf8();
    name_ = QStringLiteral("fire-ip-changer-") +
            QString::fromLatin1(QCryptographicHash::hash(user, QCryptographicHash::Sha256).toHex().left(16));
}

SingleInstance::~SingleInstance() {
    if (mutex_ != nullptr) {
        CloseHandle(mutex_);
    }
}

bool SingleInstance::Claim() {
    // The mutex decides atomically, even when the startup entry and a manual start race at sign-in.
    const std::wstring mutex_name = L"Local\\" + name_.toStdWString();
    mutex_ = CreateMutexW(nullptr, FALSE, mutex_name.c_str());
    if (mutex_ != nullptr && GetLastError() != ERROR_ALREADY_EXISTS) {
        Listen();
        return true;
    }

    // Let the first instance take the foreground; Windows would otherwise only flash its taskbar button.
    AllowSetForegroundWindow(ASFW_ANY);
    for (int attempt = 0; attempt < kAttempts; ++attempt) {
        QLocalSocket socket;
        socket.connectToServer(name_);
        if (socket.waitForConnected(kTimeoutMs)) {
            socket.write(kShow);
            socket.waitForBytesWritten(kTimeoutMs);
            break;
        }

        QThread::msleep(100);  // the first instance may still be starting its server
    }

    return false;
}

void SingleInstance::Listen() {
    // A server left behind by a crashed instance would make listen() fail.
    QLocalServer::removeServer(name_);
    server_ = new QLocalServer(this);
    server_->setSocketOptions(QLocalServer::UserAccessOption);
    connect(server_, &QLocalServer::newConnection, this, [this] {
        QLocalSocket* client = server_->nextPendingConnection();
        connect(client, &QLocalSocket::readyRead, this, [this, client] {
            if (client->readAll() == kShow) {
                emit ShowRequested();
            }
            client->disconnectFromServer();
        });
        connect(client, &QLocalSocket::disconnected, client, &QObject::deleteLater);
    });
    // Without the server a second start can no longer bring this window forward, but this instance still
    // owns the mutex, so it keeps running.
    server_->listen(name_);
}
