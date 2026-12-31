# Архитектура DalyHub

Техническое устройство сервера `DalyHub`, общего крейта `daly-agent`, протокола межсервисного моста `Hub Bridge v1` и базы данных.

---

## 1. Структура репозитория (целевая для реализации)

```text
DalyHub/
├── CLAUDE.md
├── Cargo.toml
├── Makefile
├── install.sh                       # Установка одной командой (Docker + интерактивный мастер)
├── crates/
│   ├── protocol/                    # Общие типы OIDC, Hub Bridge v1 и протокола Single-Agent
│   ├── agent/                       # Встраиваемый крейт daly-agent (lock, локальный IPC, туннель к Hub)
│   ├── docker/                      # Управление контейнерами Managed-сервисов, бэкапы и обновления
│   └── server/                      # Основной бинарник dalyhub (Axum 0.8, SQLx 0.9, фоновые jobs)
├── apps/
│   └── web/                         # Nuxt 4 SPA (Tailwind 4, Reka UI, i18n ru/uk/en)
├── locales/                         # Словари ru, uk, en (site.json, admin.json, server.json)
├── design/                          # Бренд, фикстуры, 3 живых HTML-прототипа и снимки экранов
└── docs/                            # Решения, архитектура, соглашения, мост с сервисами, перенос людей
```

> Крейт `crates/agent` и `crates/protocol` проектируются без тяжёлых серверных зависимостей (`sqlx`, `axum`), чтобы напрямую подключаться в десктопные сборки `DalyCinema` и `DalyWave`.

---

## 2. Схема базы данных (PostgreSQL 18)

Точная схема — `crates/server/migrations`, здесь её смысл.

Все первичные ключи — `uuid DEFAULT uuidv7()` (у перенесённых людей остаётся прежний `uuid`). Все временные метки — `timestamptz NOT NULL DEFAULT now()`.

### 2.1. Люди, способы входа и сессии (`Daly ID`)

- **`users`**
  - `id uuid PRIMARY KEY DEFAULT uuidv7()` — он же OIDC `sub` во всех сервисах
  - `handle text UNIQUE NOT NULL` — короткий ник (`@mira`)
  - `display_name text NOT NULL`
  - `email text UNIQUE`
  - `email_verified boolean NOT NULL DEFAULT false`
  - `avatar_key text`
  - `password_hash text` — Argon2id (может быть `NULL`, если вход только по Passkey/OAuth)
  - `role text NOT NULL DEFAULT 'member'` — `'admin' | 'member' | 'kid'`
  - `max_age_rating smallint` — ограничение возраста для семейных детских профилей (`NULL` = без ограничений)
  - `private_session_until timestamptz` — глобальный режим «не показывать активность друзьям»
  - `quiet_hours jsonb` — расписание тихих часов для уведомлений
  - `disabled_at timestamptz`, `created_at timestamptz`

- **`user_identities`** — внешние провайдеры (`google`, `discord`, `twitch`, `telegram`, `apple`)
  - `id uuid PRIMARY KEY`, `user_id uuid REFERENCES users(id) ON DELETE CASCADE`
  - `provider text NOT NULL`, `provider_sub text NOT NULL`, `provider_email text`, `profile jsonb`
  - `UNIQUE (provider, provider_sub)`

- **`user_passkeys`** — ключи WebAuthn / Passkey
  - `id uuid PRIMARY KEY`, `user_id uuid REFERENCES users(id) ON DELETE CASCADE`
  - `credential_id bytea UNIQUE NOT NULL`, `label text NOT NULL`, `passkey_json jsonb NOT NULL`, `last_used_at timestamptz`

- **`sessions`** — веб- и клиентские сессии Хаба
  - `id uuid PRIMARY KEY`, `user_id uuid REFERENCES users(id) ON DELETE CASCADE`
  - `token_hash bytea UNIQUE NOT NULL`, `device_name text`, `platform text`, `ip_hint text`
  - `expires_at timestamptz NOT NULL`, `last_seen_at timestamptz NOT NULL`

- **`invites`** — приглашения для друзей и семьи
  - `id uuid PRIMARY KEY`, `code text UNIQUE NOT NULL`, `created_by uuid REFERENCES users(id) ON DELETE CASCADE`
  - `assign_role text NOT NULL DEFAULT 'member'`, `allowed_services uuid[] NOT NULL`, `auto_befriend boolean NOT NULL DEFAULT true`
  - `max_uses int NOT NULL DEFAULT 1`, `used_count int NOT NULL DEFAULT 0`, `expires_at timestamptz`

### 2.2. Общий граф друзей и присутствие

