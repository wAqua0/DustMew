use std::{borrow::Cow, cell::Cell};

thread_local! { static ENGLISH: Cell<bool> = const { Cell::new(false) }; }

pub fn set(english: bool) {
    ENGLISH.set(english);
}

// Keep stored values and control flow in their original language. Only translate
// display text and the built-in driver strings, never commands supplied by a user.
pub fn display(text: &str) -> Cow<'_, str> {
    if !ENGLISH.get() || text.is_ascii() {
        return Cow::Borrowed(text);
    }
    if let Some(value) = phrase(text) {
        return Cow::Borrowed(value);
    }
    let mut out = String::new();
    let mut remaining = text;
    let russian = |c: char| matches!(c, 'А'..='я' | 'Ё' | 'ё');
    while let Some(i) = remaining.find(russian) {
        let (before, tail) = remaining.split_at(i);
        if before.contains(":\\") {
            break;
        }
        let mut end = 0;
        for (pos, ch) in tail.char_indices() {
            if russian(ch) {
                end = pos + ch.len_utf8();
            } else if !(ch == ' ' || ch == '-') || end != pos {
                break;
            }
        }
        out.push_str(before);
        let word = &tail[..end];
        if let Some(value) = phrase(word) {
            out.push_str(value)
        } else {
            out.push_str(word)
        }
        remaining = &tail[end..];
    }
    out.push_str(remaining);
    Cow::Owned(out)
}

