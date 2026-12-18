# Комплект сдачи Pixel OS 0.1

1. Исходный код и Cargo.lock — этот репозиторий.
2. Загружаемый диск — `build/pixel-os.img`.
3. Отдельные исполняемые приложения — `build/SNAKE.ELF`, `build/PONG.ELF`.
4. EFI-загрузчик/ядро — `build/BOOTX64.EFI`.
5. Архитектурная документация — `docs/ARCHITECTURE.md`.
6. Проверки — `docs/VERIFICATION.md`, `evidence/checks.log`, `evidence/smoke.json`.
7. Видеодемонстрация — `evidence/demo.mp4`.
8. Подготовка к защите — `docs/DEFENSE.md`.
9. Ограничения — `docs/LIMITATIONS.md`.

Для запуска выполните `python3 scripts/run.py` из корня проекта. Для сборки выполните `python3 scripts/build.py`. Архив включает исходный образ, а скрипт запуска создаёт отдельную рабочую копию для сохранения настроек.

Перед передачей преподавателю укажите ФИО, группу и требуемые учебным заведением реквизиты в отдельном титульном листе. Исходники и готовая сборка доступны в [репозитории Pixel OS](https://github.com/ivan-k-06/pixel-os).
