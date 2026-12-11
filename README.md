# Kybos

[![Русский](https://img.shields.io/badge/README-Русский-blue)](README.ru.md)
[![Version](https://img.shields.io/badge/version-0.2.0-blue)](https://github.com/Ars-Mond/Kybos/releases/tag/v0.2.0)
[![License](https://img.shields.io/badge/license-AGPL--3.0-green)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey)](https://github.com/Ars-Mond/Kybos/releases/latest)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-orange)](https://www.rust-lang.org/)
[![Uses egui](https://img.shields.io/badge/uses-egui-blueviolet)](https://github.com/emilk/egui)
[![Ko-fi](https://img.shields.io/badge/Ko--fi-FF5E5B?logo=ko-fi&logoColor=white)](https://ko-fi.com/ars_mond)

Kybos is a launcher and version manager for [Blender](https://www.blender.org/) that lives in the system tray. It installs official releases from download.blender.org, keeps any number of builds side by side on any drive, starts each of them with its own launch options and keeps the series you use up to date with patch releases.

Kybos runs on Windows, macOS and Linux, on x86-64 and ARM64. It is an independent project and is not affiliated with the Blender Foundation.

![The library: installed Blender builds with their launch, favourite and folder actions](docs/screenshots/en/library.png)

## Features

- **Catalog of official releases.** Browse every series published on download.blender.org and install a build into the shared library folder or into a folder of your choice. Each archive is checked against the SHA-256 list published with the release before it is unpacked. Releases older than 2.80 can be listed too.
- **Builds anywhere.** The library remembers where each build lives: in the shared folder or in a folder of its own on any drive. Add builds you unpacked yourself, rename them, move them to another folder, or scan the library folder to register its builds again if the list is lost.
- **Launch options.** Default options for all builds, or a set of its own for any build: factory settings, the console window on Windows, debug output, the graphics backend (OpenGL, Vulkan or Metal), an application template, a Python script to run, extra arguments and environment variables.
- **Tray.** The tray menu starts favourite and installed builds, shows how many Blender instances are running, and checks for Blender and Kybos updates on demand. Closing the window keeps Kybos in the tray, and Kybos can start in the tray when you sign in.
- **Running instances.** Every Blender process of a library build, including ones started outside Kybos, with its process ID, uptime and memory use. A process can be stopped from there.
- **Patch updates.** Every 24 hours by default (anywhere from 1 hour to 1 week), Kybos looks for newer patch releases of the series you have installed: 4.2.3 is offered 4.2.5, never 4.3 or 5.0. Updates of LTS series can install themselves; the new build takes over the favourite mark and the launch options of the one it replaces, which can then be deleted. Kybos recognises LTS series on its own, and you can mark more in the settings.
- **Kybos updates.** On the same schedule, and from the tray menu or the About section of the settings, Kybos asks GitHub for its newest release. A newer version shows up in the window header and the tray menu with a link to its release page.
- **`.blend` files.** Choose the build that opens `.blend` files. On Windows and Linux the files open through Kybos, so the build's launch options apply; on macOS the build's `Blender.app` is registered directly.
- **Add-ons.** One list of the add-ons and extensions installed for a build, marked enabled, disabled or missing (enabled in the preferences, but the files are gone), with versions and authors. Filter by state and type, search, and sort by name, author or state. Copy an add-on's name, its name with the version or its full path, or export the shown list to a text file, one add-on per line. Kybos reads `userpref.blend`, `bl_info` and extension manifests the way Blender does, without starting Blender.
- **Profiles.** Move preferences and keymap, the startup file, bookmarks, add-ons, extensions, themes, presets, startup scripts, studio lights and Kybos's own settings between builds, machines and systems as one zip archive with a JSON manifest. Import verifies the checksum of every file and can back up the files it replaces.
- **Interface** in English and Russian, with light and dark themes; both follow the system by default.

Kybos runs as a single instance: starting it again brings the open window forward. It needs no administrator rights, because everything it registers belongs to the current user.

## Screenshots

| Catalog | Add-ons | Settings |
| --- | --- | --- |
| ![Catalog of official releases with the series and the releases of the selected one](docs/screenshots/en/catalog.png) | ![Add-ons of a build with counts, filters and the list](docs/screenshots/en/addons.png) | ![Settings: library folder, language and theme](docs/screenshots/en/settings.png) |

## Download

Download Kybos from the [Releases](https://github.com/Ars-Mond/Kybos/releases/latest) page. Every system has an installer and a portable executable that needs nothing installed:

| System | Installer | Portable executable |
| --- | --- | --- |
| Windows x86-64 | `kybos-<version>-windows-x86_64-setup.exe` | `kybos-<version>-windows-x86_64.exe` |
| Windows ARM64 | `kybos-<version>-windows-aarch64-setup.exe` | `kybos-<version>-windows-aarch64.exe` |
| macOS Apple Silicon | `kybos-<version>-macos-universal.dmg` | `kybos-<version>-macos-aarch64` |
| macOS Intel | `kybos-<version>-macos-universal.dmg` | `kybos-<version>-macos-x86_64` |
| Linux x86-64 | `kybos-<version>-linux-x86_64.deb` | `kybos-<version>-linux-x86_64` |
| Linux ARM64 | `kybos-<version>-linux-aarch64.deb` | `kybos-<version>-linux-aarch64` |

`SHA256SUMS` in the same release lists the checksums of the files.

- **Windows installer:** installs Kybos for the current user without administrator rights, or for all users, with a Start menu shortcut and an uninstaller. The uninstaller removes the autostart entry and the `.blend` association of the installed copy and keeps your settings and Blender builds. Windows may warn that the publisher is unknown: choose **More info**, then **Run anyway**.
- **macOS disk image:** one app for Apple Silicon and Intel Macs; drag Kybos to Applications. Kybos is not notarized, so macOS refuses to open it until the quarantine flag is removed: `xattr -dr com.apple.quarantine /Applications/Kybos.app`.
- **Debian package:** for Ubuntu 22.04, Debian 12 and newer. It adds Kybos to the application menu and installs the libraries it needs: `sudo apt install ./kybos-<version>-linux-x86_64.deb`.
- **Portable executables:** on macOS and Linux, make the downloaded file executable with `chmod +x kybos-*`; on macOS also remove the quarantine flag: `xattr -d com.apple.quarantine kybos-*`.
- **Linux** programs need GTK 3 and a glibc no older than the version named in the release notes. The tray icon needs `libayatana-appindicator3` or `libappindicator3`; without it Kybos works without the tray icon, and closing the window quits it. File dialogs use `xdg-desktop-portal`, or `zenity` when no portal is running.

## Getting started

1. Start Kybos. The library is empty at first.
2. Open **Catalog**, pick a series and install a release, or press **Add folder** in **Library** to register a Blender build you already have.
3. Start builds from **Library** or from the tray menu. Builds you add to favourites appear near the top of the tray menu.
4. In **Settings**, choose the shared folder for new builds, the update schedule, autostart, the build that opens `.blend` files and the default launch options.

## Command line

```text
kybos                           Open the launcher window
kybos --background              Start in the tray without opening the window
kybos open <file>...            Open .blend files with the preferred build
kybos launch <build> [file]...  Start an installed build by its identifier
kybos --help | --version
```

`open` and `launch` start Blender and exit without opening the window. A single path without a subcommand works like `open`, so Kybos can be chosen in the system's "Open with" dialog. The identifier of a build is its `id` in `library.json`, such as `4.2.3-windows-x64`.

The Windows executable has no console window of its own, so pipe its output to read it in a terminal: `kybos --help | more`.

## Files and environment variables

| | Windows | macOS | Linux |
| --- | --- | --- | --- |
| Settings and the build list | `%APPDATA%\Kybos` | `~/Library/Application Support/Kybos` | `~/.config/kybos` |
| Shared build folder, state and log | `%LOCALAPPDATA%\Kybos` | `~/Library/Application Support/Kybos` | `~/.local/share/kybos` |
| Cache | `%LOCALAPPDATA%\Kybos\cache` | `~/Library/Caches/Kybos` | `~/.cache/kybos` |

On Linux, `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_CACHE_HOME` move these folders. Settings are kept in `settings.json` and the list of builds in `library.json`. Downloaded builds go to `builds/` unless you choose another shared folder, and the log of the current session is `kybos.log`.

- `KYBOS_HOME` keeps all of these in one folder, with `config/`, `data/` and `cache/` inside, for a portable setup.
- `KYBOS_LOG` sets how much goes to the log: `error`, `warn`, `info` (the default), `debug` or `trace`.

## Building from source

Kybos is written in Rust and needs Rust 1.95 or newer.

```sh
cargo build --release -p kybos-app
```

The executable is `target/release/kybos` (`kybos.exe` on Windows). `cargo run -p kybos-app` starts Kybos from the source tree, and `cargo test --workspace` runs the tests.

The TLS library compiles C code, so a C compiler is needed: the Visual Studio C++ build tools on Windows (plus their Clang component on ARM64), the Xcode command line tools on macOS, and GCC or Clang on Linux. On Linux the tray menu also needs the GTK 3 development files, for example `sudo apt install libgtk-3-dev pkg-config` on Debian and Ubuntu.

The release workflow builds the installers from the files in `packaging/`, and the same commands work locally. `cargo run -p kybos-pack -- icons <dir>` first writes the icons they need into `<dir>`. Then:

- **Windows**, with [Inno Setup](https://jrsoftware.org/isinfo.php) 6: `iscc /DAppVersion=0.2.0 /DArch=x64 /DSourceExe=target\release\kybos.exe /DIconFile=<dir>\kybos.ico packaging\windows\kybos.iss`
- **Debian and Ubuntu**, with `dpkg-dev`: `packaging/linux/build-deb.sh target/release/kybos 0.2.0 <dir> kybos.deb`
- **macOS**, from an x86-64 and an ARM64 build: `packaging/macos/build-dmg.sh <x86-64 kybos> <arm64 kybos> 0.2.0 <dir> Kybos.dmg`

The crates live in `creates/`:

| Crate | Purpose |
| --- | --- |
| `kybos-app` | The `kybos` executable: window, tray, background jobs and command line |
| `kybos-core` | Versions, builds, settings, launch options, running processes and the update policy |
| `kybos-remote` | Release index of download.blender.org, downloads, checksum verification, unpacking and the newest Kybos release on GitHub |
| `kybos-platform` | System integration: autostart, `.blend` association and the single instance |
| `kybos-backup` | Profile archives |
| `kybos-addons` | Add-on analysis: the installed add-ons and extensions of a build and the enabled ones from `userpref.blend` |
| `kybos-ui` | The DATUM design system for egui: tokens, fonts, icons, the Kybos mark and widgets |
| `kybos-pack` | Release packaging: writes the installer icons (ICO, ICNS, PNG and SVG) from the Kybos mark |

## Releases

A tag `vX.Y.Z` on a commit of `master` starts the [release workflow](.github/workflows/release.yml). It checks that the tag matches `version` in the root `Cargo.toml`, builds Kybos for Windows, macOS and Linux on x86-64 and ARM64, packs the Windows installers, the macOS disk image and the Debian packages, and publishes a GitHub release with them, the portable executables, their checksums and release notes. Running the workflow by hand from the Actions tab builds the same files without publishing them; they stay attached to the run as artifacts.

Update the version badge and its link to the tag at the top of both READMEs together with `version` in `Cargo.toml`; the workflow warns when a badge shows another version. Push `master` before the tag:

```sh
git push origin master
git tag v0.2.1
git push origin v0.2.1
```

## Contributing

Bug reports, questions and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) explains where to post what and how to prepare a pull request, and [SUPPORT.md](SUPPORT.md) where to get help. Issues, discussions and pull requests are in English.

## License

Kybos is free software: you can redistribute it and/or modify it under the terms of the GNU Affero General Public License, version 3, as published by the Free Software Foundation. It comes with no warranty. The full text is in [LICENSE](LICENSE).

The bundled fonts, Sofia Sans, Sofia Sans Extra Condensed, Martian Mono and Pixelify Sans, are licensed under the SIL Open Font License 1.1; see [creates/kybos-ui/assets/fonts/LICENSES.md](creates/kybos-ui/assets/fonts/LICENSES.md).

Blender is a trademark of the Blender Foundation. Kybos is not affiliated with or endorsed by the Blender Foundation.
