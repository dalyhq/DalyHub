# DalyHub

<p align="center">
  <a href="README.md">English</a> · Русский · <a href="README.uk.md">Українська</a>
</p>

Один аккаунт и одна главная для [DalyCinema](https://github.com/dalyhq/DalyCinema) и [DalyWave](https://github.com/dalyhq/dalywave) на своём сервере:
вход, друзья, что досмотреть и дослушать, поиск по всему сразу и общее управление.

<p align="center">
  <img src="docs/images/home-ru.webp" alt="Гостиная" width="100%">
</p>

<p align="center">
  <img src="docs/images/search-ru.webp" alt="Поиск с саундтреком" width="49%">
  <img src="docs/images/services-ru.webp" alt="Сервисы" width="49%">
  <img src="docs/images/people-ru.webp" alt="Люди и доступ" width="49%">
</p>

<p align="center">
  <img src="docs/images/phone-ru.webp" alt="Гостиная на телефоне" width="32%">
  <img src="docs/images/friends-ru.webp" alt="Друзья на телефоне" width="32%">
</p>

<p align="center"><sub>Люди, фильмы и музыка на снимках вымышлены. Фотографии — <a href="https://picsum.photos">Lorem Picsum</a>, лицензия Unsplash.</sub></p>

## Установка

Выпусков пока нет, поэтому образ собирается у вас. Нужен компьютер с Docker, x86-64 или ARM64:

```sh
git clone https://github.com/dalyhq/DalyHub.git
cd DalyHub
cp .env.example .env && chmod 600 .env
```

Заполните в `.env` первые четыре настройки: адрес, ключ, пароль базы и код установки. У каждой написано, чем её сгенерировать. Затем запустите:

```sh
docker compose -f docker-compose.yml -f infra/build.yml up -d --build
```

Откройте по этому адресу `/setup` и введите код установки. Дальше три шага: ваш аккаунт, подключение сервисов, приглашение людей.

HTTPS даст встроенный Traefik (`COMPOSE_PROFILES=https`) или прокси, который у вас уже есть ([infra/traefik.yml](infra/traefik.yml)).
Без HTTPS не работают ключи доступа и уведомления в браузере.

## Что умеет

- **Один вход.** Ключ доступа, пароль, Google, Discord, Twitch, Telegram или Apple. Хаб — обычный провайдер OpenID Connect, поэтому через него могут
  входить и другие ваши сайты. Телевизор входит во все сервисы сразу по коду из шести цифр.
- **Гостиная.** Что вы не досмотрели и не дослушали, открытые комнаты и чем заняты друзья.
- **Открывает приложения.** Сам Хаб ничего не проигрывает: карточка ведёт на то же место в DalyCinema или DalyWave, в приложении или на сайте.
- **Поиск по всему** через ⌘K. Рядом с фильмом виден его саундтрек из DalyWave.
- **Друзья** общие для всех сервисов. Людей зовут приглашением, и вы решаете, что кому открыто. Для детей есть возрастной предел.
- **Сервисы.** Работающий сервер подключается кодом. А ещё Хаб может сам ставить и обновлять DalyCinema и DalyWave и делать копии их баз. Если
  обновление не удалось, вернётся прежняя версия вместе с базой.
- **Уведомления** в браузере и в Telegram, с тихими часами.
- **Приватная сессия** прячет, что вы смотрите и слушаете, сразу во всех сервисах.

Вход и доступ уже работают с нынешними DalyCinema и DalyWave. Полка «Продолжить», комнаты и поиск наполнятся, когда эти серверы научатся
[мосту с Хабом](docs/bridge.md).

Перенос людей с другого сайта, где раньше был вход: [docs/import.md](docs/import.md).

## Разработка

Нужны Rust, Bun и Docker.

```sh
make up       # Postgres на :5300
make server   # сервер на :8300
make web      # сайт на :3300
make demo     # пробный дом: вымышленные люди, кино и музыка
make check    # формат, линтеры, типы, тесты и словари
```

Как устроен: [docs/architecture.md](docs/architecture.md), соглашения: [docs/conventions.ru.md](docs/conventions.ru.md), решения:
[docs/decisions.md](docs/decisions.md). Интерфейс на русском, украинском и английском, словари — в `locales/`.

## Лицензия

[PolyForm Noncommercial 1.0.0](LICENSE.md). Исходный код открыт: читайте, запускайте, меняйте, держите свою копию и присылайте правки. Нельзя
только зарабатывать на нём. Чужие части перечислены в [THIRD-PARTY.md](THIRD-PARTY.md).
