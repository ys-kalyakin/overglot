[English](README.md) | [Русский](README.ru.md)

# Overglot

Оверлей с переводом субтитров в реальном времени для игр на **KDE Plasma
Wayland**.

Overglot захватывает один монитор через XDG Desktop Portal, локально распознаёт
японские или английские субтитры с помощью PP-OCRv6, переводит их через
OpenAI-совместимый API, GigaChat, локальный сервер Ollama, DeepL, Google или
офлайн-движок Bergamot и рисует оверлей поверх игры, не перехватывая ввод. Поддерживаются
режимы панели и «Поверх текста», профили игр и интерфейс на русском и английском.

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

## Требования

- KDE Plasma **6.7+** на Wayland (проверено на Plasma 6.8.3).
- XDG Desktop Portal с бэкендом ScreenCast от KDE, PipeWire 1.x и GStreamer
  1.24+ с `pipewiresrc`, `videorate`, `videoconvert` и `fdsink`.
- Японский шрифт, например Noto Sans CJK JP, и шрифт интерфейса с кириллицей.
- Провайдер перевода: ключ API, ключ авторизации GigaChat, локальная
  OpenAI-совместимая конечная точка или офлайн-движок Bergamot.

GNOME, композиторы wlroots, X11, HDR, Gamescope/Steam Deck и несколько областей
перевода **не** поддерживаются.

## Установка

Установщик скачивает последний релиз, проверяет контрольную сумму SHA-256 и
распаковывает архив в `~/.local`:

```sh
wget -qO- https://raw.githubusercontent.com/ys-kalyakin/overglot/main/install.sh | sh
```

Задайте `PREFIX`, чтобы установить в другой каталог, или `VERSION`, чтобы
закрепить релиз:

```sh
wget -qO- https://raw.githubusercontent.com/ys-kalyakin/overglot/main/install.sh | PREFIX=$HOME/.local sh
wget -qO- https://raw.githubusercontent.com/ys-kalyakin/overglot/main/install.sh | VERSION=0.3.0 sh
```

Ручной архив и переносимый бинарник описаны на странице
[Releases](https://github.com/ys-kalyakin/overglot/releases). Пакеты для
дистрибутивов и другие детали установки — в
[руководстве по установке](https://ys-kalyakin.github.io/overglot/ru/installation.html).

Убедитесь, что `~/.local/bin` есть в `PATH`, затем запустите `overglot`.

## Быстрый старт

1. Запустите Overglot. При первом запуске откроется чек-лист **Настройка**.
2. Выдайте разрешение на захват игрового монитора.
3. Выберите область субтитров на экране.
4. Подтвердите языковую пару и выберите провайдера перевода.
5. Скачайте OCR-модели (около 31 МБ), запустите игру и играйте.

Оверлей появится после распознавания строки. Профиль может активировать игру и
запустить Overglot одним шагом:

```sh
overglot launch --profile "Elden Ring" -- %command%
```

## Сборка из исходников

Требования: Linux x86_64, Rust **1.91+**, `clang`, `mold`, `pkg-config` и
заголовки разработки Wayland/X11/EGL. Заголовки GStreamer для сборки не нужны.

```sh
./scripts/fetch-lexicon.sh
cargo build --release --locked -p overglot-app
packaging/install.sh
```

Для запуска отладочной сборки используйте `cargo run -p overglot-app`. Пакеты
для сборки в разных дистрибутивах — в
[руководстве по установке](https://ys-kalyakin.github.io/overglot/ru/installation.html).

## Конфиденциальность

Наружу уходит только распознанный текст, и только когда он нужен для перевода.
Изображения никогда не кодируются, не прикрепляются и не загружаются. Кеш
переводов и профили — локальные файлы; история живёт только в памяти.
Телеметрии и загрузки отчётов о падениях нет. Подробнее — в
[руководстве по конфиденциальности](https://ys-kalyakin.github.io/overglot/ru/privacy.html).

## Состояние

MVP готов на уровне кода; живая сквозная проверка продолжается. Поддерживаются
один монитор и одна область субтитров одновременно. Дробный масштаб
приближается ближайшим целым множителем буфера.

## Лицензия

Overglot — свободное ПО под лицензией **MIT OR Apache-2.0**. См.
[LICENSE-MIT](LICENSE-MIT) и [LICENSE-APACHE](LICENSE-APACHE).
