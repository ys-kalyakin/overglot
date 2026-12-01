[English](README.md) | [Русский](README.ru.md)

# Overglot

Оверлей с переводом субтитров в реальном времени для игр на **KDE Plasma
Wayland**.

Overglot захватывает один монитор через XDG Desktop Portal, локально распознаёт
японские или английские субтитры с помощью PP-OCRv6, переводит их через
OpenAI-совместимый API, локальный сервер Ollama, DeepL, Google или офлайн-движок
Bergamot и рисует панель поверх игры, не перехватывая ввод.

**Документация:** <https://ys-kalyakin.github.io/overglot/> (русский и
английский) · **Релизы:** <https://github.com/ys-kalyakin/overglot/releases> ·
**Проблемы:** <https://github.com/ys-kalyakin/overglot/issues>

## Пример

| Оригинал | Overglot |
| --- | --- |
| ![Оригинальный скриншот Persona 3 Reload](https://ys-kalyakin.github.io/overglot/assets/persona-3-reload-night.jpg) | ![Persona 3 Reload с переводом поверх текста](https://ys-kalyakin.github.io/overglot/assets/persona-3-reload-night-translated.jpg) |

Японский → русский, режим «Поверх текста». [Больше примеров](https://ys-kalyakin.github.io/overglot/#examples).

*Скриншот Persona 3 Reload © Atlus/SEGA. Overglot не связан с Atlus/SEGA и не
одобрен ею; скриншот будет удалён по требованию правообладателя.*

## Возможности

- **Локальный OCR.** PP-OCRv6 small распознаёт японский и английский на
  процессоре. Захваченные кадры не покидают компьютер.
- **Потоковый перевод.** Предварительный текст появляется, пока провайдер ещё
  отвечает; финальный перевод его заменяет.
- **Панель и режим «Поверх текста».** Держите панель фиксированной ширины снизу,
  сверху, поверх или вручную, либо закрывайте исходные субтитры на месте,
  пропуская отфильтрованные блоки HUD. Карточки растягиваются под длинный
  перевод в пределах захваченной области. Склеивание по общему фону оставляет
  имена и варианты ответа отдельными карточками.
- **Профили игр.** У каждого профиля свои область, языковая пара, заметки об
  игре, стиль перевода и расположение оверлея.
- **Фильтрация диалога.** Дубликаты OCR, случайные строки, элементы HUD и
  неправдоподобный английский текст отсекаются до перевода в обоих режимах
  оверлея.
- **История перевода.** Посмотрите последние 200 переведённых строк, не выходя
  из игры.
- **Интерфейс на русском и английском.**
- **Без телеметрии.** Никакой аналитики, загрузки отчётов о падениях или
  скриншотов.

## Поддерживаемое окружение

- KDE Plasma **6.7+** на Wayland (проверено на Plasma 6.8.3, KWin 6.8.3,
  Fedora 45).
- XDG Desktop Portal с бэкендом ScreenCast от KDE.
- PipeWire 1.x и GStreamer 1.24+ с `pipewiresrc`, `videorate`, `videoconvert` и
  `fdsink`; `gst-launch-1.0` должен быть в `PATH`.
- Noto Sans CJK JP (или другой японский шрифт) и шрифт интерфейса с кириллицей.
- Рабочие драйверы OpenGL/EGL для окна настроек.
- Провайдер перевода: ключ API, локальная OpenAI-совместимая конечная точка или
  офлайн-движок Bergamot.

GNOME, композиторы wlroots, X11, HDR, Gamescope/Steam Deck и несколько областей
перевода **не** поддерживаются.

## Установка релиза

Установщик скачивает последний релиз, проверяет контрольную сумму SHA-256 и
распаковывает архив в `~/.local`:

```sh
wget -qO- https://raw.githubusercontent.com/ys-kalyakin/overglot/main/install.sh | sh
```

Задайте `PREFIX`, чтобы установить в другой каталог, или `VERSION`, чтобы
закрепить релиз:

```sh
wget -qO- https://raw.githubusercontent.com/ys-kalyakin/overglot/main/install.sh | VERSION=0.1.0 sh
```

Или установите вручную: скачайте
`overglot-<version>-x86_64-unknown-linux-gnu.tar.gz` и `SHA256SUMS` со страницы
[Releases](https://github.com/ys-kalyakin/overglot/releases), проверьте архив и
распакуйте его в `~/.local`:

```sh
sha256sum --check --ignore-missing SHA256SUMS
tar -C ~/.local -xf overglot-<version>-x86_64-unknown-linux-gnu.tar.gz
```

В архиве есть `bin/` и `share/`: исполняемый файл, ярлык, иконка, README,
уведомления третьих сторон и файлы лицензий. Убедитесь, что `~/.local/bin` есть
в `PATH`, затем запустите:

```sh
overglot
```

### Переносимый исполняемый файл

Чтобы запустить Overglot без установки, скачайте
`overglot-<version>-x86_64-unknown-linux-gnu` и `SHA256SUMS`, проверьте
контрольную сумму, сделайте файл исполняемым и запустите его:

```sh
sha256sum --check --ignore-missing SHA256SUMS
chmod +x overglot-<version>-x86_64-unknown-linux-gnu
./overglot-<version>-x86_64-unknown-linux-gnu
```

Ему нужны те же пакеты для работы, что перечислены ниже, и glibc 2.39 или
новее (Ubuntu 24.04+, Debian 13+, Fedora 40+). Он не устанавливает ярлык,
иконку или пункт меню — для интеграции с рабочим столом используйте архив.

Пакеты для работы:

| Дистрибутив | Пакеты |
|---|---|
| Fedora | `pipewire xdg-desktop-portal xdg-desktop-portal-kde gstreamer1 gstreamer1-plugins-base gstreamer1-plugin-pipewire google-noto-sans-cjk-jp-fonts` |
| Debian/Ubuntu | `pipewire xdg-desktop-portal xdg-desktop-portal-kde gstreamer1.0-tools gstreamer1.0-plugins-base gstreamer1.0-pipewire fonts-noto-cjk` |
| Arch | `pipewire xdg-desktop-portal xdg-desktop-portal-kde gstreamer gst-plugins-base gst-plugin-pipewire noto-fonts-cjk` |

## Сборка из исходников

Требования: Linux x86_64, Rust **1.91+** с Cargo (edition 2024), `clang`,
`mold`, `pkg-config` и заголовки разработки Wayland/X11/EGL. Заголовки GStreamer
для сборки не нужны; захват запускает `gst-launch-1.0` дочерним процессом.

Fedora:

```sh
sudo dnf install clang mold pkgconf-pkg-config wayland-devel \
    libxkbcommon-devel mesa-libEGL-devel mesa-libGL-devel libX11-devel \
    libXcursor-devel libXrandr-devel libXi-devel libXinerama-devel
```

Debian/Ubuntu:

```sh
sudo apt install clang mold pkg-config libwayland-dev libxkbcommon-dev \
    libegl1-mesa-dev libgl1-mesa-dev libx11-dev libxcursor-dev \
    libxrandr-dev libxi-dev libxinerama-dev
```

Сборка и тесты из корня репозитория:

```sh
# Скачать английский словарь для тестов OCR-фильтра.
./scripts/fetch-lexicon.sh

cargo check --workspace --locked
cargo test --workspace --locked

# Собрать приложение.
cargo build --release --locked -p overglot-app

# Установить в ~/.local.
packaging/install.sh
```

Запуск отладочной сборки без установки:

```sh
cargo run -p overglot-app
```

## Быстрый старт

1. Запустите Overglot. При первом запуске откроется чек-лист **Настройка**.
2. Выдайте разрешение на захват игрового монитора.
3. Выберите область субтитров на экране.
4. Подтвердите языковую пару.
5. Выберите провайдера перевода и введите ключ, если он нужен.
6. Скачайте OCR-модели (около 31 МБ).
7. Запустите игру и играйте. Оверлей появится после распознавания строки.

Пока не выполнены все пункты чек-листа, конвейер остаётся в режиме ожидания.
Локальная конечная точка без ключа завершает шаг провайдера без ввода ключа.

Профиль может активировать игру и запустить Overglot одним шагом:

```sh
overglot launch --profile "Elden Ring" -- %command%
```

## Команды

| Команда | Что делает |
|---|---|
| `overglot` | Запускает конвейер, оверлей и трей |
| `overglot settings` | Открывает окно настроек |
| `overglot capture` | Просит запущенный экземпляр начать захват |
| `overglot pick-region` | Открывает полноэкранный выбор области |
| `overglot history` | Открывает или закрывает читалку истории |
| `overglot profiles` | Показывает профили и отмечает активный |
| `overglot profile NAME` | Активирует профиль в запущенном экземпляре |
| `overglot launch --profile NAME -- %command%` | Активирует профиль и запускает игру |

Первый экземпляр владеет захватом и оверлеем. Последующие команды передаются
ему через сокет единственного экземпляра.

## Конфиденциальность

Наружу уходит только распознанный текст, и только когда он нужен для перевода.
Запрос может содержать текст субтитра, целевой язык, заметки об игре и до
настроенного числа предыдущих строк. Изображения никогда не кодируются, не
прикрепляются и не загружаются.

- Запросы OpenAI-совместимого движка и Ollama включают заметки, контекст и
  стиль.
- DeepL и Google получают только текст; Bergamot работает офлайн.
- Кеш переводов и профили — локальные файлы только для владельца.
- История на 200 строк живёт только в памяти и очищается при выходе или смене
  профиля.
- Телеметрии, аналитики и загрузки отчётов о падениях нет.

Полная схема данных описана в
[руководстве по конфиденциальности](https://ys-kalyakin.github.io/overglot/ru/privacy.html).

## Состояние и ограничения

MVP готов на уровне кода; живая сквозная проверка на эталонной машине с KDE ещё
продолжается. Захват, OCR, перевод, оверлей, настройки, профили и трей
реализованы.

Известные ограничения:

- Один монитор и одна область субтитров одновременно.
- Только KDE Plasma Wayland; нет GNOME, wlroots, X11, HDR, Gamescope и Steam
  Deck.
- Дробный масштаб приближается ближайшим целым множителем буфера, поэтому при
  150% или 175% оверлей может выглядеть немного мягким.
- Ручная проверка нескольких мониторов и масштабов 150%/200% ещё не выполнена.
- Проверка лицензии PP-OCRv6 для упакованных моделей ещё не завершена.

## Документация

Полное руководство опубликовано на
<https://ys-kalyakin.github.io/overglot/> с выбором языка и светлой/тёмной темой.
Оно описывает установку, первый запуск, использование, профили, оверлей,
историю, выбор области, настройки, конфигурацию, перевод, OCR, захват,
конфиденциальность, производительность и устранение неполадок.

## Лицензия

Overglot — свободное ПО под лицензией **MIT OR Apache-2.0**. См.
[LICENSE-MIT](LICENSE-MIT) и [LICENSE-APACHE](LICENSE-APACHE).
