#pragma once

#include <QObject>
#include <QString>

class QLocalServer;

// One app per user: a second start asks the first to show its window and exits.
class SingleInstance : public QObject {
    Q_OBJECT

public:
    explicit SingleInstance(QObject* parent = nullptr);
    ~SingleInstance() override;

    // True when this process is the first one; otherwise the first one has been asked to show itself.
    bool Claim();

signals:
    void ShowRequested();

private:
    void Listen();

    QString name_;
    QLocalServer* server_ = nullptr;
    void* mutex_ = nullptr;
};