- **`friendships`**
  - `user_low uuid REFERENCES users(id) ON DELETE CASCADE`
  - `user_high uuid REFERENCES users(id) ON DELETE CASCADE` (`CHECK (user_low < user_high)`)
  - `status text NOT NULL` — `'pending_low_to_high' | 'pending_high_to_low' | 'friends' | 'declined_by_low' | 'declined_by_high'`
  - `updated_at timestamptz NOT NULL`, `PRIMARY KEY (user_low, user_high)`

- **`friend_links`** — персональные постоянные ссылки дружбы `/friends/<код>`
  - `user_id uuid PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE`, `code text UNIQUE NOT NULL`

### 2.3. Подключённые сервисы, OIDC и матрица доступа

- **`services`** — зарегистрированные сервисы экосистемы (`cinema`, `wave`, `photos`, `portfolio`, сторонние OIDC-приложения)
  - `id uuid PRIMARY KEY DEFAULT uuidv7()`
  - `slug text UNIQUE NOT NULL` — например `'cinema'`, `'wave'`, `'photos'`, `'daly-rest'`
  - `kind text NOT NULL` — `'dalycinema' | 'dalywave' | 'dalyphotos' | 'oidc_only'`
  - `mode text NOT NULL` — `'managed' | 'paired' | 'external_oidc'`
  - `title text NOT NULL`, `accent_hex text NOT NULL`, `public_url text NOT NULL`, `internal_url text`
  - `bridge_token_hash bytea` — токен для вызовов `Hub ↔ Service` (`/api/hub/v1/*`)
  - `docker_spec jsonb` — настройки контейнеров, томов и `.env` для режима `'managed'`
  - `version text`, `latest_version text`, `health_status text NOT NULL DEFAULT 'unknown'`, `health_json jsonb`, `last_seen_at timestamptz`

- **`service_pair_codes`** — одноразовые коды сопряжения `PAIR-XXXX-XXXX`
  - `code text PRIMARY KEY`, `mode text NOT NULL`, `expected_kind text`, `created_by uuid REFERENCES users(id) ON DELETE CASCADE`, `expires_at timestamptz NOT NULL`

- **`service_grants`** — матрица доступа пользователей к сервисам
  - `user_id uuid REFERENCES users(id) ON DELETE CASCADE`
  - `service_id uuid REFERENCES services(id) ON DELETE CASCADE`
  - `service_role text NOT NULL DEFAULT 'member'` — маппится в OIDC claim `roles` и `service_role`
  - `PRIMARY KEY (user_id, service_id)`

- **`oauth_clients`**, **`oauth_consents`**, **`oauth_codes`**, **`oauth_refresh_tokens`**, **`oidc_keys`**, **`tv_device_codes`**
  - Для встроенных сервисов Daly (`kind IN ('dalycinema', 'dalywave', 'dalyphotos')`) экран ручного согласия (`consent`) пропускается автоматически (`first_party = true`), если у пользователя есть запись в `service_grants`.
  - Таблица `tv_device_codes` хранит шестизначный код входа ТВ (`595 255`): после подтверждения человеком в браузере или телефоне телевизор получает мастер-токен устройства и авторизационные коды сразу ко всем разрешённым сервисам дома.

### 2.4. Единый домашний агент, кросс-связки и уведомления

- **`agent_machines`**
  - `id uuid PRIMARY KEY DEFAULT uuidv7()`
  - `owner_user_id uuid REFERENCES users(id) ON DELETE CASCADE`
  - `is_shared_server_agent boolean NOT NULL DEFAULT false` — общий агент администратора (для серверных фоновых задач)
  - `machine_fingerprint text NOT NULL`, `name text NOT NULL`, `os text NOT NULL`
  - `token_hash bytea UNIQUE NOT NULL`
  - `is_preferred_primary boolean NOT NULL DEFAULT false` — **ровно один `true` на `owner_user_id`** (частичный уникальный индекс `UNIQUE (owner_user_id) WHERE is_preferred_primary`)
  - `allow_home_network boolean NOT NULL DEFAULT false`, `allow_this_computer boolean NOT NULL DEFAULT false`
  - `host_app text` — какое приложение сейчас держит туннель (`'DalyCinema'`, `'DalyWave'`)
  - `last_connected_at timestamptz`

- **`ost_links`** — кэш связок «Тайтл в DalyCinema ↔ Саундтрек в DalyWave»
  - `cinema_title_id text PRIMARY KEY`
  - `imdb_id text`, `tmdb_id text`, `shikimori_id text`
  - `wave_album_id text`, `wave_playlist_id text`, `confidence real NOT NULL`, `pinned_by_admin boolean NOT NULL DEFAULT false`

- **`notifications`** и **`push_subscriptions`** (Web Push VAPID, Telegram `chat_id`, APNs device tokens).
- **`jobs`** — единая очередь фоновых задач в PostgreSQL (`SELECT … FOR UPDATE SKIP LOCKED`).

