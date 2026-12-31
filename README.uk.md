# DalyHub

<p align="center">
  <a href="README.md">English</a> · <a href="README.ru.md">Русский</a> · Українська
</p>

Один акаунт і одна головна для [DalyCinema](https://github.com/dalyhq/DalyCinema) та [DalyWave](https://github.com/dalyhq/dalywave) на своєму сервері:
вхід, друзі, що додивитися й дослухати, пошук по всьому одразу та спільне керування.

<p align="center">
  <img src="docs/images/home-en.webp" alt="Вітальня" width="100%">
</p>

<p align="center">
  <img src="docs/images/search-en.webp" alt="Пошук із саундтреком" width="49%">
  <img src="docs/images/services-en.webp" alt="Сервіси" width="49%">
  <img src="docs/images/people-en.webp" alt="Люди й доступ" width="49%">
</p>

<p align="center">
  <img src="docs/images/phone-en.webp" alt="Вітальня на телефоні" width="32%">
  <img src="docs/images/friends-en.webp" alt="Друзі на телефоні" width="32%">
</p>

<p align="center"><sub>Люди, фільми й музика на знімках вигадані. Фотографії — <a href="https://picsum.photos">Lorem Picsum</a>, ліцензія Unsplash.</sub></p>

## Встановлення

Випусків поки немає, тому образ збирається у вас. Потрібен компʼютер з Docker, x86-64 або ARM64:

```sh
git clone https://github.com/dalyhq/DalyHub.git
cd DalyHub
cp .env.example .env && chmod 600 .env
```

Заповніть у `.env` перші чотири налаштування: адресу, ключ, пароль бази та код встановлення. Біля кожного написано, чим його згенерувати. Потім запустіть:

```sh
docker compose -f docker-compose.yml -f infra/build.yml up -d --build
```

Відкрийте за цією адресою `/setup` і введіть код встановлення. Далі три кроки: ваш акаунт, підключення сервісів, запрошення людей.

HTTPS дасть вбудований Traefik (`COMPOSE_PROFILES=https`) або проксі, який у вас уже є ([infra/traefik.yml](infra/traefik.yml)).
Без HTTPS не працюють ключі доступу та сповіщення в браузері.

## Що вміє

- **Один вхід.** Ключ доступу, пароль, Google, Discord, Twitch, Telegram або Apple. Хаб — звичайний провайдер OpenID Connect, тому через нього можуть
  входити й інші ваші сайти. Телевізор входить в усі сервіси одразу за кодом із шести цифр.
- **Вітальня.** Що ви не додивилися й не дослухали, відкриті кімнати та чим зайняті друзі.
- **Відкриває застосунки.** Сам Хаб нічого не програє: картка веде на те саме місце в DalyCinema або DalyWave, у застосунку чи на сайті.
- **Пошук по всьому** через ⌘K. Поруч із фільмом видно його саундтрек із DalyWave.
- **Друзі** спільні для всіх сервісів. Людей кличуть запрошенням, і ви вирішуєте, що кому відкрито. Для дітей є вікова межа.
- **Сервіси.** Сервер, що вже працює, підключається кодом. А ще Хаб може сам встановлювати й оновлювати DalyCinema та DalyWave і робити копії їхніх
  баз. Якщо оновлення не вдалося, повернеться попередня версія разом із базою.
- **Сповіщення** в браузері та в Telegram, з тихими годинами.
- **Приватна сесія** ховає, що ви дивитеся й слухаєте, одразу в усіх сервісах.

Вхід і доступ уже працюють із нинішніми DalyCinema та DalyWave. Полиця «Продовжити», кімнати й пошук наповняться, коли ці сервери навчаться
[мосту з Хабом](docs/bridge.md) (російською).

Перенесення людей з іншого сайту, де раніше був вхід: [docs/import.md](docs/import.md) (російською).

## Розробка

Потрібні Rust, Bun і Docker.

```sh
make up       # Postgres на :5300
make server   # сервер на :8300
make web      # сайт на :3300
make demo     # пробний дім: вигадані люди, кіно й музика
make check    # формат, лінтери, типи, тести та словники
```

Як влаштований: [docs/architecture.md](docs/architecture.md), угоди: [docs/conventions.ru.md](docs/conventions.ru.md) (російською).
Інтерфейс українською, російською та англійською, словники — у `locales/`.

## Ліцензія

[PolyForm Noncommercial 1.0.0](LICENSE.md). Вихідний код відкритий: читайте, запускайте, змінюйте, тримайте свою копію та надсилайте правки. Не можна
лише заробляти на ньому. Чужі частини перелічено в [THIRD-PARTY.md](THIRD-PARTY.md).
