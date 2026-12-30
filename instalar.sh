#!/bin/sh
# Compila e instala só para o usuário atual, sem sudo.
set -eu
cd "$(dirname "$0")"
PATH="$PATH:$HOME/.cargo/bin"
bin="$HOME/.local/bin"
data="${XDG_DATA_HOME:-$HOME/.local/share}"

# Mensagens no idioma do sistema.
case "${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}" in
pt*)
    is_open="O Pomodoro está aberto. Feche pelo menu do ícone (Sair) e rode de novo."
    finished="Pronto. Procure por \"Pomodoro\" no menu de aplicativos."
    ;;
*)
    is_open="Pomodoro is open. Close it from the tray menu (Quit) and run this again."
    finished="Done. Look for \"Pomodoro\" in the application menu."
    ;;
esac

cargo build --release --locked

if pgrep -u "$(id -u)" -f "^$bin/pomodoro( |\$)" > /dev/null; then
    echo "$is_open" >&2
    exit 1
fi

install -Dm755 target/release/pomodoro "$bin/pomodoro"
icons="$data/icons/hicolor/scalable/apps"
# O painel guarda ícones na memória pelo nome: ao mudar o desenho, mude o nome.
install -Dm644 pomodoro-chama.svg "$icons/pomodoro-chama.svg"
touch "$data/icons/hicolor" # faz o painel perceber o ícone novo
mkdir -p "$data/applications"
cat > "$data/applications/pomodoro.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Pomodoro
Comment=Focus timer that tracks study time by subject
Comment[pt]=Timer de foco com registro de estudo por matéria
Exec="$bin/pomodoro"
Icon=pomodoro-chama
Categories=Education;Utility;
EOF

if command -v kbuildsycoca6 > /dev/null; then
    kbuildsycoca6 > /dev/null 2>&1 || true
fi
echo "$finished"
