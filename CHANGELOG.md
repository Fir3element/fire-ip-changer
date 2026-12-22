# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.1] - 2026-12-22

### Fixed

- 32-bit builds of Tibia 11 and newer, such as 13.10, were taken for classic clients and refused a login URL.
- When a client's executable is missing or is not a Tibia client, the main window says so instead of
  complaining about the server address.

## [0.1.0] - 2026-12-10

### Added

- Point classic Tibia clients (7.7 to 10.x) at an Open Tibia server, at launch or while they run: RSA key,
  login servers and the single-instance check, in memory only.
- Launch Tibia 11 and newer pointed at a server's login URL, with the OpenTibia RSA key.
- Favorite and recent servers, a client list with version detection, and portable or per-user settings.
- Notification-area icon, start with Windows, and `otserv://` links.
- Self-contained Windows zip (`scripts/package.ps1`).

[Unreleased]: https://github.com/Fir3element/fire-ip-changer/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/Fir3element/fire-ip-changer/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/Fir3element/fire-ip-changer/releases/tag/v0.1.0
