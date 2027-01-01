<p align="center"><img src="assets/logo.png" width="96" alt=""></p>

<h1 align="center">QuickBar <a href="https://github.com/megatocha"><picture><source media="(prefers-color-scheme: dark)" srcset=".github/leafen/title-dark.svg"><img align="right" src=".github/leafen/title-light.svg" width="20%" alt="leafen.eu" title="leafen.eu"></picture></a><picture><img align="left" src=".github/leafen/gap.svg" width="20%" alt=""></picture></h1>

<p align="center">Быстрые настройки для Windows 11 вместо системных: звук, яркость, плеер, Bluetooth, языки клавиатуры.</p>

<p align="center">
  <a href="https://github.com/megatocha/QuickBar/releases/latest"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/github/v/release/megatocha/QuickBar?label=%D0%B2%D0%B5%D1%80%D1%81%D0%B8%D1%8F&style=for-the-badge&color=1b6fa8&labelColor=262b33&logo=github&logoColor=white"><img src="https://img.shields.io/github/v/release/megatocha/QuickBar?label=%D0%B2%D0%B5%D1%80%D1%81%D0%B8%D1%8F&style=for-the-badge&color=1b6fa8&labelColor=e6e9ed&logo=github&logoColor=1f2328" height="28" alt="Последняя версия"></picture></a>
  <a href="LICENSE"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/%D0%BB%D0%B8%D1%86%D0%B5%D0%BD%D0%B7%D0%B8%D1%8F-MIT-1b6fa8?style=for-the-badge&color=1b6fa8&labelColor=262b33&logo=opensourceinitiative&logoColor=white"><img src="https://img.shields.io/badge/%D0%BB%D0%B8%D1%86%D0%B5%D0%BD%D0%B7%D0%B8%D1%8F-MIT-1b6fa8?style=for-the-badge&color=1b6fa8&labelColor=e6e9ed&logo=opensourceinitiative&logoColor=1f2328" height="28" alt="Лицензия MIT"></picture></a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://skillicons.dev/icons?i=rust%2Cwindows%2Cpowershell&theme=dark">
    <img src="https://skillicons.dev/icons?i=rust,windows,powershell&theme=light" height="40" alt="Сделано на Rust, Windows API и PowerShell">
  </picture>
</p>

<p align="center"><a href="README.md">English</a> · <b>Русский</b></p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/ru/hero-dark.png">
    <img src="docs/images/ru/hero-light.png" width="360" alt="Окно QuickBar: плеер, интернет и Bluetooth, круглые кнопки, ползунки яркости и громкости">
  </picture>
</p>

<h3 align="center"><a href="https://github.com/megatocha/QuickBar/releases/latest/download/QuickBar.exe">Скачать QuickBar.exe</a></h3>

<table align="center">
  <tr>
    <td align="center" width="25%"><h3>0,9 МБ</h3>один файл,<br>без установки</td>
    <td align="center" width="25%"><h3>9 МБ</h3>памяти<br>в фоне</td>
    <td align="center" width="25%"><h3>0,1%</h3>одного ядра<br>в фоне</td>
    <td align="center" width="25%"><h3>0</h3>аккаунтов, рекламы<br>и телеметрии</td>
  </tr>
</table>

