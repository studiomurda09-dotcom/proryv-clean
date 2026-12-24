"use strict";
/* Английский перевод. Интерфейс пишется по-русски, наблюдатель переводит текст, который
   появляется на странице. Строки с числами и именами — через L(ru, en) в коде.
   Внутрь [data-raw] не лезем: там имена файлов пользователя. */

const EN = {
  // Меню и окно
  "Свернуть": "Minimize", "Закрыть": "Close", "Очистка": "Clean", "Место": "Space", "Карантин": "Quarantine", "Защита": "Protection", "Твики": "Tweaks", "Автозагрузка": "Startup",
  "Настройки": "Settings", "О программе": "About", "Отмена": "Cancel", "Да": "Yes", "Нет": "No", "Не сейчас": "Not now",

  // Очистка
  "ГОТОВО К ПРОВЕРКЕ": "READY TO SCAN", "СКАНИРОВАНИЕ": "SCANNING", "МОЖНО ОСВОБОДИТЬ": "CAN BE FREED", "ОЧИСТКА": "CLEANING",
  "УБРАНО В КАРАНТИН": "MOVED TO QUARANTINE", "ОСВОБОЖДЕНО": "FREED", "ГБ": "GB",
  "Сначала только смотрим — ничего не удалится без вашего подтверждения.": "First we only look — nothing is removed without your confirmation.",
  "Сканировать": "Scan", "Пересканировать": "Rescan", "Сканировать снова": "Scan again", "Очистить": "Clean", "Нечего чистить": "Nothing to clean",
  "не найдено": "not found", "чисто": "clean", "Смотрим, что можно убрать…": "Looking for what can go…",
  "Файлы .blend, .psd, .fbx и другие проекты не удаляются никогда — даже из Temp.": "Your .blend, .psd, .fbx and other projects are never deleted — not even from Temp.",
  "Удалённое сначала попадает в карантин: всё можно вернуть, пока не выйдет срок.": "Removed files go to quarantine first: you can restore them until the term runs out.",
  "Свежие файлы не трогаем — ими может пользоваться открытая программа.": "Recent files are left alone — an open program may be using them.",
  "Никакой «чистки реестра»: она не ускоряет Windows, а только ломает программы.": "No “registry cleaning”: it doesn't speed up Windows, it only breaks programs.",
  "Бесплатно навсегда: без рекламы, телеметрии и платных версий. Открытый код.": "Free forever: no ads, no telemetry, no paid versions. Open source.",
  "Система": "System", "Игры и драйверы": "Games & drivers", "Браузеры и мессенджеры": "Browsers & messengers", "Разработка": "Development",
  "Временные файлы Windows": "Windows temporary files",
  "Папки Temp. Файлы младше суток пропускаем — ими могут пользоваться открытые программы.": "Temp folders. Files newer than a day are skipped — open programs may be using them.",
  "Краш-дампы и отчёты об ошибках": "Crash dumps and error reports",
  "Снимки памяти упавших программ и синих экранов, очередь отчётов Windows Error Reporting.": "Memory dumps of crashed programs and blue screens, the Windows Error Reporting queue.",
  "Остатки установщиков драйверов": "Driver installer leftovers",
  "Распакованные установщики NVIDIA и AMD в корне системного диска.": "Unpacked NVIDIA and AMD installers in the root of the system drive.",
  "Кеш шейдеров": "Shader cache",
  "DirectX / NVIDIA / AMD / Intel и шейдеры Steam. Освобождает много места, но первый запуск игр после очистки может подтормаживать.": "DirectX / NVIDIA / AMD / Intel and Steam shaders. Frees a lot of space, but games may stutter on first launch afterwards.",
  "Логи и веб-кеш Steam": "Steam logs and web cache",
  "Логи клиента, дампы и кеш встроенного браузера. Игры и сохранения не трогаются.": "Client logs, dumps and the built-in browser cache. Games and saves are untouched.",
  "Логи Roblox": "Roblox logs", "Логи клиента и Studio. Места (.rbxl) и модели не трогаются.": "Client and Studio logs. Places (.rbxl) and models are untouched.",
  "Кеш Discord": "Discord cache",
  "Кеш картинок и кода. Переписка и настройки не трогаются. Лучше закрыть Discord перед очисткой.": "Image and code cache. Messages and settings are untouched. Better close Discord first.",
  "Кеш браузеров": "Browser cache",
  "Chrome, Edge, Яндекс, Brave, Opera, Firefox. Только кеш — пароли, история и вкладки остаются.": "Chrome, Edge, Yandex, Brave, Opera, Firefox. Cache only — passwords, history and tabs stay.",
  "Кеши пакетных менеджеров": "Package manager caches",
  "npm, pnpm, pip, Yarn, Bun, NuGet, Go, Gradle, Cargo. Пакеты скачаются заново при следующей сборке.": "npm, pnpm, pip, Yarn, Bun, NuGet, Go, Gradle, Cargo. Packages are downloaded again on the next build.",

  "Проверка не закончена — ничего не удалено.": "The scan was not finished — nothing was deleted.", "ОСТАНОВЛЕНО · ОСВОБОЖДЕНО": "STOPPED · FREED",
  "Старые установщики Proryv Launcher": "Old Proryv Launcher installers",
  "Установщики утилит Proryv, которые лаунчер уже скачал и запустил. Сами программы не трогаются, а свежие и открытые файлы пропускаем.": "Installers of Proryv tools the launcher has already downloaded and run. The programs themselves are untouched; recent and open files are skipped.",

  // История
  "История": "History", "ОСВОБОЖДЕНО ВСЕГО": "FREED IN TOTAL", "По очисткам": "By cleanup", "Карантин стёрт": "Quarantine erased", "Файлы с вкладки «Место» — в Корзину": "Files from the Space tab — to Recycle Bin",
  "Здесь появятся ваши очистки": "Your cleanups will appear here",
  "Считаем только то, что действительно ушло с диска. Файлы в карантине и Корзине место ещё занимают, поэтому в общую сумму не входят. История хранится только на этом компьютере.": "Only what really left the disk is counted. Files in quarantine and the Recycle Bin still take up space, so they are not in the total. History is stored only on this computer.",

  // Карантин
  "Временные файлы сначала попадают сюда. Когда выйдет срок из настроек, они стираются сами, а до этого всё можно вернуть на место в один клик. Пока файлы в карантине, место на диске они занимают.": "Temporary files land here first. They are erased when the term set in Settings runs out; until then you can put everything back in one click. While in quarantine they still take up disk space.",
  "Скачанные обновления Windows": "Downloaded Windows updates",
  "Уже установленные пакеты обновлений и кеш оптимизации доставки. Если что-то понадобится, Windows скачает заново.": "Already installed update packages and the Delivery Optimization cache. Windows downloads them again if needed.",
  "Остатки установки Windows": "Windows upgrade leftovers",
  "Папки $WINDOWS.~BT, $WINDOWS.~TMP, $Windows.~WS и ESD, которые остаются после обновления Windows до новой версии.": "The $WINDOWS.~BT, $WINDOWS.~TMP, $Windows.~WS and ESD folders left after upgrading Windows to a new version.",
  "Журналы установки Windows": "Windows setup logs",
  "Логи обновлений и обслуживания (CBS, DISM, Panther). Нужны только для разбора старых ошибок установки.": "Update and servicing logs (CBS, DISM, Panther). Only useful for investigating old setup errors.",
  "Корзина": "Recycle Bin",
  "Всё, что вы удалили в Корзину, на всех дисках. Вернуть после очистки будет нельзя.": "Everything you deleted to the Recycle Bin on all drives. It can't be restored after cleaning.",
  "Кеш Spotify, Telegram и лаунчеров": "Spotify, Telegram and launcher cache",
  "Кеш музыки Spotify, медиа Telegram, веб-кеш Epic Games и Battle.net. Скачанные треки, чаты и игры не трогаются.": "Spotify music cache, Telegram media, Epic Games and Battle.net web cache. Downloaded tracks, chats and games are untouched.",
  "Освободить сейчас": "Free up now", "Стереть всё и освободить место": "Erase all and free up space",
  "Стереть весь карантин?": "Erase the whole quarantine?", "Место освободится сразу, но вернуть эти файлы будет нельзя.": "Space is freed right away, but these files can't be restored.", "Стереть": "Erase",
  "Карантин пуст": "Quarantine is empty", "Вернуть": "Restore", "Удалить навсегда": "Delete forever", "Удалить навсегда?": "Delete forever?",
  "Эти файлы больше нельзя будет вернуть.": "You won't be able to restore these files.", "Удалить": "Delete", "Удалено": "Deleted", "Сессия не найдена": "Session not found",

  // Защита
  "Эти файлы Proryv Clean не тронет никогда — даже если они лежат в Temp или кеше. Например, Blender пишет туда автосохранения.": "Proryv Clean will never touch these files — even in Temp or a cache. Blender, for example, writes autosaves there.",
  "Защищённые расширения": "Protected extensions", "Например: ma или .spp": "For example: ma or .spp", "Добавить": "Add", "Вернуть по умолчанию": "Reset to defaults",
  "Защищённые папки": "Protected folders", "D:\\Проекты\\Анимации": "D:\\Projects\\Animation", "Убрать": "Remove",
  "Пока нет. Добавьте папки с проектами, которые нельзя трогать ни при каких условиях.": "None yet. Add project folders that must never be touched.",
  "Введите расширение, например: ma": "Enter an extension, e.g. ma", "Укажите полный путь, например D:\\Проекты": "Enter a full path, e.g. D:\\Projects",
  "Blender и 3D": "Blender & 3D", "Видео и монтаж": "Video & editing", "Музыка и звук": "Music & sound", "Рисование и дизайн": "Drawing & design",
  "Игровые движки": "Game engines", "Документы": "Documents", "Свои": "Custom", "Не защищать": "Stop protecting", "Снова защищать": "Protect again",

  // Твики
  "ТВИКИ WINDOWS": "WINDOWS TWEAKS", "ЕСТЬ НЕПРИМЕНЁННЫЕ ИЗМЕНЕНИЯ": "UNAPPLIED CHANGES", "ТВИКОВ ПРИМЕНЕНО": "TWEAKS APPLIED",
  "Рекомендуемые": "Recommended", "Вернуть всё": "Revert all", "Точка восстановления": "Restore point", "Применить": "Apply",
  "безопасно": "safe", "осторожно": "caution", "рекомендуем": "recommended", "ярлык": "shortcut", "файл не найден": "file not found", "состояние не распознано": "state not recognized",
  "ЗАПУСКАЮТСЯ С WINDOWS": "START WITH WINDOWS", "Ваши программы": "Your programs", "Пусто": "Empty",
  "Чем меньше программ стартует с Windows, тем быстрее загрузка. Выключение ничего не удаляет: запись остаётся, вернуть можно тем же переключателем. Так же это делает Диспетчер задач.": "The fewer programs start with Windows, the faster it boots. Turning one off deletes nothing: the entry stays and the same switch brings it back. Task Manager does it the same way.",
  "Здесь только автозагрузка вашей учётной записи. Службы, задачи Планировщика и программы для всех пользователей не показываем и не трогаем.": "Only your account's startup is shown here. Services, Task Scheduler tasks and programs for all users are not shown or touched.",
  "У вашей учётной записи нет программ в автозагрузке.": "Your account has no startup programs.",
  "У записей с пометкой «состояние не распознано» Windows хранит отметку в незнакомом виде. Их мы только показываем — переключить можно в Диспетчере задач.": "For entries marked “state not recognized”, Windows stores the flag in an unfamiliar format. We only show them — you can switch them in Task Manager.",
  "Этой записи в автозагрузке уже нет": "This startup entry is gone", "Windows хранит состояние этой записи в незнакомом виде — не трогаем": "Windows stores this entry's state in an unfamiliar format, so we leave it alone", "Нужны права администратора": "Needs administrator rights",
  "Windows попросит права администратора — один раз на всё.": "Windows will ask for administrator rights once.", "Права администратора не нужны.": "No administrator rights needed.",
  "Готово. Часть изменений заработает после перезапуска проводника или ПК.": "Done. Some changes take effect after restarting Explorer or the PC.",
  "Нужно разрешение администратора — изменения для всей системы не применены": "Administrator permission is required — system-wide changes were not applied",
  "Приватность": "Privacy", "Реклама и ИИ": "Ads & AI", "Удобство и игры": "Convenience & games",
  "Телеметрия Windows": "Windows telemetry", "Две службы меньше в фоне и меньше записи на диск": "Two fewer background services and less disk writing",
  "Минимальный уровень сбора данных и отключение служб DiagTrack и dmwappushservice.": "Minimum data collection; the DiagTrack and dmwappushservice services are disabled.",
  "Рекламный идентификатор": "Advertising ID", "Только приватность, на скорость не влияет": "Privacy only, no effect on speed",
  "Приложения не смогут показывать рекламу по вашему профилю.": "Apps can't show ads based on your profile.",
  "Персональные советы по данным диагностики": "Tailored tips from diagnostic data",
  "Windows не будет подбирать советы и рекламу по собранной диагностике.": "Windows won't pick tips and ads using collected diagnostics.",
  "Журнал действий": "Activity history", "Приватность и чуть меньше фоновой записи": "Privacy and slightly less background writing",
  "Не собирать и не отправлять историю открытых программ и файлов.": "Don't collect or send the history of opened apps and files.",
  "Запросы отзывов": "Feedback requests", "Меньше всплывающих окон": "Fewer pop-ups",
  "Убирает всплывающие «Оцените Windows» и уведомления центра отзывов.": "Removes “Rate Windows” pop-ups and Feedback Hub notifications.",
  "Отчёты об ошибках": "Error reporting", "После сбоев Windows не собирает и не отправляет отчёты в фоне": "After crashes Windows doesn't collect and send reports in the background",
  "Windows перестанет отправлять отчёты о сбоях в Microsoft. Иногда они помогают найти решение проблемы.": "Windows stops sending crash reports to Microsoft. Sometimes they help find a fix.",
  "Реклама в «Пуске» и настройках": "Ads in Start and Settings", "Windows не ставит лишние игры — бережёт место": "Windows doesn't install unwanted games — saves space",
  "Убирает «рекомендуемые» приложения и тихую установку игр вроде Candy Crush.": "Removes “recommended” apps and silent installs of games like Candy Crush.",
  "Советы на экране блокировки": "Lock screen tips", "Только чистота интерфейса": "Just a cleaner interface",
  "Без «интересных фактов» и рекламы поверх обоев блокировки.": "No “fun facts” and ads over the lock screen wallpaper.",
  "Bing в поиске «Пуска»": "Bing in Start search", "Поиск в «Пуске» быстрее и работает без интернета": "Start search is faster and works offline",
  "Поиск ищет только на компьютере и не отправляет запросы в интернет.": "Search looks only on your computer and sends nothing to the internet.",
  "Убирает лишний процесс и кнопку": "Removes an extra process and button", "Отключает встроенного ассистента и убирает его кнопку с панели задач.": "Turns off the built-in assistant and removes its taskbar button.",
  "Recall (снимки экрана ИИ)": "Recall (AI screenshots)", "Экономит место на диске и ресурсы на ПК с Copilot+": "Saves disk space and resources on Copilot+ PCs",
  "Запрещает Windows периодически сохранять снимки экрана для поиска по истории.": "Stops Windows from regularly saving screenshots for history search.",
  "Виджеты и новости": "Widgets and news", "Минус фоновый процесс виджетов, обычно 100–200 МБ памяти": "One less background process, usually 100–200 MB of memory",
  "Убирает панель новостей и погоды, которая висит в фоне.": "Removes the news and weather panel running in the background.",
  "Фоновая запись игр (Game DVR)": "Background game recording (Game DVR)", "Меньше нагрузки на видеокарту и диск в играх": "Less GPU and disk load in games",
  "Xbox Game Bar перестанет писать видео в фоне — меньше нагрузка в играх. Скриншоты Win+Alt+PrtSc пропадут.": "Xbox Game Bar stops recording in the background — less load in games. Win+Alt+PrtSc screenshots stop working.",
  "Показывать расширения файлов": "Show file extensions", "Безопасность: видно подделки вроде «фото.jpg.exe»": "Security: fakes like “photo.jpg.exe” become visible",
  "Видно, где «фото.jpg», а где «фото.jpg.exe».": "Tells “photo.jpg” from “photo.jpg.exe”.",
  "«Завершить задачу» на панели задач": "“End task” on the taskbar", "Удобство": "Convenience",
  "ПКМ по зависшей программе на панели задач — и она закрыта, без диспетчера задач.": "Right-click a frozen app on the taskbar to close it, no Task Manager needed.",
  "Классическое контекстное меню": "Classic context menu",
  "Полное меню по правой кнопке без «Показать дополнительные параметры». Только Windows 11, после перезапуска проводника.": "The full right-click menu without “Show more options”. Windows 11 only, after restarting Explorer.",

  // Место
  "Посмотрите, что и сколько занимает. Лишние большие файлы и дубликаты можно отправить в Корзину — только те, что вы выберете сами.": "See what takes up space. Large files and duplicates you don't need can go to the Recycle Bin — only the ones you pick yourself.",
  "Снять выбор": "Clear selection", "В Корзину": "To Recycle Bin", "Выбрать лишние": "Select extra copies", "Понятно": "Got it",
  "Файлы уйдут в Корзину Windows, оттуда их можно вернуть.": "Files go to the Windows Recycle Bin, you can restore them from there.",
  "Хотя бы одна копия должна остаться": "At least one copy must stay", "Эти файлы не удалены:": "These files were not deleted:",
  "защищён": "protected", "системный": "system", "в облаке": "in the cloud",
  "Файл защищён настройками на вкладке «Защита»": "The file is protected by the settings on the Protection tab", "Защищён настройками на вкладке «Защита»": "Protected by the settings on the Protection tab",
  "Системные файлы и папки программ не удаляем": "System files and program folders are never deleted", "Системный файл": "System file",
  "Файл в облаке: удалился бы и оттуда": "Cloud file: it would be deleted from the cloud too", "Файла уже нет": "The file is gone",
  "Изменился после проверки — просканируйте диск заново": "Changed since the scan — scan the drive again", "Необычное имя файла — удалите его сами": "Unusual file name — delete it yourself",
  "Занят другой программой или нет прав": "In use by another program or no access", "Другой копии уже нет — этот файл оставлен": "The other copy is gone — this file was kept",
  "Список дубликатов устарел — найдите их заново": "The duplicate list is outdated — search again",
  "На этом диске нет Корзины": "This drive has no Recycle Bin", "Не помещается в Корзину: очистите её или увеличьте размер в её свойствах": "Doesn't fit in the Recycle Bin: empty it or make it larger in its properties",
  "Windows удалила файл мимо Корзины": "Windows deleted the file bypassing the Recycle Bin",
  "Выберите диск — проверка обычно занимает от нескольких секунд до пары минут.": "Pick a drive — a scan usually takes from a few seconds to a couple of minutes.",
  "Обзор": "Overview", "Большие файлы": "Large files", "Дубликаты": "Duplicates", "Остановить": "Stop", "Остановлено": "Stopped",
  "Имя": "Name", "Доля": "Share", "Размер": "Size", "Файлов": "Files", "Изменён": "Modified", "По типам": "By type",
  "Показать в Проводнике": "Show in Explorer", "Копировать путь": "Copy path", "Защитить папку от очистки": "Protect folder from cleaning",
  "Путь скопирован": "Path copied", "Папка защищена от очистки": "Folder is protected from cleaning", "нет доступа": "no access", "Пусто": "Empty",
  "Поиск по имени": "Search by name", "Любой размер": "Any size", "от 10 МБ": "10 MB and up", "от 100 МБ": "100 MB and up", "от 1 ГБ": "1 GB and up", "от 1 МБ": "1 MB and up",
  "Любая дата": "Any date", "Не менялись полгода": "Unchanged for 6 months", "Не менялись год": "Unchanged for a year", "Не менялись 3 года": "Unchanged for 3 years",
  "Все типы": "All types", "Ничего не нашлось": "Nothing found", "Найти дубликаты": "Find duplicates",
  "Сравниваем содержимое, а не имена. Системные папки, Program Files и AppData пропускаем — там копии нужны самим программам.": "Contents are compared, not names. System folders, Program Files and AppData are skipped — programs need their copies there.",
  "Видео": "Video", "Данные игр": "Game data", "Проекты и 3D": "Projects & 3D", "Архивы": "Archives", "Образы дисков": "Disk images", "Программы": "Programs",
  "Картинки": "Pictures", "Прочее": "Other",
  "Нет такой папки — просканируйте диск заново": "No such folder — scan the drive again", "Сначала просканируйте диск": "Scan a drive first",
  "Диск не найден": "Drive not found", "Подождите, идёт другая проверка": "Please wait, another scan is running", "нет такого файла": "no such file",

  // Настройки
  "Всё сохраняется само — кнопки «Сохранить» нет.": "Everything is saved automatically — there's no Save button.",
  "Внешний вид": "Appearance", "Тема": "Theme", "Тёмная, чёрная (для OLED-экранов) или светлая.": "Dark, black (for OLED screens) or light.",
  "Тёмная": "Dark", "Чёрная": "Black", "Светлая": "Light", "Акцентный цвет": "Accent color", "Кнопки, прогресс, галочки и переключатели.": "Buttons, progress, checkmarks and switches.",
  "Картинка на фоне": "Background picture", "Своя картинка под интерфейсом. Хранится в настройках — исходный файл можно удалить.": "Your own picture behind the interface. It is stored in settings — you can delete the original file.",
  "Выбрать…": "Choose…", "Затемнение картинки": "Picture dimming", "Чтобы текст хорошо читался.": "Keeps the text readable.",
  "Прозрачность окна": "Window transparency", "Сквозь окно размыто виден рабочий стол. Mica и Acrylic работают только в Windows 11.": "The desktop shows through, blurred. Mica and Acrylic work only on Windows 11.",
  "Анимации": "Animations", "Отключите для слабых ПК.": "Turn off on slow PCs.",
  "Удалять через карантин": "Remove through quarantine", "Файлы можно вернуть, пока не выйдет срок. Если выключить — удаляются сразу.": "Files can be restored until the term runs out. If off, they are deleted right away.",
  "Срок карантина": "Quarantine term", "Через сколько дней файлы из карантина стираются окончательно.": "After how many days quarantined files are erased for good.",
  "3 дня": "3 days", "7 дней": "7 days", "14 дней": "14 days", "30 дней": "30 days",
  "Сканировать при запуске": "Scan on startup", "Сразу показывать, сколько места можно освободить. Без подтверждения ничего не удаляется.": "Show right away how much can be freed. Nothing is deleted without confirmation.",
  "Напоминать об очистке": "Cleaning reminder", "Если давно не чистили, при входе в Windows появится вопрос, открыть ли программу. Само ничего не удаляется, в фоне ничего не висит.": "If you haven't cleaned for a while, a question whether to open the app appears when you sign in to Windows. Nothing is deleted on its own and nothing runs in the background.",
  "Не напоминать": "Don't remind", "Раз в 2 недели": "Every 2 weeks", "Раз в месяц": "Every month", "Раз в 3 месяца": "Every 3 months", "Напоминание работает только в установленной программе": "The reminder works only in the installed app",
  "Язык": "Language", "Как в Windows": "Same as Windows", "Язык и обновления": "Language & updates",
  "Проверять обновления при запуске": "Check for updates on startup", "Программа спросит у GitHub номер последней версии. Больше ничего не отправляется.": "The app asks GitHub for the latest version number. Nothing else is sent.",
  "Спросить": "Ask", "Данные": "Data", "Сбросить настройки": "Reset settings", "Тема, цвет, защита и параметры очистки вернутся к стандартным.": "Theme, color, protection and cleaning options return to defaults.",
  "Сбросить": "Reset", "Сбросить настройки?": "Reset settings?",
  "Тема, цвет, защищённые расширения и папки, параметры очистки вернутся к стандартным.": "Theme, color, protected extensions and folders, and cleaning options return to defaults.",
  "Настройки сброшены": "Settings reset", "Не удалось открыть картинку": "Could not open the picture",

  // Обновления и «О программе»
  "Проверять обновления?": "Check for updates?",
  "При запуске Proryv Clean будет спрашивать у GitHub номер последней версии. Больше ничего не отправляется. Ставится обновление только по вашему нажатию.": "On startup Proryv Clean will ask GitHub for the latest version number. Nothing else is sent. Updates are installed only when you click.",
  "Проверять": "Check", "Обновления": "Updates", "Новые версии ставятся прямо из программы.": "New versions are installed right from the app.", "Проверить": "Check",
  "Проверяем…": "Checking…", "Скачиваем…": "Downloading…", "Установлена последняя версия": "You have the latest version", "Не удалось связаться с GitHub": "Could not reach GitHub",
  "Не удалось скачать обновление": "Could not download the update", "Файл обновления повреждён — установка отменена": "The update file is damaged — installation cancelled",
  "Не удалось проверить подлинность обновления": "Could not verify the update", "В новом релизе нет установщика": "The new release has no installer",
  "GitHub ответил непонятно, попробуйте позже": "Unexpected reply from GitHub, try again later", "Обновить": "Update", "Позже": "Later",
  "Безопасная очистка Windows для геймеров, художников и разработчиков. Написано на Rust.": "Safe Windows cleaning for gamers, artists and developers. Written in Rust.",
  "Discord-сервер": "Discord server", "Новости, помощь и другие утилиты Proryv.": "News, help and other Proryv tools.", "Открыть": "Open",
  "Лицензия": "License", "Движок": "Engine", "Принципы": "Principles", "Бесплатно. Навсегда": "Free. Forever",
  "Как и все утилиты Proryv — без подписок, платных версий и «премиума».": "Like all Proryv tools — no subscriptions, paid versions or “premium”.",
  "Только известные папки": "Known folders only", "Чистим кеши и логи по списку, а не «ищем мусор» по всему диску.": "We clean a fixed list of caches and logs instead of hunting for “junk” across the drive.",
  "Ваши проекты в безопасности": "Your projects are safe", ".blend, .psd, .fbx, .rbxl и десятки других форматов защищены всегда.": ".blend, .psd, .fbx, .rbxl and dozens of other formats are always protected.",
  "Без «чистки реестра»": "No “registry cleaning”", "Она не ускоряет Windows, а только ломает программы. Твики меняют только конкретные настройки и откатываются одним кликом.": "It doesn't speed up Windows, it only breaks programs. Tweaks change specific settings and revert in one click.",
  "Без рекламы и телеметрии": "No ads or telemetry", "Открытый код, никаких фоновых процессов и сбора данных.": "Open source, no background processes or data collection.",
};

