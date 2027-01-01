# Monte seu cronograma de estudos com IA

[English](schedule-with-ai.md) · [Voltar para o Pomodoro](../README.md)

O Pomodoro vem com a agenda vazia. Você pode preenchê-la à mão ou pedir o cronograma a
uma IA, como Claude, ChatGPT ou Gemini, e importar a resposta de uma vez.

## Passo a passo

1. Copie o [pedido pronto](#o-pedido) e troque o que está entre colchetes.
2. Cole na IA. Se tiver um edital, uma ementa ou um roteiro em PDF, anexe também.
3. Leia a resposta. Se algo não servir, peça para mudar: "tire o estudo de sexta" ou
   "comece mais cedo no sábado".
4. Salve só o código, da primeira `{` até a última `}`, em um arquivo chamado
   `cronograma.json`.
5. No app, abra **Ajustes > Dados > Backup > Importar** e escolha o arquivo.
6. Em **Agenda**, abra **Mensal** (ou **Semanal**) e clique em **Usar esta**, se o botão
   aparecer.
7. No **Timer**, ligue **Seguir agenda**. A matéria passa a mudar sozinha a cada horário.

Importar soma ao que você já tem: não apaga nada, e repetir o mesmo arquivo não duplica.

## O pedido

````text
Monte um cronograma de estudos para mim e responda só com um arquivo JSON,
sem explicações, para eu importar no app Pomodoro.

Sobre mim
- Objetivo: [passar no vestibular / no concurso X / aprender inglês]
- Matérias e o que já sei: [matemática básica, inglês do zero...]
- Período: de [04/01/2027] a [28/02/2027]
- Trabalho ou aulas, sem estudar: [segunda a sexta, das 9h às 19h]
- Horários bons para estudar: [segunda a sexta, 20h às 21h30; sábado, 9h às 11h]
- Dias livres: [domingo]
- Material: [siga o arquivo anexado / escolha a ordem dos conteúdos]

Como planejar
- Comece pelo que é base para o resto.
- Alterne matérias e reserve tempo para exercícios e revisão.
- Diga em cada sessão exatamente o que estudar.

Formato do JSON
- "versao" é sempre 1 e "registros" é sempre [].
- "materias": lista com o nome de cada matéria.
- "grupos": cada um com "nome" e "materias". Cada matéria fica em um grupo só.
- "descricoes": "materia" e "texto", com até 500 caracteres.
- "checklists": "materia" e "itens". Cada item tem "texto" e, se quiser, "horas",
  um número inteiro. A soma das horas vira a meta da matéria.
- "cronograma_mensal": sessões em datas certas, com "dia" ("2027-01-04"),
  "inicio" ("20:00"), "minutos" (número inteiro), "materia" e "conteudo", com até
  200 caracteres.
- "cronograma": use no lugar do mensal só se eu pedir uma rotina igual toda semana.
  "dia" é "seg", "ter", "qua", "qui", "sex", "sáb" ou "dom", e não há "conteudo".
- Escreva o nome da matéria exatamente igual em todos os lugares.
- Uma sessão não pode começar antes de a anterior terminar nem passar da meia-noite.

Exemplo
{
  "versao": 1,
  "registros": [],
  "materias": ["Matemática", "Inglês"],
  "grupos": [
    {"nome": "Vestibular", "materias": ["Matemática"]},
    {"nome": "Idiomas", "materias": ["Inglês"]}
  ],
  "descricoes": [
    {"materia": "Matemática", "texto": "Resolver exercícios depois de cada tema."}
  ],
  "checklists": [
    {"materia": "Matemática", "itens": [
      {"texto": "Funções", "horas": 6},
      {"texto": "Geometria plana", "horas": 8}
    ]}
  ],
  "cronograma": [],
  "cronograma_mensal": [
    {"dia": "2027-01-04", "inicio": "20:00", "minutos": 60,
     "materia": "Matemática", "conteudo": "Função afim: gráfico e 10 exercícios"},
    {"dia": "2027-01-04", "inicio": "21:10", "minutos": 30,
     "materia": "Inglês", "conteudo": "Vocabulário: rotina diária"}
  ]
}

Antes de responder, confira se nenhuma sessão cai nos meus horários ocupados, se
os horários não se sobrepõem e se o JSON é válido.
````

## Antes de confiar no plano

- A IA erra datas e contas. Abra a **Agenda** e olhe a primeira semana antes de começar.
- Para prova ou concurso, compare os conteúdos com o edital oficial.
- Prefira um plano com folga: é melhor cumprir 6 horas por semana do que falhar em 15.
- Não cole documentos nem dados pessoais. A IA só precisa dos seus objetivos e horários.

## Se algo der errado

| O que aconteceu | O que fazer |
| --- | --- |
| "Não consegui importar" | O arquivo tem texto além do JSON ou um valor inválido. Mostre a mensagem à IA e peça a correção |
| Faltaram sessões | Elas caíam em cima de outro horário já marcado. Peça à IA para separar os horários |
| O Timer não mostra o plano | Clique em **Usar esta** na agenda importada e ligue **Seguir agenda** |
| Quer recomeçar | **Ajustes > Dados > Limpar agenda**. Uma cópia fica guardada para restaurar |
