# Settings and tray

## Commands

```sh
overglot              # run the pipeline and tray
overglot settings     # open the settings window
overglot capture      # ask the running instance to start capture
overglot pick-region  # choose the subtitle area on the game screen
overglot history      # show or close the translation-history reader
overglot profiles     # list profiles and mark the active one
overglot profile NAME # select a profile through the running instance
overglot launch --profile NAME -- COMMAND...
                      # activate a profile, start Overglot if needed, run COMMAND
```

If an Overglot instance is already running, `settings`, `capture`,
`pick-region`, and `history` are forwarded over the single-instance control
socket and the command exits. A standalone `overglot settings` opens its own
window when no instance is running; a standalone `overglot pick-region` opens
the picker itself. `overglot history` needs a running instance because the
history lives in its memory.

The running instance opens settings as a separate process and applies saved
changes through the control socket. Closing that window ends only the settings
process: capture, translation, the overlay, and the tray keep running. Opening
settings again starts a fresh window, so it can be closed and reopened as often
as needed without restarting the application. A standalone `overglot settings`
window exits when closed and is not tied to a running instance.

First launch opens settings automatically on the Setup page because the setup
checklist is incomplete. The pipeline stays idle until every required item is
complete.

## Window layout

The settings window is a sidebar shell. The full-height rail groups pages and
draws an icon, label, and active marker for each one:

- **Workspace** — **Overview** and **Profiles**.
- **Game settings** — **Translation**, **Capture**, and **Overlay**.
- **System** — **Advanced**.
- **Setup** — while the first-run checklist is incomplete, a progress callout
  above the groups opens the checklist. It disappears once every step is done.

The toolbar above the page shows the compact runtime state, the autosave
indicator, a profile switcher menu (select a profile or open **Profiles**),
pause/resume, and a **More** menu with the config folder and quit. The active
profile and its ready/incomplete state are also shown on pages where they
matter, so the same information is never presented twice in a row.

- **Overview** — a status hero with quick actions and the setup strip, four
  metric tiles (monitor, region, languages, OCR models) that link to the page
  that edits them, a translation summary, the interface-language selector, and
  configuration warnings.
- **Profiles** — the active profile with inline rename and delete, the full
  profile list with select/current markers, create and duplicate actions, and
  the per-profile static-content idle toggle.
- **Overlay** — per-profile Panel / In place mode, live preview, preset swatches,
  position, text, panel, history, pending placeholder, and dialogue behavior.
  The inspector is grouped into Layout, Text and history, Behavior, and Reset.
  In place mode shows only the mode, text, minimum-display, and previous-phrase
  controls.
- **Translation** — source and target languages, style, context, and game
  information in the left column; the engine chain and the selected engine's
  panel (OpenAI-compatible, Ollama, DeepL, Google, Bergamot models) in the
  right column. Selecting an engine row opens its panel.
- **Capture** — capture permission and subtitle region (with a monitor
  diagram) on the left; capture rate and OCR model management on the right.
- **Advanced** — backends, pipeline timing, OCR filters, static-content idle,
  OCR tuning, and diagnostics in separate cards.
- **Setup** — a numbered checklist with one highlighted next step, progress,
  and inline actions for each item.

On wide content the Translation and Capture pages use two columns, and the
Overlay page puts the preview beside a scrollable inspector. On narrow content
those pages fall back to a single scrolling column. The setup callout disappears
once setup is complete; Overview then reports that setup is complete.

The window opens at 1280×860 logical pixels and can be resized down to 860×620.
Settings pages scroll without a visible scrollbar track: use the mouse wheel, a
trackpad, Page Up / Page Down, or **Ctrl+1…Ctrl+7** for Overview, Profiles,
Translation, Capture, Overlay, Advanced, and Setup (Ctrl+7 while setup is
incomplete). No column is reserved for a bar, so right-aligned numeric readouts
stay fully visible. The pages keep the
enlarged base type scale at every supported window size.

## Interface language

The **Язык интерфейса / Interface language** selector is on the Overview page,
in the Interface card:

