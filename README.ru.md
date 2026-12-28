[English](README.md)

# omni-pipes

![omni-pipes](docs/images/banner.svg)

Трубы ползут по терминалу и поворачивают как попало, как в старом
скринсейвере Windows. Переписал
[pipes.sh](https://github.com/pipeseroni/pipes.sh) на Rust, флаги те
же и все десять стилей труб те же, символ в символ.

Оригинал - это bash-скрипт на 11 КиБ, и для запуска ему нужен bash.
Здесь бинарник на 21 КиБ, а с UPX на 14 КиБ. CPU уходит 0.52% при
60 FPS, оригинал при этом ест 12.20% и все равно дотягивает только
до 54.

## Использование

```bash
omni-pipes            # по умолчанию, выход по q
omni-pipes -p 5       # пять труб
omni-pipes -t 2       # стиль труб 2
omni-pipes -f 30      # 30 кадров в секунду
omni-pipes -h         # все флаги
```

Клавиши на ходу: `q` выходит, `B` переключает жирный шрифт, `C`
переключает цвет.

## Установка

Скрипт установки спросит способ, папку и нужен ли алиас `pipes`:

```sh
curl -fsSL https://raw.githubusercontent.com/Zukioralian/omni-pipes/main/install.sh | sh
```

На Windows:

```powershell
irm https://raw.githubusercontent.com/Zukioralian/omni-pipes/main/install.ps1 | iex
```

Через Cargo:

```sh
cargo install omni-pipes
```

Homebrew:

```sh
brew install Zukioralian/tap/omni-pipes
```

mise:

```sh
mise use -g github:Zukioralian/omni-pipes
```

Готовые архивы лежат на [странице релизов](https://github.com/Zukioralian/omni-pipes/releases).

Из исходников:

```sh
git clone https://github.com/Zukioralian/omni-pipes
cd omni-pipes
cargo build --release
```

