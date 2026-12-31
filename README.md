# DalyHub

<p align="center">
  English · <a href="README.ru.md">Русский</a> · <a href="README.uk.md">Українська</a>
</p>

One account and one home screen for [DalyCinema](https://github.com/dalyhq/DalyCinema) and [DalyWave](https://github.com/dalyhq/dalywave) on your own server:
sign-in, friends, what to continue watching and listening to, search across everything, and one place to manage it all.

<p align="center">
  <img src="docs/images/home-en.webp" alt="Living room" width="100%">
</p>

<p align="center">
  <img src="docs/images/search-en.webp" alt="Search with a soundtrack" width="49%">
  <img src="docs/images/services-en.webp" alt="Services" width="49%">
  <img src="docs/images/people-en.webp" alt="People and access" width="49%">
</p>

<p align="center">
  <img src="docs/images/phone-en.webp" alt="Living room on a phone" width="32%">
  <img src="docs/images/friends-en.webp" alt="Friends on a phone" width="32%">
</p>

<p align="center"><sub>The people, films and music in the screenshots are made up. Photos: <a href="https://picsum.photos">Lorem Picsum</a>, Unsplash License.</sub></p>

## Install

There is no release yet, so for now you build the image yourself. You need a computer with Docker, x86-64 or ARM64:

```sh
git clone https://github.com/dalyhq/DalyHub.git
cd DalyHub
cp .env.example .env && chmod 600 .env
```

Fill in the first four settings in `.env`: the address, the key, the database password and the setup code. Each one says how to generate it. Then start:

```sh
docker compose -f docker-compose.yml -f infra/build.yml up -d --build
```

Open `/setup` on that address and enter the setup code. Three steps follow: your account, connecting services, inviting people.

HTTPS comes from the bundled Traefik (`COMPOSE_PROFILES=https`) or from a proxy you already run ([infra/traefik.yml](infra/traefik.yml)).
Passkeys and browser notifications need it.

## What it does

- **One sign-in.** A passkey, a password, Google, Discord, Twitch, Telegram or Apple. The Hub is a regular OpenID Connect provider, so your other
  sites can use it too. A TV signs in to every service with one six-digit code.
- **Living room.** What you haven't finished watching or listening to, open rooms and what friends are up to.
- **Opens the apps.** The Hub plays nothing itself: a card leads to the same place in DalyCinema or DalyWave, in the app or on the site.
- **Search everywhere** with ⌘K. A film shows its soundtrack from DalyWave next to it.
- **Friends** are shared by all services. People join by invitation, and you decide who can open what. Children get an age limit.
- **Services.** Connect a running server with a code, or let the Hub install, update and back up DalyCinema and DalyWave itself. If an update
  fails, the previous version comes back together with its database.
- **Notifications** in the browser and in Telegram, with quiet hours.
- **Private session** hides what you watch and listen to in all services at once.

Sign-in and access already work with the current DalyCinema and DalyWave. The “Continue” shelf, rooms and search fill up once those servers support
[the bridge](docs/bridge.md) (in Russian).

Moving people over from another site that handled sign-in: [docs/import.md](docs/import.md) (in Russian).

## Development

You need Rust, Bun and Docker.

```sh
make up       # Postgres on :5300
make server   # server on :8300
make web      # site on :3300
make demo     # a sample home: made-up people, films and music
make check    # formatting, linters, types, tests and dictionaries
```

How it works: [docs/architecture.md](docs/architecture.md), conventions: [docs/conventions.ru.md](docs/conventions.ru.md) (in Russian).
The interface is in English, Russian and Ukrainian; the dictionaries are in `locales/`.

## License

[PolyForm Noncommercial 1.0.0](LICENSE.md). The source code is available: read it, run it, change it, keep a fork and send changes. The one
thing you may not do is make money from it. Third-party parts are listed in [THIRD-PARTY.md](THIRD-PARTY.md).