---

## 3. Ключевые протоколы

### 3.1. OIDC + Общие друзья (100% совместимо с `DalyWave` и `DalyCinema`)

Discovery документ `GET /.well-known/openid-configuration` включает:
- `issuer`: `https://hub.example.com`
- `scopes_supported`: `["openid", "email", "profile", "friends", "offline_access"]`
- `friends_endpoint`: `https://hub.example.com/oauth/friends`

В `id_token` (`ES256`) и `/oauth/userinfo` отдаются:
- `sub` (постоянный UUID человека), `name`, `preferred_username`, `picture`, `email`, `email_verified`;
- `roles`: `["admin"]` или `[]` с учётом `service_grants` для данного `client_id`;
- `max_age_rating` и `private_session` (чтобы `DalyCinema` и `DalyWave` применяли семейный возрастной фильтр и режим приватной сессии без ручной настройки в каждом сервисе).

Эндпоинты друзей полностью повторяют уже поддержанный в `DalyWave` и `DalyCinema` контракт:
- `GET /oauth/friends/{sub}` → `{ friends, incoming, outgoing }` + дополнительное поле `presence` у каждого друга (`null` при приватной сессии или офлайне, либо `{ service: "cinema" | "wave", label: "Смотрит «Станция Сайто» · 2×07", roomUrl: "..." }`).
- `PUT /oauth/friends/{sub}/{other}`, `DELETE /oauth/friends/{sub}/{other}`, `GET|POST /oauth/friends/{sub}/invite`.

### 3.2. Межсервисный мост (`Hub Bridge v1`)

Каждый подключённый сервис Daly реализует компактную группу маршрутов `/api/hub/v1/*`, защищённую заголовком `Authorization: Bearer <bridge_token>`:

| Маршрут на сервисе | Назначение |
|---|---|
| `GET /api/hub/v1/manifest` | Тип сервиса, версия, публичный URL, список нативных сборок для `/apps`, здоровье подсистем (`ml`, `fetcher`, `torrents`), использование дисков |
| `GET /api/hub/v1/feed?sub=<uuid>&lang=` | До 4 карточек «Продолжить» для «Гостиной» (название, подзаголовок, обложка/кадр, прогресс `0..1`, `remainingMs`, `appUrl` со схемой приложения и `webUrl`) |
| `GET /api/hub/v1/rooms?sub=<uuid>` | Открытые сейчас комнаты («Смотреть вместе» / «Слушать вместе»), доступные пользователю и его друзьям |
| `GET /api/hub/v1/search?q=<text>&sub=<uuid>&limit=6` | Быстрый поиск для палитры `⌘K` в Хабе (тайтлы, серии, треки, альбомы, плейлисты) |
| `GET /api/hub/v1/ost-lookup?title=...&year=...` | (На `DalyWave`) поиск альбома-саундтрека по названию/композитору/внешнему ID для кнопки «Саундтрек в DalyWave» в `DalyCinema` |
| `GET /api/hub/v1/music…` | (На `DalyWave`) музыка от имени человека для других сервисов: слайд-шоу в `DalyPhotos` |

На сервисе есть ещё `POST /api/hub/v1/people`: Хаб сразу сообщает о снятом доступе, роли, возрасте и приватной сессии человека. Что именно делать сервисам — [bridge.md](bridge.md).

В обратную сторону сервис пушит события в `DalyHub`:
- `POST /api/bridge/presence` — начало/пауза/остановка воспроизведения или открытие общей комнаты;
- `POST /api/bridge/notify` — отправка уведомления пользователю(ям) через единый центр уведомлений Хаба;
- `POST /api/bridge/changed`, `/private`, `/address` — изменились полка, комнаты или манифест; человек переключил приватную сессию; сервис переехал;
- `GET /api/bridge/ost` — саундтрек для страницы фильма;
- `GET /api/bridge/services` — какие ещё сервисы дома есть у этого человека и что они умеют;
- `GET /api/bridge/music…` — его музыка из `DalyWave`; звук идёт мимо Хаба, по временной ссылке;
- `POST /api/bridge/agent/fetch` — выполнение HTTP/потокового запроса через единственный активный домашний агент пользователя (или общий агент сервера).

### 3.3. Протокол единого встроенного агента (`Single-Agent Election & Failover`)

