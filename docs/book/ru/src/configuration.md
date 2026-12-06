# Конфигурация

Overglot хранит настройки в TOML. Обычно их меняют через
[окно настроек](settings.md); эта страница — полный справочник по значениям по
умолчанию, диапазонам, расположению файлов и миграции.

## Файлы и миграция

| Путь | Содержимое | Права |
|---|---|---|
| `$XDG_CONFIG_HOME/overglot/config.toml` | Глобальная конфигурация и slug активного профиля | `0600`, каталог `0700` |
| `$XDG_CONFIG_HOME/overglot/profiles/<slug>.toml` | Профили игр | `0600`, каталог `0700` |
| `$XDG_DATA_HOME/overglot/models/ppocrv6/` | Проверенные OCR-модели | — |
| `$XDG_DATA_HOME/overglot/lexicon/` | Английский словарь Hunspell | — |
| `$XDG_DATA_HOME/overglot/bergamot/` | Офлайн-движок и языковые пакеты | — |
| `$XDG_CACHE_HOME/overglot/translations.redb` | Кеш переводов | `0600`, каталог `0700` |
| `$XDG_RUNTIME_DIR/overglot/control.sock` | Сокет управления единственным экземпляром | `0600`, каталог `0700` |

Если переменные XDG не заданы, действуют обычные значения: `~/.config`,
`~/.local/share`, `~/.cache` и каталог сеанса. Если `$XDG_RUNTIME_DIR` нет,
сокет управления переносится в каталог с uid в системном временном каталоге.

Файл читается при запуске. Отсутствующая секция заменяется значениями по
умолчанию. Неверное значение попадает в предупреждения и заменяется значением
по умолчанию; остальной файл применяется. Файл, который не удаётся разобрать как
TOML, сохраняется без изменений, а Overglot запускается со значениями по
умолчанию и не перезаписывает его.

### Миграция версии 1

Файл версии 1 мигрирует один раз:

- его настройки становятся профилем **default**;
- новый глобальный файл записывается с `version = 2`;
- исходный файл сохраняется рядом как `config.toml.v1.bak`;
- старая таблица `[translation.deepseek]` читается как
  `[translation.openai]` и при следующем сохранении переписывается под новым
  именем;
- устаревший ключ `overlay.max_lines` игнорируется с предупреждением;
  используйте `history_slots` и `slot_lines`.

## Полный пример

Ниже — эффективная конфигурация по умолчанию. Необязательные ключи показаны
закомментированными. В профилях хранится только профильная часть секций;
глобальный файл хранит остальное.

```toml
version = 2
active_profile = "default"

[ui]
# system, ru или en
language = "system"

[general]
# auto, ja или en
source_language = "auto"
target_language = "ru"
game_notes = ""
translation_style = "neutral"  # neutral, gangster, fantasy, sci-fi, ...

[capture]
backend = "auto"               # auto или portal
fps = 4                        # 1..=10
# output = "DP-1"              # имя коннектора
# restore_token = "..."        # управляется порталом

[region]
x = 0.15
y = 0.78
w = 0.70
h = 0.16

# [[region.cutouts]]
# x = 0.15
# y = 0.78
# w = 0.10
# h = 0.05

[setup]
region_confirmed = false
languages_confirmed = false

[ocr]
engine = "ppocr-v6"
confidence = 0.5               # 0..=1
min_chars = 2                  # 1..=100
threads = 2                    # 1..=16
det_limit_side_len = 960       # 480..=1280
enhance_contrast = false       # принадлежит профилю; контраст перед OCR

[pipeline]
settle_ms = 500                # 0..=10000
growth_settle_ms = 1000        # 0..=10000
similarity = 0.85              # 0..=1
linger_ms = 2500               # 0..=60000
min_text_chars = 15            # 0..=100
filter_patterns = []           # до 64 regex, по 512 символов

# адаптивное OCR: фокусная полоса
idle_enter_threshold = 0.01
idle_unlock_threshold = 0.02
idle_text_similarity = 0.95
idle_passes = 3                # 1..=10
idle_min_ms = 250
idle_sample_ms = 1500          # 200..=10000, интервал OCR-проб
idle_deep_sample_ms = 6000     # 500..=30000, >= idle_sample_ms
idle_burst_samples = 8         # 1..=64

[dialogue]
advance_mode = "auto"          # auto или manual
text_reveal = "typewriter"     # typewriter или instant
static_content_idle = true     # false = высокая нагрузка CPU
min_visible_ms = 1000          # 0..=10000
max_pending_lines = 12         # 1..=64

[overlay]
backend = "auto"               # auto или layer-shell
mode = "panel"                 # panel или in_place
in_place_grouping = "background"  # background или nearby
placement = "below"            # below, above, overlay или manual
gap_px = 24                    # 0..=1000
# manual_x = 100               # 0..=100000, нужен manual_y
# manual_y = 100
font_size = 28                 # 6..=200
# font_family = "Noto Sans"
max_width_px = 900             # 100..=10000
history_slots = 2              # 0..=4
slot_lines = 2                 # 1..=4
previous_alpha = 0.5           # 0..=1
placeholder = "source"         # source, dots или none
padding = 12                   # 0..=100
corner_radius = 8              # 0..=100
text_color = "#FFFFFFFF"
background = "#000000B0"

[translation]
max_in_flight = 3              # 1..=5
# Упорядоченная цепочка резервных движков. Первый — основной.
engines = ["openai"]           # openai, gigachat, ollama, deepl, google, bergamot

[translation.openai]
preset = "deepseek"            # deepseek или generic
base_url = "https://api.deepseek.com"
model = "deepseek-flash"
context_lines = 3              # 0..=10
min_context_chars = 20         # 0..=1000
timeout_ms = 5000              # 500..=60000, общий для всей цепочки
stream = true
api_key_required = true
# extra_body = '{"thinking": {"type": "disabled"}}'
# api_key = "sk-..."           # лучше использовать переменную окружения

[translation.gigachat]
model = "GigaChat-2-Max"
# auth_key = "..."             # лучше использовать GIGACHAT_AUTH_KEY

[translation.ollama]
host = "http://127.0.0.1:11434"
model = ""                     # обязателен, если Ollama включена
stream = true

[translation.deepl]
# api_key = "..."              # ключи с суффиксом :fx идут на бесплатный хост

[translation.google]

[translation.bergamot]
```

