# После выпуска

## VirusTotal

Каждый выпуск сам отправляется на VirusTotal: Actions, VirusTotal. Проверить последний выпуск ещё раз: `gh workflow run virustotal.yml`.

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
   - Additional information, по-английски: версия и что нашёл VirusTotal, номера прошлых жалоб и ответы на них, что это за программа и ссылка на код, SHA-256, что программа обновляет сама себя и не подписана, что показал свой Defender. QuickBar собирается на своём компьютере, а не на GitHub, об этом тоже напиши. Пиши только то, что проверил.
4. Нажми Continue, сверь данные. Капчу вводит человек, потом Submit.
5. Когда ответят, запусти проверку VirusTotal ещё раз.