function resolveLang(v) {
  if (v === "ru" || v === "en") return v;
  return /^(ru|be|uk|kk)/i.test(navigator.language || "ru") ? "ru" : "en";
}
// Язык известен сразу, ещё до чтения настроек; при смене окно перезагружается.
let savedLang = "system";
try { savedLang = localStorage.getItem("lang") || "system"; } catch {}
const LANG = resolveLang(savedLang);
const LOC = LANG === "en" ? "en-US" : "ru-RU";
document.documentElement.lang = LANG;

const L = (ru, en) => (LANG === "en" ? en : ru);
function t(s) {
  if (LANG !== "en") return s;
  return EN[s.trim().replace(/\s+/g, " ")] ?? s;
}

function trNode(n) {
  if (n.nodeType === 3) {
    const p = n.parentElement;
    if (!p || !/[а-яё]/i.test(n.nodeValue) || p.closest("script, style, [data-raw]")) return;
    const v = t(n.nodeValue);
    if (v !== n.nodeValue) n.nodeValue = v;
    return;
  }
  if (n.nodeType !== 1 || n.closest("[data-raw]")) return;
  for (const a of ["placeholder", "title"]) {
    const v = n.getAttribute(a);
    if (v && t(v) !== v) n.setAttribute(a, t(v));
  }
  n.childNodes.forEach(trNode);
}
if (LANG === "en") {
  trNode(document.body);
  new MutationObserver((list) => list.forEach((m) => (m.type === "characterData" ? trNode(m.target) : m.addedNodes.forEach(trNode))))
    .observe(document.body, { subtree: true, childList: true, characterData: true });
}
