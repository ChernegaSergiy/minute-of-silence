<div align="center">

<img src="public/logo-squircle.svg" alt="Minute of Silence" width="160" height="160" />

# Minute of Silence

*A desktop app for Ukraine's daily moment of silence.*

[![minute-of-silence](https://snapcraft.io/minute-of-silence/badge.svg)](https://snapcraft.io/minute-of-silence)
[![CI](https://github.com/ChernegaSergiy/minute-of-silence/actions/workflows/ci.yml/badge.svg)](https://github.com/ChernegaSergiy/minute-of-silence/actions)
[![License: CSSM Unlimited License v2.0](https://img.shields.io/badge/License-CSSM%20Unlimited%20License%20v2.0-blue.svg?logo=opensourceinitiative)](LICENSE)

[Screenshots](#screenshots) · [Features](#features) · [Installation](#installation) · [Building](#building-from-source) · [Contributing](#contributing)

---

</div>

**Minute of Silence** is a lightweight desktop application built with [Tauri 2](https://tauri.app) (Rust + TypeScript) that runs silently in the system tray and accurately triggers the daily ceremony at 09:00 using NTP time correction. Upon activation, it automatically pauses background media, plays the audio you set up in the ceremony constructor, and seamlessly restores playback afterward, offering flexible control through persistent settings and a convenient one-shot skip option.

## Screenshots

| Main Settings | Audio Settings |
| :---: | :---: |
| ![Main Settings Tab](docs/images/01-settings-main.png) | ![Audio Settings](docs/images/03-settings-audio.png) |
| **Theme Collage** | **About Tab** |
| ![Theme Collage](docs/images/00-theme-collage.png) | ![About Tab](docs/images/02-about-tab.png) |
| **Changelog Tab** | **Active Ceremony Overlay** |
| ![Changelog Tab](docs/images/05-changelog-tab.png) | ![Active Ceremony Overlay](docs/images/04-active-overlay.png) |

## Features

- **Automatic Daily Activation**: Activates at 09:00 with NTP time correction.
- **Ceremony Constructor**: Build the ceremony from an optional opening bell, an optional announcement, a metronome or one minute of silence, and an optional closing ending, bell or national anthem. Options the selected voice cannot play are disabled.
- **Voice Selection**: Five announcer voices available (original, Vshanui organization voices, Radio BG, Vinnytsia city system).
- **Media Management**: Pauses Spotify, browser video, VLC, and other players before the ceremony (supports MPRIS on Linux).
- **Visual Status**: A visual overlay with an animated candle and progress ring is displayed during the ceremony.
- **Skip Next**: Suppresses a single upcoming activation via the tray menu or the main window.
- **Post-Sleep Handling**: If the system wakes from sleep after 09:00, a configurable grace window decides whether to activate late or skip.
- **Persistent Settings**: Stored as JSON in the platform config directory; no registry writes.
- **Autostart on Login**: Can be registered for autostart via the settings menu.
- **Structured Logging**: Log files written to the platform log directory.

## Voice Selection

| # | Voice | Description |
| --- | --- | --- |
| 1 | Bohdan Hdal | Original voice with "Slava Ukrajini" ending |
| 2 | Sonia Sotnyk | Voice from Vshanui with "Slava Ukrajini" ending |
| 3 | Dania Khomutovskyi | Voice from Vshanui with "Slava Ukrajini" ending |
| 4 | Radio BG | Audio recording from Grinchenko University Radio (announcement and ending available) |
| 5 | Vinnytsia (city alert) | Recording from the Vinnytsia city announcement system (announcement only, no ending) |

## Installation

### Windows

[![Get it from Microsoft](https://get.microsoft.com/images/en-us%20dark.svg)](https://apps.microsoft.com/detail/9N6P3X0KDD5W)

Alternatively, you can download the `.msi` or `.exe` installer from the [Releases](https://github.com/ChernegaSergiy/minute-of-silence/releases) page. The application will start in the system tray, and autostart can be enabled in the settings.

### Linux (Ubuntu / Debian)

<a href="https://snapcraft.io/minute-of-silence">
  <img alt="Get it from the Snap Store" src="https://snapcraft.io/static/images/badges/en/snap-store-black.svg" width="180">
</a>

```bash
# Debian package
sudo dpkg -i Minute.of.Silence_0.12.4_amd64.deb

# AppImage
chmod +x Minute.of.Silence_0.12.4_amd64.AppImage
./Minute.of.Silence_0.12.4_amd64.AppImage
```

## Building from Source

### Prerequisites

| Tool | Minimum version |
| --- | --- |
| Rust | 1.92 |
| Node.js | 20 LTS |
| Tauri CLI | 2.x |

Install the Tauri CLI:

```bash
npm install -g @tauri-apps/cli
```

**Linux only** — install required system libraries:

```bash
sudo apt-get install -y \
  libwebkit2gtk-4.1-dev libappindicator3-dev \
  librsvg2-dev patchelf libasound2-dev

# Fedora:
# sudo dnf install -y \
#   webkit2gtk4.1-devel libappindicator-gtk3-devel \
#   librsvg2-devel patchelf alsa-lib-devel
```

### Development

```bash
git clone https://github.com/ChernegaSergiy/minute-of-silence.git
cd minute-of-silence
npm install
npm run tauri dev
```

### Release build

```bash
npm run tauri build
```

#### Flatpak
To build and install the Flatpak package locally:

```bash
# Install flatpak-builder if needed (example for Fedora/Ubuntu)
sudo dnf install flatpak-builder 
# or: sudo apt install flatpak-builder

# Initialize required submodules
git submodule update --init

# Build and install locally
flatpak-builder --user --install --force-clean --ccache build-dir flatpak/ua.pp.khvylyna.MinuteOfSilence.yml
```

#### Windows (MSIX)
The application is distributed as an **MSIX package** to support native Windows features. To build and sign the package manually:

1. **Assemble the Bundle**:
   Collect the binary, manifest, and resources (audio and localized PRI files) into a single folder:
   ```powershell
   # Create directory structure
   New-Item -ItemType Directory -Path dist\msix\audio -Force

   # Copy manifest and compiled binary
   copy appxmanifest.xml dist\msix\AppxManifest.xml
   copy src-tauri\target\release\MinuteOfSilence.exe dist\msix\

   # Copy audio and localized resources
   Copy-Item src-tauri\audio\*.ogg dist\msix\audio\
   Copy-Item -Path src-tauri\Strings -Destination dist\msix\Strings -Recurse -Force
   Copy-Item dist\msix\Strings\resources.pri dist\msix\resources.pri
   ```

2. **Package and Sign**:
   Windows requires signed packages. Use the [WinApp SDK CLI](https://github.com/microsoft/WinAppCli) tool to handle certificate generation and bundling in one step:
   ```powershell
   winapp package dist\msix --manifest AppxManifest.xml --output dist\minute-of-silence.msix --generate-cert --install-cert
   ```

> [!NOTE]
> The `--generate-cert` and `--install-cert` flags are only required for the first build on a new machine.

Artifacts are written to `src-tauri/target/release/bundle/`.

## Project Structure

```
minute-of-silence/
+-- crates/
|   +-- khvylyna-core/                       # Shared core domain, models, scheduler & contracts (no_std)
|   |   +-- src/
|   |   |   +-- bundle.rs                    # Import/export bundle serialization
|   |   |   +-- error.rs                     # Configuration and validation errors
|   |   |   +-- lib.rs                       # Crate root and public exports
|   |   |   +-- models/                      # Domain data structures (settings, presets, dates, status)
|   |   |   +-- scheduler.rs                 # Pure scheduling, compensation, and window checks
|   |   |   \-- voices.rs                    # Audio asset manifest, durations, and block filtering
|   |   +-- Cargo.toml
|   |   \-- README.md
|   \-- khvylyna-pairing/                    # Authenticated, encrypted settings transfer
|       +-- src/                             # Pairing codes, key exchange, protocol and transport
|       +-- examples/                        # Pairing test vector generator
|       +-- tests/                           # Protocol tests and reference vectors
|       \-- Cargo.toml
+-- src/                                     # TypeScript frontend (Vite)
|   +-- components/                          # React tab and overlay components
|   |   +-- AboutTab.tsx                     # About application tab
|   |   +-- ChangelogTab.tsx                 # Changelog and version history UI
|   |   +-- DeviceDiscoveryCard.tsx          # Local device discovery, pairing and settings transfer
|   |   +-- Overlay.tsx                      # Active ceremony overlay component
|   |   +-- PersonalDatesTab.tsx             # Personal remembrance dates management
|   |   +-- SettingsTab.tsx                  # Main settings interface
|   |   +-- UpdateDialog.tsx                 # Update available dialog with progress tracking
|   |   \-- VoicePreview.tsx                 # Listen and stop button for the announcement voice
|   +-- hooks/                               # Custom React hooks
|   |   \-- useIdle.ts                       # User inactivity detection hook
|   +-- locales/                             # JSON translation files (UK, EN)
|   +-- utils/                               # Core utilities and services
|   |   +-- api.ts                           # Typed wrappers around Tauri IPC invoke()
|   |   +-- changelog.ts                     # Changelog parser/loader helper
|   |   +-- i18n.ts                          # Localization configuration
|   |   +-- nearbyDateSelection.ts           # Weighted proximity algorithm for personal dates
|   |   +-- presetBlocks.ts                  # Ceremony constructor slots mapped to the stored blocks
|   |   +-- presetBlocks.test.ts             # Ceremony block mapping tests
|   |   +-- settingsChanged.test.ts          # Unsaved settings detection tests
|   |   \-- settingsChanged.ts               # Unsaved settings detection
|   +-- App.tsx                              # Root container, layout, and event handlers
|   +-- main.tsx                             # React mounting entry point
|   +-- style.css                            # Custom global CSS overrides
|   +-- types.gen.ts                         # Generated TypeScript interfaces from khvylyna-core
|   \-- types.ts                             # Shared type definitions mirroring Rust
+-- src-tauri/
|   +-- android-template/                    # Native Android app, Kotlin tests and build templates
|   |   \-- app/src/main/                    # Kotlin ceremony service, alarms, playback, voice preview and volume routing
|   +-- locales/                             # Backend translations for tray menus and notifications
|   +-- Strings/                             # Localized Windows package resources
|   +-- capabilities/                        # Tauri v2 application permissions configuration
|   +-- src/
|   |   +-- app/                             # Tauri application modules
|   |   |   +-- mod.rs
|   |   |   +-- apng.rs                      # Pure-Rust APNG decoder for progress ring
|   |   |   +-- commands.rs                  # Tauri IPC command handlers
|   |   |   +-- notification_actions.rs      # Skip and restore actions from Android notifications
|   |   |   \-- tray.rs                      # System tray menu and setup
|   |   +-- core/                            # Runtime orchestration
|   |   |   +-- mod.rs
|   |   |   +-- audio.rs                     # Audio engine orchestration (rodio)
|   |   |   +-- ceremony.rs                  # Ceremony flow and state management
|   |   |   +-- mdns.rs                      # Local network device discovery
|   |   |   +-- peer_sync.rs                 # Encrypted settings transfer between paired devices
|   |   |   +-- receiving.rs                 # Session-scoped receiving and pairing codes
|   |   |   +-- ntp_service.rs               # NTP time synchronization and offset caching
|   |   |   +-- scheduler.rs                 # Precise daily scheduler check loop
|   |   |   +-- settings.rs                  # Application configuration load/save
|   |   |   \-- voice_preview.rs             # Desktop voice preview playback (rodio)
|   |   +-- platform/                        # OS-specific trait and implementations
|   |   |   +-- mod.rs                       # Platform selection logic
|   |   |   +-- windows/
|   |   |   |   +-- mod.rs
|   |   |   |   +-- autostart.rs             # Windows startup shortcuts management
|   |   |   |   +-- media.rs                 # Pause and resume Windows media sessions
|   |   |   |   +-- notifications.rs         # Windows MSIX toast notifications
|   |   |   |   +-- power.rs                 # Windows power state/sleep event handlers
|   |   |   |   +-- theme.rs                 # Windows system dark theme detection
|   |   |   |   \-- volume.rs                # Windows Endpoint volume controls API
|   |   |   +-- linux/
|   |   |   |   +-- mod.rs
|   |   |   |   +-- autostart.rs             # Linux autostart desktop entry generator
|   |   |   |   +-- media.rs                 # Linux MPRIS media controller via DBus
|   |   |   |   +-- theme.rs                 # Linux GSettings dark theme detection
|   |   |   |   \-- volume.rs                # Linux ALSA volume control API wrapper
|   |   |   +-- macos/
|   |   |   |   +-- mod.rs
|   |   |   |   +-- autostart.rs             # macOS autostart via tauri_plugin_autostart
|   |   |   |   +-- media.rs                 # Pause and resume macOS players via AppleScript
|   |   |   |   +-- now_playing.rs           # macOS now playing info via MediaPlayer framework
|   |   |   |   +-- now_playing.m            # Objective-C bridge for now-playing session detection
|   |   |   |   +-- theme.m                  # ObjC helper for system theme detection
|   |   |   |   +-- theme.rs                 # macOS system dark theme detection
|   |   |   |   \-- volume.rs                # macOS system volume controller API
|   |   |   \-- android/
|   |   |       +-- mod.rs
|   |   |       +-- audio.rs                 # Android audio playback via Kotlin MediaPlayer
|   |   |       +-- autostart.rs             # Android autostart boot receiver coordination
|   |   |       +-- bridge.rs                # Tauri JNI bridge bindings
|   |   |       +-- custom_tabs.rs           # Android custom tabs integration
|   |   |       +-- device.rs                # Android device information and system APIs
|   |   |       +-- headless.rs              # Android headless ceremony execution
|   |   |       +-- media.rs                 # Android media player audio focus management
|   |   |       +-- notification_actions.rs  # Android notification action handlers
|   |   |       +-- permission.rs            # Android runtime permissions management
|   |   |       +-- schedule.rs              # Android AlarmManager ceremony alarm scheduling
|   |   |       \-- volume.rs                # Android audio stream volume controls
|   |   +-- error.rs                         # Unified custom application error types
|   |   +-- state.rs                         # Thread-safe global application state
|   |   +-- main.rs                          # Rust entry point (forwarder)
|   |   \-- lib.rs                           # Tauri run block and event loops
|   +-- audio/                               # Built-in ceremony audio tracks (.ogg)
|   +-- tests/                               # Rust integration tests
|   +-- Cargo.toml                           # Rust/Cargo project dependency manifest
|   \-- tauri.conf.json                      # Tauri v2 application configuration file
+-- docs/
|   +-- architecture.md                      # System design and data flow
|   \-- images/                              # Documentation images (screenshots)
+-- public/                                  # Static assets (logo, etc.)
+-- .github/
|   +-- workflows/                           # CI, releases, Android builds and Linux packaging
|   +-- ISSUE_TEMPLATE/                      # Bug report and feature request forms
|   \-- dependabot.yml                       # Automated dependency updates
+-- flatpak/                                 # Flatpak manifest and application metadata
+-- snap/                                    # Snapcraft packaging and desktop assets
+-- Assets/                                  # Windows package icons and tile artwork
+-- appxmanifest.xml                         # Windows MSIX package manifest
+-- winapp.yaml                              # Windows packaging configuration
+-- CHANGELOG.yaml                           # Release entries and translation keys for the Changelog tab
+-- CHANGELOG.md
+-- CONTRIBUTING.md
\-- index.html                               # HTML entry point for the React app
```

## Contributing

Contributions are welcome and appreciated! Here's how you can contribute:

1. Fork the project
2. Create your feature branch (`git checkout -b feature/AmazingFeature`)
3. Commit your changes (`git commit -m 'Add some AmazingFeature'`)
4. Push to the branch (`git push origin feature/AmazingFeature`)
5. Open a Pull Request

Please make sure to update tests as appropriate and adhere to the existing coding style.

## License

This project is licensed under the CSSM Unlimited License v2.0 (CSSM-ULv2). See the [LICENSE](LICENSE) file for details.

## Acknowledgments

- Inspired by Bohdan Hdal's ["MemoryMinute" app](https://bohdan.com.ua/memoryminute)
