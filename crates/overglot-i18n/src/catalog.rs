//! The compiled Russian/English interface catalog.
//!
//! Every user-facing string is declared once here. The macro keeps the key
//! enum, the exhaustive lookup, and the iteration list in sync.

macro_rules! catalog {
    ($($variant:ident => $ru:literal, $en:literal;)*) => {
        /// A user-facing interface string.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Key {
            $($variant),*
        }

        impl Key {
            /// Every key, in declaration order. Used by completeness tests.
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];

            /// Returns the text for `language`.
            pub fn text(self, language: super::Language) -> &'static str {
                match self {
                    $(Self::$variant => match language {
                        super::Language::Russian => $ru,
                        super::Language::English => $en,
                    }),*
                }
            }

            /// Renders a parameterized message for `language`.
            pub fn format(self, language: super::Language, values: &[(&str, &str)]) -> String {
                super::render(self.text(language), values)
            }
        }
    };
}

catalog! {
    // Application chrome.
    AppTitle => "Настройки Overglot", "Overglot settings";
    CommonPause => "Пауза", "Pause";
    CommonResume => "Продолжить", "Resume";
    CommonSaved => "Сохранено", "Saved";
    CommonSaving => "Сохранение…", "Saving…";
    CommonError => "Ошибка", "Error";
    CommonMore => "Ещё", "More";
    CommonOpenConfigFolder => "Открыть папку конфига", "Open config folder";
    CommonQuit => "Выход", "Quit";
    CommonOpenSection => "Открыть раздел", "Open section";
    CommonRefresh => "Обновить", "Refresh";
    CommonDelete => "Удалить", "Delete";
    CommonCancel => "Отмена", "Cancel";
    CommonSave => "Сохранить", "Save";
    CommonRetry => "Повторить", "Retry";
    CommonSettings => "Настройки…", "Settings…";
    CommonSelectRegion => "Выбрать область", "Select region";
    CommonPositionOverlay => "Разместить оверлей", "Position overlay";
    CommonWarnings => "Предупреждения", "Warnings";
    CommonBack => "Назад", "Back";
    CommonNext => "Далее", "Next";
    CommonApply => "Применить", "Apply";
    CommonClose => "Закрыть", "Close";
    CommonNone => "Нет", "None";
    CommonManage => "Управление", "Manage";
    CommonActive => "Активный", "Active";
    CommonUnknown => "Неизвестно", "Unknown";

    // Units. Russian needs a space before the unit; English does not.
    UnitMs => " мс", " ms";
    UnitPx => " px", " px";
    UnitPercent => " %", " %";
    UnitFps => " к/с", " fps";

    // Navigation and page headers.
    NavOverview => "Обзор", "Overview";
    NavProfiles => "Профили", "Profiles";
    NavOverlay => "Оверлей", "Overlay";
    NavTranslation => "Перевод", "Translation";
    NavCapture => "Захват", "Capture";
    NavAdvanced => "Дополнительно", "Advanced";
    NavSetup => "Настройка", "Setup";
    NavGroupWorkspace => "Рабочее пространство", "Workspace";
    NavGroupConfiguration => "Настройки игры", "Game settings";
    NavGroupSystem => "Система", "System";
    NavSettingsCaption => "Настройки", "Settings";
    NavSetupProgress => "Настройка: {done} из {total}", "Setup: {done} of {total}";
    NavSetupOpen => "Открыть настройку", "Open setup";
    SubtitleOverview => "Состояние приложения и быстрые действия", "Application status and quick actions";
    SubtitleProfiles => "Игровые профили и переключение", "Game profiles and switching";
    SubtitleOverlay => "Внешний вид и поведение панели перевода", "Translation panel appearance and behavior";
    SubtitleTranslation => "Языки, контекст, движки перевода и их порядок", "Languages, context, translation engines, and their order";
    SubtitleCapture => "Монитор, регион субтитров и OCR-модели", "Monitor, subtitle region, and OCR models";
    SubtitleAdvanced => "Технические настройки и диагностика", "Technical settings and diagnostics";
    SubtitleSetup => "Шаги, которые нужно пройти до запуска перевода", "Steps to complete before translation can start";

    // Save and configuration feedback.
    SaveFailed => "Не удалось сохранить настройки: {error}", "Could not save settings: {error}";
    SaveInvalid => "Недопустимое значение: {error}", "Invalid value: {error}";
    ConfigWarningsCount => "В конфигурации есть предупреждения: {count}", "Configuration warnings: {count}";
    ConfigWarningsTitle => "Предупреждения конфигурации", "Configuration warnings";
    SetupComplete => "Настройка завершена", "Setup complete";
    SetupProgress => "Настройка: {done} из {total}", "Setup: {done} of {total}";
    SetupRemaining => "Осталось: {items}", "Remaining: {items}";
    SetupContinue => "Продолжить настройку", "Continue setup";
    SetupStartsAutomatically => "Перевод запускается автоматически.", "Translation starts automatically.";

    // Tray.
    TrayStatus => "Статус: {status}", "Status: {status}";
    TrayProfile => "Профиль: {profile}\n{status}", "Profile: {profile}\n{status}";
    TraySelectRegion => "Выбрать область субтитров…", "Select subtitle region…";
    TrayPositionOverlay => "Разместить оверлей…", "Position overlay…";
    TrayProfiles => "Профили", "Profiles";
    TraySettings => "Настройки…", "Settings…";
    TrayQuit => "Выход", "Quit";

    // Translation history.
    TrayHistory => "История перевода…", "Translation history…";
    HistoryTitle => "История перевода", "Translation history";
    HistoryHelp => "↑↓ — по одной, PgUp/PgDn — страницами, колесо — прокрутка", "Up/Down: one line · PgUp/PgDn: page · wheel: scroll";
    HistoryCloseHint => "Esc или правый клик — закрыть", "Esc or right-click to close";
    HistoryPage => "Страница {page} из {pages} · {count} реплик", "Page {page} of {pages} · {count} entries";
    HistoryPending => "Перевод…", "Translating…";
    HistoryFailed => "⚠ Перевод не удался", "⚠ Translation failed";
    HistoryEmpty => "Пока нет переведённых реплик", "No translated lines yet";
    HistoryConflict => "Сначала закройте выбор области или размещение оверлея", "Finish region selection or overlay positioning first";
    HistoryUnavailable => "История недоступна: {error}", "Translation history is unavailable: {error}";

    // Runtime status codes.
    StatusIdle => "Ожидание", "Idle";
    StatusStartingCapture => "Запуск захвата", "Starting capture";
    StatusCapturing => "Захват", "Capturing";
    StatusTranslating => "Перевод", "Translating";
    StatusShowing => "Показ перевода", "Showing translation";
    StatusPaused => "Пауза", "Paused";
    StatusError => "Ошибка: {detail}", "Error: {detail}";
    StatusUnknown => "{raw}", "{raw}";
    StatusReady => "Готово", "Ready";
    StatusRunning => "Работает", "Running";
    StatusStarting => "Запуск", "Starting";
    StatusPausedDetail => "Перевод приостановлен", "Translation is paused";
    StatusReadyDetail => "Ожидание субтитров", "Waiting for subtitles";
    StatusRunningDetail => "Захват и перевод активны", "Capture and translation are active";
    StatusStartingDetail => "Подключаю захват экрана", "Connecting screen capture";
    StatusUnavailableDetail => "Запустите Overglot, чтобы включить захват и перевод", "Start Overglot to enable capture and translation";

    // Interface language.
    InterfaceLanguage => "Язык интерфейса", "Interface language";
    InterfaceLanguageSystem => "Системный", "System";
    InterfaceLanguageRussian => "Русский", "Russian";
    InterfaceLanguageEnglish => "Английский", "English";
    InterfaceLanguageHelp => "Системный язык определяется из локали. Если язык не поддерживается, используется русский.", "System follows the desktop locale. If the language is not supported, Russian is used.";
    InterfaceLanguageGlobal => "Глобальная настройка: применяется ко всему приложению и не зависит от профиля.", "Global setting: applies to the whole application and is independent of the active profile.";

    // Shell and setup.
    NavigationIncomplete => "Настройка не завершена", "Setup is incomplete";
    SetupDoneCount => "Выполнено {done} из {total}", "{done} of {total} complete";
    SetupReady => "Готово", "Done";
    SetupRunsAutomatically => "Перевод запустится автоматически, когда все шаги будут выполнены.", "Translation starts automatically once every step is complete.";
    SetupScope => "Регион и языковая пара сохраняются в активном профиле; ключ и OCR-модели общие для всех профилей.", "The region and language pair belong to the active profile; the credential and OCR models are shared by all profiles.";
    SetupCapturePermission => "Разрешение на захват", "Capture permission";
    SetupRegion => "Область субтитров", "Subtitle region";
    SetupLanguages => "Языковая пара", "Language pair";
    SetupCredential => "Провайдер перевода", "Translation provider";
    SetupModels => "OCR-модели", "OCR models";
    SetupCapturePermissionHelp => "Один раз разрешите захват монитора в системном диалоге KDE.", "Grant monitor capture once in the KDE system dialog.";
    SetupRegionHelp => "Выделите область субтитров на игровом экране и подтвердите.", "Select the subtitle area on the game screen and confirm it.";
    SetupLanguagesHelp => "Выберите исходный язык и язык перевода.", "Choose the source language and the translation language.";
    SetupCredentialHelp => "Укажите endpoint и ключ на странице «Перевод». Локальному серверу ключ не нужен.", "Set the endpoint and key on the Translation page. A local server needs no key.";
    SetupModelsHelp => "Скачайте и проверьте модели PP-OCRv6.", "Download and verify the PP-OCRv6 models.";
    SetupRequestCapture => "Запросить захват", "Request capture";
    SetupGrantAgain => "Выдать доступ заново", "Grant access again";
    SetupRequestAgain => "Запросить снова", "Request again";
    SetupReconnect => "Переподключить", "Reconnect";
    SetupSelecting => "Идёт выбор…", "Selecting…";
    SetupSelectOnScreen => "Выбрать на экране…", "Select on screen…";
    SetupConfirmLanguages => "Подтвердить языки", "Confirm languages";
    SetupOpenTranslation => "Открыть перевод", "Open translation";
    SetupDownloadModels => "Скачать модели", "Download models";
    SetupProgressStep => "Шаг {done} из {total}", "Step {done} of {total}";
    SetupIntro => "Пять шагов до первого перевода. Настройка сохраняется автоматически.", "Five steps to your first translation. Setup is saved automatically.";
    SetupNext => "Следующий шаг", "Next step";
    SetupCompleted => "Выполнено", "Complete";

    // Settings actions and feedback.
    CaptureRequesting => "Отправляю запрос захвата…", "Requesting capture…";
    CaptureStarted => "Запускаю захват; ожидаю системный диалог…", "Starting capture; waiting for the system dialog…";
    CaptureRestoring => "Восстанавливаю сохранённое разрешение…", "Restoring the saved permission…";
    CaptureAlreadyActive => "Захват уже идёт на текущем мониторе", "Capture is already active on the current monitor";
    CaptureStartFailed => "Не удалось запустить захват: {error}", "Could not start capture: {error}";
    CaptureRequestSent => "Запрос захвата отправлен", "Capture request sent";
    RuntimeUnreachable => "Не удалось связаться с Overglot: {error}", "Could not reach Overglot: {error}";
    RuntimeNoResponse => "Не удалось получить ответ от Overglot", "Overglot did not reply";
    UnexpectedReply => "Неожиданный ответ: {other}", "Unexpected reply: {other}";
    SettingsReloaded => "Настройки перезагружены", "Settings reloaded";
    ProfileChangedExternally => "Активный профиль изменён извне. Сохраните настройки или перезагрузите окно.", "The active profile changed externally. Save the settings or reload the window.";
    ProfileChanged => "Активный профиль изменён", "Active profile changed";
    InvalidSettingsBeforeClose => "Исправьте некорректные настройки перед закрытием", "Fix the invalid settings before closing";
    LanguagePairConfirmed => "Языковая пара подтверждена", "Language pair confirmed";
    OcrModelsReady => "OCR-модели готовы", "OCR models are ready";
    BergamotModelReady => "Модель Bergamot готова", "Bergamot model is ready";
    BergamotEngineInstalled => "Движок Bergamot установлен", "Bergamot engine installed";
    PickerSaved => "Область субтитров сохранена", "Subtitle region saved";
    PickerCancelled => "Выбор области отменён", "Region selection cancelled";
    PickerRegionUnchanged => "Область не изменена", "The region is unchanged";
    PickerOpening => "Открываю выбор области на игровом экране…", "Opening region selection on the game screen…";
    PickerUnavailable => "Выбор области на экране недоступен: {error}", "On-screen region selection is unavailable: {error}";
    PickerInstruction => "Выделите область субтитров на игровом экране", "Select the subtitle area on the game screen";
    PositionerAlreadyOpen => "Позиционирование уже открыто", "Positioning is already open";
    PositionerOpening => "Открываю позиционирование…", "Opening positioning…";
    PositionerDrag => "Перетащите панель на игровом экране", "Drag the panel on the game screen";
    PositionerInProgress => "Позиционирование на игровом экране…", "Positioning on the game screen…";
    PositionerSaved => "Позиция оверлея сохранена", "Overlay position saved";
    PositionerCancelled => "Позиционирование отменено", "Positioning cancelled";
    PositionerNotFinished => "Позиционирование не завершено", "Positioning did not finish";
    PickerSaveFailed => "Не удалось сохранить область: {error}", "Could not save the region: {error}";
    PickerDirty => "Исправьте некорректные настройки перед выбором области", "Fix the invalid settings before selecting a region";
    PositionerDirty => "Исправьте некорректные настройки перед позиционированием", "Fix the invalid settings before positioning";
    PositionerUnavailable => "Позиционирование на экране недоступно: {error}", "On-screen positioning is unavailable: {error}";
    RegionUnavailable => "Не удалось определить область субтитров: {error}", "Could not resolve the subtitle region: {error}";
    PositionerNeedsKWin => "Для позиционирования поверх субтитров нужен KWin capture exclusion: {error}", "Positioning over the subtitles requires KWin capture exclusion: {error}";
    PositionerOpenFailed => "Не удалось открыть позиционирование: {error}", "Could not open positioning: {error}";
    PositionerSaveFailed => "Не удалось сохранить позицию: {error}", "Could not save the position: {error}";
    CapturePermissionGranted => "Разрешение получено", "Permission granted";
    CapturePermissionGrantedHelp => "Захват разрешён для выбранного монитора.", "Capture is permitted for the selected monitor.";
    CapturePermissionRenewal => "Нужно новое разрешение", "A new permission is required";
    CapturePermissionRenewalHelp => "Монитор изменён. Нажмите «Запросить захват», чтобы выбрать его в системном диалоге заново.", "The monitor changed. Press Request capture to select it again in the system dialog.";
    CapturePermissionMissing => "Разрешение не получено", "Permission not granted";
    CapturePermissionMissingHelp => "Нажмите «Запросить захват» и выберите монитор с игрой в системном диалоге.", "Press Request capture and choose the game monitor in the system dialog.";
    BergamotModelsWorkerExited => "процесс загрузки моделей Bergamot неожиданно завершился", "the Bergamot model download process exited unexpectedly";
    BergamotEngineWorkerExited => "процесс загрузки движка Bergamot неожиданно завершился", "the Bergamot engine download process exited unexpectedly";
    OcrModelsWorkerExited => "процесс загрузки моделей неожиданно завершился", "the model download process exited unexpectedly";

    // Overview.
    OverviewQuickActions => "Быстрые действия", "Quick actions";
    OverviewReconnectCapture => "Переподключить захват", "Reconnect capture";
    OverviewCurrentConfig => "Текущая конфигурация", "Current configuration";
    OverviewProfile => "Профиль", "Profile";
    OverviewMonitor => "Игровой монитор", "Game monitor";
    OverviewRegion => "Область субтитров", "Subtitle region";
    OverviewLanguages => "Языки", "Languages";
    OverviewModels => "OCR-модели", "OCR models";
    OverviewAuto => "Авто", "Auto";
    OverviewLanguagePair => "{source} / {target}", "{source} / {target}";
    OverviewSetup => "Настройка", "Setup";
    OverviewStatusHeroReady => "Готово к переводу", "Ready to translate";
    OverviewStatusHeroRunning => "Перевод работает", "Translation is running";
    OverviewStatusHeroPaused => "Перевод на паузе", "Translation is paused";
    OverviewStatusHeroError => "Нужно внимание", "Needs attention";
    OverviewStatusHeroUnavailable => "Overglot не запущен", "Overglot is not running";
    OverviewStatusHeroStarting => "Подключение захвата", "Connecting capture";
    OverviewRegionDetail => "Доли монитора", "Monitor fractions";
    OverviewMonitorDetail => "Выбранный монитор", "Selected monitor";
    OverviewLanguagesDetail => "Исходный / целевой", "Source / target";
    OverviewModelsDetail => "Локальное распознавание", "Local recognition";
    OverviewChange => "Изменить", "Change";
    OverviewTranslationTitle => "Перевод", "Translation";
    OverviewPrimaryEngine => "Основной движок", "Primary engine";
    OverviewFallbackEngines => "Запасные движки", "Fallback engines";
    OverviewStyle => "Стиль", "Style";
    OverviewNoWarnings => "Предупреждений нет", "No configuration warnings";
    OverviewManage => "Управление", "Manage";

    // Profiles.
    ProfilesActiveTitle => "Активный профиль", "Active profile";
    ProfilesActiveHelp => "Регион, языки и информация об игре применяются к выбранной игре.", "The region, languages, and game information apply to the selected game.";
    ProfilesName => "Название", "Name";
    ProfilesSlug => "Идентификатор", "Identifier";
    ProfilesSetupState => "Настройка", "Setup";
    ProfilesReady => "Готов", "Ready";
    ProfilesNotConfirmed => "Регион или языки не подтверждены", "Region or languages are not confirmed";
    ProfilesIdleTitle => "Адаптивное OCR", "Adaptive OCR";
    ProfilesIdleHelp => "Распознавание запускается только при изменении полосы субтитров, а не на каждом кадре. Включено по умолчанию и удерживает простой около 2% CPU. Выключение — выбор с высокой нагрузкой: OCR снова пойдёт на каждом изменённом кадре с заданным FPS.", "Recognition runs only when the subtitle band changes, not on every frame. It is on by default and keeps idle near 2% CPU. Turning it off is the high-CPU choice: OCR runs again on every changed frame at the configured fps.";
    ProfilesIdleToggle => "Адаптивное OCR (выкл. = высокая нагрузка)", "Adaptive OCR (off = high CPU)";
    ProfilesContrastTitle => "Контраст OCR", "OCR contrast";
    ProfilesContrastToggle => "Усиливать контраст перед OCR", "Enhance contrast before OCR";
    ProfilesContrastHelp => "Переводит кадр в оттенки серого и растягивает контраст перед распознаванием. Помогает белому тексту на светлом пёстром фоне, но может добавить ложные срабатывания. По умолчанию выключено.", "Converts the frame to grayscale and stretches contrast before recognition. Helps white text on light, busy backgrounds but may add false detections. Off by default.";
    ProfilesGlobalHelp => "Настройка сохраняется в активном профиле.", "The setting belongs to the active profile.";
    ProfilesAllTitle => "Все профили", "All profiles";
    ProfilesAllHelp => "Новый профиль начинает с глобальных значений и требует подтверждения.", "A new profile starts from the global defaults and requires confirmation.";
    ProfilesFileError => "ошибка файла", "file error";
    ProfilesSetupIncompleteChip => "настройка не завершена", "setup is incomplete";
    ProfilesSelect => "Выбрать", "Select";
    ProfilesActiveMarker => "Активный профиль", "Active profile";
    ProfilesInactiveMarker => "Неактивный профиль", "Inactive profile";
    ProfilesRenameTitle => "Переименовать активный профиль", "Rename the active profile";
    ProfilesRenameHelp => "Идентификатор профиля не меняется.", "The profile identifier does not change.";
    ProfilesRenameHint => "Название профиля", "Profile name";
    ProfilesRenameAction => "Переименовать", "Rename";
    ProfilesNewTitle => "Новый профиль", "New profile";
    ProfilesNewHelp => "Создать пустой профиль или копию активного.", "Create an empty profile or a copy of the active one.";
    ProfilesNewHint => "Название игры", "Game name";
    ProfilesCreate => "Создать", "Create";
    ProfilesDuplicate => "Дублировать активный", "Duplicate active";
    ProfilesDeleteAction => "Удалить активный профиль…", "Delete active profile…";
    ProfilesDeleteTitle => "Удалить профиль?", "Delete profile?";
    ProfilesDeleteHelp => "Это действие нельзя отменить.", "This action cannot be undone.";
    ProfilesDeleteConfirm => "Профиль «{name}» будет удалён.", "Profile “{name}” will be deleted.";
    ProfilesReloadSettings => "Перезагрузить настройки", "Reload settings";
    ProfilesSaveBeforeSwitch => "Исправьте настройки перед сменой профиля. Если профиль изменился извне, перезагрузите окно.", "Fix the settings before switching profiles. If the profile changed externally, reload the window.";
    ProfileNameRequired => "Введите название профиля", "Enter a profile name";
    ProfileSelected => "Профиль выбран: {name}", "Profile selected: {name}";
    ProfileCreated => "Профиль создан: {name}", "Profile created: {name}";
    ProfileRenamed => "Профиль переименован: {name}", "Profile renamed: {name}";
    ProfileDeletedDefault => "Профиль удалён; активен default", "Profile deleted; default is active";
    ProfileDefaultCannotDelete => "Профиль default нельзя удалить", "The default profile cannot be deleted";
    ProfilesSwitchHelp => "Выберите профиль, чтобы применить его регион, языки и оформление оверлея.", "Choose a profile to apply its region, languages, and overlay style.";
    ProfilesCount => "Профилей: {count}", "Profiles: {count}";
    ProfilesCreateHint => "Введите название и создайте пустой профиль или копию активного.", "Enter a name, then create an empty profile or a copy of the active one.";
    ProfilesDuplicateHint => "Копия активного профиля получит введённое название.", "The copy of the active profile uses the entered name.";
    ProfilesDeleteProfile => "Удалить профиль", "Delete profile";
    ProfilesRenameHintInline => "Новое название профиля", "New profile name";
    ProfilesSaveRename => "Сохранить", "Save";
    ProfilesCancelRename => "Отмена", "Cancel";
    ProfilesCurrentChip => "Текущий", "Current";

    // Overlay page and preview.
    OverlayModeTitle => "Режим оверлея", "Overlay mode";
    OverlayModeHelp => "Профиль выбирает панель или непрозрачные карточки на месте распознанного текста.", "The profile chooses a panel or opaque cards over the recognized text.";
    OverlayModePanel => "Панель", "Panel";
    OverlayModeInPlace => "Поверх текста", "In place";
    OverlayModeInPlaceHelp => "Непрозрачные карточки поверх исходных подписей. История, отступы и размещение панели не используются; нужен KWin capture exclusion.", "Opaque cards over the source labels. Panel history, gap, and placement are unused; KWin capture exclusion is required.";
    OverlayModePanelOnly => "Эти настройки относятся только к режиму панели.", "These controls apply to panel mode only.";
    OverlayPreviewInPlaceHelp => "Карточки рисуются на месте распознанных блоков; история и размещение панели не показываются.", "Cards are drawn at the recognized block positions; panel history and placement are not shown.";
    OverlayPreviewTitle => "Предпросмотр", "Preview";
    OverlayPreviewHelp => "Панель рисуется тем же кодом, что и настоящий оверлей.", "The panel is drawn by the same code as the live overlay.";
    OverlayPreviewHistory => "История", "History";
    OverlayPreviewPending => "Ожидание", "Pending";
    OverlayPreviewPlaceFirst => "Сначала разместите панель на экране", "Place the panel on screen first";
    OverlayPreviewNoPermission => "Превью использует стилизованную сцену и не требует разрешения на захват.", "The preview uses a stylized scene and needs no capture permission.";
    OverlayPreviewUnavailable => "Предпросмотр недоступен", "Preview unavailable";
    OverlayPreviewRegion => "Регион субтитров", "Subtitle region";
    OverlayPreviewFragment => "Фрагмент {width}x{height} · {scale}%", "Fragment {width}x{height} · {scale}%";
    OverlayPreviewClamped => " · позиция ограничена", " · position clamped";
    OverlayPresetsTitle => "Пресеты", "Presets";
    OverlayPresetsHelp => "Меняют только внешний вид, не положение.", "Change only the appearance, not the position.";
    OverlayPresetDefault => "По умолчанию", "Default";
    OverlayPresetCinema => "Кино", "Cinema";
    OverlayPresetCompact => "Компактно", "Compact";
    OverlayPresetHighContrast => "Контраст", "High contrast";
    OverlayCustom => "Настроено", "Custom";
    OverlayPositionTitle => "Положение", "Position";
    OverlayPositionHelp => "Позиция хранится в активном игровом профиле; глобальные [overlay] — значения по умолчанию.", "The position belongs to the active game profile; the global [overlay] values are the defaults.";
    PlacementBelow => "Снизу", "Below";
    PlacementAbove => "Сверху", "Above";
    PlacementOverlay => "Поверх", "Overlay";
    PlacementOverlayFull => "Поверх субтитров", "Over the subtitles";
    PlacementManual => "Вручную", "Manual";
    OverlayGap => "Отступ от субтитров", "Gap from the subtitles";
    OverlayManualCoords => "Вручную: X {x}, Y {y}", "Manual: X {x}, Y {y}";
    OverlayOverlayHelp => "Панель по центру субтитров. Для перекрытия нужен KWin capture exclusion.", "The panel is centered on the subtitles. Overlap requires KWin capture exclusion.";
    OverlayUseGlobal => "Использовать глобальные настройки", "Use global settings";
    OverlayGlobalApplied => "Используются глобальные настройки положения", "Using the global position settings";
    OverlayProfileReset => "Профильная позиция сброшена", "The profile position was cleared";
    OverlayResetFailed => "Не удалось сбросить позицию профиля: {error}", "Could not clear the profile position: {error}";
    OverlayResetHelp => "Сброс удалит сохранённые в профиле ручные координаты.", "Resetting removes the manual coordinates stored in the profile.";
    OverlayPlaceOnScreen => "Разместить на экране…", "Place on screen…";
    OverlayDragHelp => "Перетащите панель на игровом экране; Enter или двойной клик сохраняет, Esc отменяет.", "Drag the panel on the game screen; Enter or double-click saves, Esc cancels.";
    OverlayTextTitle => "Текст", "Text";
    OverlayFont => "Шрифт", "Font";
    OverlaySystemFont => "Системный", "System default";
    OverlayFontSearch => "Поиск шрифта", "Search fonts";
    OverlayFontNotInstalled => "{font} (не установлен)", "{font} (not installed)";
    OverlayFontFallback => "Шрифт «{font}» не установлен; используется системный fallback. Выберите установленный шрифт или «Системный».", "The font “{font}” is not installed; the system fallback is used. Choose an installed font or System default.";
    OverlayTextSize => "Размер текста", "Text size";
    OverlayTextAlign => "Выравнивание текста", "Text alignment";
    OverlayTextAlignLeft => "Слева", "Left";
    OverlayTextAlignCenter => "По центру", "Center";
    OverlayTextAlignRight => "Справа", "Right";
    OverlayTextColor => "Цвет текста", "Text color";
    OverlayPanelTitle => "Панель", "Panel";
    OverlayPanelWidth => "Ширина панели", "Panel width";
    OverlayPanelPadding => "Внутренние поля", "Padding";
    OverlayPanelCorners => "Скругление углов", "Corner radius";
    OverlayBackground => "Фон", "Background";
    OverlayBackgroundOpacity => "Непрозрачность фона", "Background opacity";
    OverlayHistoryTitle => "История", "History";
    OverlayHistoryHelp => "Сколько прошлых реплик остаётся на экране и сколько строк помещается в каждой прошлой реплике.", "How many previous lines stay on screen and how many wrapped lines each previous entry may use.";
    OverlayHistorySlots => "Предыдущих реплик", "Previous lines";
    OverlayHistoryLines => "Строк в реплике", "Lines per entry";
    OverlayHistoryOpacity => "Прозрачность истории", "History opacity";
    OverlayHistoryExplanation => "«Предыдущих реплик» — сколько прошлых реплик остаётся на экране. «Строк в реплике» — сколько строк текста помещается в одной прошлой реплике; текущая реплика переносится целиком и может увеличить панель в пределах экрана. Оба значения задают высоту панели.", "“Previous lines” sets how many earlier entries remain visible. “Lines per entry” sets how many text lines each previous entry may use; the current entry wraps fully and may grow the panel within the output. Both determine the panel height.";
    OverlayPendingTitle => "Пока идёт перевод", "While translating";
    OverlayPendingHelp => "Что показывать в зарезервированном слоте до ответа провайдера.", "What to show in the reserved slot before the provider replies.";
    PendingSource => "Исходный текст", "Source text";
    PendingDots => "Точки", "Dots";
    PendingNone => "Ничего", "Nothing";
    OverlayBehaviorTitle => "Поведение", "Behavior";
    OverlayBehaviorHelp => "Режим диалога и появление текста сохраняются в активном профиле. Минимальное время показа задаётся глобально.", "The dialogue mode and text reveal belong to the active profile. The minimum display time is global.";
    AdvanceAuto => "Авто", "Auto";
    AdvanceManual => "Вручную", "Manual";
    OverlayAdvanceHelp => "Авто — игра листает реплики сама, вручную — ждёт игрока.", "Auto follows the game's own line advance; Manual waits for the player.";
    OverlayReveal => "Появление текста", "Text reveal";
    RevealInstant => "Сразу", "Instant";
    RevealTypewriter => "Печатается", "Typewriter";
    OverlayRevealHelp => "«Сразу» отключает ожидание стабилизации и дописывание для этого профиля. «Печатается» использует задержки из расширенных настроек; если OCR поймал фрагмент, возможен повторный перевод.", "“Instant” disables stabilization and growth waits for this profile. “Typewriter” uses the delays from Advanced; if OCR catches a fragment, a line may be translated twice.";
    OverlayMinVisible => "Минимальное время показа", "Minimum display time";
    OverlayMinVisibleHelp => "В ручном режиме минимальное время не применяется.", "The minimum display time does not apply in manual mode.";
    OverlayInPlaceMinVisibleHelp => "Карточка не сменится раньше этого времени, даже если диалог уже изменился.", "A card stays for at least this long before the next dialogue replaces it.";
    OverlayInPlacePreviousTitle => "Предыдущая реплика", "Previous phrase";
    OverlayInPlacePreviousHelp => "Прошлая реплика висит над текущей полупрозрачной карточкой. Время 0 отключает её.", "The previous phrase sits above the current card, semi-transparent. A display time of 0 turns it off.";
    OverlayInPlacePreviousOpacity => "Прозрачность", "Opacity";
    OverlayInPlacePreviousDuration => "Время показа", "Display time";
    OverlayInPlaceGroupingTitle => "Склеивание строк", "Line grouping";
    OverlayInPlaceGroupingHelp => "«Близкие строки» склеивают соседние строки, даже если это имя или варианты ответа. «Общий фон» склеивает только строки на одной видимой плашке; имя и отдельные пузыри остаются отдельными карточками.", "“Nearby lines” merges adjacent lines even when they are a name or answer choices. “Shared background” merges only lines on one visible plate; names and separate bubbles stay separate cards.";
    OverlayInPlaceGroupingNearby => "Близкие строки", "Nearby lines";
    OverlayInPlaceGroupingBackground => "Общий фон", "Shared background";
    OverlayResetTitle => "Сброс", "Reset";
    OverlayResetText => "Текст", "Text";
    OverlayResetPanel => "Панель", "Panel";
    OverlayResetHistory => "История", "History";
    OverlayResetPending => "Ожидание", "Pending";
    OverlayResetBehavior => "Поведение", "Behavior";
    OverlayResetAll => "Сбросить весь оверлей", "Reset the whole overlay";
    OverlayGroupLayout => "Раскладка", "Layout";
    OverlayGroupText => "Текст и история", "Text and history";
    OverlayGroupBehavior => "Поведение", "Behavior";
    OverlayGroupReset => "Сброс", "Reset";
    PositionProfileSource => "Профиль «{profile}»: {position}", "Profile “{profile}”: {position}";
    PositionGlobalSource => "Глобальные настройки: {position}", "Global settings: {position}";
    PositionGapSuffix => ", отступ {gap} px", ", gap {gap} px";
    PositionManualSuffix => " (X {x}, Y {y})", " (X {x}, Y {y})";
    PositionManualExtra => "; ручные: X {x}, Y {y}", "; manual: X {x}, Y {y}";

    // Translation page and target languages.
    TranslationLanguagesTitle => "Языки", "Languages";
    TranslationLanguagesHelp => "Исходный язык можно определить автоматически. Языки и информация об игре сохраняются в активном профиле.", "The source language can be detected automatically. Languages and game information belong to the active profile.";
    TargetLanguageLabel => "Целевой язык", "Target language";
    TargetLanguageCustom => "Другой код…", "Other code…";
    TargetLanguageHint => "код языка, например pt", "language code, for example pt";
    SourceAuto => "Авто", "Auto";
    TargetLanguageRu => "Русский", "Russian";
    TargetLanguageEn => "Английский", "English";
    TargetLanguageJa => "Японский", "Japanese";
    TargetLanguageDe => "Немецкий", "German";
    TargetLanguageFr => "Французский", "French";
    TargetLanguageEs => "Испанский", "Spanish";
    TargetLanguageZh => "Китайский", "Chinese";
    TargetLanguageKo => "Корейский", "Korean";
    TargetLanguageUk => "Украинский", "Ukrainian";
    TranslationConfirmPair => "Подтвердить языковую пару", "Confirm language pair";
    TranslationConfirmed => "Подтверждено", "Confirmed";
    TranslationUnconfirmed => "Не подтверждено", "Not confirmed";
    TranslationContextLines => "Предыдущих строк контекста", "Previous context lines";
    TranslationMinContextChars => "Минимум символов контекста", "Minimum context characters";
    TranslationStyleTitle => "Стиль перевода", "Translation style";
    TranslationStyleHelp => "Меняет только тон и лексику перевода, а не смысл, имена или язык. Сохраняется в активном профиле.", "Changes only the tone and vocabulary of the translation, not the meaning, names, or language. It belongs to the active profile.";
    TranslationStyleLabel => "Стиль", "Style";
    TranslationStyleFooter => "Стиль применяется к следующим переводам без перезапуска. Смена стиля не очищает кэш. «Нейтральный» — обычная литературная локализация.", "The style applies to subsequent translations without a restart. Changing it does not clear the cache. “Neutral” is ordinary literary localization.";
    GameInfoTitle => "Информация об игре", "Game information";
    GameInfoHelp => "Имена персонажей, термины и глоссарий. Передаётся в каждом запросе и сохраняется в активном профиле.", "Character names, terms, and glossary. Sent with every request and stored in the active profile.";
    GameInfoHint => "Имена, термины, особенности перевода…", "Names, terms, translation notes…";
    EnginesTitle => "Движки перевода", "Translation engines";
    EnginesHelp => "Первый движок — основной. Если строка не переводится основным, она повторяется на следующем движке в этом порядке.", "The first engine is primary. If a line fails on it, the same line is retried on the next engine in this order.";
    EnginePrimary => "Основной", "Primary";
    EngineFallback => "Запасной {index}", "Fallback {index}";
    EngineMoveUp => "Выше", "Up";
    EngineMoveDown => "Ниже", "Down";
    EngineMoveUpHelp => "Переместить движок выше", "Move the engine up";
    EngineMoveDownHelp => "Переместить движок ниже", "Move the engine down";
    EngineMakePrimary => "Сделать основным", "Make primary";
    EngineConfigure => "Настроить", "Configure";
    EngineDisable => "Отключить", "Disable";
    EngineEnable => "Включить:", "Enable:";
    EngineAllEnabled => "Все движки уже включены.", "All engines are already enabled.";
    EngineChainHelp => "Все попытки для одной строки укладываются в общий таймаут перевода. Чем длиннее цепочка, тем больший таймаут ей нужен (см. «Дополнительно»).", "All attempts for one line share the overall translation timeout. A longer chain needs a larger timeout (see Advanced).";
    EngineSettings => "Настройки:", "Settings:";
    TranslationSourceLabel => "Исходный язык", "Source language";
    TranslationAddEngine => "Добавить движок", "Add engine";
    TranslationNoEngines => "Нет включённых движков", "No engines enabled";
    TranslationEngineRowHelp => "Выберите движок, чтобы открыть его настройки.", "Select an engine to edit its settings.";
    TranslationContextTitle => "Контекст перевода", "Translation context";
    TranslationAdvancedNote => "Таймаут и число одновременных запросов — в разделе «Дополнительно».", "Timeout and concurrency live in Advanced.";
    OpenAIEngineTitle => "OpenAI-совместимый движок", "OpenAI-compatible engine";
    OpenAIEngineHelp => "Любой сервер с OpenAI-совместимым /chat/completions.", "Any server with an OpenAI-compatible /chat/completions.";
    GigaChatTitle => "GigaChat", "GigaChat";
    GigaChatHelp => "Перевод через API GigaChat. Нужен ключ авторизации из кабинета Сбера; модель выбирается отдельно.", "Translation through the GigaChat API. Requires an authorization key from Sber; the model is selected separately.";
    GigaChatAuthKey => "Ключ авторизации", "Authorization key";
    GigaChatAuthKeyHelp => "Ключ авторизации GigaChat хранится только в конфиге с правами владельца и никогда не показывается целиком.", "The GigaChat authorization key is stored only in an owner-only config and is never shown in full.";
    GigaChatModelHelp => "Модель GigaChat, которая выполняет перевод. Смена модели меняет ключ кэша.", "The GigaChat model that performs translation. Changing it changes the cache key.";
    GigaChatEndpointHelp => "Адрес API GigaChat фиксирован; изменить можно только модель.", "The GigaChat API endpoint is fixed; only the model can be changed.";
    OpenAiPresetDeepSeek => "DeepSeek preset", "DeepSeek preset";
    OpenAiPresetGeneric => "Generic endpoint", "Generic endpoint";
    OpenAiPresetGenericButton => "Универсальный", "Generic";
    OpenAiPresetLocalButton => "Локальный", "Local";
    BaseUrl => "Base URL", "Base URL";
    Model => "Модель", "Model";
    StreamResponse => "Стриминг ответа", "Stream response";
    ApiKeyRequired => "Требуется API-ключ", "API key required";
    ExtraBody => "Дополнительные поля (JSON)", "Extra body fields (JSON)";
    ApiKeyTitle => "Ключ API", "API key";
    ApiKeyHelp => "Ключ хранится только в конфиге с правами владельца и никогда не показывается целиком.", "The key is stored only in an owner-only config and is never shown in full.";
    CredentialStored => "Сохранённый ключ: {key} ({source})", "Saved key: {key} ({source})";
    CredentialEnvironment => "Переменная окружения: {value} (имеет приоритет)", "Environment variable: {value} (takes priority)";
    CredentialNotRequired => "Ключ не требуется для этого endpoint.", "This endpoint does not require a key.";
    CredentialMissing => "Ключ не задан", "No key configured";
    SaveKey => "Сохранить ключ", "Save key";
    RemoveSavedKey => "Удалить сохранённый ключ", "Remove saved key";
    KeySaved => "Ключ сохранён", "Key saved";
    KeyRemoved => "Сохранённый ключ удалён", "Saved key removed";
    ApiKeyFooter => "Полный ключ никогда не отображается, не пишется в лог и не попадает в диагностику.", "The full key is never displayed, logged, or included in diagnostics.";
    CredentialSourceEnvironment => "окружение", "environment";
    CredentialSourceConfig => "конфиг", "config";
    CredentialFromEnvironment => "ключ из окружения", "key from the environment";
    CredentialNotRequiredShort => "не требуется", "not required";
    CredentialNotSetShort => "не задан", "not set";
    OllamaTitle => "Локальный Ollama", "Local Ollama";
    OllamaHelp => "Ollama использует те же подсказки, что и OpenAI-движок: контекст, заметки, стиль и защита от подмены инструкций.", "Ollama uses the same prompt features as the OpenAI engine: context, notes, style, and instruction-injection protection.";
    ServerAddress => "Адрес сервера", "Server address";
    ProbeServer => "Проверить сервер", "Check server";
    ServerReachable => "Сервер доступен", "Server reachable";
    ServerUnreachable => "Сервер недоступен", "Server unreachable";
    ServerNotChecked => "Не проверен", "Not checked";
    OllamaFooter => "Ollama не требует ключа. Недоступный сервер — обычная ошибка движка: строка переходит к следующему движку цепочки.", "Ollama needs no key. An unreachable server is an ordinary engine failure: the line moves to the next engine in the chain.";
    DeepLTitle => "DeepL", "DeepL";
    DeepLHelp => "DeepL переводит распознанный текст как есть: без контекста, заметок и стиля. Ключ с суффиксом :fx использует бесплатный сервер.", "DeepL translates the recognized text as is: no context, notes, or style. A key with the :fx suffix uses the free server.";
    DeepLKeyMissing => "Ключ не задан — движок отключён", "No key configured — the engine is disabled";
    DeepLKeySaved => "Ключ DeepL сохранён", "DeepL key saved";
    DeepLKeyRemoved => "Ключ DeepL удалён", "DeepL key removed";
    DeepLFooter => "Без ключа движок сообщает об ошибке, а строка переходит к следующему движку. Ключ хранится как секрет и редактируется в логах и диагностике.", "Without a key the engine reports an error and the line moves to the next engine. The key is stored as a secret and redacted from logs and diagnostics.";
    GoogleTitle => "Google Translate", "Google Translate";
    GoogleNoKey => "Ключ не требуется — движок работает сразу.", "No key is required — the engine works immediately.";
    GoogleHelp => "Google переводит распознанный текст как есть: без контекста, заметок и стиля. Это публичный веб-сервис: он может ограничивать частоту запросов, и такая ошибка считается обычным сбоем движка с переходом к следующему.", "Google translates the recognized text as is: no context, notes, or style. It is a public web service and may rate-limit requests; that failure moves the line to the next engine.";
    BergamotTitle => "Bergamot (офлайн)", "Bergamot (offline)";
    BergamotHelp => "Локальный перевод без сети. Модели скачиваются пакетами для языковой пары; во время перевода текст не покидает компьютер.", "Local translation without a network. Models download as packages for the language pair; translated text never leaves the computer.";
    BergamotPair => "Пара", "Pair";
    BergamotTarget => "Цель: {target}", "Target: {target}";
    BergamotPackage => "Пакет {pair}", "Package {pair}";
    BergamotUnavailableHelp => "Для этой пары пока не опубликован пакет модели. Bergamot недоступен; оставьте запасной движок в цепочке.", "No model package is published for this pair yet. Bergamot is unavailable; keep a fallback engine in the chain.";
    Location => "Расположение", "Location";
    DownloadRestore => "Скачать / восстановить", "Download / repair";
    RemovePackage => "Удалить пакет", "Remove package";
    BergamotPackageHelp => "Пакет проверяется по контрольной сумме; повреждённый файл заменяется при «Скачать / восстановить». Готовность применяется без перезапуска.", "The package is checksum-verified; a corrupt file is replaced by Download / repair. Readiness applies without a restart.";
    DownloadEngine => "Скачать движок", "Download engine";
    Binary => "Бинарник", "Binary";
    BergamotEngineHelp => "Бинарник скачивается по кнопке и проверяется по SHA-256; в дистрибутив он не входит. Можно также задать OVERGLOT_BERGAMOT_ENGINE.", "The binary downloads on demand and is verified by SHA-256; it is not part of the distribution. You can also set OVERGLOT_BERGAMOT_ENGINE.";
    BergamotUnknown => "Проверка моделей Bergamot…", "Checking Bergamot models…";
    BergamotModelUnavailable => "Для пары {pair} пакет модели не опубликован", "No model package is published for {pair}";
    BergamotModelMissing => "Пакет модели для пары {pair} не установлен", "The model package for {pair} is not installed";
    BergamotModelPartial => "Пакет {pair} загружен не полностью", "Package {pair} is partially downloaded";
    BergamotModelCorrupt => "Файл пакета {pair} повреждён: {file}", "Package file {pair} is corrupt: {file}";
    BergamotModelReadyForPair => "Модель Bergamot для {pair} готова", "Bergamot model for {pair} is ready";
    BergamotModelDownloading => "Загрузка {pair}: {file}{percent}", "Downloading {pair}: {file}{percent}";
    BergamotModelRemoving => "Удаление пакета {pair}…", "Removing package {pair}…";
    BergamotModelError => "Ошибка моделей Bergamot: {error}", "Bergamot model error: {error}";
    BergamotPackageReady => "готов", "ready";
    BergamotPackageMissing => "не установлен", "not installed";
    BergamotPackagePartial => "установлен не полностью", "partially installed";
    BergamotPackageCorrupt => "повреждён: {file}", "corrupt: {file}";
    BergamotPreparing => "подготовка", "preparing";
    BergamotEngineUnknown => "Проверка движка Bergamot…", "Checking the Bergamot engine…";
    BergamotEngineMissing => "Движок Bergamot не установлен: доступен для скачивания", "The Bergamot engine is not installed and can be downloaded";
    BergamotEngineManual => "Движок Bergamot не установлен: готового артефакта нет", "The Bergamot engine is not installed and no artifact is published";
    BergamotEngineInstalledAt => "Движок Bergamot установлен: {path}", "Bergamot engine installed: {path}";
    BergamotEngineDownloading => "Загрузка движка Bergamot…{percent}", "Downloading the Bergamot engine…{percent}";
    BergamotEngineError => "Ошибка движка Bergamot: {error}", "Bergamot engine error: {error}";

    // Translation style labels.
    StyleNeutral => "Нейтральный", "Neutral";
    StyleGangster => "Гангстерский", "Gangster";
    StyleFantasy => "Фэнтези", "Fantasy";
    StyleSciFi => "Sci-fi / киберпанк", "Sci-fi / cyberpunk";
    StyleHorror => "Хоррор", "Horror";
    StyleMilitary => "Военный", "Military";
    StyleHistorical => "Исторический", "Historical";
    StyleAnime => "Аниме / JRPG", "Anime / JRPG";
    StyleComedy => "Комедийный", "Comedy";
    StyleNoir => "Нуар / детектив", "Noir / detective";
    StyleWestern => "Вестерн", "Western";
    StylePostApocalyptic => "Постапокалипсис", "Post-apocalyptic";
    StyleSuperhero => "Супергеройский", "Superhero";
    StyleSteampunk => "Стимпанк", "Steampunk";
    StyleNeutralHelp => "Естественная литературная локализация без жанровой окраски. Подходит для любой игры.", "Natural literary localization with no genre coloring. Works for any game.";
    StyleGangsterHelp => "Уличный сленг, фамильярность и напряжение криминальной драмы.", "Street slang, familiarity, and the tension of a crime drama.";
    StyleFantasyHelp => "Возвышенная, архаичная речь и эпический ритм.", "Elevated, archaic speech and an epic rhythm.";
    StyleSciFiHelp => "Техничная лексика, неологизмы и сдержанные эмоции; в киберпанке — уличный техно-сленг.", "Technical vocabulary, neologisms, and restrained emotion; cyberpunk adds street tech slang.";
    StyleHorrorHelp => "Тревожный, мрачный тон, короткие фразы и недосказанность.", "An uneasy, grim tone with short phrases and implication.";
    StyleMilitaryHelp => "Сухие команды, аббревиатуры и тактическая терминология.", "Curt commands, abbreviations, and tactical terminology.";
    StyleHistoricalHelp => "Формальные обращения и лексика ушедшей эпохи без современного сленга.", "Formal address and period vocabulary without modern slang.";
    StyleAnimeHelp => "Эмоциональная, энергичная подача и естественные обращения.", "Emotional, energetic delivery and natural address.";
    StyleComedyHelp => "Ирония и панчлайны без выдуманных шуток.", "Irony and punchlines without invented jokes.";
    StyleNoirHelp => "Циничная атмосфера, жёсткие короткие фразы.", "A cynical atmosphere and hard, short sentences.";
    StyleWesternHelp => "Просторенная, сдержанная речь Дикого Запада.", "The plain, restrained speech of the Old West.";
    StylePostApocalypticHelp => "Грубоватый, усталый тон выживания и лексика пустошей.", "A rough, weary survival tone and wasteland vocabulary.";
    StyleSuperheroHelp => "Динамичная, уверенная комиксовая подача.", "A dynamic, confident comic-book delivery.";
    StyleSteampunkHelp => "Витиеватая вежливость и индустриальная лексика.", "Ornate politeness and industrial vocabulary.";

    // Capture page.
    CapturePermissionTitle => "Разрешение на захват", "Capture permission";
    CapturePermissionHelp => "KDE показывает системный диалог один раз; токен восстановления сохраняется.", "KDE shows the system dialog once; the restore token is saved.";
    CaptureRegionTitle => "Область субтитров", "Subtitle region";
    CaptureRegionHelp => "Область хранится в долях монитора и переживает смену разрешения. Сохраняется в активном профиле.", "The region is stored as monitor fractions and survives resolution changes. It belongs to the active profile.";
    CaptureSavedRegion => "Сохранённая область", "Saved region";
    CaptureExcludedPieces => "Исключённые участки", "Excluded pieces";
    CaptureRegionConfirmed => "Область подтверждена", "Region confirmed";
    CaptureRegionUnconfirmed => "Область не подтверждена", "Region not confirmed";
    CaptureMonitor => "Игровой монитор", "Game monitor";
    CaptureMonitorSavedRenewal => "Игровой монитор сохранён; нужно новое разрешение", "Game monitor saved; a new permission is required";
    CaptureMonitorSaved => "Игровой монитор сохранён", "Game monitor saved";
    CaptureSelectingOnScreen => "Идёт выбор на экране…", "Selecting on screen…";
    CapturePickerHelp => "Enter или двойной клик подтверждает; Esc или правый клик отменяет. Shift+протяжка исключает край области. Захват для выбора не обязателен.", "Enter or double-click confirms; Esc or right-click cancels. Shift+drag excludes an edge of the region. Selecting does not require capture permission.";
    CaptureRateTitle => "Частота захвата", "Capture rate";
    CaptureFps => "Кадров в секунду", "Frames per second";
    OcrModelsTitle => "OCR-модели", "OCR models";
    OcrModelsHelp => "PP-OCRv6 распознаёт японский и английский текст локально.", "PP-OCRv6 recognizes Japanese and English text locally.";
    RemoveModels => "Удалить модели", "Remove models";
    CaptureRegionFractions => "Доли монитора", "Monitor fractions";
    CaptureRegionPixels => "Пиксели", "Pixels";
    CaptureRegionPreviewHelp => "Схема показывает положение области на мониторе.", "The diagram shows the region position on the monitor.";
    CaptureNoOutputs => "Мониторы не найдены; будет использован монитор по умолчанию.", "No monitors were detected; the default monitor will be used.";

    // OCR model UI.
    ModelUnknown => "Проверка моделей…", "Checking models…";
    ModelMissing => "Модели не установлены", "Models are not installed";
    ModelPartial => "Модели загружены не полностью", "Models are partially downloaded";
    ModelCorrupt => "Файл модели повреждён: {file}", "Model file is corrupt: {file}";
    ModelReady => "OCR-модели готовы", "OCR models are ready";
    ModelDownloading => "Загрузка {file}{percent}", "Downloading {file}{percent}";
    ModelRemoving => "Удаление моделей…", "Removing models…";
    ModelError => "Ошибка модели: {error}", "Model error: {error}";
    ModelPreparing => "подготовка", "preparing";

    // Advanced page.
    BackendsTitle => "Бэкенды", "Backends";
    BackendsHelp => "Оставьте «auto», если нет причины выбирать вручную.", "Leave “auto” unless there is a reason to choose manually.";
    CaptureBackend => "Захват", "Capture";
    OverlayBackend => "Оверлей", "Overlay";
    PipelineTitle => "Пайплайн", "Pipeline";
    PipelineSettle => "Задержка стабилизации для печатающегося текста", "Settle delay for typewriter text";
    PipelineGrowth => "Задержка при дописывании", "Growth settle delay";
    PipelineSettleHelp => "Действуют для профилей с режимом «Печатается». 0 — подтверждать на ближайшем тике.", "Apply to profiles using Typewriter. 0 confirms on the next tick.";
    PipelineInstantHelp => "В активном профиле выбран режим «Сразу» — эти задержки к нему не применяются.", "The active profile uses Instant, so these delays do not apply.";
    PipelineSimilarity => "Схожесть строк", "Line similarity";
    PipelineLinger => "Linger", "Linger";
    PipelineMinText => "Минимум символов распознанного текста", "Minimum recognized text characters";
    PipelineMinTextHelp => "Большие значения фильтруют шум OCR, но могут скрыть короткие реплики.", "Larger values filter OCR noise but can hide short lines.";
    PipelineMaxPending => "Максимум ожидающих строк", "Maximum pending lines";
    PipelineMaxInFlight => "Одновременных запросов", "Concurrent requests";
    PipelineTimeout => "Таймаут перевода", "Translation timeout";
    OcrFiltersTitle => "Фильтры OCR", "OCR filters";
    OcrFiltersHelp => "Регулярные выражения удаляют мусор из распознанного текста до перевода. Настройка сохраняется в активном профиле.", "Regular expressions remove noise from recognized text before translation. The setting belongs to the active profile.";
    OcrFiltersFieldHelp => "По одному выражению на строку. Синтаксис Rust regex; регистр учитывается, если не указать (?i). Совпавшие фрагменты вырезаются, остальной текст переводится. Пустые строки игнорируются; до 64 выражений по 512 символов.", "One expression per line. Rust regex syntax; matching is case-sensitive unless (?i) is set. Matched fragments are removed and the remaining text is translated. Blank lines are ignored; up to 64 expressions of 512 characters each.";
    OcrFiltersExample => r"Пример: (?i)\b[A-Z]{2}\s?\d{4}\b удаляет номера вида LC 5241. Слишком широкое выражение может удалить часть реплики.", r"Example: (?i)\b[A-Z]{2}\s?\d{4}\b removes plate numbers such as LC 5241. An overly broad expression can remove part of a line.";
    IdleTitle => "Адаптивное OCR: пороги и пробы", "Adaptive OCR thresholds and probes";
    IdleGlobalHelp => "Глобальные пороги режима, который включается в профиле. Частота захвата не меняется.", "Global thresholds for the mode enabled by a profile. The capture rate does not change.";
    IdleEnter => "Порог спокойной полосы", "Quiet band threshold";
    IdleUnlock => "Порог изменения полосы", "Band change threshold";
    IdleUnlockHelp => "Выход срабатывает после изменения полосы, когда полоса снова успокоилась и прошло минимальное время простоя. Значения между порогами не меняют состояние.", "Unlocking happens after a band change, once the band is quiet again and the minimum idle time has passed. Values between the thresholds keep the current state.";
    IdleTextSimilarity => "Сходство текста для простоя", "Idle text similarity";
    IdlePasses => "Проходов OCR подряд", "Consecutive OCR passes";
    IdleMinTime => "Минимальное время простоя", "Minimum idle time";
    IdleSample => "Интервал OCR-пробы в простое", "Idle OCR probe interval";
    IdleDeepSample => "Интервал глубокой OCR-пробы", "Deep idle OCR probe interval";
    IdleBurst => "Длина быстрой серии", "Fast burst length";
    IdleHelp => "Интервалы управляют только частотой OCR-проб; кадры захвата продолжают идти с заданным FPS. После долгой паузы включается короткая серия проб на активном интервале, чтобы не пропустить начало новой реплики.", "The intervals control only the OCR probe rate; capture frames keep arriving at the configured fps. After a long still period a short burst of probes at the active interval avoids missing the start of a new line.";
    AdvancedOcrTitle => "OCR", "OCR";
    OcrEngine => "Движок", "Engine";
    OcrConfidence => "Порог уверенности", "Confidence threshold";
    OcrMinChars => "Минимум символов в OCR", "Minimum OCR characters";
    OcrThreads => "Потоки OCR", "OCR threads";
    OcrDetLimit => "Предел стороны детектора", "Detector side limit";
    OcrDetLimitHelp => "Меньше значение — ниже нагрузка OCR, но мелкий текст может потеряться. 960 — значение по умолчанию; диапазон 480–1280.", "A lower value lowers OCR load but may lose small text. 960 is the default; range 480–1280.";
    DiagnosticsTitle => "Диагностика", "Diagnostics";
    ConfigFile => "Файл конфигурации", "Configuration file";
    OpenConfigFolder => "Открыть папку конфигурации", "Open configuration folder";
    AdvancedPipelineHelp => "Задержки и пороги, общие для всех профилей.", "Delays and thresholds shared by every profile.";
    AdvancedCaptureHelp => "Источники видео и способ вывода оверлея.", "Video sources and how the overlay is drawn.";
    AdvancedOcrHelp => "Распознавание текста: пороги, потоки и фильтры.", "Text recognition: thresholds, threads, and filters.";
    AdvancedDiagnosticsHelp => "Путь к конфигурации, предупреждения и состояние движка.", "Configuration path, warnings, and runtime state.";

    // On-screen picker and positioner.
    PickerInstructionBanner => "Выделите область субтитров · Shift+протяжка: исключить край · Enter или двойной клик: подтвердить · Esc или правый клик: отменить", "Drag over the subtitle area · Shift+drag: exclude an edge · Enter or double-click: confirm · Esc or right-click: cancel";
    PositionerInstructionBanner => "Перетащите панель · Enter или двойной клик: сохранить · Esc или правый клик: отменить", "Drag the panel · Enter or double-click: save · Esc or right-click: cancel";
    RuntimeNotRunning => "overglot не запущен", "overglot is not running";
}
