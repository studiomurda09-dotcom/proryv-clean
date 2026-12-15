# Proryv Clean

Безопасная очистка Windows для геймеров, художников и разработчиков. Часть линейки бесплатных утилит **Proryv**.

**Бесплатно навсегда** — без рекламы, телеметрии, подписок и «премиума». Открытый код.

## Скачать

Последняя версия — на странице [Releases](../../releases/latest): файл `ProryvClean-Setup-x.y.z.exe`.
Установка для текущего пользователя, права администратора не нужны.

> **Windows пишет «Интеллектуальное управление приложениями заблокировало приложение»?**
> Это значит только то, что у файла пока нет цифровой подписи — мы её оформляем (бесплатная подпись для open-source через SignPath Foundation). Программа не вирус: весь исходный код открыт в этом репозитории, а установщик собирается автоматически на GitHub Actions.

## Что чистит

| Группа | Что именно |
|---|---|
| Система | Папки Temp (файлы младше суток не трогаем), краш-дампы, отчёты об ошибках Windows |
| Игры и драйверы | Остатки установщиков NVIDIA/AMD, кеш шейдеров, логи и веб-кеш Steam, логи Roblox |
| Браузеры и мессенджеры | Кеш Chrome, Edge, Яндекс, Brave, Opera, Firefox, Discord — пароли, история и вкладки остаются |
| Разработка | Кеши npm, pip, Yarn, Gradle, Cargo |

## Место

Вкладка «Место» показывает, что и сколько занимает: дерево папок, карта диска, большие файлы, разбивка по типам и дубликаты (сравнивается содержимое).
Здесь **ничего не удаляется** — только просмотр. Жёсткие ссылки считаются один раз, размер — реально занятый на диске, файлы из облака не скачиваются.

## Твики Windows

Отдельная вкладка: каждый твик — переключатель, всё возвращается обратно одним кликом.

| Группа | Что именно |
|---|---|
| Приватность | Телеметрия (службы DiagTrack и dmwappushservice), рекламный ID, журнал действий, запросы отзывов, отчёты об ошибках |
| Реклама и ИИ | Реклама в «Пуске» и на экране блокировки, Bing в поиске, Copilot, Recall, виджеты |
| Удобство и игры | Game DVR, расширения файлов, «Завершить задачу» на панели задач, классическое контекстное меню |

Системные твики просят права администратора один раз на всё применение, перед ними можно создать точку восстановления.

## Автозагрузка

Вкладка «Автозагрузка» показывает программы, которые запускаются вместе с Windows у вашей учётной записи, и выключает их переключателем. Ничего не удаляется: Proryv Clean ставит ту же отметку «выключено», что и Диспетчер задач, вернуть можно в один клик. Службы, задачи Планировщика и автозагрузку для всех пользователей программа не трогает.

## Почему ему можно доверять

- **Только известные папки.** Никакого «поиска мусора» по всему диску.
- **Ваши проекты защищены.** `.blend` (и `.blend1…`), `.fbx`, `.psd`, `.rbxl`, `.rbxm`, `.mp4`, `.mp3`, проекты After Effects, Premiere, DaVinci, FL Studio и десятки других форматов не удаляются никогда — даже из Temp, куда Blender пишет автосохранения. Список можно дополнить своими расширениями и папками.
- **Карантин.** Удалённое сначала переносится в карантин, и всё можно вернуть в один клик (срок настраивается: 3–30 дней). Даже если программа закроется посреди очистки.
- **Без «чистки реестра».** Она не ускоряет Windows, а только ломает программы. Твики меняют только конкретные документированные настройки и откатываются.
- **По ссылкам не ходим.** Символические ссылки и junction-папки пропускаются.

## Внешний вид

Как в Proryv: тёмная, чёрная и светлая тема, акцентный цвет, своя картинка на фоне, прозрачность окна Mica / Acrylic (Windows 11).

## Сборка

Нужны [Rust](https://rustup.rs), [Node.js](https://nodejs.org) и Visual Studio Build Tools (C++).

```powershell
npm install
.\build.ps1
```

Готовый установщик появится в `dist\`. Программа — `src-tauri` + `ui`, установщик — `installer`.

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

- **Committers and reviewers:** [studiomurda09-dotcom](https://github.com/studiomurda09-dotcom)
- **Approvers:** [studiomurda09-dotcom](https://github.com/studiomurda09-dotcom)
- Releases are built only by GitHub Actions from this repository ([release.yml](.github/workflows/release.yml)); every signing request is approved manually.

**Privacy policy:** this program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it. It has no telemetry and works fully offline. Update checks are off until the user allows them; then the app requests the latest release number from GitHub, and downloads an update only when the user clicks “Update”.

## Сообщество

Новости, помощь и другие утилиты Proryv — в [Discord](https://discord.gg/SzRm7GNyU9).

## Лицензия

[GPL-3.0](LICENSE)
