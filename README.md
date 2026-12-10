# Fire IP Changer

Tibia IP changer for Open Tibia servers: classic clients (7.7 to 10.x) and Tibia 11+.

Status: 0.1.0, the first release.

Runs on Windows 10 and 11 (x64).

Fire IP Changer is not affiliated with or endorsed by CipSoft. It writes to the memory of the Tibia clients it
starts or re-points, and is meant for Open Tibia servers only; don't use it on the official servers.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/main-window-light.png">
  <img alt="The main window" src="docs/images/main-window.png">
</picture>

## Using it

Unzip the release anywhere and run `fire-ip-changer.exe`; there is no installer.

1. Open **Settings** (the gear) and add your Tibia clients: choose each client's `Tibia.exe` (7.7 to 10.x)
   or `client.exe` (Tibia 11 and newer). The version of classic clients is detected for you.
2. Type the server in the main window: `host` or `host:port` for classic clients (port 7171 by default), or the
   server's login URL for Tibia 11 and newer. The star keeps a server in your favorites; the list also holds
   the last ten servers you used, and Delete removes the highlighted one while the list is open.
3. **Launch new** starts a client already pointed at the server. **Apply** points a classic client that is
   already running; the arrow next to it lists every running client of that version.

Links such as `otserv://host/7171/8.60` on server sites open the right client when Fire IP Changer handles
them (Settings → General). A link carries no login URL, so for Tibia 11 and newer it uses your favorite login
URL on the same host. With "Run at Windows startup" on, the app starts in the notification area.

Settings are kept in `%LOCALAPPDATA%\Fire IP Changer\config.toml`. To carry the app on a USB stick, put an
empty `config.toml` next to `fire-ip-changer.exe`; it then keeps its settings there and changes nothing in the
registry on its own (you can still turn on otserv:// links and Windows startup in Settings).

## Screenshots

| | Dark | Light |
| --- | --- | --- |
| Server list | ![Server list](docs/images/server-list.png) | ![Server list, light theme](docs/images/server-list-light.png) |
| Settings | ![Settings](docs/images/settings.png) | ![Settings, light theme](docs/images/settings-light.png) |
| Adding a client | ![Adding a client](docs/images/client-dialog.png) | ![Adding a client, light theme](docs/images/client-dialog-light.png) |

The app follows the Windows light or dark mode.

## Antivirus and SmartScreen

The executable is not code-signed, so Windows SmartScreen may warn the first time you run it ("More info" →
"Run anyway"). Some antivirus programs also flag IP changers in general, because pointing a client at a
server means starting it suspended and writing to its memory. The source is all here; build it yourself (see
below) if you would rather not trust a download.

## Building

You need Visual Studio 2022 or newer with the C++ desktop workload, Rust (through rustup) and Qt 6.8 or newer
for MSVC x64.

```powershell
$env:FIRE_QT_DIR = 'C:/Qt/6.12.1/msvc2022_64'
scripts/build.ps1 -Preset release     # or -Preset dev, with debug symbols
scripts/package.ps1                   # zip with the exe and its DLLs in dist/
```

There is no Debug preset: Rust links the release C runtime, so the C++ side has to as well.

## License

[MIT](LICENSE). Third-party components are listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
