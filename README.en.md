# Pomodoro

[Português](README.md)

A Pomodoro timer written in Rust, with its own window and a system tray icon. It
tracks how long you study each subject. Works on KDE Plasma and other panels that
support StatusNotifierItem (GNOME needs the AppIndicator extension).

## Install

    ./instalar.sh

Requires [Rust](https://rustup.rs) 1.89 or newer. Installs to `~/.local/bin`,
without sudo, and adds an entry to the application menu.

## Language

English and Portuguese. The app starts in your system language. To change it, use
**Settings > Idioma / Language** or, in the tray, **Options > Idioma / Language**.
Your subject names are not translated.

## Use

The window has six tabs: **Timer**, **Schedule**, **Progress**, **Achievements**,
**Tips** and **Settings**. The space bar starts or pauses. Closing the window does
not stop the timer: it keeps running in the tray.

| On the tray icon | Result |
| --- | --- |
| Left click | Opens the window or brings it to the front |
| Middle click | Starts or pauses |
| Right click | Opens the menu |
| Hover | Time, subject and total for the day |

Colors follow the KDE color scheme, light or dark.

`pomodoro --summary` prints your statistics in the terminal.

## Features

- **Hours per subject**: set a weekly or total goal in Settings and see how much
  time is left.
- **Schedule**: plan your week and get a reminder at each time slot. In **Follow
  schedule** mode, the subject changes by itself.
- **Streak**: each day with at least 1 minute of focus counts. Every 7 days in a
  row earn a freeze (up to 2), used automatically on a day without study.
- **Achievements**: a mastery level for each subject, plus streak and time medals.
- **Backup**: exports study time, subjects, goals and schedule to a `.json` file.
  Importing adds to your current data and never duplicates it.

Only focus time counts. An interrupted focus is saved from 1 minute on, but does
not count as a complete pomodoro.

## Files

- `~/.config/pomodoro/config.toml`: settings, applied as soon as you save.
- `~/.local/share/pomodoro/historico.csv`: history, opens in spreadsheets.
- `~/.local/state/pomodoro/registro.log`: error log, without subject names.

The names inside these files are in Portuguese in both languages, so a backup
works in either one.

## Uninstall

Quit the app and delete:

- `~/.local/bin/pomodoro`
- `~/.local/share/applications/pomodoro.desktop`
- `~/.local/share/icons/hicolor/scalable/apps/pomodoro-chama.svg`
- `~/.config/autostart/pomodoro.desktop`, if it exists

## Author

Lucas Renan Cardoso Vidal

## License

[MIT](LICENSE): use, modify and distribute it, keeping the copyright notice.