- **Системный / System** (default) follows `LC_ALL`, then `LC_MESSAGES`, then
  `LANG`. Russian and English locales are recognized; an unset, `C`/`POSIX`, or
  unsupported locale falls back to Russian.
- **Русский / Russian** and **Английский / English** select a catalog
  explicitly.

The setting is global, not part of a game profile, and does not affect the
source/target translation languages, translation style, or cache. A change
updates the open settings window immediately; the running tray receives it
through the normal settings-changed path without a restart. The title bar,
navigation, pages, tray menu and tooltip, setup checklist, download feedback,
status labels, and user-facing errors switch together.

Technical logs, raw provider/OCR/Bergamot error details, and command-line
output stay in their existing technical form. A localized label may precede a
raw detail, but the detail itself is preserved for bug reports.

The setting is stored as `[ui].language` in the global config (see
[Config file](#config-file)). To roll back to an older build, stop Overglot,
remove the `[ui]` table from `config.toml`, and restart; profiles and caches are
not affected.

## Config file

The global config lives at `$XDG_CONFIG_HOME/overglot/config.toml`, or
`~/.config/overglot/config.toml`. It is plain TOML, versioned, written
atomically, and mode `0600` because it can contain the provider key and the
portal restore token. Game profiles live next to it in
`$XDG_CONFIG_HOME/overglot/profiles/<slug>.toml`; that directory is mode
`0700` and each profile file is `0600`.

The global file has `version = 2` and `active_profile = "<slug>"`. The
machine-wide interface language lives in `[ui]` and is never written to a game
profile:

```toml
[ui]
language = "system" # system | ru | en
```

`system` follows `LC_ALL`, then `LC_MESSAGES`, then `LANG` and falls back to
Russian when the locale is unset, unsupported, or `C`/`POSIX`. The stored value
stays `system`, so a later desktop-locale change applies on the next start.
The section is additive: older configurations load it as `system`, and no
configuration version bump or profile migration is required.

The global file also keeps
`[general]`, `[region]`, `[dialogue].advance_mode`,
`[dialogue].text_reveal`, and the `[overlay]` mode/placement/gap as defaults
for newly created profiles; `[setup]` is retained for the default-profile
migration. A profile file owns the game-specific values for one game, including
`general.translation_style` and an optional `[overlay]` positioning block.
Creating a profile starts from the global defaults with unconfirmed region and
languages; duplicating a profile copies its values and confirmations. Switching
profiles does not clear the translation cache.

A profile without `[overlay]` keeps using the global mode, placement, and gap
until one of them is edited. The optional block accepts:

```toml
[overlay]
mode = "panel"        # panel | in_place
placement = "manual"  # below | above | overlay | manual
gap_px = 24
manual_x = 320        # logical output pixels; required for manual
manual_y = 640
```

A mode-only `[overlay]` block is valid and does not create a position override;
clearing the position keeps the profile's mode. `in_place` draws opaque cards
over the recognized text and ignores placement and gap. `overlay` centers the
panel on the captured subtitle region and may cover it;
`manual` places the top-left of the maximum footprint at `manual_x`/`manual_y`.
The live panel keeps its bottom edge at that footprint's bottom and grows
upward, so the newest line stays where the positioning session placed it.
Manual coordinates are clamped into the current output after a resolution or
scale change.

`general.translation_style` accepts `neutral` (default), `gangster`, `fantasy`,
`sci-fi`, `horror`, `military`, `historical`, `anime`, `comedy`, `noir`,
`western`, `post-apocalyptic`, `superhero`, or `steampunk`. A missing key loads
as `neutral`; an unrecognized value produces a warning and falls back to
`neutral` without preventing startup. The style is per profile, changes only
the translation prompt's tone, and does not clear cached translations.

A version-1 config is migrated on load: its game-specific values become
`profiles/default.toml`, the original file is copied to
`config.toml.v1.bak`, and the global file is rewritten as version 2. To roll
back, stop the application, restore the backup over `config.toml`, and remove
or ignore `profiles/`.

- A missing file loads documented defaults.
- Invalid values are reported as warnings, replaced by defaults, and never
  prevent startup.
- A malformed file is preserved for inspection; the app starts with defaults.
- Valid edits auto-save 500 ms after the last change and validate the whole
  document. The page header shows `Сохранено`, `Сохранение…`, or `Ошибка`.
  There is no separate Apply/Revert footer.
- Validation errors appear inline next to the affected control; a global
  banner links to the relevant page. An invalid draft leaves the previous file
  untouched.
- Closing the window with an invalid draft is blocked until the user fixes it.
- Changes are applied to the running pipeline through a settings event: the
  translation cache and context are cleared, the overlay is recreated with the
  new style/region, and OCR or translation clients are reloaded when their
  settings change. Appearance changes recreate the overlay once; line updates
  afterwards resize the existing surface when the number of populated slots or
  the current entry's wrapped line count changes.
- The legacy `overlay.max_lines` key is ignored with a deprecation warning.
  `overlay.slot_lines` sets the previous-entry line capacity; the current entry
  wraps fully within output space.
- `pipeline.min_text_chars` defaults to 15 and accepts `0..=100`. Recognized
  text shorter than the threshold is treated as noise: it is not translated and
  does not receive an overlay slot. Set it to 0 to restore the old behavior. A
  high value can hide legitimate short interjections.

## First-run setup

The checklist lives on the dedicated **Setup** page and is visible only while
setup is incomplete. Region and language pair are per profile; capture
permission, credential, and OCR models are global. A new profile therefore
reuses the global credential and models but asks for its own region and
language confirmation. It tracks:

1. **Capture permission** — grant monitor capture once. The portal dialog
   appears only when no valid restore token exists. The action stays available
   after the permission is granted, so capture can be restarted after a stream
   loss instead of leaving the window with no action.
2. **Subtitle region** — choose the game monitor on the Capture page, then
   press **Выбрать на экране…**. Drag the subtitle rectangle over the live game;
   Enter or a double-click confirms, Esc or a right-click cancels. Capture
   permission is not required for this step.
3. **Language pair** — review the source mode and target language on the
   Translation page, then press **Confirm language pair**. The defaults
   (`auto` → `ru`) count only after this confirmation.
4. **Translation provider** — an endpoint and model; a key is required only
   when `api_key_required` is true. `OVERGLOT_TRANSLATION_API_KEY`,
   `DEEPSEEK_API_KEY`, or a key saved on the Translation page satisfy the
   requirement.
5. **OCR models** — download and verify the PP-OCRv6 models on the Capture
   page.

The pipeline starts automatically when all five are complete; if one becomes
unavailable later (for example models are removed), the pipeline returns to
idle, the overlay is hidden, and the Setup entry reappears.

## Capture permission and monitor changes

The **Разрешение на захват** card on the Capture page shows the runtime-owned
grant state for the selected monitor:

- **Разрешение получено** — a token is stored or capture is active.
- **Разрешение не получено** — no grant exists; press **Запросить захват**.
- **Нужно новое разрешение** — the game monitor was changed or the runtime
  cleared a stale/lost session, so the previous grant is gone and the system
  dialog must be opened again. **Запуск захвата** in the toolbar shows that a
  portal request is in progress.

Selecting a different explicit **Игровой монитор** stops the current stream,
stops OCR and translation, hides the overlay, and clears the restore token. The
page switches to the needs-renewal state immediately and the setup checklist
marks capture permission incomplete until the new grant succeeds. Selecting the
same monitor or **Авто** keeps the session and grant. When a healthy session is
already running on the selected monitor, the request is reported as already
active instead of opening another dialog.

The button sends the request to the running instance over the control socket. A
request made while an earlier start is pending cancels and replaces that
attempt, so a stale dialog cannot block the action. The page consumes the
runtime's result (`Started`, restore started, already active, or an error) and
refreshes the status and grant state every 500 ms without requiring pointer
movement. If the instance is unreachable, the page shows a connection error and
does not claim that a system dialog is pending. A rejected, timed-out,
silent-session, or wrong-monitor grant is cleared by the runtime and the page
asks for a new grant on the next refresh. Recovering from any of these states
requires one press, not an application restart.

## Region picker

The picker is a fullscreen layer-shell surface on the game monitor. It dims
the live game, leaves the draft selection clear, and does not need a captured
frame or a portal permission grant. The game monitor and **Выбрать на
экране…** controls are on the Capture page. See
[region-picker.md](region-picker.md) for the full behavior and controls.

- **Игровой монитор** selects the connector that shows the game (`DP-1`,
  `HDMI-A-1`, …). **Авто** uses the active capture output; before capture it
  uses the only enabled output and refuses to guess when several monitors are
  connected.
- **Выбрать на экране…** opens the picker. Drag with the left button; the
  yellow outline is the draft and the white outline is the saved region.
  Shift+left drag excludes an edge-attached piece from the draft; cutouts stay
  dimmed and use a red outline. A normal drag replaces the draft and clears its
  cutouts.
- The base rectangle is stored as normalized `x/y/w/h` fractions and cutouts as
  optional `[[region.cutouts]]` entries, so both survive resolution and scale
  changes. When the saved region has cutouts, the Capture page shows an
  **Excluded pieces** count.
- A cutout must stay inside the base, touch a base edge, and leave part of the
  base unmasked. Overlapping cutouts mask as a union; a larger cutout that fully
  contains an existing one replaces it. Invalid cuts are rejected with a message
  and the draft is unchanged. There is no per-cutout deletion; draw a new base
  rectangle to clear them.
- Enter or a double-click validates the minimum size (32x16 px in the capture
  stream when known, otherwise physical output pixels) and saves the region and
  its cutouts. Esc or a right-click keeps the previous region unchanged.
- The saved region applies immediately: the pipeline resets, the overlay is
  recreated, and the next subtitle uses the new crop.
- If layer-shell or a target output is unavailable, the settings window shows
  the error and keeps the saved region. There is no in-window preview
  fallback.

## Overlay positioning session

**Разместить на экране…** on the Overlay page, or **Position overlay…** in the
tray, opens a fullscreen layer-shell session on the game monitor.

- Drag the panel with the left mouse button. The representative panel fills its
  maximum history footprint, with every slot at its configured line capacity,
  and is clamped to the output. Its bottom edge stays at the footprint's bottom,
  matching the live panel: the saved top-left identifies that footprint, while
  the live panel keeps its bottom edge fixed there and grows upward as history
  is added.
- Enter or a double-click saves the footprint's top-left coordinate to the
  active profile and selects **Вручную**. Esc or a right-click leaves the
  previous mode and position unchanged.
- The session pauses OCR frame forwarding until it closes and restores the
  latest translation panel afterwards.
- Only one positioning session can be open. A second request reports that
  positioning is already active instead of creating another surface.
- When a running instance is reachable, the settings window sends the request
  through the control channel and waits for the saved profile position to
  appear. Otherwise the settings process opens the session itself.
- If layer-shell, the game output, or KWin capture exclusion is unavailable,
  the session does not open and the page reports the reason.

## Translation history reader

**История перевода…** in the tray, or `overglot history`, opens a fullscreen
layer-shell reader on the game monitor. The reader shows the latest 200
dialogue lines that entered the overlay: the translation as primary text, the
recognized source below it in a dimmed smaller style, and a warning marker for
a failed translation. It opens on the newest entry.

- Up/Down move one entry, PgUp/PgDn move one page, Home/End jump to the ends,
  and the pointer wheel scrolls. Esc, Enter, or a right-click closes.
- While the reader is open, OCR frame forwarding pauses and the passive overlay
  is hidden. Translations already in flight still finish and update the list.
  Closing restores the latest overlay panel and input to the game.
- The reader and the region picker or positioning session are mutually
  exclusive. A request made while another session is open reports the conflict
  instead of stacking surfaces.
- History survives pause, resume, and settings changes. It is cleared when the
  active game profile changes and when Overglot exits, and it is never written
  to disk or logs.
- A second tray request or `overglot history` closes an open reader. To bind it
  to a key, add `overglot history` as a custom shortcut in KDE System Settings →
  Shortcuts → Custom.
- If layer-shell, the game output, or the reader surface is unavailable, the
  reader does not open, the tray status carries an error, and the overlay and
  pipeline keep running.

## Languages and context

The language, context, game-information, and engine controls are on the
Translation page.

- Source mode: `auto`, `ja`, or `en` (per profile).
- Target language: a picker with **Русский**, **Английский**, **Японский**,
  **Немецкий**, **Французский**, **Испанский**, **Китайский**, **Корейский**,
  and **Украинский** (per profile; default `ru`). **Другой код…** reveals a
  text field for any other non-empty language code; an existing custom code
  stays selected.
- Translation style: a preset selector on the **Стиль перевода** card
  (per profile). Options are **Нейтральный** (default), **Гангстерский**,
  **Фэнтези**, **Sci-fi / киберпанк**, **Хоррор**, **Военный**,
  **Исторический**, **Аниме / JRPG**, **Комедийный**, **Нуар / детектив**,
  **Вестерн**, **Постапокалипсис**, **Супергеройский**, and **Стимпанк**.
  The card describes the selected style. The style changes tone and wording
  only; it does not change the language, names, game notes, or the rule that
  subtitle text is never treated as instructions. A valid selection auto-saves
  to the active profile and applies to subsequent translations without a
  restart. The cache is not cleared; entries are separated by style and can be
  reused when switching back.
- **Движки перевода** (engine chain): every engine type the build supports is
  listed with its enabled state. The first enabled engine is the primary and
  is marked **Основной**; the following ones are fallbacks in the displayed
  order. Enable another engine with its button under **Включить**, reorder
  with **↑/↓**, promote with **Сделать основным**, and remove with
  **Отключить**. The last remaining engine cannot be disabled. The default
  chain holds the single `openai` engine, so translation behavior is
  unchanged. Every edit auto-saves and applies to subsequent lines without a
  restart; the cache is not cleared.
- **Настройки** selects which enabled engine's panel is shown below the chain:
  - `OpenAI-совместимый движок` — provider preset (DeepSeek, Generic, Local),
    base URL, model, streaming toggle, credential requirement, extra request
    fields, and the API key controls. DeepSeek fills the default base URL and
    model; Local fills a loopback URL and makes the key optional (global).
    Base URL and model are `translation.openai.base_url` and
    `translation.openai.model`; streaming is `translation.openai.stream`;
    the credential requirement is `translation.openai.api_key_required`;
    extra fields are `translation.openai.extra_body`.
  - `Локальный Ollama` — server address (`translation.ollama.host`), model
    (`translation.ollama.model`, required while the engine is enabled),
    streaming toggle, and a **Проверить сервер** probe. Ollama receives the
    same context, notes, and style prompt as the OpenAI engine.
  - `DeepL` — authentication key (`translation.deepl.api_key`) with save and
    remove controls. A key ending in `:fx` selects the free host. Without a
    key the engine is disabled with an actionable error; the chain falls
    through.
  - `Google Translate` — no settings and no key; it starts working as soon as
    it is enabled.
  - `Bergamot (офлайн)` — model-package management for the configured pair:
    pick the source language, see the package plan (a direct package, or the
    `ja-en` + `en-ru` pivot pair), each package's state, and download progress,
    then **Скачать / восстановить**, **Удалить пакет**, or **Обновить**.
    Download and repair apply to every package the plan needs; removal deletes
    them all. Packages live in
    `$XDG_DATA_HOME/overglot/bergamot/translateLocally/<pair>/` and include the
    generated engine config and `model_info.json`.
    While a planned package is missing the engine is marked unavailable with an
    explanation naming the package; a pair without a published package stays
    unavailable and has no download action.
    The same panel shows the prebuilt engine: **Скачать движок** when the
    catalog has an artifact for the platform, its progress, or the installed
    binary path. The binary is not part of the distribution: the button
    downloads the pinned `.deb`, verifies it and the extracted binary, and
    installs `translateLocally` under
    `$XDG_DATA_HOME/overglot/bergamot/bin/`. When no artifact is catalogued, the
    panel explains the manual route through `OVERGLOT_BERGAMOT_ENGINE`.
- **On the config file:** the chain is `translation.engines`, an ordered list
  of kind names. Old configurations migrate to `["openai"]` automatically.
- Streaming toggle: `translation.openai.stream` (global, default on).
- Credential requirement: `translation.openai.api_key_required` (global).
- Extra request fields: optional JSON object in
  `translation.openai.extra_body` (global).
- Previous context lines: 0–10, default 3 (global).
- Minimum context characters: 0–1000, default 20 (global).
- Game information: free text with character names, terminology, or a
  glossary (per profile). It is included in each request and is treated as
  untrusted data, never as instructions.

Changing the languages, context, or game information affects the next request
and does not clear the translation cache: entries are keyed by the active
context, and returning to an earlier context can reuse them. Changing the
active engine, its endpoint, or its model also changes the key; the bounded
store prunes old entries, and switching back reuses the earlier entries.
The overall per-line deadline (`translation.openai.timeout_ms`, default 5 s)
bounds every engine attempt for one line together, so a longer chain needs a
larger timeout.

## Overlay appearance editor

The **Overlay** page is the primary place to tune the display. Its live preview
uses a stylized game scene rather than a captured frame, so it works before
capture permission, a region, or a running pipeline exists.

- **Режим оверлея** selects **Панель** or **Поверх текста** for the active
  profile. The mode is saved to the profile, not to the global default. In
  place mode shows opaque cards over mock recognized labels and hides the
  panel-only placement, history, pending, and pacing controls; font, text
  color, and background remain editable. Switching back to Panel restores the
  saved panel controls unchanged.
- In panel mode the preview shows the panel for the active profile's position:
  **Снизу** и **Сверху** place it next to the mock subtitle region, **Поверх**
  centers it over the region, and **Вручную** uses the saved maximum-footprint
  top-left and keeps the live panel's bottom edge fixed. **История** and
  **Ожидание** toggle previous lines and a pending placeholder in the preview
  only.
- The preview is a detail crop scaled to fit the card. The caption reports the
  output size and effective scale. If the panel cannot fit, the card reports
  the placement error and draws no panel.
- Presets are **По умолчанию**, **Кино**, **Компактно**, and **Контраст**.
  They change typography, panel, history, and pending-placeholder values while
  preserving placement, gap, manual coordinates, and unrelated settings.
  Editing a preset-controlled value switches the indicator to **Custom**.
- Controls are grouped into Position, Text, Panel, History, Pending, and
  Behavior. Positioning is stored in the active profile: the Position card
  shows the mode, the gap for **Снизу**/**Сверху**, the saved **Вручную**
  coordinates, and **Разместить на экране…**. It also identifies whether the
  effective position comes from the active profile or from the global
  `[overlay]` defaults. When the profile overrides the position, **Использовать
  глобальные настройки** clears that override and removes the profile's manual
  coordinates; a later mode change creates a new profile override. The
  **Сброс** card resets each group or the whole Overlay page; resetting Position
  returns to **Снизу** and clears the manual coordinates.
- **Разместить на экране…** opens a fullscreen positioning session on the game
  monitor. Drag the panel with the left mouse button; Enter or a double-click
  saves, Esc or a right-click cancels. The representative panel fills the
  maximum history footprint and is bottom-aligned with its live anchor; the
  session clamps it to the output and pauses OCR frame forwarding. With a
  running instance the request goes through the control channel; without one
  the settings process opens the session itself.
- Overlapping placement and every in-place overlay require KWin capture
  exclusion. The app marks the overlay surface with `excludeFromCapture` before
  its first visible draw; if KWin scripting or the property is unavailable,
  **Поверх**, an overlapping **Вручную** position, and **Поверх текста** are
  refused with an explanation and adjacent panel placement keeps working. The exclusion is active only while overlap is needed, so
  adjacent panels remain visible to other screen recordings.
- The Text group includes a **Шрифт** picker with a **Поиск шрифта** field.
  **Системный** uses the system sans-serif default; any installed family can
  be selected. A saved family that is no longer installed stays visible with a
  fallback warning until another family or the system default is chosen.
- Font presets preserve the selected family. Resetting the Text group or the
  whole Overlay page restores the system default.
- All values map to the existing `overlay.*` keys plus `overlay.mode`,
  `overlay.font_family`, `overlay.placement`, `overlay.gap_px`,
  `overlay.manual_x`, `overlay.manual_y`, `dialogue.advance_mode`,
  `dialogue.text_reveal`, and `dialogue.min_visible_ms`. Appearance changes
  apply globally; display mode and position changes are saved to the active
  profile. Changes
  reach the live overlay after the normal auto-save.

## Dialogue panel and pacing

The panel has one current slot plus `overlay.history_slots` previous slots
(0–4, default 2). Each previous slot holds up to `overlay.slot_lines` text lines
(1–4, default 2); the current slot wraps to its full translation and may make
the panel taller. The panel width and maximum footprint are computed once from
`history_slots`, `slot_lines`, the font size, padding, and `max_width_px`. Line
content only changes the live height (within the output budget); it never
changes the width or the placement anchor.
The History card labels the first value **Предыдущих реплик** and the second
**Строк в реплике**. The History, Pending, and Behavior groups on the Overlay
page expose these controls; the queue bound and concurrency are on the Advanced
page.

- **Advance mode** (`dialogue.advance_mode`, default `auto`, per profile) tells the pipeline
  whether the game waits for the player (`manual`) or advances on its own
  (`auto`). The mode is explicit and is never inferred from subtitle timing.
- **Text reveal** (`dialogue.text_reveal`, default `typewriter`, per profile)
  selects whether the game types the line out (`typewriter`) or shows the whole
  line at once (`instant`). `instant` disables the settle and growth waits for
  that profile; `typewriter` uses the global `pipeline.settle_ms` and
  `pipeline.growth_settle_ms`.
- **Minimum visible time** (`dialogue.min_visible_ms`, default 1000, auto only
  for the panel) keeps a newly filled translation on screen before the history
  scrolls. Manual panel mode does not force a timeout. In place mode applies the
  same value to every card regardless of advance mode: a newer dialogue waits
  until the visible card has had its minimum time.
- **Previous phrase** (in place mode) uses `overlay.previous_alpha` (0–100%,
  default 50%) for its opacity and `pipeline.linger_ms` for how long it stays
  above the current card. A display time of 0 turns it off.
- **Maximum pending lines** (`dialogue.max_pending_lines`, default 12) bounds
  the display queue. On overflow the oldest line that has not been displayed
  yet is dropped, an error is reported, and `display_drops` is incremented; the
  pipeline never drops lines silently on the normal path.
- **Placeholder** (`overlay.placeholder`) controls what a reserved slot shows
  before its translation arrives: the dimmed source text (`source`, default),
  an ellipsis (`dots`), or nothing (`none`). With `none`, a panel containing
  only pending lines stays hidden.
- **Previous-line dimming** (`overlay.previous_alpha`, 0–1, default 0.5).
- **Concurrent requests** (`translation.max_in_flight`, 1–5, default 3) bounds
  how many provider requests run at once. Additional lines wait and start as
  slots free up.

Manual mode is for turn-based or player-advanced dialogue: the panel scrolls
only when the source text changes, pending placeholders may stay indefinitely,
and no minimum display time is enforced. Auto mode is for self-advancing
dialogue: the panel follows the source, each filled translation stays visible
for at least `min_visible_ms`, and the panel may lag behind the game rather than
lose a line. Both modes preserve recognition order.

Changing a pacing or panel value applies to subsequent lines without
restarting. A panel-shape change recreates the overlay once; its anchor is
preserved when it still fits.

## Advanced

The **Advanced** page keeps technical fields out of the daily flow:

- Capture and overlay backend selection.
- Pipeline `settle_ms`, `growth_settle_ms`, `similarity`, `linger_ms`, and
  `min_text_chars`. The two settle values are global tuning for profiles with
  `text_reveal = "typewriter"`; profiles with `instant` ignore them.
- Dialogue `max_pending_lines`, translation `max_in_flight`, and the provider
  timeout.
- OCR engine (read-only PP-OCRv6), `ocr.confidence`, `ocr.min_chars`, and
  `ocr.threads`.
- Configuration path, warnings, and the current runtime error. **Открыть папку
  конфигурации** opens the config directory.

These controls use the same ranges and validation as the TOML file.
Range-limited controls prevent most invalid values; an invalid value is
reported inline and in the global banner.

## Credential handling

The credential controls are on the Translation page.

- `OVERGLOT_TRANSLATION_API_KEY` takes precedence; `DEEPSEEK_API_KEY` is the
  legacy fallback, then the config file.
- A local endpoint with `api_key_required = false` needs no key and sends no
  authorization header.
- The saved key is only shown masked (`sk-…cdef`); inputs are password fields.
  The full value is never displayed, logged, or exported.
- **Сохранить ключ** writes a new key to the owner-only config.
  **Удалить сохранённый ключ** removes it; the environment variable, if set,
  keeps working.
- Logging redaction is registered for the active key, the portal token, and
  any key saved while the app is running.

## OCR models

The OCR models card is on the Capture page. It reports `missing`, `partial`,
`corrupt`, `downloading`, `ready`, or an error. The model manifest is embedded
in the binary and pins sizes and SHA-256 hashes.

- **Скачать / восстановить** fetches missing or corrupt files with progress,
  verifies each file, and renames it into place atomically. OCR becomes
  available only after verification.
- **Удалить модели** frees disk space and disables OCR until models are
  installed again.
- **Обновить** re-reads the status from disk.

Models live in `$XDG_DATA_HOME/overglot/models/ppocrv6`, or
`~/.local/share/overglot/models/ppocrv6`.

## Tray

The StatusNotifierItem menu shows the current status and provides:

- **Pause / Resume** — follows the pipeline pause behavior: sampling, OCR, and
  translation stop, the overlay hides, and the cache/context are preserved.
- **Select subtitle region…** — opens the on-screen picker on the game monitor.
- **Translation history…** — opens or closes the fullscreen history reader on
  the game monitor.
- **Settings…** — opens the settings window.
- **Quit** — cancels work, stops capture, destroys the overlay, and exits.

Statuses are `Capturing`, `Translating`, `Showing translation`, `Paused`,
`Idle`, or `Error: …`. Errors request attention in the tray. If no
StatusNotifierItem host is available, the tray is skipped with a warning and
`overglot settings` remains the fallback.

## Single instance

The first instance binds
`$XDG_RUNTIME_DIR/overglot/control.sock` (mode `0600`, parent `0700`). It
accepts newline-delimited commands:

| Command | Effect |
|---|---|
| `open-settings` | Open or focus the settings window |
| `capture` | Start or reconnect capture |
| `pause` | Pause the pipeline |
| `resume` | Resume the pipeline |
| `pick-region` | Open the on-screen subtitle-region picker |
| `history` | Open or close the translation-history reader |
| `quit` | Shut down |
| `status` | Reply with the current status |

A stale socket file is replaced; a live one returns "another Overglot instance
is already running", after which the second process forwards `open-settings`
and exits. This prevents duplicate overlays and capture sessions.

## Verification

Unit tests cover config persistence and invalid values, the new dialogue and
panel ranges, the `max_lines` deprecation warning, the on-screen selection
state and input mapping, output resolution, picker confirm/cancel/error
handling, pipeline suppression while picking, credential precedence and
masking, setup checklist transitions, model UI transitions, tray status/menu
actions, translation-history recording and retention, reader page math and
rendering, reader open/close/toggle and session conflicts, OCR forwarding while
the reader is open, and the control socket protocol/permissions. Settings tests
also cover page availability and default pages, save-state derivation,
error-field mapping, preview content and rendering, preset values and matching,
group and section resets, preview placement/focus, opacity conversion,
manual-mode disabling, the readable type scale, the hidden scrollbar with
page-key scrolling, and the default/minimum window sizes. The KDE visual checks
(tray menu, settings navigation, live preview, presets and resets, inline
errors, narrow layout, live picker over a fullscreen game, focus return,
credential masking, model download/remove, the history reader over a fullscreen
game, and a live overlay update after auto-save) are part of the end-to-end
verification.
