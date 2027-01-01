<div align="center">

<img src="pomodoro-chama.svg" width="96" alt="">

# Pomodoro

**O timer de estudos que fica na bandeja e segue o seu cronograma.**

Windows e Linux · Português e inglês · Gratuito, feito em Rust

[**Baixar**](https://github.com/LuckVidal07/Pomodoro/releases/latest) · [**Montar o cronograma com IA**](docs/cronograma-com-ia.md) · [English](README.en.md)

<img src="docs/imagens/pt/capa.webp" width="860" alt="Três janelas do Pomodoro: a agenda do mês, o timer com o anel em chamas e o progresso com 39 dias de ofensiva">

</div>

## O que ele faz

- **Conta o tempo de foco de cada matéria**, com pausas e o ritmo que você escolher.
- **Segue a sua agenda**: na hora marcada, avisa e já deixa a matéria pronta no Timer.
- **Mostra quanto falta** para a meta de horas e o que falta no checklist de cada matéria.
- **Mantém a sua ofensiva**: dias seguidos de estudo, com bloqueios, medalhas e um mascote.
- **Guarda tudo no seu PC**: sem conta e sem internet. O backup é um arquivo só.

O app começa vazio, com algumas matérias de exemplo e nenhuma sessão na agenda.

## Cronograma com IA

Peça o plano a uma IA e importe a resposta no app, com datas, horários e o que estudar em
cada sessão:

1. Copie o [pedido pronto](docs/cronograma-com-ia.md#o-pedido) e preencha seu objetivo e seus horários.
2. Salve a resposta como `cronograma.json`.
3. No app, use **Ajustes > Dados > Backup > Importar**.

O [guia completo](docs/cronograma-com-ia.md) mostra cada passo e o que conferir no plano.

## Telas

Os dados destas imagens são fictícios.

<table>
<tr>
<td align="center" width="33%"><img src="docs/imagens/pt/relatorios.png" alt="Relatório da semana, com total, média por dia e gráfico"><br><b>Relatórios</b><br>O estudo por semana, mês e ano</td>
<td align="center" width="33%"><img src="docs/imagens/pt/checklist.png" alt="Checklist de Biologia aberto no Timer"><br><b>Checklist</b><br>Os itens de cada matéria, com horas opcionais</td>
<td align="center" width="33%"><img src="docs/imagens/pt/conquistas.png" alt="Aba Conquistas com o nível de seis matérias"><br><b>Conquistas</b><br>Níveis pelo tempo estudado e medalhas</td>
</tr>
</table>

## Instalar

Funciona no KDE Plasma e em outros painéis com suporte a StatusNotifierItem. No GNOME, exige
a extensão AppIndicator.

Baixe na página de [Releases](https://github.com/LuckVidal07/Pomodoro/releases/latest):

| Sistema | Arquivo | Como instalar |
| --- | --- | --- |
| Windows 10 e 11 | `-windows-x64-instalador.exe` | Abra o arquivo |
| Windows, sem instalar | `-windows-x64.zip` | Extraia e abra `pomodoro.exe` |
| Debian, Ubuntu, Mint | `.deb` | `sudo apt install ./pomodoro_*.deb` |
| Fedora, openSUSE | `.rpm` | `sudo dnf install ./pomodoro-*.rpm` |
| Arch, CachyOS, Manjaro | `.pkg.tar.zst` | `sudo pacman -U pomodoro-*.pkg.tar.zst` |
| Outros Linux | `-linux-x64.tar.gz` | Extraia e rode `./pomodoro` |

O instalador do Windows não tem assinatura paga, então o SmartScreen pode avisar
que o app não é conhecido: **Mais informações > Executar assim mesmo**. Para
conferir o arquivo, compare com `SHA256SUMS.txt`.

A janela precisa de OpenGL 2.0, presente em quase todo PC com o driver de vídeo
instalado. Em máquinas virtuais, ela pode não abrir.

Para compilar no Linux, com o [Rust](https://rustup.rs) 1.89 ou mais novo, rode
`./instalar.sh`: ele instala em `~/.local/bin`, sem sudo.

## Idioma

Português e inglês. O app começa no idioma do sistema; para trocar, use
**Ajustes > Geral > Idioma / Language** ou, na bandeja, **Opções > Idioma / Language**.
Os nomes das suas matérias não são traduzidos.

## Usar

A janela tem seis abas: **Timer**, **Agenda**, **Progresso**, **Conquistas**, **Dicas** e
**Ajustes** (durações, metas, som, matérias e início junto com o PC). O coração, no canto da
barra, abre o Sobre e a doação. A barra de espaço inicia ou pausa. Fechar a janela não para o
timer: ele continua na bandeja.

| No ícone da bandeja | Resultado |
| --- | --- |
| Clique esquerdo | Abre a janela ou a traz para a frente |
| Clique do meio | Inicia ou pausa |
| Clique direito | Abre o menu |
| Mouse em cima | Tempo, matéria e total do dia |

O ícone mostra os minutos restantes, no estilo da barra de menus do macOS: na cor
do texto do painel durante o foco, verde na pausa curta, azul na pausa longa e
apagado quando pausado.

As cores da janela e do ícone vêm do esquema de cores do KDE, claro ou escuro, e
mudam junto com ele.

`pomodoro --resumo` mostra as estatísticas no terminal.

Durante o foco, o anel do timer queima como um pavio, e o fogo cresce conforme o
tempo passa. Para desligar: **Ajustes > Geral > Fogo no anel durante o foco**.

## Horas por matéria

Em **Ajustes > Matérias**, defina quantas horas estudar de cada uma, por semana
(recomeça na segunda-feira) ou no total (conta todo o histórico). O tempo que
falta aparece no Timer, no Progresso, no menu da bandeja e nas notificações.

## Grupos

Em **Ajustes > Matérias > Grupos**, crie grupos como "Música" ou "Engenharia elétrica" e
clique nas matérias que fazem parte de cada um. Cada matéria fica em um grupo só:
para mudá-la, desmarque no atual e ela volta a aparecer nos outros.
Com o filtro de grupo, as listas de matérias mostram só as do grupo escolhido.
Eles organizam a escolha de matéria no Timer, na Agenda e na bandeja, e o
Progresso mostra as horas somadas. Remover um grupo não remove as matérias.

## Checklist e ritmo

Clique em **Checklist**, no Timer ou em **Ajustes > Matérias**, para listar o que
estudar em cada matéria e marcar o que já foi feito. O menu da bandeja também marca os itens.

Mudar as durações em **Ajustes > Ritmo** cria o seu ritmo **Personalizado**. O app o
guarda quando você escolhe um dos modelos, para voltar a ele com um clique.

## Descrições

Em **Ajustes > Matérias**, cada matéria pode ter uma descrição, opcional, com o
que estudar nela. O texto aparece no Timer quando a matéria está escolhida e no
aviso do horário dela.

## Registro de erros

O app anota erros, travamentos e a abertura e o fechamento da janela em
`~/.local/state/pomodoro/registro.log`. Para abrir: **coração > Registro de erros** ou, na
bandeja, **Opções > Registro de erros**. O arquivo não traz nomes de matérias e
fica pequeno: ao chegar a 256 KB, vira `registro.antigo.log` e começa outro.

## Agenda

Há dois cronogramas, cada um com o seu conteúdo:

- **Semanal**: horários que se repetem toda semana, com duração e matéria.
- **Mensal**: um calendário com sessões em datas certas, bom para se preparar para um
  concurso ou uma prova. Cada sessão pode dizer o conteúdo a estudar e se repetir
  até o fim do mês.

O Timer, os avisos e a bandeja seguem um deles: troque com **Usar esta**. No começo de
cada horário, um aviso traz o botão "Começar", que já inicia o foco da matéria.
Ele só chega com o app aberto e pode ser desligado nos Ajustes.

Para recomeçar, **Ajustes > Dados > Limpar agenda** esvazia a semanal ou a mensal. Uma cópia fica
guardada, e **Restaurar** devolve as sessões sem mexer nas que você marcou depois.

No **Timer**, escolha entre **Matéria livre**, em que você decide o que estudar,
e **Seguir agenda**, em que a matéria muda sozinha: vale o horário em curso ou,
fora dele, o primeiro do dia ainda não cumprido. Em um dia vazio, vale a próxima
sessão marcada. Um foco já começado nunca troca
de matéria, e escolher uma matéria à mão volta para o modo livre.

O mesmo modo fica no menu da bandeja, em **Matéria > Seguir agenda**. Com ele
ligado, o menu mostra os horários de hoje e a situação de cada um. Sem nada
marcado, o app avisa e oferece montar a agenda.

## Conquistas

Cada matéria tem um nível de maestria pelo tempo estudado: Iniciante, Aprendiz
(5h), Praticante (20h), Avançado (50h), Especialista (100h) e Mestre (200h). Há
também medalhas pelo recorde de ofensiva e pelo total de horas. Tudo é calculado
do histórico, então vale para o que já foi estudado e volta com um backup.

Remover uma matéria da lista não apaga a conquista dela. Se quiser, use **Remover
conquista** no próprio cartão: ela sai da tela, mas o tempo continua no histórico
e dá para trazê-la de volta.

## Ofensiva

Cada dia com pelo menos 1 minuto de foco soma um dia à ofensiva. A cada 7 dias
seguidos você ganha um bloqueio (guarda até 2), usado sozinho quando um dia passa
sem estudo: a contagem não sobe, mas também não zera. Às 20h, um aviso lembra se
ainda falta estudar; ele pode ser desligado nos Ajustes.

A chama muda de expressão: dorme antes da primeira ofensiva, espera, chora à
noite se ainda falta estudar, fica concentrada durante o foco e comemora depois.
Se um bloqueio salvou o dia anterior, ela aparece congelada até o próximo
estudo. Se a ofensiva zerou, aparece apagada.

## Backup

Em **Ajustes > Dados > Backup**, "Exportar" guarda o tempo estudado, as matérias, as
metas, os grupos, as descrições, os checklists e a agenda em um arquivo `.json`, e "Importar" soma esse arquivo aos dados atuais. Importar duas
vezes não duplica nada. Durações, meta e outros ajustes não vão no arquivo, e o
foco em andamento só entra depois de terminar.

## Sincronizar computadores

Instale o app em cada computador e, em **Ajustes > Dados > Sincronizar computadores**,
escolha a mesma pasta: do Google Drive, do Dropbox, do OneDrive ou do Syncthing. É o programa
da nuvem que leva os arquivos; o app não usa internet nem conta.

- O tempo estudado e os itens feitos do checklist passam sozinhos, a cada minuto e ao fechar.
- Matérias, checklists e agenda novos só vêm ao clicar em **Trazer matérias e agenda**.
- Cada computador grava só o próprio arquivo, então não há conflito nem tempo repetido.
- Apagar um registro em um computador não o apaga nos outros, e ele volta na próxima troca.
- Durações, meta diária e outros ajustes ficam em cada computador.

Os arquivos não têm senha: quem abre a pasta vê suas matérias e horários de estudo.

## O que conta como estudo

- Só o tempo de foco conta; pausas não.
- O tempo conta durante o foco. Se o computador desligar de repente, o que já foi estudado
  volta ao abrir o app, com perda de no máximo um minuto.
- Um foco que passa da meia-noite conta em cada um dos dois dias.
- Foco interrompido entra no histórico a partir de 1 minuto, mas não conta como
  pomodoro completo.
- Trocar de matéria no meio do foco divide o tempo entre as duas.
- No checklist do Timer ou da bandeja, você pode escolher um item para receber também o tempo
  do foco. É opcional, e o total da matéria não muda. Remover o item não apaga as horas.
- Com o PC suspenso, o relógio para.

## Arquivos

- `~/.config/pomodoro/config.toml`: durações, meta diária e matérias.
  Mudanças valem assim que você salva.
- `~/.local/share/pomodoro/historico.csv`: histórico, abre em planilhas.

No Windows, os dois primeiros ficam em `%APPDATA%\pomodoro`, e o registro de
erros, em `%LOCALAPPDATA%\pomodoro`.

## Desinstalar

Use o gerenciador de pacotes ou, no Windows, **Configurações > Aplicativos**. Seus
dados são mantidos. Se instalou com `./instalar.sh`:

Saia do app e apague:

- `~/.local/bin/pomodoro`
- `~/.local/share/applications/pomodoro.desktop`
- `~/.local/share/icons/hicolor/scalable/apps/pomodoro-chama.svg`
- `~/.config/autostart/pomodoro.desktop`, se existir

## Apoiar o projeto

<img src="docs/imagens/pt/sobre.webp" alt="Tela Sobre, com o mascote e o cafezinho animados" width="320">

O Pomodoro é gratuito. Se ele ajuda nos seus estudos, que tal um cafezinho? Doe qualquer
valor por Pix, no **coração** do app ou por aqui:

<img src="docs/imagens/pix.png" alt="QR Code do Pix para doação" width="220">

Pix copia e cola:

```text
00020126770014br.gov.bcb.pix0136e01cf83c-64a0-4174-8ba9-3e887fdcdf1b0215Doacao Pomodoro5204000053039865802BR5925LUCAS RENAN CARDOSO VIDAL6006BRASIL62120508POMODORO63046F44
```

A doação é voluntária e não dá direito a produto, serviço, suporte ou função extra.

## Autor

Lucas Renan Cardoso Vidal

## Licença

[PolyForm Noncommercial 1.0.0](LICENSE): pode usar, modificar e distribuir de
graça, mantendo o aviso de autoria. O uso comercial não é permitido.

## Organização do código

O app da bandeja guarda todo o estado. A janela é outro processo do mesmo
programa e conversa com ele por um socket Unix (`src/ipc.rs`). Os textos ficam no
código com os dois idiomas lado a lado (`src/i18n.rs`).
