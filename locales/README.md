# UI translations

Every user-facing text of the app (web console, lock screen, OAuth pages, tray menu, approval
dialog, desktop overlay, tunnel status, localized CLI lines) lives in one catalog per language:

| File | Language | Notes |
|---|---|---|
| `en.json` | English | Source of truth. Always compiled in. Default and fallback for every missing key. |
| `ja.json` | Japanese | cargo feature `locale-ja` |
| `zh-CN.json` | Chinese (Simplified) | cargo feature `locale-zh-cn` |

A catalog is a flat JSON object, UTF-8, one `"key": "text"` pair per line. Blank lines are fine;
comments are not (it is plain JSON). The build validates every catalog and fails with a clear
message if something is wrong, so a broken translation can never ship.

## Translating

1. Copy `en.json` to `<tag>.json`, where `<tag>` is a BCP 47 language tag: `fr.json`, `pt-BR.json`,
   `zh-TW.json`.
2. Translate the values only. Do not rename keys or add new ones: a key that is not in `en.json`
   is an error. You may leave keys out; they are shown in English until someone translates them.
3. Keep every `{placeholder}` exactly as it is in English (`{sec}`, `{tool}`, `{n}` ...). You may
   move it inside the sentence.
4. Keep `<strong>...</strong>` and `<code>...</code>` where English has them. No other HTML works:
   everything else is shown literally (text is always escaped).
5. A console label often stands in a narrow place (a navigation item, a button, a table column).
   Prefer the short word.
6. `meta.native_name` is the name of the language in that language. It is the label in the
   language switcher. If it is missing, the switcher shows the tag instead.
7. The four window titles `title.console`, `title.auth_bridge`, `title.oauth_consent` and
   `title.approval_dialog` must start with `DeskUse · ` (the name, a space, a middle dot
   `·`, a space) followed by a translated name. The app refuses to automate windows with these
   titles, in every language compiled into the build, so they must stay distinctive. The build
   rejects a title that breaks this rule.
8. Use one term per concept (pairing code, approval prompt, emergency stop and so on), the same
   one the documentation site uses in your language if it has pages in it. Keep the labels of
   other products (for example **Settings** and **Connected Apps** in the Gemini app) as that
   product shows them; do not translate them yourself.

Keys are grouped by where the text appears:

| Prefix | Where |
|---|---|
| `title.*` | Window / page titles |
| `web.*` | Browser pages: console and lock screen (`web.nav`, `web.lock`, `web.state`, `web.live`, `web.action`, `web.act` for the activity view, `web.part` and `web.err` for the time and the errors of an action, `web.approval`, `web.grants`, `web.connect`, `web.guide`, `web.set` for the settings, `web.diag`, `web.palette`, `web.keys`, ...), sign-in bridge (`web.bridge`), OAuth pages (`web.consent`, `web.oauth_error`) |
| `oauth.err.*` | Pairing-code errors shown on the OAuth consent page |
| `tunnel.*` | Tunnel status lines (console, CLI). The English text is also what the AI model reads in `desktop_status`, so keep it exact. |
| `cli.*` | Localized lines printed to the terminal |
| `dialog.*` | Native approval dialog |
| `settings.err.*` | Why the console did not save a setting |
| `tray.*` | Tray tooltip and menu |
| `overlay.*` | What is drawn over the desktop while the AI works: the label at the pointer and the status pill. The console says the same in the same words |

Text sent to the AI model (tool names, descriptions, results, errors, the skill) is **not** in the
catalogs. It is English only, on purpose, in every build.

## Registering a new locale

After adding `locales/<tag>.json`:

1. `crates/winuse-common/Cargo.toml`, section `[features]`: add `locale-<tag in lowercase> = []`
   and list it in `default`.
2. `crates/winuse-cli/Cargo.toml`, section `[features]`: add
   `locale-<tag in lowercase> = ["winuse-common/locale-<tag in lowercase>"]` and list it in
   `default`. Feature names are lowercase: `zh-TW.json` gets `locale-zh-tw`.
3. Optional: fonts come from the brand tokens (`assets/brand/tokens.css`), which already choose
   a font stack by `lang` for Chinese, Japanese and Korean. A language that needs another stack
   gets a `:lang(<tag>)` rule there.
4. Run the tests. They iterate over every compiled catalog, so the new locale is covered by the
   protected-title and page-rendering tests automatically:

   ```
   cargo test --workspace --locked
   cargo test --workspace --locked --no-default-features --features winuse-common/locale-<tag in lowercase>
   ```

   The first command tests the universal build, the second a build with English and your locale
   only. Set `DESKUSE_DATA_DIR` to a scratch folder first, so the tests do not write into
   the data folder of an installed copy.

