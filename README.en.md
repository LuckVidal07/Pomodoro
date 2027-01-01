<div align="center">

<img src="pomodoro-chama.svg" width="96" alt="">

# Pomodoro

**The study timer that lives in your tray and follows your schedule.**

Windows and Linux · English and Portuguese · Free, written in Rust

[**Download**](https://github.com/LuckVidal07/Pomodoro/releases/latest) · [**Build a schedule with AI**](docs/schedule-with-ai.md) · [Português](README.md)

<img src="docs/imagens/en/capa.webp" width="860" alt="Three Pomodoro windows: the monthly schedule, the timer with its burning ring, and progress with a 39-day streak">

</div>

## What it does

- **Tracks focus time for each subject**, with breaks and the pace you choose.
- **Follows your schedule**: at the set time, it reminds you and has the subject ready.
- **Shows what is left** of each subject's hour goal and checklist.
- **Keeps your streak**: study days in a row, with freezes, medals and a mascot.
- **Stores everything on your PC**: no account, no internet. A backup is a single file.

The app starts empty, with a few sample subjects and nothing on the schedule.

## Schedule with AI

Ask an AI for the plan and import the answer, with dates, times and what to study in each
session:

1. Copy the [ready-made request](docs/schedule-with-ai.md#the-request) and fill in your goal and free hours.
2. Save the answer as `schedule.json`.
3. In the app, use **Settings > Data > Backup > Import**.

The [full guide](docs/schedule-with-ai.md) covers each step and what to check in the plan.

## Screens

The data in these pictures is made up.

<table>
<tr>
<td align="center" width="33%"><img src="docs/imagens/en/relatorios.png" alt="Weekly report with total, average per day and chart"><br><b>Reports</b><br>Study time per week, month and year</td>
<td align="center" width="33%"><img src="docs/imagens/en/checklist.png" alt="Biology checklist open in the Timer"><br><b>Checklist</b><br>The items of each subject, with optional hours</td>
<td align="center" width="33%"><img src="docs/imagens/en/conquistas.png" alt="Achievements tab with the level of six subjects"><br><b>Achievements</b><br>Levels by study time, plus medals</td>
</tr>
</table>

## Install

Works on KDE Plasma and other panels that support StatusNotifierItem. GNOME needs the
AppIndicator extension.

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
**Settings > General > Idioma / Language** or, in the tray, **Options > Idioma / Language**.
Your subject names are not translated.

## Use

The window has six tabs: **Timer**, **Schedule**, **Progress**, **Achievements**,
**Tips** and **Settings**. The heart at the end of the bar opens About and
donations. The space bar starts or pauses. Closing the window does not stop the timer: it
keeps running in the tray.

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
  You can also pick an item to receive your focus time. Removing it keeps the hours.
- **Custom pace**: change the durations in **Settings > Pace** and the app remembers
  them when you pick a preset.
- **Descriptions**: optionally note what to study in each subject. The text shows
  up in the Timer and in the reminder.
- **Schedule**: plan your week, or a whole month with dated sessions and their
  content, and get a reminder at each time slot. In **Follow
  schedule** mode, the subject changes by itself.
  **Settings > Data > Clear schedule** empties it and keeps a copy you can restore.
- **Streak**: each day with at least 1 minute of focus counts. Every 7 days in a
  row earn a freeze (up to 2), used automatically on a day without study.
- **Achievements**: a mastery level for each subject, plus streak and time medals.
- **Backup**: exports study time, subjects, goals, groups and schedule to a `.json` file.
  Importing adds to your current data and never duplicates it.
- **Sync between computers**: in **Settings > Data**, choose the same Google Drive, Dropbox,
  OneDrive or Syncthing folder on each one. Study time and finished checklist items sync every
  minute; new subjects and schedules only when you ask. The cloud program moves the files: the
  app itself uses no internet or account. A record deleted on one computer comes back from the
  others. The files have no password.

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

## Support the project

<img src="docs/imagens/en/sobre.webp" alt="About screen, with the animated mascot and coffee" width="320">

Pomodoro is free. If it helps you study, how about a coffee? Donate any amount with Pix, from
the **heart** in the app or right here. It only works from Brazilian bank apps:

<img src="docs/imagens/pix.png" alt="Pix QR code for donations" width="220">

Pix copy and paste code:

```text
00020126770014br.gov.bcb.pix0136e01cf83c-64a0-4174-8ba9-3e887fdcdf1b0215Doacao Pomodoro5204000053039865802BR5925LUCAS RENAN CARDOSO VIDAL6006BRASIL62120508POMODORO63046F44
```

Donations are voluntary: no product, service, support or extra feature in return.

## Author

Lucas Renan Cardoso Vidal

## License

[PolyForm Noncommercial 1.0.0](LICENSE): free to use, modify and distribute,
keeping the copyright notice. Commercial use is not allowed.
