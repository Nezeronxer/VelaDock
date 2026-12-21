# Как установить VelaDock

Откройте [выпуски VelaDock на GitHub](https://github.com/Nezeronxer/VelaDock/releases) и раскройте Assets у нужной версии.

| Версия Windows | Установка в профиль пользователя | Запуск без установки |
| --- | --- | --- |
| Windows 10 или 11 x64 | VelaDock-x64.msi | VelaDock-x64.exe |
| Windows 10 x86 | VelaDock-x86.msi | VelaDock-x86.exe |

Скачайте один подходящий файл и `SHA256SUMS`. В PowerShell из каталога загрузок проверьте SHA-256. Укажите имя своего файла.

```powershell
Get-FileHash -Algorithm SHA256 .\VelaDock-x64.msi
Get-Content .\SHA256SUMS
```

Сверьте хеш со строкой выбранного файла. При несовпадении остановитесь. Сборки без цифровой подписи, Windows может показать предупреждение.

Перед заменой версии завершите VelaDock через меню панели. Для переносимого EXE выберите постоянное место до включения автозапуска. Установщик создаёт ярлык в меню «Пуск». Настройки обоих вариантов хранятся в `%LOCALAPPDATA%\VelaDock`.
