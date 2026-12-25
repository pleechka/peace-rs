# peace-rs

Переписываю [Peace](https://sourceforge.net/projects/peace-equalizer-apo-extension/), оболочку Питера Вербека (Peter Verbeek) для [Equalizer APO](https://sourceforge.net/projects/equalizerapo/), с AutoIt на Rust. Цель: плавный индикатор уровня и интерфейс, который не ждёт записи настроек.

*An unofficial Rust port of Peace, Peter Verbeek's user interface for Equalizer APO. Early work in progress.*

> Проект в начале пути: главное окно работает, но большей части возможностей Peace ещё нет.

## Что готово

- **Ядро (`crates/peace-core`)**: чтение и запись файлов `.peace`, все 18 типов фильтров, эффекты, объёмный звук, upmix, mid/side, запись команд для Equalizer APO, расчёт кривой АЧХ.
- **Окно (`crates/peace-app`)**: индикатор по каналам, громкость Windows, предусиление, включение и отключение звука, до 31 полосы, кривая АЧХ, выбор и сохранение пресетов.

## Чего ещё нет

Панелей эффектов (сами эффекты из пресетов применяются), выбора устройства, правки каналов, трея, горячих клавиш, автоматизации, MIDI, AutoEQ, импорта и экспорта, тестового генератора, тем и файлов перевода.

## Запуск

```
cargo run --release -p peace-app
```

Сначала закройте Peace: обе программы пишут одни и те же файлы, и пока он открыт, peace-rs ничего не меняет. Чтобы попробовать на копии настроек, добавьте `-- --config-dir <папка>`.

## Проверка

```
cargo test --workspace
python tools/oracle.py 2000
```

`tools/oracle.py` переводит функции из исходника Peace в Python и сравнивает их вывод с ядром на случайных пресетах. Для этого положите `Peace17012.au3` из раздела Files на SourceForge в `reference/au3/`.

## Отличия от Peace 1.7.0.12

- Peace сохраняет качество фильтра Mid, но при загрузке читает вместо него значение Side. Здесь читается правильное значение.

## Лицензия

GPLv2, как у оригинала. Автор Peace: P.E. Verbeek. Это производная работа, автор оригинала к ней отношения не имеет. Пресеты в `crates/peace-core/tests/fixtures` взяты из Peace.
