# Build your study schedule with AI

[Português](cronograma-com-ia.md) · [Back to Pomodoro](../README.en.md)

Pomodoro comes with an empty schedule. You can fill it in by hand, or ask an AI such as
Claude, ChatGPT or Gemini for a plan and import the answer in one go.

## Step by step

1. Copy the [ready-made request](#the-request) and replace what is in brackets.
2. Paste it into the AI. If you have a syllabus or a roadmap as a PDF, attach it too.
3. Read the answer. If something does not suit you, ask for a change: "no study on
   Fridays" or "start earlier on Saturday".
4. Save only the code, from the first `{` to the last `}`, in a file named
   `schedule.json`.
5. In the app, open **Settings > Data > Backup > Import** and choose the file.
6. In **Schedule**, open **Monthly** (or **Weekly**) and click **Use this one**, if the
   button is there.
7. In the **Timer**, turn on **Follow schedule**. The subject now changes by itself at
   each time slot.

Importing adds to what you already have: it deletes nothing, and importing the same file
again does not duplicate it.

## The request

The names inside the file are in Portuguese in both languages. Keep them as they are.

````text
Build a study schedule for me and answer only with a JSON file, with no
explanations, so I can import it into the Pomodoro app.

About me
- Goal: [pass an exam / learn Spanish]
- Subjects and what I already know: [basic math, Spanish from scratch...]
- Period: from [2027-01-04] to [2027-02-28]
- Work or classes, no study: [Monday to Friday, 09:00 to 19:00]
- Good times to study: [Monday to Friday, 20:00 to 21:30; Saturday, 09:00 to 11:00]
- Days off: [Sunday]
- Material: [follow the attached file / choose the order of the topics]

How to plan
- Start with what the rest depends on.
- Alternate subjects and set aside time for exercises and review.
- Say exactly what to study in each session.

JSON format (keep the keys in Portuguese)
- "versao" is always 1 and "registros" is always [].
- "materias": list with the name of each subject.
- "grupos": groups, each with "nome" (name) and "materias". A subject belongs to one
  group only.
- "descricoes": "materia" and "texto" (notes), up to 500 characters.
- "checklists": "materia" and "itens". Each item has "texto" and, optionally, "horas",
  a whole number of hours. Their sum becomes the subject's goal.
- "cronograma_mensal": sessions on specific dates, with "dia" ("2027-01-04"),
  "inicio" (start, "20:00"), "minutos" (whole number), "materia" and "conteudo" (what
  to study), up to 200 characters.
- "cronograma": use it instead of the monthly one only if I ask for a routine that
  repeats every week. "dia" is "seg", "ter", "qua", "qui", "sex", "sáb" or "dom"
  (Monday to Sunday), and there is no "conteudo".
- Write each subject's name exactly the same everywhere.
- A session cannot start before the previous one ends or go past midnight.

Example
{
  "versao": 1,
  "registros": [],
  "materias": ["Math", "Spanish"],
  "grupos": [
    {"nome": "Exams", "materias": ["Math"]},
    {"nome": "Languages", "materias": ["Spanish"]}
  ],
  "descricoes": [
    {"materia": "Math", "texto": "Solve exercises after each topic."}
  ],
  "checklists": [
    {"materia": "Math", "itens": [
      {"texto": "Functions", "horas": 6},
      {"texto": "Plane geometry", "horas": 8}
    ]}
  ],
  "cronograma": [],
  "cronograma_mensal": [
    {"dia": "2027-01-04", "inicio": "20:00", "minutos": 60,
     "materia": "Math", "conteudo": "Linear functions: graph and 10 exercises"},
    {"dia": "2027-01-04", "inicio": "21:10", "minutos": 30,
     "materia": "Spanish", "conteudo": "Vocabulary: daily routine"}
  ]
}

Before answering, check that no session falls in my busy hours, that sessions do
not overlap and that the JSON is valid.
````

## Before you trust the plan

- AI gets dates and sums wrong. Open **Schedule** and look at the first week before you
  start.
- For an exam, compare the topics with the official syllabus.
- Leave some slack: 6 hours a week that you keep beat 15 that you miss.
- Do not paste documents or personal data. The AI only needs your goals and free hours.

## If something goes wrong

| What happened | What to do |
| --- | --- |
| "Could not import" | The file has text besides the JSON, or an invalid value. Show the message to the AI and ask for a fix |
| Sessions are missing | They overlapped another time slot. Ask the AI to keep the times apart |
| The Timer does not show the plan | Click **Use this one** in the imported schedule and turn on **Follow schedule** |
| You want to start over | **Settings > Data > Clear schedule**. A copy is kept so you can restore it |
