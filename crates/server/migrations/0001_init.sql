-- DalyHub: люди, вход, друзья, сервисы дома, агент, уведомления и очередь задач.
-- Время — timestamptz, длительности — миллисекунды. Токены и секреты лежат хешами, ключи подписи — шифром.

-- ─── Люди и способы входа ───

CREATE TABLE users (
    -- Он же sub во всех сервисах. У тех, кто переехал с daly.rest, прежний
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    handle text NOT NULL,
    display_name text NOT NULL,
    email text,
    email_verified boolean NOT NULL DEFAULT false,
    avatar_key text,
    -- Argon2id. NULL — вход только ключом или через провайдера
    password_hash text,
    role text NOT NULL DEFAULT 'member' CHECK (role IN ('admin', 'member', 'kid')),
    max_age_rating smallint CHECK (max_age_rating BETWEEN 0 AND 21),
    private_session_until timestamptz,
    -- {"from":"23:00","to":"08:00","zone":"Europe/Kyiv"}
    quiet_hours jsonb,
    -- Темы уведомлений, которые человек выключил. Новая тема, пока её не выключили, приходит
    notify_off text[] NOT NULL DEFAULT '{}',
    lang text NOT NULL DEFAULT 'ru' CHECK (lang IN ('ru', 'uk', 'en')),
    disabled_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    last_seen_at timestamptz
);
CREATE UNIQUE INDEX users_handle ON users (lower(handle));
CREATE UNIQUE INDEX users_email ON users (lower(email));

CREATE TABLE user_identities (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    provider text NOT NULL,
    provider_sub text NOT NULL,
    provider_email text,
    profile jsonb NOT NULL DEFAULT '{}',
    created_at timestamptz NOT NULL DEFAULT now(),
    last_used_at timestamptz,
    UNIQUE (provider, provider_sub)
);
CREATE INDEX user_identities_user ON user_identities (user_id);

CREATE TABLE user_passkeys (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    credential_id bytea NOT NULL UNIQUE,
    label text NOT NULL,
    passkey_json jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    last_used_at timestamptz
);
CREATE INDEX user_passkeys_user ON user_passkeys (user_id);

CREATE TABLE sessions (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    token_hash bytea NOT NULL UNIQUE,
    -- cookie браузера или токен dhd_ приложения и телевизора
    kind text NOT NULL DEFAULT 'web' CHECK (kind IN ('web', 'device', 'tv')),
    device_name text,
    platform text,
    ip_hint text,
    auth_method text NOT NULL,
    -- Когда человек входил по-настоящему: это auth_time в id_token
    auth_time timestamptz NOT NULL DEFAULT now(),
    created_at timestamptz NOT NULL DEFAULT now(),
    last_seen_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL
);
CREATE INDEX sessions_user ON sessions (user_id);

CREATE TABLE invites (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    code text NOT NULL UNIQUE,
    created_by uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    assign_role text NOT NULL DEFAULT 'member' CHECK (assign_role IN ('member', 'kid')),
    max_age_rating smallint CHECK (max_age_rating BETWEEN 0 AND 21),
    allowed_services uuid[] NOT NULL DEFAULT '{}',
    auto_befriend boolean NOT NULL DEFAULT true,
    max_uses int NOT NULL DEFAULT 1 CHECK (max_uses BETWEEN 1 AND 100),
    used_count int NOT NULL DEFAULT 0,
    note text,
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz
);

-- ─── Друзья ───

-- Одна строка на пару: «половины дружбы» не бывает
CREATE TABLE friendships (
    user_low uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    user_high uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    -- declined_by_X — X ответил отказом. Звавший об этом не узнаёт: у него запрос так и висит отправленным
    status text NOT NULL CHECK (status IN ('pending_low_to_high', 'pending_high_to_low', 'friends', 'declined_by_low', 'declined_by_high')),
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_low, user_high),
    CHECK (user_low < user_high)
);
CREATE INDEX friendships_high ON friendships (user_high);

CREATE TABLE friend_links (
    user_id uuid PRIMARY KEY REFERENCES users ON DELETE CASCADE,
    code text NOT NULL UNIQUE,
    created_at timestamptz NOT NULL DEFAULT now()
);

-- ─── Сервисы дома и доступ ───