<sub>Измерено на Windows 11 24H2 с одним монитором: собственная память процесса и 0,05 с процессорного времени за 50 с. Почему программа маленькая, написано [ниже](#почему-она-маленькая).</sub>

## Что умеет

Открывается по Win+A и по значкам сети и звука у часов. Сама панель задач остаётся прежней, только вместо значка сети стоит солнце с яркостью.

- **Плеер.** Лежит на размытой обложке: трек, исполнитель, альбом, перемотка, случайный порядок и повтор. У фильмов и длинных записей вместо них переходы на 10 и 30 секунд. Нажатие открывает страницу с большой обложкой, скоростью, громкостью программы и другими плеерами, их можно запустить и остановить прямо оттуда. Видны только те кнопки, которые программа поддерживает.
- **Интернет и Bluetooth.** Круг включает и выключает, остальная плитка открывает список. У Bluetooth виден заряд наушников, нажатие в списке подключает и отключает их.
- **Круглые кнопки.** На выбор двенадцать: не беспокоить, ночной свет, микрофон, снимок, тёмная тема, не засыпать, проекция, без экрана, расписание яркости, экономия энергии, режим «в самолёте», хот-спот. Порядок меняется перетаскиванием, подписи можно скрыть.
- **Звук.** Имя устройства внизу открывает страницу, где устройства вывода и ввода и громкость каждой программы. Нажатие на устройство раскрывает список, чтобы выбрать другое. Популярные наушники нарисованы такими, какие они есть, от Galaxy Buds до WH-1000XM5.
- **Батарея.** На ноутбуке внизу виден заряд, а значок показывает питание от сети и экономию энергии. Нажатие открывает параметры питания Windows.
- **Яркость.** У каждого монитора свой ползунок. Несколько мониторов можно двигать вместе, разница между ними сохраняется.
- **Расписание.** Кривая на сутки, её точки двигаются мышью. Яркость, выставленная вручную, держится до следующей точки. После сна каждому монитору возвращается его яркость.
- Русский, украинский и английский, светлая, тёмная и контрастная темы, управление с клавиатуры.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/ru/windows-dark.png">
    <img src="docs/images/ru/windows-light.png" alt="Страница плеера, страница звука и расписание яркости">
  </picture>
</p>

### Колесо и каждый процент

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/ru/wheel-dark.png">
    <img src="docs/images/ru/wheel-light.png" alt="Ползунки яркости и громкости, которые показывает колесо, и ползунок с раскрытой шкалой">
  </picture>
</p>

- Колесо над солнцем меняет яркость, над динамиком громкость, и на секунду показывает только ползунок.
- Правая кнопка открывает настройки яркости или страницу звука, средняя над динамиком выключает звук.
- Зажми ползунок и задержи мышь: откроется шкала с делением на каждый процент. Колесо над ползунком двигает его на 1%.
- Ниже 50% лучи у солнца короткие. Когда интернет пропадает, возвращается значок Windows. На нулевой громкости у динамика появляется крестик: сама Windows рисует там бледные волны.

### Языки клавиатуры

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/ru/languages-dark.png">
    <img src="docs/images/ru/languages-light.png" width="728" alt="Маленькая полоска при быстром нажатии и большая с названиями, выбран немецкий">
  </picture>
</p>

Win+Пробел и Alt+Shift открывают полоску вместо списка Windows. Каждый язык всегда стоит на своём месте.

- Каждое нажатие выбирает следующий язык, с Shift предыдущий. При быстром нажатии видна только маленькая капсула с буквами.
- Если удерживать клавиши, она вырастает в кнопки с названиями. Нажми ещё раз, цифру языка по порядку, стрелку или щёлкни по языку. Esc отменяет. Язык меняется, только когда клавиши отпущены.
- Менять язык может и Caps Lock, это включается в настройках. Заглавные буквы тогда включает Shift+Caps Lock.
- Нажатие на буквы языка у часов открывает ту же полоску, правая кнопка открывает её настройки.

Win+A, солнце, значки и каждую из клавиш для языков можно по отдельности вернуть Windows в настройках. Там же плеер, ползунок микрофона, кнопки − и + у ползунков, их цвет и шаг колеса.

## Какие мониторы подходят

| Экран | Как управляется | Что может помешать |
| --- | --- | --- |
| Внешний монитор | DDC/CI, команды по видеокабелю | DDC/CI бывает выключен в меню самого монитора |
| Встроенный экран ноутбука | Через Windows | Ещё не проверено |

В монитор записывается только яркость, остальные его настройки программа не трогает.

## Ещё не проверено

Программа молодая. Проверены чтение состояния системы, колесо над значками, смена языка, картинки и модульные тесты. Win+A, нажатия на значки и заряд работают на ноутбуке с Wi-Fi. Остальное в живом окне не проверено: подключение наушников, ночной свет, «Не беспокоить», режим «в самолёте» и хот-спот. Не было также второго монитора, HDR и панели задач у другого края экрана. Если что-то не так, [напиши об этом](https://github.com/megatocha/QuickBar/issues/new).

## Установка

1. Скачай [QuickBar.exe](https://github.com/megatocha/QuickBar/releases/latest/download/QuickBar.exe) и положи в любую папку.
2. Запусти. У часов появится солнце, а Win+A откроет QuickBar.
3. Чтобы программа запускалась сама, включи в настройках, в разделе «Система», «Запускать вместе с Windows».

Нужна Windows 11 на 64-битном процессоре x86.

Новые версии ставятся сами: QuickBar каждые четыре часа ищет их на GitHub и перезапускается, когда его окно закрыто и ничего не открыто на весь экран. Это можно выключить в настройках, в разделе «Система». Нажатие на номер версии вверху настроек сразу ищет новую, ставит её и перезапускает программу. Версия 0.1.0 так ещё не умеет: закрой её и замени exe файлом со [страницы выпусков](https://github.com/megatocha/QuickBar/releases).

Чтобы удалить программу, выключи запуск вместе с Windows, нажми в настройках «Закрыть QuickBar» и удали exe и папку `%APPDATA%\QuickBar`.

### Безопасно ли это

У exe нет цифровой подписи, поэтому Windows может показать «Система Windows защитила ваш компьютер»: нажми «Подробнее» и «Выполнить в любом случае».

- В описании каждого выпуска есть SHA-256. Сравни его с `Get-FileHash QuickBar.exe`
- Весь код лежит здесь, `./build.ps1` собирает из него программу.
- Каждый выпуск после 0.4.0 собирает GitHub из кода в этом репозитории, а не мой компьютер. [Журнал каждой сборки](https://github.com/megatocha/QuickBar/actions/workflows/release.yml) открыт.
- Можно собрать точно такой же файл самому, байт в байт: возьми код выпуска, запусти `./build.ps1` и сравни SHA-256. Версия Rust должна быть та, что указана в описании выпуска. Версия 0.4.0 собрана на моём компьютере, и [у GitHub получился такой же файл](https://github.com/megatocha/QuickBar/actions/runs/53019338054).
- GitHub подписывает, откуда взялись выпуски после 0.4.0. Проверка через [GitHub CLI](https://cli.github.com): `gh attestation verify QuickBar.exe --repo megatocha/QuickBar`
- Некоторые антивирусы могут по ошибке назвать программу трояном: exe маленький, новый и без подписи. У Microsoft такие догадки машинного обучения кончаются на `!ml`, например `Wacatac.B!ml`. Начиная с версии 0.4.0 каждый выпуск проверяется на VirusTotal, результат есть в журнале [выпуска](https://github.com/megatocha/QuickBar/actions/workflows/release.yml), а для 0.4.0 в [отдельной проверке](https://github.com/megatocha/QuickBar/actions/workflows/virustotal.yml). Если Defender удалил файл, причина, скорее всего, в этом.
- Чтобы поймать Win+A и клавиши для языков, программа получает от Windows каждое нажатие, ищет только эти сочетания и ничего не хранит: [src/keys.rs](src/keys.rs). Если выключить их все в настройках, нажатия она не получает.
- Программа не просит прав администратора. В сеть она выходит только за обновлениями: спрашивает у GitHub последний выпуск и сверяет SHA-256 скачанного. Если выключить «Обновлять автоматически», запросов не будет, пока не нажать на номер версии в настройках.

## Чего нет

- Выбор сети Wi-Fi, VPN и сопряжение нового устройства открывают окна Windows.
- Win+A, Win+Пробел и Alt+Shift не доходят до QuickBar, пока впереди окно программы, запущенной от имени администратора: Windows не пропускает клавиши. Тогда на них отвечает сама Windows. То же сделано намеренно, пока что-то открыто на весь экран.
- Устройств Bluetooth Low Energy, в том числе большинства мышей, в списке нет.

У «Не беспокоить», ночного света и выбора устройства вывода в Windows нет открытого интерфейса. Они сделаны так же, как в других открытых программах, и обновление Windows может их сломать.

## Почему она маленькая

- Без Electron, браузера и .NET. Это Rust и Windows API.
- Программа рисует себя сама через [barkit](https://github.com/megatocha/barkit), общую библиотеку с [BudsBar](https://github.com/megatocha/BudsBar).
- Она спит, пока ничего не происходит. За изменениями в Windows следит, только пока открыто окно, и перерисовывает только то, что изменилось.

## Сборка

Нужен [rustup](https://rustup.rs) и больше ничего: ни Visual Studio, ни Windows SDK. Скрипт поставит инструменты, прогонит тесты и положит программу в `dist`.

    ./build.ps1

Где что лежит и по каким правилам написан код, рассказано в [AGENTS.md](AGENTS.md) (на английском).

## Лицензия <a href="https://github.com/megatocha"><picture><source media="(prefers-color-scheme: dark)" srcset=".github/leafen/line-dark.svg"><img align="right" src=".github/leafen/line-light.svg" height="38" alt="leafen.eu" title="leafen.eu"></picture></a>

[MIT](LICENSE). Коды, под которыми мониторы хранят яркость, взяты из [Twinkle Tray](https://github.com/xanderfrangos/twinkle-tray), автор Xander Frangos, лицензия MIT. Других связей с этой программой нет.
