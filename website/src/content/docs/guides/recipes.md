---
title: "Recipes: keep steps that worked and run them again"
description: Let the AI keep steps that worked under a name and run them again in one call with other values, or run them yourself in the console.
sidebar:
  label: Recipes
  order: 45
---

A recipe is a batch of steps that the AI keeps under a name once all of them have worked; later it runs all of them again in one call, with other values where the steps have gaps. You can run a recipe yourself, too, without an AI.

The first time, a model needs several turns to find out how a report is exported from a program. The second time the steps are the same, and only the month is different. A recipe saves the turns in between.

## Keep a recipe

1. Let the AI do the task once, step by step. Any prompt will do, for example:

   ```text wrap
   In the Ledger window, export the report for March as a PDF.
   ```

2. When it has worked, ask the AI to keep the steps:

   ```text wrap
   Do that again for April in one batch, and keep it as a recipe called "Export report". The month should be a value I can change.
   ```

   The model sends the steps with `save_as`. `{{month}}` is a gap, and `values` says what goes into it this time:

   ```json
   {
     "action": "batch",
     "target_window": "Ledger",
     "save_as": "Export report",
     "values": { "month": "April" },
     "steps": [
       { "action": "click", "find": "Export" },
       { "action": "type", "find": "Month", "text": "{{month}}", "clear_first": true },
       { "action": "click", "find": "Create PDF", "role": "button" },
       { "action": "wait", "find": "Export finished", "timeout_ms": 20000 }
     ]
   }
   ```

3. Check the answer. `saved_as` with the name means that the recipe is kept. If a step failed, nothing is kept, and `note` says so.

A name has at most 60 characters. Names that differ only in capitals, spaces and signs are the same recipe, and keeping a recipe under a name that exists replaces the old one.

## Run it again

Ask for it by its name:

```text wrap
Run the recipe "Export report" for May.
```

```json
{ "action": "batch", "recipe": "Export report", "values": { "month": "May" } }
```

The answer is that of a batch: what each step did, and a picture of what the last one led to. A recipe that was kept from a batch in the [background](./work-in-background.md) runs there again, also when you run it yourself in the console; `background` next to `recipe`, `true` or `false`, overrides that. A step that fails ends the recipe there, unless it says `"on_fail": "continue"`. If a value is missing, nothing runs, and the error names the values that are needed. A value is a text, a number, or true or false.

The `status` action lists the recipes with the number of their steps and the names of their values, so the model can find out what there is. With `target_window` in the call, a recipe runs in another window than the one it was kept for.

## Read, run or delete one yourself

Open the [console](./autostart-and-tray.md#the-local-console) and go to **Recipes**. It lists what the AI has kept, the newest first, each with the window it is for, the number of its steps, whether it runs in the background, and its age. While the view is open, the list stays in its order, so that nothing moves under the pointer; a new recipe comes at the end until you open the view again. A step that does not run where the recipe does says so, for example "in front, with your mouse and keyboard".

- **Read it:** a click on the name shows the steps in words. **What the file says** has the file, word by word.
- **Run it:** fill in the gaps, for example the month, and choose **Run**. No AI is needed. The console goes to **Live**, where you see what happens and can stop it. The steps are checked and rated as if the AI had sent them, and with `--strict-approvals` a high-risk step asks you. While the AI is stopped, paused or may only look, a recipe does not start. Only the steps that the page shows are run: when an AI has changed or deleted the recipe in the meantime, nothing happens, and the page says so and shows the new ones.
- **Delete it:** the button with the bin, after one more question. This cannot be undone.

A DeskUse that an AI app has started has no console. Start one yourself, with `deskuse.exe serve --tunnel none --open-ui`: it shows the same recipes, if both use the same data folder.

## What can be kept

| In a step | Kept? |
| --- | --- |
| `find` with `role`, `near`, `nth`; `menu`; `target_window`; text, shortcuts, waits | Yes |
| `x` and `y` of `window_control`, which say where a window goes | Yes |
| Numbers of controls (`element_id`), coordinates, `region`, `via`, window handles (`hwnd`), `observation_id`, `session_id`, `tab_id` | No: they are only good for one screenshot or one run. The call is refused before a step runs. |
| Steps in a page of Chrome (`chrome_*`) | No: the references of elements (`ref`) are only good for the page as it was read. The call is refused as well. |
| A text that looks like a secret or personal data, by the [redaction rules](../reference/policy.md#redaction-rules) of the policy | No. Use a gap and pass the text in `values`; values are not stored. |

A recipe has at most 50 steps, like every batch. Shell, file and document steps can be part of it.

## Where recipes are stored

Each recipe is a file in the `recipes` folder of the data folder (`%LOCALAPPDATA%\DeskUse\recipes` by default), for example `recipe-export-report.json`. It is plain JSON that you can read, change and copy to another PC. To remove a recipe, delete it in the console, or delete its file; the AI has no action for that.

Every AI client that uses this data folder sees the same recipes.

:::caution[A recipe is not an approval]
Nothing in a recipe is trusted. Every step passes the same checks and the same policy as a single action, and with `--strict-approvals` a high-risk step asks you as it would outside a recipe. The files are not protected either: the AI can read and change them with its file tools.
:::

## Limits

- **It repeats, it does not understand.** The steps run as they were kept. If the program shows something unexpected, a step fails, and the model has to look at the screen and decide.
- **Labels are what it goes by.** An update of the program that renames a button, or another display language, breaks the steps that name it.
- **It does not undo.** When a recipe stops in the middle, the steps before it have happened. Running it again starts from the first step.
- **You can interrupt it like any batch.** Your mouse or keyboard ends it at the step that is running, and it does not go on by itself ([staying in control](../concepts/human-control.md#human-yield)). In [the background](./work-in-background.md) they do not end it; the emergency stop does.
- **Other apps wait.** A recipe that uses the mouse, the keyboard or a window keeps the desktop until its end. Another app that uses DeskUse waits for it, at most 45 seconds.
- **Look only.** While the AI may [only look](../concepts/human-control.md#look-only), no recipe can be kept, and a recipe stops with `LOOK_ONLY` at the first step that would change something. One that is running when you turn it on ends.

## Related pages

- [Tool reference](../reference/tools.md): every parameter of `batch`
- [Your first tasks](../start/first-task.md#batch): batches
- [What leaves your PC](../concepts/privacy.md#what-is-stored-on-disk): what is stored on disk
- [How-to guides](./index.md)
