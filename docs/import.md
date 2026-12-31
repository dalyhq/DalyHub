# Перенос людей с прежнего сайта

Если вход, друзья и ключи доступа раньше жили на другом сайте, людей можно перенести в Хаб с прежними номерами. Номер человека — это `sub`, по нему DalyCinema, DalyWave и другие сайты узнают своих.

```sh
docker compose exec -T app dalyhub import-people < people.json
```

Команду можно запускать много раз: переносится только новое. Правки у тех, кто уже перенесён (имя, роль, снятая дружба), второй раз не читаются.

В файле обязателен только список `people`:

```json
{
  "people": [
    { "id": "10000000-0000-4000-8000-000000000001", "name": "Мира Ланская", "handle": "mira", "avatarUrl": null,
      "email": "mira@example.com", "emailVerified": true, "admin": true,
      "createdAt": "2025-03-01T00:00:00Z", "lastSeenAt": null, "disabledAt": null }
  ],
  "identities": [{ "userId": "…", "provider": "google", "subject": "…", "email": null, "name": null, "username": null, "picture": null, "createdAt": "…", "lastUsedAt": null }],
  "passkeys": [{ "userId": "…", "credentialId": "<hex>", "name": "iPhone", "credential": {}, "createdAt": "…", "lastUsedAt": null }],
  "friends": [{ "a": "…", "b": "…", "since": "…" }],
  "requests": [{ "from": "…", "to": "…", "createdAt": "…", "declinedAt": null }],
  "friendLinks": [{ "userId": "…", "code": "…", "createdAt": "…" }],
  "visits": [{ "userId": "…", "url": "https://cinema.example.com/api/auth/oidc/callback" }]
}
```

- **`identities`** — вход через `google`, `discord`, `twitch`, `telegram` или `apple`. У провайдеров должно остаться прежнее приложение: у нового те же люди получили бы другие номера.
- **`passkeys`** — ключ в том виде, в каком его хранит `webauthn-rs`. Заработает, если `DALYHUB_RP_ID` — домен, на котором ключ создан, а Хаб живёт на нём или на его поддомене.
- **`visits`** — кто каким сервисом пользовался: ему этот сервис и откроется. Сервис узнаётся по адресу, поэтому сначала подключите его, потом запустите перенос ещё раз.

В файле личные данные: не храните его дольше, чем нужно.
