# Выпуск

Собирает и выкладывает GitHub, `.github/workflows/release.yml`. Свой `./build.ps1` нужен только для проверки у себя.

1. Поставь версию в `Cargo.toml`, выполни `cargo check`, чтобы она попала в `Cargo.lock`. В `CHANGELOG.md` напиши под заголовком `## 0.5.0`, что изменилось: это станет описанием выпуска. Пересними картинки, закоммить и запушь.
2. Репетиция: `gh workflow run release.yml`. Она собирает exe и ничего не публикует.
3. Скачай его: `gh run download <номер запуска> -n QuickBar -D <папка>`. Проверь в Defender: `MpCmdRun.exe -Scan -ScanType 3 -File <файл> -DisableRemediation`. Закрой свой QuickBar и дай этому поработать две минуты: программа обновляется сама, поэтому плохой файл уйдёт всем.
4. Поставь тег на тот же коммит: `git tag v0.5.0`, `git push origin v0.5.0`. GitHub соберёт exe, подпишет, откуда он взялся, выложит выпуск и отправит файл на VirusTotal.
5. Сверь SHA-256 в описании выпуска с репетицией: сборка воспроизводимая, он должен совпасть. Если он другой, проверь выложенный файл так же, как в шаге 3.
6. Проверь подпись: `gh attestation verify QuickBar.exe --repo megatocha/QuickBar`. Прочитай, что ответил VirusTotal.

## VirusTotal

Каждый выпуск сам отправляется на VirusTotal: Actions, Release, последняя работа. Проверить последний выпуск ещё раз: `gh workflow run virustotal.yml`.

Зелёный запуск не значит, что файл чистый. Прочитай в журнале строку «N / 70» и имена под ней: кто ругается и на что. Красный запуск значит, что VirusTotal не ответил или не подошёл ключ.

Ключ лежит в секрете `VT_API_KEY`, берётся на <https://www.virustotal.com/gui/my-apikey>. Поставить новый: `gh secret set VT_API_KEY`.

## Жалоба в Microsoft

Подавай её после каждого выпуска, на который ругается Microsoft: каждая сборка проверяется заново. Агент делает всё сам, от человека нужны вход в аккаунт и капча.

1. Открой <https://www.microsoft.com/en-us/wdsi/submissionhistory> и посмотри, что ответили на прошлые жалобы. Они хранятся 30 дней.
2. Скачай `QuickBar.exe` из выпуска и сверь SHA-256 с описанием. Проверь этот файл своим Defender: `MpCmdRun.exe -Scan -ScanType 3 -File <файл> -DisableRemediation`.
3. Открой <https://www.microsoft.com/en-us/wdsi/filesubmission?persona=SoftwareDeveloper> и заполни:
   - продукт: Microsoft Defender Antivirus (Windows 11);
   - Company Name: `megatocha`, номера обращения нет;
   - файл из выпуска, Incorrectly detected as malware/malicious;
   - Detection name: имя с VirusTotal, Definition version: `(Get-MpComputerStatus).AntivirusSignatureVersion`;
   - Additional information, по-английски: версия и что нашёл VirusTotal, номера прошлых жалоб и ответы на них, что это за программа и ссылка на код, SHA-256, что программа обновляет сама себя и не подписана, что показал свой Defender. Напиши и то, что файл собирает GitHub и как это проверить; 0.4.0 и старше собраны на своём компьютере. Пиши только то, что проверил.
4. Нажми Continue, сверь данные. Капчу вводит человек, потом Submit.
5. Когда ответят, запусти проверку VirusTotal ещё раз.