## `[ui]`

| Ключ | По умолчанию | Значения |
|---|---|---|
| `language` | `system` | `system`, `ru`, `en` |

`system` учитывает `LC_ALL`, `LC_MESSAGES` и `LANG`; неподдерживаемая локаль
откатывается к русскому. Секция глобальная и не хранится в профиле.

## `[general]`

| Ключ | По умолчанию | Значения |
|---|---|---|
| `source_language` | `auto` | `auto`, `ja`, `en` |
| `target_language` | `ru` | код языка |
| `game_notes` | пусто | свободный текст |
| `translation_style` | `neutral` | см. ниже |

Стили: `neutral`, `gangster`, `fantasy`, `sci-fi`, `horror`, `military`,
`historical`, `anime`, `comedy`, `noir`, `western`, `post-apocalyptic`,
`superhero`, `steampunk`.

Ключи принадлежат профилю. `auto` определяет японский по кане или иероглифам
CJK, иначе использует английский.

## `[capture]`

| Ключ | По умолчанию | Значения |
|---|---|---|
| `backend` | `auto` | `auto`, `portal` |
| `fps` | `4` | `1..=10` |
| `output` | не задан | коннектор монитора, например `DP-1` |
| `restore_token` | не задан | управляется порталом |

`output` закрепляет монитор, на который нацелен выборщик, и устраняет
неоднозначность одинаковых по размеру выходов при калибровке. `restore_token` —
секрет, записываемый после успешного разрешения; не редактируйте его вручную.
Секция глобальная.

## `[region]`

| Ключ | По умолчанию | Смысл |
|---|---|---|
| `x`, `y`, `w`, `h` | `0.15`, `0.78`, `0.70`, `0.16` | Доли выхода, `0..=1` |
| `[[region.cutouts]]` | нет | Прижатые к краю прямоугольники, исключаемые из OCR |

У каждого вырезания те же ключи `x`, `y`, `w`, `h`. Оно должно лежать внутри
базы, касаться края и оставлять часть базы незамаскированной. Область
принадлежит профилю. См. [Выбор области](region-picker.md).

## `[setup]`

| Ключ | По умолчанию | Смысл |
|---|---|---|
| `region_confirmed` | `false` | Пользователь проверил область профиля |
| `languages_confirmed` | `false` | Пользователь проверил языковую пару |

Оба ключа принадлежат профилю. Ручная установка обходит чек-лист настройки для
этого профиля.

## `[ocr]`

| Ключ | По умолчанию | Диапазон |
|---|---|---|
| `engine` | `ppocr-v6` | фиксировано |
| `confidence` | `0.5` | `0..=1` |
| `min_chars` | `2` | `1..=100` |
| `threads` | `2` | `1..=16` |
| `det_limit_side_len` | `960` | `480..=1280`; меньше — ниже CPU, но мелкий текст может потеряться |
| `enhance_contrast` | `false` | boolean; grayscale-нормализация контраста, принадлежит профилю |