fn phrase(text: &str) -> Option<&'static str> {
    Some(match text {
        "История и умная очистка" => "History and smart cleanup",
        "Поиск файлов и копии драйверов" => {
            "File search and driver backups"
        }
        "Кэш пакетов VS Code" => "VS Code packages",
        "Кэш Gradle" => "Gradle cache",
        "После установки RustMew перезапустится." => {
            "RustMew will restart after installation."
        }
        "Перезапускаем RustMew…" => "Restarting RustMew…",
        "Проверьте сеть и доступ GitHub к RustMew." => {
            "Check your connection to GitHub."
        }
        "Восстановите RustMew из файла .bak." => {
            "Restore RustMew from the .bak file."
        }
        "Не удалось открыть окно драйверов" => {
            "Could not open Drivers"
        }
        "Проверьте доступ к" => "Check access to",
        "изменился путь или правило" => "path or rule changed",
        "файл изменён" => "file changed",
        "приложение запущено" => "application running",
        "нет данных" => "unavailable",
        "Удалено файлов" => "Files deleted",
        "Изменение свободного места" => "Free space change",
        "Очистка остановлена" => "Cleanup stopped",
        "Очистка завершена" => "Cleanup complete",
        "Пропущено" => "Skipped",
        "Журнал не сохранён" => "Log not saved",
        "папка исключена из очистки" => "folder excluded",
        "Корзина" => "Recycle Bin",
        "общие" => "general",
        "не обработаны" => "unprocessed",
        "версия" => "version",
        "Папка исключена из очистки" => "Folder excluded",
        "Папка или путь изменились" => "The folder or path changed",
        "Файл занят или недоступен" => "File busy or unavailable",
        "Журнал изменился" => "Log changed",
        "Не удалось проверить журнал" => "Could not verify log",
        "Защищённый файл" => "Protected file",
        "Новые журналы" => "New logs",
        "Удалено старых архивов журналов" => "Old log archives removed",
        "Не удалось сохранить настройки" => "Could not save settings",
        "Папка недоступна" => "Folder unavailable",
        "Папка изменилась" => "Folder changed",
        "Выберите папку" => "Choose the",
        "или" => "or",
        "приложения в" => "folder under",
        "Не удалось открыть папку" => "Could not open folder",
        "Очистка" => "Cleanup",
        "Окно закрыто" => "Window closed",
        "по-прежнему не отвечает после запроса на закрытие" => {
            "is still frozen after the close request"
        }
        "Перезагрузить компьютер сейчас" => "Restart the PC now",
        "Сохраните работу во всех приложениях" => {
            "Save your work in all apps"
        }
        "Несохранённые данные могут быть потеряны" => {
            "Unsaved changes may be lost"
        }
        "не приняла запрос на перезагрузку" => {
            "could not start the restart"
        }
        "не отвечает" => "is not responding",
        "Попросить приложение закрыть это окно" => {
            "Ask the app to close this window"
        }
        "Не удалось отправить запрос на закрытие" => {
            "Could not request a close"
        }
        "Выберите локальную папку без ссылок" => {
            "Choose a local folder without links"
        }
        "Поиск файлов" => "Finding files",
        "Не удалось показать файл в Проводнике" => {
            "Could not show the file in Explorer"
        }
        "Отмена" => "Cancel",
        "Найдено" => "Found",
        "Нажмите для показа в папке" => "Click to show in folder",
        "Проводник" => "Explorer",
        "Папки журналов" => "Log folders",
        "Автоочистка архивов" => "Clean archives automatically",
        "Убрать из списка" => "Remove from list",
        "Нет доступных журналов" => "No available logs",
        "Нет папок журналов" => "No log folders",
        "из" => "of",
        "Только просмотр" => "Read only",
        "Убрать" => "Remove",
        "Выкл" => "Off",
        "Исключено" => "Excluded",
        "Удалить журнал" => "Delete log",
        "Без корзины" => "Permanently",
        "Удалить" => "Delete",
        "Включить автоочистку" => "Enable automatic cleanup",
        "Только архивы старше" => "Only archives older than",
        "дней" => "days",
        "Обычные" => "Regular",
        "останутся" => "will be kept",
        "Включить" => "Enable",
        "Недоступно" => "Unavailable",
        "не очищена" => "not emptied",
        "состав изменился" => "contents changed",
        "файл используется другой программой" => {
            "file in use by another program"
        }
        "часть файла заблокирована" => "part of the file is locked",
        "файл используется в памяти" => "file mapped in memory",
        "нет прав на удаление" => "no delete permission",
        "файл уже удалён или перемещён" => "file already removed or moved",
        "ссылка или изменённый путь" => "link or changed path",
        "ошибка доступа к файлу" => "file access error",
        "Нужна проверка" => "Check needed",
        "Нет доступа" => "No access",
        "Не полностью" => "Partial",
        "исключено" => "excluded",
        "ссылка или системный файл" => "link or system file",
        "подпапка исключена" => "subfolder excluded",
        "включено" => "enabled",
        "уже учтено" => "already counted",
        "занят" => "busy",
        "ссылка или нет доступа" => "link or no access",
        "Б" => "B",
        "КБ" => "KB",
        "МБ" => "MB",
        "ГБ" => "GB",
        "ТБ" => "TB",
        "Есть файлы" => "Files found",
        "Чисто" => "Clean",
        "К очистке" => "To clean",
        "Проверка" => "Scan",
        "не завершена" => "incomplete",
        "Сначала закройте окно драйверов" => {
            "Close the driver window first"
        }
        "Остановить очистку и выйти" => "Stop cleanup and exit",
        "Остановлено" => "Stopped",
        "Ошибка проверки" => "Check failed",
        "Не удалось сохранить результат очистки" => {
            "Could not save the cleanup result"
        }
        "Не удалось прочитать папку" => "Could not read the folder",
        "Найти приложение" => "Find an app",
        "Приложение" => "Application",
        "Кэш изображений" => "Image cache",
        "Для проверки приложения укажите его исполняемый файл" => {
            "Select the executable to verify the application"
        }
        "Кэш" => "Cache",
        "Поиск папок" => "Finding folders",
        "Просмотр" => "Preview",
        "Не удалось изменить автозагрузку" => {
            "Could not change startup settings"
        }
        "Путь изменился" => "Path changed",
        "Откройте" => "Open",
        "Изменить правило" => "Edit rule",
        "и проверьте папку заново" => "and check the folder again",
        "Не удалось найти локальный" => "Could not find a local",
        "этого ярлыка" => "for this shortcut",
        "Выберите отдельную папку кэша или временных файлов приложения" => {
            "Choose a dedicated cache or temporary folder for the app"
        }
        "например" => "for example",
        "Корневые папки" => "Root folders",
        "ссылки и профили запрещены" => "links and profiles are not allowed",
        "Выберите доступную папку кэша приложения" => {
            "Choose an accessible app cache folder"
        }
        "Укажите название и проверьте список файлов" => {
            "Enter a name and review the file list"
        }
        "Папка или программа изменилась" => "The folder or app changed",
        "Повторите проверку" => "Check again",
        "Папка пересекается с другим правилом" => {
            "This folder overlaps another rule"
        }
        "Открыть настройки приложения" => "Open app settings",
        "Настроить очистку" => "Set up cleanup",
        "Открыть папку" => "Open folder",
        "Не удалось открыть настройки приложения" => {
            "Could not open app settings"
        }
        "Выход" => "Exit",
        "Не удалось создать папку настроек" => {
            "Could not create the settings folder for"
        }
        "Проверьте сеть и доступ" => "Check your connection and access to",
        "к" => "for",
        "Не удалось проверить сборку" => "Could not verify the update",
        "Нет доступа к папке" => "Cannot access the folder for",
        "Восстановите" => "Restore",
        "из файла" => "from the",
        "Очистить" => "Clean",
        "Идёт очистка" => "Cleaning",
        "Обновления" => "Updates",
        "Настройки" => "Settings",
        "Скрыть" => "Hide",
        "Повторите проверку в настройках" => "Scan again in Settings",
        "Проверка файлов" => "Scanning files",
        "Кэш приложений" => "App cache",
        "Авто" => "Auto",
        "Назад" => "Back",
        "Проверить заново" => "Scan again",
        "Остановить очистку" => "Stop cleanup",
        "Остановить проверку" => "Stop scan",
        "Результат очистки" => "Cleanup results",
        "Драйверы" => "Drivers",
        "режим теста" => "test mode",
        "Открываем драйверы" => "Opening drivers",
        "Журналы приложений" => "App logs",
        "Сообщать о зависаниях" => "Report frozen apps",
        "Уведомления" => "Notifications",
        "Подтверждать удаление" => "Confirm deletion",
        "Автозагрузка" => "Run at startup",
        "Инструменты" => "Tools",
        "Сиреневая" => "Lilac",
        "Белая" => "White",
        "Тема" => "Theme",
        "Сообщать о новых журналах" => "Notify me about new logs",
        "Просмотр и удаление" => "View and delete",
        "Добавить папку" => "Add folder",
        "Забыть папку" => "Forget folder",
        "Папок" => "Folders",
        "Автоочистка удаляет только архивы старше" => {
            "Auto-clean only removes archives older than"
        }
        "дней в выбранных папках" => "days in selected folders",
        "Добавить программу или настроить папку" => {
            "Add an app or set up a folder"
        }
        "Добавить приложение" => "Add application",
        "Исключить кэш из очистки" => "Exclude cache from cleanup",
        "Проверяем обновления" => "Checking for updates",
        "После установки" => "After installation",
        "перезапустится" => "will restart",
        "Обновить сейчас" => "Update now",
        "Дождитесь окончания операции" => {
            "Wait for the operation to finish"
        }
        "Проверка не удалась" => "Check failed",
        "Установлена последняя версия" => "You’re up to date",
        "Проверить ещё раз" => "Check again",
        "Обновление" => "Update",
        "Загружаем сборку" => "Downloading",
        "Проверяем и устанавливаем" => "Verifying and installing",
        "Перезапускаем" => "Restarting",
        "Подтверждение" => "Confirmation",
        "Корзина на всех дисках будет очищена" => {
            "The Recycle Bin will be emptied on all drives"
        }
        "Файлы будут удалены без корзины" => {
            "Files will be deleted permanently"
        }
        "Удалить файлы" => "Delete files",
        "Умная очистка" => "Smart cleanup",
        "Дубликаты" => "Duplicates",
        "Крупные файлы" => "Large files",
        "Из установленных" => "Installed apps",
        "Просмотр файлов" => "File preview",
        "Найденные папки" => "Folders found",
        "Крупные файлы от" => "Large files from",
        "Найти дубликаты" => "Find duplicates",
        "Поиск в выбранной папке без удаления" => {
            "Search one folder without deleting files"
        }
        "Очищать в фоне при превышении" => "Clean in the background above",
        "Включить кэш приложений" => "Include application caches",
        "Файлы удаляются без подтверждения" => {
            "Deletes files without confirmation"
        }
        "Выберите временные файлы" => "Select temp files",
        "отчёты и кэш" => "reports and shaders",
        "шейдеров на главной панели" => "on the main panel",
        "Исключённые" => "Excluded",
        "приложения" => "apps",
        "свои папки и корзина" => "custom folders and the Recycle Bin",
        "остаются без изменений" => "will be left untouched",
        "Выбрать" => "Choose",
        "Выбрать ярлык" => "Choose shortcut",
        "Категории" => "Categories",
        "Найти папки" => "Find folders",
        "Папка не выбрана" => "No folder selected",
        "Название" => "Name",
        "Включать подпапки" => "Include subfolders",
        "Проверено файлов" => "Files checked",
        "Приложение может не восстановить файлы" => {
            "The app may be unable to restore these files"
        }
        "Проверьте путь и содержимое папки" => {
            "Check the path and folder contents"
        }
        "Посмотреть файлы" => "Review files",
        "Добавить" => "Add",
        "Остановить" => "Stop",
        "Файлов" => "Files",
        "Далее" => "Next",
        "Страница" => "Page",
        "Путь и файлы проверены" => "Path and files verified",
        "Ничего не найдено" => "Nothing found",
        "Выберите папку вручную" => "Choose a folder manually",
        "Похожие папки приложения" => "Possible app folders",
        "Проверьте файлы" => "Review the files",
        "Папка кэша рядом с данными" => "Cache folder next to app data",
        "Вернуться к настройке" => "Back to setup",
        "Освобождено" => "Space cleared",
        "Сегодня" => "Today",
        "За эту неделю" => "This week",
        "За этот месяц" => "This month",
        "Временные файлы" => "Temporary files",
        "Отчёты о сбоях" => "Crash reports",
        "Кэш шейдеров" => "Shader cache",
        "Кэш страниц" => "Page cache",
        "Кэш кода" => "Code cache",
        "Кэш графики" => "Graphics cache",
        "Кэш пакетов" => "Package cache",
        "Проверить снова" => "Check again",
        "Закрыть" => "Close",
        "Определяем модель компьютера" => "Detecting PC model",
        "Все устройства" => "All devices",
        "Поиск по модели" => "Find model",
        "Копировать модель" => "Copy model",
        "Установить выбранные" => "Install selected",
        "Установить все" => "Install all",
        "Сохранить копию драйверов" => "Back up drivers",
        "Сохранить копию сторонних драйверов перед установкой" => {
            "Back up third-party drivers before installation"
        }
        "Выбрано" => "Selected",
        "Повторить установку" => "Retry installation",
        "Нет драйвера" => "Missing driver",
        "Версия изменилась" => "Version changed",
        "Код" => "Code",
        "Логических процессоров" => "Logical processors",
        "Отсутствует" => "Missing",
        "Версия неизвестна" => "Unknown version",
        "мастер установки" => "setup wizard",
        "Нет подтверждённого пакета для установки" => {
            "No verified installation package"
        }
        "Устройств" => "Devices",
        "Только обновления" => "Updates only",
        "Сверьте модель и версию" => "Check your model and version of",
        "на сайте производителя" => "on the manufacturer website",
        "После установки нажмите" => "After installing, click",
        "чтобы увидеть изменения" => "to see changes",
        "Нет подтверждённых обновлений" => "No verified updates",
        "Устройства без подходящих пакетов нельзя выбрать для установки" => {
            "Devices without matching packages cannot be selected"
        }
        "Установка доступна только для проверенных совпадений" => {
            "Only verified matches can be installed"
        }
        "Выберите нужные драйверы" => "Choose your drivers",
        "Перезагрузить компьютер" => "Restart the computer",
        "Установщик или" => "The installer or",
        "запросили перезагрузку" => "requested a restart",
        "Сохраните документы и проверьте драйверы после перезагрузки" => {
            "Save your work and check the drivers after restart"
        }
        "Позже" => "Later",
        "Перезагрузить" => "Restart",
        "Установить драйверы" => "Install drivers",
        "Источник" => "Source",
        "запросит права администратора" => {
            "will ask for administrator permission"
        }
        "Экран или сеть могут ненадолго отключиться" => {
            "The screen or network may briefly disconnect"
        }
        "Если установщик предложит дополнительные приложения" => {
            "If the installer offers additional apps"
        }
        "их можно пропустить" => "you can skip them",
        "Установить" => "Install",
        "В очереди" => "Queued",
        "Подготовка к установке" => "Preparing installation",
        "Сохраняем копию драйверов" => "Backing up drivers",
        "Проверяем оборудование и каталог производителя" => {
            "Checking hardware and manufacturer catalog"
        }
        "Ничего не будет установлено без подтверждения" => {
            "Nothing will be installed without confirmation"
        }
        "Не установлено" => "Not installed",
        "Копия не создана" => "Backup failed",
        "Установка отменена" => "Installation cancelled",
        "Проверьте права и место на диске" => {
            "Check permissions and free space"
        }
        "Копия" => "Backup",
        "Установлено" => "Installed",
        "Ошибок" => "Errors",
        "Ожидают проверки" => "Awaiting verification",
        "Повторная попытка" => "Retry",
        "Журнал" => "Log",
        "Не удалось сохранить журнал" => "Log not saved",
        "Перезагрузка уже началась" => "Restart already started",
        "Проверьте версию снова" => "Check the version again",
        "Операция не завершена" => "Operation incomplete",
        "Проверьте доступ к оборудованию и повторите проверку" => {
            "Check access to hardware and try again"
        }
        "Не удалось открыть сайт производителя" => {
            "Could not open the manufacturer website"
        }
        "Модель скопирована" => "Model copied",
        "Не удалось скопировать модель" => "Could not copy the model",
        "Перезагрузите компьютер вручную" => {
            "Restart the computer manually"
        }
        "Неизвестное устройство" => "Unknown device",
        "Недопустимый источник" => "Invalid source",
        "Источник недоступен" => "Source unavailable",
        "Нет каталога для этой модели" => "No catalog for this model",
        "не предлагает драйверы для этой версии" => {
            "does not offer drivers for this version of"
        }
        "Модель или система не совпадает с каталогом" => {
            "Model or system does not match the catalog for"
        }
        "Не совпадает" => "Mismatch in",
        "описания драйвера" => "driver description",
        "Неизвестная модель или система" => "Unknown model or system",
        "Каталог" => "Catalog",
        "недоступен" => "unavailable",
        "Нет описания пакета" => "No package description",
        "Не подтверждена подпись" => "Unverified signature",
        "Слишком большой каталог" => "Catalog too large",
        "Не удалось прочитать каталог" => "Could not read the catalog",
        "Нет каталога для этой модели и версии" => {
            "No catalog for this model and version of"
        }
        "не подходит" => "incompatible",
        "Нет проверенного каталога для этой модели" => {
            "No verified catalog for this model"
        }
        "Показаны устройства" => "Showing devices",
        "Доступно обновлений" => "Updates available",
        "проверена часть каталога" => "partial catalog checked",
        "Не удалось проверить каталог" => {
            "Could not check the catalog for"
        }
        "для этой модели и версии" => "for this model and version of",
        "Ручная проверка драйверов" => "Manual driver check",
        "Не удалось проверить размер файла" => {
            "Could not check file size"
        }
        "Превышен размер файла драйвера" => "Driver file too large",
        "Загрузка" => "Downloading",
        "Загрузка прервана" => "Download interrupted",
        "Пакет" => "Package",
        "не совпадает с каталогом" => "does not match the catalog",
        "Повреждён заголовок установщика" => {
            "Corrupt installer header"
        }
        "Формат установщика не подходит для" => {
            "Incompatible installer for"
        }
        "Устройство изменилось" => "Device changed",
        "не запустила установщик" => "did not launch the installer",
        "Запуск" => "Launch",
        "Запрос прав администратора отменён" => {
            "Administrator permission cancelled"
        }
        "отказала в запуске с правами администратора" => {
            "denied administrator access"
        }
        "Нет доступа к файлу установщика" => {
            "Cannot access the installer"
        }
        "Неподходящий формат или архитектура файла" => {
            "Incompatible file format or architecture"
        }
        "Не удалось получить драйвер" => "Could not get the driver",
        "Проверьте сеть" => "Check your connection",
        "Соединение прервано" => "Connection interrupted",
        "Недостаточно места на диске" => "Insufficient disk space",
        "Установщик не смог запуститься" => "Installer failed to start",
        "Установка отменена до запуска" => {
            "Installation cancelled before launch"
        }
        "Ошибка при установке драйвера" => "Driver installation error",
        "Установка прервана" => "Installation interrupted",
        "Установщик не прошёл предварительную проверку" => {
            "Installer pre-check failed"
        }
        "Перед новой попыткой нужна перезагрузка" => {
            "Restart before trying again"
        }
        "Установщик сообщил о критической ошибке" => {
            "Installer reported a critical error"
        }
        "Дождитесь завершения другой установки" => {
            "Wait for the other installation to finish"
        }
        "Пакет не поддерживает эту платформу" => {
            "Package does not support this platform"
        }
        "Установщик завершился с ошибкой" => "Installer failed",
        "Ждём обновления данных" => "Waiting for updated information from",
        "устройство временно недоступно" => {
            "device temporarily unavailable"
        }
        "Совместимость" => "Compatibility",
        "Совместимость проверена" => "Compatibility verified",
        "Установка" => "Installation",
        "Запуск с запросом прав администратора" => {
            "Requesting administrator access"
        }
        "Версия уже установлена или новее" => {
            "This or a newer version is already installed"
        }
        "Не выполнены условия установки драйвера" => {
            "Driver installation requirements not met"
        }
        "Пакет не подходит для этой системы" => {
            "Package incompatible with this system"
        }
        "Установка не подтверждена" => "Installation unconfirmed",
        "Проверка результата" => "Verifying result",
        "Устройство не найдено" => "Device not found",
        "Проверьте версию после перезагрузки" => {
            "Check the version after restart"
        }
        "Ошибка устройства" => "Device error in",
        "Драйвер не изменился" => "Driver unchanged",
        "Можно повторить установку" => "You can try again",
        "Версия не подтверждена" => "Version unconfirmed",
        "Подключение к" => "Connecting to",
        "Проверка файла" => "Checking file",
        "Подпись проверена" => "Signature verified",
        "Файл проверен" => "File verified",
        "Началась перезагрузка" => "Restart started",
        "Очистка временного файла" => "Removing temporary file",
        "Язык" => "Language",
        "авто" => "auto",
        _ => return None,
    })
}

#[test]
fn language_switch_keeps_values_and_paths() {
    assert_eq!(display("Настройки"), "Настройки");
    set(true);
    assert_eq!(
        display("Удалено файлов: 2 (14 МБ)"),
        "Files deleted: 2 (14 MB)"
    );
    assert_eq!(display(r"C:\Корзина\Кэш"), r"C:\Корзина\Кэш");
    assert_eq!(
        display("Крупные файлы от 100 МБ"),
        "Large files from 100 MB"
    );
    set(false);
    assert_eq!(display("Настройки"), "Настройки");
}
