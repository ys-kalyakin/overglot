# Установка

Overglot поставляется готовым архивом и отдельным исполняемым файлом для Linux
x86_64, а также может быть собран из исходников. Архив устанавливается в
пользовательский префикс, обычно `~/.local`; исполняемый файл запускается на
месте. Оба хранят данные в каталогах XDG.

## Требования

Для работы нужны:

- KDE Plasma **6.7+** на Wayland с KWin.
- `xdg-desktop-portal` и бэкенд ScreenCast от KDE
  (`xdg-desktop-portal-kde`).
- PipeWire 1.x.
- GStreamer 1.24+ с `pipewiresrc`, `videorate`, `videoconvert` и `fdsink`.
  Команда `gst-launch-1.0` должна быть в `PATH`.
- Noto Sans CJK JP (или другой японский шрифт) и шрифт интерфейса с кириллицей.
- Драйверы OpenGL/EGL для окна настроек.

Пакеты по дистрибутивам:

| Дистрибутив | Пакеты |
|---|---|
| Fedora | `pipewire xdg-desktop-portal xdg-desktop-portal-kde gstreamer1 gstreamer1-plugins-base gstreamer1-plugin-pipewire google-noto-sans-cjk-jp-fonts` |
| Debian/Ubuntu | `pipewire xdg-desktop-portal xdg-desktop-portal-kde gstreamer1.0-tools gstreamer1.0-plugins-base gstreamer1.0-pipewire fonts-noto-cjk` |
| Arch | `pipewire xdg-desktop-portal xdg-desktop-portal-kde gstreamer gst-plugins-base gst-plugin-pipewire noto-fonts-cjk` |

Проверьте компоненты захвата перед первым запуском:

```sh
gst-launch-1.0 --version
gst-inspect-1.0 pipewiresrc
gst-inspect-1.0 fdsink
```

## Установка релиза

Установщик скачивает последний релиз, проверяет контрольную сумму SHA-256 и
распаковывает архив в `~/.local`:

```sh
wget -qO- https://raw.githubusercontent.com/ys-kalyakin/overglot/main/install.sh | sh
```

Задайте `PREFIX`, чтобы установить в другой каталог, или `VERSION`, чтобы
закрепить релиз:

```sh
wget -qO- https://raw.githubusercontent.com/ys-kalyakin/overglot/main/install.sh | VERSION=0.2.0 sh
```

Или установите вручную: скачайте
`overglot-<version>-x86_64-unknown-linux-gnu.tar.gz` и `SHA256SUMS` со страницы
[Releases](https://github.com/ys-kalyakin/overglot/releases), проверьте архив и
распакуйте его в `~/.local`:

```sh
sha256sum --check --ignore-missing SHA256SUMS
tar -C ~/.local -xf overglot-<version>-x86_64-unknown-linux-gnu.tar.gz
```

В архиве есть каталоги `bin/` и `share/`: исполняемый файл, ярлык, иконка,
README, уведомления третьих сторон и файлы лицензий. Убедитесь, что
`~/.local/bin` есть в `PATH`:

```sh
export PATH="$HOME/.local/bin:$PATH"
overglot
```

Если сразу после установки пропала иконка в меню, один раз выйдите из сеанса и
войдите снова либо перезапустите Plasma: KDE кеширует иконки приложений.

### Переносимый исполняемый файл

Чтобы запустить Overglot без установки, скачайте
`overglot-<version>-x86_64-unknown-linux-gnu` и `SHA256SUMS`, проверьте
контрольную сумму, сделайте файл исполняемым и запустите его:

```sh
sha256sum --check --ignore-missing SHA256SUMS
chmod +x overglot-<version>-x86_64-unknown-linux-gnu
./overglot-<version>-x86_64-unknown-linux-gnu
```

Исполняемый файл собран на Ubuntu 24.04, поэтому ему нужны glibc 2.39 или
новее (Ubuntu 24.04+, Debian 13+, Fedora 40+) и пакеты для работы, перечисленные
выше. Он не устанавливает ярлык, иконку или пункт меню — для интеграции с
рабочим столом используйте архив. Конфигурация, скачанные модели и кеш переводов
по-прежнему лежат в каталогах XDG и общие с установленной копией.

## Сборка из исходников

Что нужно для сборки:

- Linux x86_64.
- Rust **1.91+** с Cargo. Рабочее пространство использует Rust edition 2024.
- `clang`, `mold`, `pkg-config` и заголовки разработки Wayland/X11/EGL.
  `.cargo/config.toml` компонует через clang и mold; установите их или удалите
  эту конфигурацию локально.
- Заголовки GStreamer для сборки не нужны: Overglot запускает
  `gst-launch-1.0` как дочерний процесс.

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
# Скачать словарь для тестов английского OCR-фильтра.
./scripts/fetch-lexicon.sh

cargo check --workspace --locked
cargo test --workspace --locked

# Собрать приложение.
cargo build --release --locked -p overglot-app
```

Установите бинарник, ярлык, иконку и документацию в `~/.local`:

```sh
packaging/install.sh
```

Переменные `PREFIX`, `BINDIR`, `DATADIR`, `DOCDIR` и `BINARY` можно
переопределить. Запускайте установщик повторно после изменения ярлыка или
иконки.

Запуск отладочной сборки без установки:

```sh
cargo run -p overglot-app
```

## Первый запуск

При первом запуске открывается окно настроек с чек-листом **Настройка**. Пока
не готовы разрешение на захват, область субтитров, языковая пара, провайдер
перевода и OCR-модели, конвейер остаётся в режиме ожидания. Пройдите
[Первый запуск](first-run.md), чтобы завершить настройку.

## Обновление и удаление

Для обновления закройте Overglot и распакуйте новый архив поверх старого.
Конфигурация и скачанные модели сохранятся.

Чтобы удалить установленные файлы:

```sh
rm -f ~/.local/bin/overglot
rm -f ~/.local/share/applications/overglot.desktop
rm -f ~/.local/share/icons/hicolor/scalable/apps/overglot.svg
rm -rf ~/.local/share/doc/overglot
```

Удаляйте `~/.config/overglot`, `~/.local/share/overglot` и `~/.cache/overglot`
только если хотите также стереть профили, модели и кеш переводов.
