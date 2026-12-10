#pragma once

// Text crossing the bridge: Rust strings are UTF-8, Qt's are UTF-16.

#include <QString>
#include <string>

#include "rust/cxx.h"

inline QString ToQ(const rust::String& text) {
    return QString::fromUtf8(text.data(), static_cast<qsizetype>(text.size()));
}

inline std::string ToRust(const QString& text) { return text.toStdString(); }