```mermaid
flowchart LR
  subgraph Mac["Компьютер пользователя (macOS / Windows / Linux)"]
    Lock["~/.config/daly/agent.lock + agent.sock"]
    CinemaApp["Приложение DalyCinema (встроен daly-agent)"]
    WaveApp["Приложение DalyWave (встроен daly-agent)"]
    CinemaApp <-->|"Лидер: держит lock"| Lock
    WaveApp -.->|"Ведомый: читает статус по IPC"| Lock
  end
  CinemaApp <==>|"1 исходящий WSS-туннель"| Hub["DalyHub (:8300)"]
  Hub <--> CinemaSrv["Сервер DalyCinema (.wasm плагины)"]
  Hub <--> WaveSrv["Сервер DalyWave (загрузчик)"]
```

1. **Единый локальный каталог `~/.config/daly/`** (на Windows — `%APPDATA%\Daly\`):
   - На macOS папка — контейнер общей группы приложений `<команда>.rest.daly` (`~/Library/Group Containers/…`): DalyCinema живёт в песочнице и до `~/.config` не дотянется. Папку агенту называет приложение.
   - `agent.json` (права `600`): адрес `DalyHub`, токен машины `dham_…`, `machineId`, `sub` хозяина, постоянный номер компьютера, `enabled` и разрешения `homeNetwork`, `thisComputer`. Там же `apps` — приложения, где хозяин сейчас вошёл: вышел из последнего — компьютер отвязывается. Поскольку десктопное приложение уже авторизовано через OIDC `DalyHub`, регистрация компьютера происходит в один клик прямо из настроек любого приложения Daly без копирования токенов в терминал.
   - `agent.lock`: эксклюзивная блокировка ОС (`flock(LOCK_EX | LOCK_NB)` / `LockFileEx`), которая автоматически снимается ядром ОС даже при аварийном падении (`SIGKILL`) приложения-лидера.
   - `agent.sock`: локальный Unix-сокет (права `600` в папке `700`; на Windows — именованный канал, чужому человеку и из сети он закрыт). Токенов по нему не бывает: только названия приложений и состояние.
2. **Алгоритм выбора лидера между открытыми приложениями:**
   - При старте любое десктопное приложение Daly запускает `daly_agent::Agent::start(папка, название)`. Приложение не на Rust держит рядом свой же файл из пакета и говорит с ним строками JSON (`daly_agent::stdio`).
   - Задача пытается неблокирующе взять `agent.lock`:
     - **Успех (Лидер):** открывает `agent.sock`, поднимает **единственный** исходящий мультиплексированный WSS-туннель к `wss://<hub>/api/agent/tunnel`, в рукопожатии сообщает `hostApp: "DalyCinema"`.
     - **Занято (Ведомый):** подключается к `agent.sock`, получает живой поток состояния (`{ state: "active", hostApp: "DalyCinema", others: ["DalyWave"] }`) для своего экрана. Настройку можно поменять и в нём: лидер перечитает `agent.json` сразу.
   - **Бесшовный перехват (Failover):** если приложение-лидер закрывается, `agent.sock` мгновенно закрывается и `agent.lock` освобождается. Ведомые приложения ждут случайные `20–80 мс`, одно из них берёт `agent.lock` и за <1 с переподключает WSS-туннель к `DalyHub`.
3. **Гарантия единственного агента на стороне `DalyHub`:**
   - В памяти `DalyHub` хранится `DashMap<UserId, ActiveAgentHandle>`.
   - Если у пользователя подключены два разных компьютера (например, домашний стационарный Mac и ноутбук), трафик получает **только** компьютер с `is_preferred_primary = true`; второму по WSS уходит кадр `{ role: "standby", primaryMachineName: "Mac Studio дома" }`, и он спит с нулевым трафиком.
   - Если с того же `machine_id` приходит новое соединение (после failover между `DalyWave` и `DalyCinema`), старый сокет немедленно закрывается кодом `4001 Replaced`, исключая работу двух агентов одновременно. Живой агент, получивший `4001`, пять минут место не отбирает: иначе две копии гоняли бы друг друга по кругу.

---

## 4. Готовность под следующий сервис — `DalyPhotos`

В архитектуру `DalyHub` заранее заложены точки расширения под **`DalyPhotos`** (следующий этап после запуска Хаба):
- Зарезервированная серия портов `3600` (веб), `8650` (API, чтобы не пересекаться с опциональным `8600` торрент-движка Cinema), `5600` (Postgres), `4600` (макеты) и сигнальный акцент `#2DD4BF`.
- Тип карточек `Hub Bridge` поддерживает `kind: "memory" | "shared_album"` (для полки «В этот день» и общих альбомов поездок/вечеринок в «Гостиной»).
- В `DalyWave` и `Hub Bridge` предусмотрен метод подбора фонового трека по настроению для ТВ-слайд-шоу альбомов из `DalyPhotos`.
- Домашний агент для фото не нужен: телефоны загружают снимки сами в фоне, на компьютере пока только сайт.