CREATE TABLE services (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    slug text NOT NULL UNIQUE,
    kind text NOT NULL CHECK (kind IN ('dalycinema', 'dalywave', 'dalyphotos', 'oidc_only')),
    mode text NOT NULL CHECK (mode IN ('managed', 'paired', 'external_oidc')),
    title text NOT NULL,
    accent_hex text NOT NULL,
    public_url text NOT NULL,
    -- Адрес, который сервис прислал вместо прежнего. Действует, только когда его подтвердит администратор
    pending_url text,
    internal_url text,
    -- Мост: сам токен выводится из ключа сервера и этого числа, поэтому в базе его нет
    bridge_salt bytea,
    bridge_token_hash bytea UNIQUE,
    -- Что решил администратор при установке в Docker. Пароли — в .env, не здесь
    docker_spec jsonb,
    auto_update boolean NOT NULL DEFAULT false,
    -- Идёт установка или обновление: шаг и ошибка
    task jsonb,
    version text,
    latest_version text,
    release_note text,
    health_status text NOT NULL DEFAULT 'unknown' CHECK (health_status IN ('unknown', 'ok', 'warn', 'down', 'stopped', 'installing')),
    manifest jsonb,
    health_json jsonb,
    last_backup_at timestamptz,
    last_backup_bytes bigint,
    last_seen_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE service_pair_codes (
    code text PRIMARY KEY,
    mode text NOT NULL DEFAULT 'paired' CHECK (mode IN ('paired')),
    expected_kind text,
    -- Новый код для уже подключённого сервиса: ключи сменятся, а доступы людей останутся
    service_id uuid REFERENCES services ON DELETE CASCADE,
    created_by uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    used_at timestamptz,
    used_by uuid REFERENCES services ON DELETE SET NULL
);

CREATE TABLE service_grants (
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    service_id uuid NOT NULL REFERENCES services ON DELETE CASCADE,
    service_role text NOT NULL DEFAULT 'member' CHECK (service_role IN ('member', 'admin')),
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, service_id)
);
CREATE INDEX service_grants_service ON service_grants (service_id);

-- ─── OpenID Connect ───

CREATE TABLE oauth_clients (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    client_id text NOT NULL UNIQUE,
    secret_hash bytea NOT NULL,
    service_id uuid NOT NULL UNIQUE REFERENCES services ON DELETE CASCADE,
    name text NOT NULL,
    homepage text,
    redirect_uris text[] NOT NULL,
    -- Сервис экосистемы: доступ уже дал администратор, спрашивать человека второй раз незачем
    first_party boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT now(),
    last_used_at timestamptz
);

-- Начатый вход ждёт, пока человек войдёт и согласится
CREATE TABLE oauth_requests (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    client_id uuid NOT NULL REFERENCES oauth_clients ON DELETE CASCADE,
    redirect_uri text NOT NULL,
    scopes text[] NOT NULL,
    state text,
    nonce text,
    code_challenge text NOT NULL,
    prompt text NOT NULL DEFAULT '',
    max_age int,
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL
);

CREATE TABLE oauth_consents (
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    client_id uuid NOT NULL REFERENCES oauth_clients ON DELETE CASCADE,
    scopes text[] NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    last_used_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, client_id)
);

CREATE TABLE oauth_codes (
    code_hash bytea PRIMARY KEY,
    client_id uuid NOT NULL REFERENCES oauth_clients ON DELETE CASCADE,
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    redirect_uri text NOT NULL,
    scopes text[] NOT NULL,
    nonce text,
    code_challenge text NOT NULL,
    auth_time timestamptz NOT NULL,
    -- Всё, что выдано по этому коду, — одна семья: повторное предъявление отзывает её целиком
    family uuid NOT NULL DEFAULT gen_random_uuid(),
    used_at timestamptz,
    expires_at timestamptz NOT NULL
);

CREATE TABLE oauth_access_tokens (
    token_hash bytea PRIMARY KEY,
    client_id uuid NOT NULL REFERENCES oauth_clients ON DELETE CASCADE,
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    scopes text[] NOT NULL,
    family uuid NOT NULL,
    expires_at timestamptz NOT NULL
);
CREATE INDEX oauth_access_tokens_family ON oauth_access_tokens (family);

-- Токен обновления одноразовый: предъявили использованный — значит, его украли, и семья отзывается
CREATE TABLE oauth_refresh_tokens (
    token_hash bytea PRIMARY KEY,
    client_id uuid NOT NULL REFERENCES oauth_clients ON DELETE CASCADE,
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    scopes text[] NOT NULL,
    family uuid NOT NULL,
    auth_time timestamptz NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    used_at timestamptz,
    expires_at timestamptz NOT NULL
);
CREATE INDEX oauth_refresh_tokens_family ON oauth_refresh_tokens (family);