The build stops if a catalog file has no feature, so step 1 cannot be forgotten.

To see what a locale still lacks, run `deskuse doctor`: `ui_locale_untranslated_keys` counts
the keys served in English per locale.

## How the language is chosen at runtime

First match wins:

1. `--lang <tag>` on the command line
2. environment variable `DESKUSE_LANG` (or legacy `GEMINI_WINUSE_LANG`)
3. `"language"` in `config.json` (`deskuse config --language <tag>`; `"auto"` is the default)
4. the Windows display language of the user
5. English

Empty or `auto` means "not set". A value is matched to the closest compiled locale: exact tag
first, then the same language (`ja-JP` -> `ja`, `en-GB` -> `en`). Chinese also has to agree on the
script: `zh`, `zh-CN`, `zh-SG`, `zh-Hans-*` are Simplified and use `zh-CN`; `zh-TW`, `zh-HK`,
`zh-MO`, `zh-Hant-*` are Traditional and do not fall back to the Simplified catalog. Until a
Traditional catalog exists they continue down the list and normally end at English. A value that
matches nothing is logged and skipped; startup never fails because of a language setting.

The browser pages start in that language and have their own switcher. The choice is kept in the
browser (`localStorage` key `winuse_lang`) and does not change the tray, dialog or CLI language.

## Single-locale builds

English is always included. To leave other locales out of a binary:

```
cargo build --release -p winuse-cli --no-default-features --features locale-ja
cargo test --workspace --no-default-features --features winuse-common/locale-ja
```

`scripts/build-release.ps1 -Locales ja` does the same and then scans the binary to prove that no
text of an excluded catalog is in it. (The multilingual risk keywords of
`config/default_policy.yaml` are in every build on purpose; they are not UI text.)

## For developers

- Add a key: add it to `en.json` (and to the other catalogs if you can translate it), then use it.
- Rust: there is no global locale. Take a `Locale` (`RuntimeState::locale()`, or a parameter) and
  call `locale.t("some.key")` or `locale.tf("some.key", &[("name", &value)])`. For a message the
  web console must be able to show in its own language, build a
  `UiMessage::key(locale, "some.key")` / `UiMessage::localized(locale, |l| ...)`.
- Web pages (`crates/winuse-mcp/assets/`, the console in `assets/console/`): write `<h1 data-i18n="web.some.key"></h1>`
  (leave the element empty), `data-i18n-html` for text with `<strong>`/`<code>`,
  `data-i18n-placeholder|alt|title|aria-label` for attributes. The server pre-renders these in
  the resolved locale; `assets/i18n.js` re-applies them when the visitor switches language.
- Links into the docs site: `<a data-doc="guides/remote-access/" href="{{docs_url}}guides/remote-access/">`.
  A link is its own element, never part of a catalog text; `i18n.js` points it at the docs in
  the visitor's language.
- A page carries the texts it can show and no others: the console those of its own language (the
  switcher gets another language from `/ui?lang=<tag>`), the small pages those of every language.
  The keys are collected from the template and from the quoted literals in the scripts, so a key
  that is put together at run time would be missing.
- Page script: `t('web.some.key')`, `t('web.other.key', {name: value})`, always with the key as
  one quoted literal. Write the result with `textContent`; the console scripts use
  `innerHTML` in one place, for escaped catalog text. Tests fail if a page references a key that is not in `en.json`, or if a `web.*`
  key is no longer used.
- Look: every page embeds the brand tokens (`assets/brand/tokens.css`) and uses `var(--gwu-*)`
  for colour, type, spacing and radii. Shared components are in `assets/base.css`, icons in
  `assets/icons.svg`, the light / dark choice in `assets/theme.js`. Pages load nothing from the
  network; a test checks that.
- Never put text that is matched against the desktop (window titles to protect, risk keywords,
  PII patterns) behind the UI locale. Those lists are the union of all languages:
  `PROTECTED_CONTROL_WINDOW_TITLES` is generated from every catalog compiled into the build, the
  keyword lists live in `config/default_policy.yaml`.
- Renaming the product: change the title values in the catalogs and the required prefix
  `BRAND_TITLE_PREFIX` in `crates/winuse-common/src/i18n_shared.rs`. The guard list and the tests
  are derived from them. Add the old prefix to `LEGACY_PROTECTED_TITLE_MARKERS` in the same
  file, so the windows of an older copy that is still running stay protected (the titles used
  before the rename to "DeskUse" are kept this way).
