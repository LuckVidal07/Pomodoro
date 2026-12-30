# Pomodoro

[Português](README.md)

A Pomodoro timer written in Rust, with its own window and a system tray icon. It
tracks how long you study each subject. Works on Windows and Linux: KDE Plasma and
other panels that support StatusNotifierItem (GNOME needs the AppIndicator
extension).

## Install

Download from [Releases](https://github.com/LuckVidal07/Pomodoro/releases/latest):

| System | File | How to install |
| --- | --- | --- |
| Windows 10 and 11 | `-windows-x64-instalador.exe` | Open the file |
| Windows, portable | `-windows-x64.zip` | Extract and open `pomodoro.exe` |
| Debian, Ubuntu, Mint | `.deb` | `sudo apt install ./pomodoro_*.deb` |
| Fedora, openSUSE | `.rpm` | `sudo dnf install ./pomodoro-*.rpm` |
| Arch, CachyOS, Manjaro | `.pkg.tar.zst` | `sudo pacman -U pomodoro-*.pkg.tar.zst` |
| Other Linux | `-linux-x64.tar.gz` | Extract and run `./pomodoro` |

The Windows installer is not signed, so SmartScreen may say the app is not
recognized: **More info > Run anyway**. To check a file, compare it with
`SHA256SUMS.txt`.

The window needs OpenGL 2.0, which almost any PC with a graphics driver has. It may
not open in virtual machines.

To build on Linux with [Rust](https://rustup.rs) 1.89 or newer, run
`./instalar.sh`: it installs to `~/.local/bin`, without sudo.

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

Colors follow the KDE or Windows color scheme, light or dark.

`pomodoro --summary` prints your statistics in the terminal.

## Features

- **Hours per subject**: set a weekly or total goal in Settings and see how much
  time is left.
- **Groups**: gather subjects under a name, like "Music", filter the lists by group
  and see the hours added up.
- **Checklist**: list what to study in each subject and tick what is done, in the
  Timer or in **Settings > Subjects**.
- **Custom pace**: change the durations in **Settings > Pace** and the app remembers
  them when you pick a preset.
- **Descriptions**: optionally note what to study in each subject. The text shows
  up in the Timer and in the reminder.
- **Schedule**: plan your week, or a whole month with dated sessions and their
  content, and get a reminder at each time slot. In **Follow
  schedule** mode, the subject changes by itself.
  **Settings > Clear schedule** empties it and keeps a copy you can restore.
- **Streak**: each day with at least 1 minute of focus counts. Every 7 days in a
  row earn a freeze (up to 2), used automatically on a day without study.
- **Achievements**: a mastery level for each subject, plus streak and time medals.
- **Backup**: exports study time, subjects, goals, groups and schedule to a `.json` file.
  Importing adds to your current data and never duplicates it.

Only focus time counts. An interrupted focus is saved from 1 minute on, but does
not count as a complete pomodoro.

## Files

- `~/.config/pomodoro/config.toml`: settings, applied as soon as you save.
- `~/.local/share/pomodoro/historico.csv`: history, opens in spreadsheets.
- `~/.local/state/pomodoro/registro.log`: error log, without subject names.

On Windows, the first two are in `%APPDATA%\pomodoro`, and the error log is in
`%LOCALAPPDATA%\pomodoro`.

The names inside these files are in Portuguese in both languages, so a backup
works in either one.

## Uninstall

Use your package manager or, on Windows, **Settings > Apps**. Your data is kept.
If you installed with `./instalar.sh`, quit the app and delete:

- `~/.local/bin/pomodoro`
- `~/.local/share/applications/pomodoro.desktop`
- `~/.local/share/icons/hicolor/scalable/apps/pomodoro-chama.svg`
- `~/.config/autostart/pomodoro.desktop`, if it exists

## Author

Lucas Renan Cardoso Vidal

## License

[MIT](LICENSE): use, modify and distribute it, keeping the copyright notice.
