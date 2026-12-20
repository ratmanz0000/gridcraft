# GridCraft Extreme

Экспериментальный форк [GridCraft](https://github.com/storytold/gridcraft) для Windows x64. Здесь мы ускоряем работу с большими книгами и добавляем функции для повседневной работы с таблицами. Это независимый проект на основе GridCraft от команды ArtCraft и сообщества.

[Скачать выпуски](https://github.com/ratmanz0000/gridcraft/releases) · [Исходный код форка](https://github.com/ratmanz0000/gridcraft/tree/codex/extreme) · [Документация GridCraft](https://github.com/storytold/gridcraft/tree/main/docs)

## Запуск

Скачайте GridCraft-Extreme.exe из раздела Releases и запустите его. Отдельный установщик не требуется. Программа использует системные шрифты, драйверы и пользовательские настройки. Обновления форка устанавливаются вручную. Первые выпуски экспериментальные, поэтому работайте с копиями важных документов и сверяйте результаты формул перед сохранением.

## Что изменено

- Большие книги XLSX и XLSM, открытые с диска, разбираются в фоновом потоке. Если доступны сохранённые значения, подходящие книги показывают их до окончания пересчёта. В это время данные могут быть устаревшими.
- Общие индексы ВПР, повторное чтение диапазонов из кэша и параллельный расчёт независимых арифметических выражений. Русский ввод ВПР.
- Фильтры с поиском по маске, добавлением к выбору, группировкой дат и количеством совпадений. Список рисует видимые строки.
- Настраиваемые поля печати с перетаскиванием границ. В предпросмотре видны заливки, сетка и границы.
- Разделение текста по фиксированным позициям или разделителям с предпросмотром. Исправления выбора и отображения шрифтов.

Скорость зависит от структуры книги, формул, доступной памяти и числа ядер. Название Extreme обозначает направление разработки. Сравнительных замеров этого выпуска на пользовательских книгах пока нет.

## Сборка Windows x64

Для сборки нужны Rust MSVC, Visual Studio Build Tools с C++ и Windows SDK. В PowerShell из корня репозитория выполните

```powershell
$env:CARGO_PROFILE_RELEASE_LTO = "false"
cargo build --locked --release -j 2 -p gridcraft --bin gridcraft
Copy-Item target/release/gridcraft.exe target/release/GridCraft-Extreme.exe
```

## Происхождение и лицензия

База первой версии — [storytold/gridcraft 894b418b](https://github.com/storytold/gridcraft/commit/894b418bf24f4366c83e35a964567c876cfe6df1). Авторы исходного проекта не выпускают и не поддерживают эту сборку. Заимствованные идеи и адаптации перечислены в [EXTREME.md](EXTREME.md).

Copyright (c) 2026 ArtCraft Team and the GridCraft contributors. [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE). See [NOTICE](NOTICE) and [ATTRIBUTION.md](ATTRIBUTION.md). Third-party assets retain their own licenses. Upstream brand images are excluded.