-- Свои ключи сервера: подпись id_token и Web Push. Зашифрованы ключом из .env
CREATE TABLE server_keys (
    name text NOT NULL,
    kid text NOT NULL,
    sealed text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (name, kid)
);

CREATE TABLE tv_device_codes (
    device_hash bytea PRIMARY KEY,
    user_code text NOT NULL UNIQUE,
    device_name text NOT NULL,
    platform text,
    ip_hint text,
    code_challenge text,
    status text NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'denied')),
    user_id uuid REFERENCES users ON DELETE CASCADE,
    auth_time timestamptz,
    polled_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL
);

-- ─── Домашний агент ───

CREATE TABLE agent_machines (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    owner_user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    -- Через него ходят фоновые задачи сервера, у которых нет человека
    is_shared_server_agent boolean NOT NULL DEFAULT false,
    machine_fingerprint text NOT NULL,
    name text NOT NULL,
    os text NOT NULL,
    token_hash bytea NOT NULL UNIQUE,
    is_preferred_primary boolean NOT NULL DEFAULT false,
    allow_home_network boolean NOT NULL DEFAULT false,
    allow_this_computer boolean NOT NULL DEFAULT false,
    host_app text,
    last_connected_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (owner_user_id, machine_fingerprint)
);
CREATE UNIQUE INDEX agent_machines_primary ON agent_machines (owner_user_id) WHERE is_preferred_primary;
CREATE UNIQUE INDEX agent_machines_shared ON agent_machines (is_shared_server_agent) WHERE is_shared_server_agent;

-- ─── Связки, уведомления, очередь ───

CREATE TABLE ost_links (
    cinema_service_id uuid NOT NULL REFERENCES services ON DELETE CASCADE,
    cinema_title_id text NOT NULL,
    title text NOT NULL,
    imdb_id text,
    tmdb_id text,
    shikimori_id text,
    wave_service_id uuid REFERENCES services ON DELETE CASCADE,
    wave_album_id text,
    wave_playlist_id text,
    -- Ответ DalyWave целиком: обложка, треки, ссылки. NULL — искали и не нашли
    soundtrack jsonb,
    confidence real NOT NULL DEFAULT 0,
    pinned_by_admin boolean NOT NULL DEFAULT false,
    checked_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (cinema_service_id, cinema_title_id)
);
CREATE INDEX ost_links_album ON ost_links (wave_service_id, wave_album_id);

CREATE TABLE notifications (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    service_id uuid REFERENCES services ON DELETE CASCADE,
    topic text NOT NULL,
    title text NOT NULL,
    body text NOT NULL DEFAULT '',
    image_url text,
    app_url text,
    web_url text,
    dedupe_key text,
    urgent boolean NOT NULL DEFAULT false,
    read_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (user_id, dedupe_key)
);
CREATE INDEX notifications_user ON notifications (user_id, id DESC);

CREATE TABLE push_subscriptions (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    -- Вышли на этом устройстве — уведомления на него больше не идут. У Telegram устройства нет
    session_id uuid REFERENCES sessions ON DELETE CASCADE,
    kind text NOT NULL CHECK (kind IN ('web', 'telegram', 'apns')),
    -- Адрес зашифрован: по нему можно слать человеку что угодно
    address text NOT NULL,
    address_hash bytea NOT NULL UNIQUE,
    label text,
    last_error text,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX push_subscriptions_user ON push_subscriptions (user_id);

CREATE TABLE jobs (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    kind text NOT NULL,
    payload jsonb NOT NULL DEFAULT '{}',
    -- Пока такая же задача ждёт, вторая не нужна
    dedupe_key text,
    status text NOT NULL DEFAULT 'queued' CHECK (status IN ('queued', 'running', 'done', 'failed')),
    attempts int NOT NULL DEFAULT 0,
    max_attempts int NOT NULL DEFAULT 5,
    run_at timestamptz NOT NULL DEFAULT now(),
    locked_until timestamptz,
    last_error text,
    created_at timestamptz NOT NULL DEFAULT now(),
    finished_at timestamptz
);
CREATE INDEX jobs_ready ON jobs (run_at) WHERE status IN ('queued', 'running');
CREATE UNIQUE INDEX jobs_dedupe ON jobs (dedupe_key) WHERE status = 'queued' AND dedupe_key IS NOT NULL;

-- Мелочи, которым не нужна своя таблица: название дома, место в обновлениях Telegram
CREATE TABLE settings (
    key text PRIMARY KEY,
    value jsonb NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now()
);
