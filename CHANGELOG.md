# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- Initial project structure: overlay window, wgpu renderer, Liquid Glass shader
- Activation zone: cursor polling via GetCursorPos, 125 Hz idle loop
- Modules: Media (SMTC), Volume (WASAPI), Microphone (WASAPI)
- Config system with hot-reload (config.toml at %APPDATA%\Isla)
- Glass levels: Performance (flat tint), Basic (DWM acrylic), High (screen capture)
- Single-instance guard via Win32 named mutex
- Autostart support via HKCU Run registry key

[Unreleased]: https://github.com/Edgard007/isla/compare/HEAD...HEAD