`enhance_contrast` принадлежит профилю; глобальное значение — по умолчанию для
новых профилей. Когда параметр включён, Overglot переводит кадр для OCR в
оттенки серого и растягивает контраст перед детекцией. Это помогает светлому
тексту на пёстром фоне, но может добавить ложные срабатывания; для игр, где
распознавание уже работает, оставляйте выключенным. Изменение гейта и
размещение оверлея по-прежнему используют исходный кадр.

Ставьте 4 потока, если у игры остаётся запас CPU: общая нагрузка примерно та
же, но время японского распознавания снижается примерно на 20%. См.
[OCR](ocr.md).

## `[pipeline]`

| Ключ | По умолчанию | Диапазон | Смысл |
|---|---|---|---|
| `settle_ms` | `500` | `0..=10000` | Ожидание стабилизации новой строки |
| `growth_settle_ms` | `1000` | `0..=10000` | Дополнительное ожидание роста строки |
| `similarity` | `0.85` | `0..=1` | Порог сходства кадров |
| `linger_ms` | `2500` | `0..=60000` | Сколько держится прошлая строка |
| `min_text_chars` | `15` | `0..=100` | Минимум символов исходника для панели; 0 отключает; в режиме «Поверх текста» не применяется |
| `filter_patterns` | `[]` | до 64 × 512 символов | Пользовательские regex OCR |

Адаптивное OCR (лестница простоя):

| Ключ | По умолчанию | Диапазон | Смысл |
|---|---|---|---|
| `idle_enter_threshold` | `0.01` | `0..=1` | Порог «тишины» фокусной полосы субтитров |
| `idle_unlock_threshold` | `0.02` | `0..=1` | Изменение полосы для выхода; больше порога входа |
| `idle_text_similarity` | `0.95` | `0..=1` | Сходство текста OCR для входа в простой |
| `idle_passes` | `3` | `1..=10` | Похожих проходов подряд до простоя |
| `idle_min_ms` | `250` | длительность | Минимум простоя до выхода при спокойной полосе |
| `idle_sample_ms` | `1500` | `200..=10000` | Интервал OCR-проб в простое; FPS захвата не меняется |
| `idle_deep_sample_ms` | `6000` | `500..=30000` | Интервал OCR-проб в глубоком простое; не меньше `idle_sample_ms` |
| `idle_burst_samples` | `8` | `1..=64` | Частые пробы после выхода из простоя |

`filter_patterns` принадлежит профилю; глобальный список — значение по
умолчанию для новых профилей. Шаблоны — регулярные выражения, применяемые к
строкам OCR и блокам «Поверх текста» до перевода. Совпавшие фрагменты удаляются,
а блок, опустевший после фильтра, не переводится. Для регистронезависимого
поиска используйте `(?i)`. Неверные выражения попадают в предупреждения и
игнорируются.

## `[dialogue]`

| Ключ | По умолчанию | Диапазон |
|---|---|---|
| `advance_mode` | `auto` | `auto`, `manual` |
| `text_reveal` | `typewriter` | `typewriter`, `instant` |
| `static_content_idle` | `true` | boolean; `false` отключает адаптивное OCR и даёт высокую нагрузку CPU |
| `min_visible_ms` | `1000` | `0..=10000` |
| `max_pending_lines` | `12` | `1..=64` |

Ключи принадлежат профилю. `instant` отключает ожидание стабилизации для этого
профиля; `typewriter` использует глобальные тайминги конвейера.

## `[overlay]`

| Ключ | По умолчанию | Диапазон / значения |
|---|---|---|
| `backend` | `auto` | `auto`, `layer-shell` |
| `mode` | `panel` | `panel`, `in_place` |
| `in_place_grouping` | `background` | `nearby`, `background` |
| `placement` | `below` | `below`, `above`, `overlay`, `manual` |
| `gap_px` | `24` | `0..=1000` |
| `manual_x`, `manual_y` | не заданы | `0..=100000`; оба нужны для `manual` |
| `font_size` | `28` | `6..=200` |
| `font_family` | не задан | установленное семейство; пусто = системный sans-serif |
| `text_align` | `left` | `left`, `center`, `right` |
| `max_width_px` | `900` | `100..=10000` |
| `history_slots` | `2` | `0..=4` |
| `slot_lines` | `2` | `1..=4` |
| `previous_alpha` | `0.5` | `0..=1` |
| `placeholder` | `source` | `source`, `dots`, `none` |
| `padding` | `12` | `0..=100` |
| `corner_radius` | `8` | `0..=100` |
| `text_color` | `#FFFFFFFF` | `#RRGGBBAA` |
| `background` | `#000000B0` | `#RRGGBBAA` |

`mode`, `in_place_grouping`, `placement`, `gap_px` и ручные координаты
принадлежат профилю. Ключи внешнего вида глобальные. Режим `manual` без обеих
координат неверен и откатывается к `below` с предупреждением.

Склеивание строк в режиме «Поверх текста» выбирает, как соседние строки делят
одну карточку. `nearby` оставляет геометрическое склеивание: любые вертикально
соседние строки с горизонтальным перекрытием становятся одним блоком, даже имя
или варианты ответа. `background` дополнительно требует, чтобы зазор выглядел
как плашка за обеими строками, поэтому отдельные пузыри и вкладка имени остаются
раздельными. Неизвестное значение предупреждает и откатывается к `background`;
профиль без ключа берёт глобальное значение.

## `[translation]`

| Ключ | По умолчанию | Диапазон |
|---|---|---|
| `max_in_flight` | `3` | `1..=5` |
| `engines` | `["openai"]` | упорядоченные уникальные имена движков |

Имена движков: `openai`, `gigachat`, `ollama`, `deepl`, `google`, `bergamot`.
Первый в списке — основной; для одной строки движки перебираются по порядку и
делят общий таймаут. Неизвестные и повторяющиеся имена отбрасываются. Пустой
список откатывается к `["openai"]`; нужен хотя бы один движок.

### `[translation.openai]`

| Ключ | По умолчанию | Диапазон / значения |
|---|---|---|
| `preset` | `deepseek` | `deepseek`, `generic` |
| `base_url` | `https://api.deepseek.com` | URL конечной точки |
| `model` | `deepseek-flash` | имя модели |
| `context_lines` | `3` | `0..=10` |
| `min_context_chars` | `20` | `0..=1000` |
| `timeout_ms` | `5000` | `500..=60000` |
| `stream` | `true` | boolean |
| `api_key_required` | `true` | boolean |
| `extra_body` | не задан | JSON-объект строкой TOML |
| `api_key` | не задан | секрет |

Пресет `deepseek` сохраняет исторический идентификатор кеша для
`https://api.deepseek.com`. Пресет `generic` подходит для любой
OpenAI-совместимой chat-конечной точки.

### `[translation.gigachat]`

| Ключ | По умолчанию | Диапазон / значения |
|---|---|---|
| `model` | `GigaChat-2-Max` | имя модели GigaChat |
| `auth_key` | не задан | секретный ключ авторизации |

Конечная точка фиксирована: `https://api.giga.chat/v1`. Ключ обменивается на
короткоживущий OAuth-токен в памяти. `GIGACHAT_AUTH_KEY` и
`GIGACHAT_CREDENTIALS` важнее сохранённого ключа.

### `[translation.ollama]`

| Ключ | По умолчанию | Смысл |
|---|---|---|
| `host` | `http://127.0.0.1:11434` | Сервер Ollama |
| `model` | пусто | обязательна, если Ollama включена |
| `stream` | `true` | Потоковые ответы `/api/chat` |

### `[translation.deepl]`

| Ключ | По умолчанию | Смысл |
|---|---|---|
| `api_key` | не задан | Ключ DeepL; ключи с `:fx` идут на бесплатный хост |

### `[translation.google]` и `[translation.bergamot]`

Обе таблицы зарезервированы и не имеют ключей. Google использует бесплатную
веб-конечную точку без ключа. Файлы движка Bergamot и языковые пакеты
управляются как скачанные пакеты, а не как поля конфигурации.

## Учётные данные

Ключ API выбирается в таком порядке:

1. `OVERGLOT_TRANSLATION_API_KEY`;
2. `DEEPSEEK_API_KEY` (устаревший резерв);
3. `translation.openai.api_key` в конфигурации.

Переменная окружения важнее. Пустое значение переменной игнорируется. Ключ
DeepL хранится только в `translation.deepl.api_key`. GigaChat использует
`GIGACHAT_AUTH_KEY`, затем `GIGACHAT_CREDENTIALS`, затем
`translation.gigachat.auth_key`. Ключи вымарываются из журналов и маскируются в
окне настроек.

## Применение изменений

Окно настроек сохраняет изменения через 500 мс. При ручном редактировании файла
нужен перезапуск, кроме случаев, когда интерфейс сообщает о немедленном
применении. Неверные значения из окна настроек не перезаписывают последнюю
рабочую конфигурацию; испорченный вручную файл остаётся на месте, чтобы его
можно было исправить.
