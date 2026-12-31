#!/bin/sh
# DalyHub на своём сервере одной командой:
#   curl -fsSL https://github.com/dalyhq/DalyHub/releases/latest/download/install.sh | sh
# Та же команда ещё раз — обновление. Что делает: проверяет Docker, спрашивает адрес и можно ли Хабу ставить сервисы самому,
# придумывает пароли, кладёт docker-compose.yml и .env в ~/dalyhub и запускает. Больше на компьютере ничего не меняется.
#
# Без вопросов: DALYHUB_DIR (куда ставить), ADDRESS (http://192.168.1.10:8300 или https://hub.example.com),
# WITH_DOCKER=1 (ставить сервисы самому) или 0, MEDIA_DIR, YES=1 — «да» на всё. DALYHUB_LANG=ru, uk или en — язык.
set -eu

REPO=dalyhq/DalyHub
FROM="${DALYHUB_FROM:-https://github.com/$REPO/releases/latest/download}"
DIR="${DALYHUB_DIR:-$HOME/dalyhub}"

case "${DALYHUB_LANG:-${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}}" in uk*) L=uk ;; ru* | be* | kk*) L=ru ;; *) L=en ;; esac
# Везде одна очередь: по-русски, по-английски, по-украински
pick() { case $L in ru) printf '%s' "$1" ;; uk) printf '%s' "$3" ;; *) printf '%s' "$2" ;; esac; }
say() { printf '%s\n' "$(pick "$@")"; }
fail() { say "$@" >&2; exit 1; }
# Скрипт приходит по конвейеру, поэтому отвечают с терминала, а не со стандартного ввода
if [ -z "${YES:-}" ] && ( : < /dev/tty ) 2> /dev/null; then ASK=1; else ASK=; fi
ask() { # вопрос на трёх языках, ответ по умолчанию → REPLY
  REPLY=$4
  [ -n "$ASK" ] || return 0
  printf '%s [%s]: ' "$(pick "$@")" "$4" > /dev/tty
  IFS= read -r answer < /dev/tty || answer=
  [ -z "$answer" ] || REPLY=$answer
}
agree() { ask "$1 (y/n)" "$2 (y/n)" "$3 (y/n)" y; case "$REPLY" in [YyДдТт]*) return 0 ;; *) return 1 ;; esac; }
secret() { od -An -N"$1" -tx1 /dev/urandom | tr -d ' \n'; }
get() { curl -fsSL --retry 3 "$FROM/$1" -o "$2"; }

command -v curl > /dev/null || fail 'Нужен curl.' 'curl is required.' 'Потрібен curl.'

# ─── Docker ───
if ! command -v docker > /dev/null; then
  if [ "$(uname -s)" = Linux ] && [ -n "$ASK" ] && agree 'Docker не найден. Поставить его официальным скриптом get.docker.com?' 'Docker is not installed. Install it with the official get.docker.com script?' 'Docker не знайдено. Встановити його офіційним скриптом get.docker.com?'; then
    curl -fsSL https://get.docker.com | sh
  else
    fail 'Сначала поставьте Docker: https://docs.docker.com/get-started/get-docker/' 'Please install Docker first: https://docs.docker.com/get-started/get-docker/' 'Спершу встановіть Docker: https://docs.docker.com/get-started/get-docker/'
  fi
fi
SUDO=
# Стандартный ввод — это сам скрипт: без /dev/null docker прочитал бы его остаток
dock() { $SUDO docker "$@" < /dev/null; }
if ! dock info > /dev/null 2>&1; then
  if [ "$(id -u)" != 0 ] && command -v sudo > /dev/null && sudo docker info > /dev/null 2>&1; then
    SUDO=sudo
  else
    fail 'Docker стоит, но не отвечает. Запустите его и повторите.' 'Docker is installed but not running. Start it and try again.' 'Docker встановлено, але він не відповідає. Запустіть його й повторіть.'
  fi
fi
dock compose version > /dev/null 2>&1 || fail 'Нужен Docker Compose версии 2: https://docs.docker.com/compose/install/' 'Docker Compose v2 is required: https://docs.docker.com/compose/install/' 'Потрібен Docker Compose версії 2: https://docs.docker.com/compose/install/'

mkdir -p "$DIR"
cd "$DIR"
umask 077

# ─── Уже стоит: обновление ───
if [ -f .env ]; then
  say "Обновляю $DIR" "Updating $DIR" "Оновлюю $DIR"
  # docker-compose.yml мог быть исправлен руками: прежний остаётся рядом
  get docker-compose.yml .compose.new
  if ! cmp -s .compose.new docker-compose.yml; then
    if [ -f docker-compose.yml ]; then
      cp docker-compose.yml docker-compose.old.yml
      say 'docker-compose.yml обновлён, прежний — docker-compose.old.yml. Свои правки держите в docker-compose.override.yml' 'docker-compose.yml is updated, the previous one is docker-compose.old.yml. Keep your changes in docker-compose.override.yml' 'docker-compose.yml оновлено, попередній — docker-compose.old.yml. Свої правки тримайте в docker-compose.override.yml'
    fi
  fi
  mv .compose.new docker-compose.yml
  dock compose pull
  if [ -n "$(dock compose ps -q db 2> /dev/null)" ]; then
    say 'Сохраняю копию базы…' 'Backing up the database…' 'Зберігаю копію бази…'
    dock compose exec -T db pg_dump -U dalyhub -Z 6 dalyhub > .dump.new
    mv .dump.new before-update.sql.gz
  fi
  dock compose up -d --wait --remove-orphans
  say 'Готово.' 'Done.' 'Готово.'
  exit 0
fi

# ─── Первый запуск ───
say 'DalyHub — один вход, друзья и пульт для DalyCinema и DalyWave.' 'DalyHub — one sign-in, friends and controls for DalyCinema and DalyWave.' 'DalyHub — один вхід, друзі й пульт для DalyCinema та DalyWave.'

port=8300
while curl -s -o /dev/null --max-time 2 "http://127.0.0.1:$port/" || [ $? -ne 7 ]; do port=$((port + 1)); [ $port -lt 8320 ] || fail 'Не нашёл свободного порта.' 'No free port found.' 'Не знайшов вільного порту.'; done
if [ "$(uname -s)" = Darwin ]; then ip=$(ipconfig getifaddr en0 2> /dev/null || ipconfig getifaddr en1 2> /dev/null || true); else ip=$(ip route get 1.1.1.1 2> /dev/null | sed -n 's/.* src \([0-9.]*\).*/\1/p'); [ -n "$ip" ] || ip=$(hostname -I 2> /dev/null | awk '{print $1}'); fi
if [ -n "${ADDRESS:-}" ]; then REPLY=$ADDRESS; else
  say 'Адрес, по которому будете открывать Хаб. Есть домен — впишите https://hub.example.com: сертификат сервер получит сам.' \
    'The address you will open. If you have a domain, enter https://hub.example.com: the server gets a certificate by itself.' \
    'Адреса, за якою відкриватимете Хаб. Є домен — впишіть https://hub.example.com: сертифікат сервер отримає сам.'
  ask 'Адрес' 'Address' 'Адреса' "http://${ip:-localhost}:$port"
fi
url=${REPLY%/}
case "$url" in http://* | https://*) ;; *.*[a-z]) url="https://$url" ;; *) url="http://$url" ;; esac
printf '%s' "$url" | LC_ALL=C grep -Eq '^https?://[A-Za-z0-9.-]+(:[0-9]+)?$' || fail "Не похоже на адрес: $url" "This is not an address: $url" "Не схоже на адресу: $url"

listen=$port profiles='' host='' network='' header=''
case "$url" in
  https://*:*) listen=127.0.0.1:$port ;;
  https://*)
    host=${url#https://}
    busy=
    for p in 80 443; do curl -s -o /dev/null --max-time 2 "http://127.0.0.1:$p/" && busy=1 || [ $? -eq 7 ] || busy=1; done
    listen=127.0.0.1:$port
    if [ -n "$busy" ]; then
      say "Порты 80 и 443 заняты: HTTPS оставляю вашему веб-серверу. Направьте $host на 127.0.0.1:$port" "Ports 80 and 443 are in use, so HTTPS is up to your web server. Point $host to 127.0.0.1:$port" "Порти 80 і 443 зайняті: HTTPS лишаю вашому вебсерверу. Спрямуйте $host на 127.0.0.1:$port"
    else
      profiles=https network=dalyhub header=x-real-ip
    fi
    ;;
  http://*:*) listen=${url##*:} ;;
  *) listen=80 ;;
esac

# Доступ к Docker равен доступу ко всему компьютеру: спрашиваем отдельно, а если спросить некого, не даём
docker=false gid=0 socket='' media=/srv/media
if [ "${WITH_DOCKER:-}" = 1 ] || { [ -z "${WITH_DOCKER:-}" ] && [ -n "$ASK${YES:-}" ] && agree 'Разрешить Хабу самому ставить и обновлять DalyCinema и DalyWave? Для этого он получит доступ к Docker, а это полный доступ к компьютеру' 'Let the Hub install and update DalyCinema and DalyWave by itself? It needs access to Docker, which means full access to this computer' 'Дозволити Хабу самому встановлювати й оновлювати DalyCinema та DalyWave? Для цього він отримає доступ до Docker, а це повний доступ до компʼютера'; }; then
  docker=true socket=/var/run/docker.sock
  # На Mac и Windows сокет внутри контейнера принадлежит root
  [ "$(uname -s)" != Linux ] || gid=$(stat -c %g "$socket" 2> /dev/null || echo 0)
  if [ -n "${MEDIA_DIR:-}" ]; then REPLY=$MEDIA_DIR; else ask 'Папка для фильмов и музыки' 'Folder for movies and music' 'Тека для фільмів і музики' "$DIR/media"; fi
  # shellcheck disable=SC2088
  case "$REPLY" in "~") media=$HOME ;; "~/"*) media=$HOME/${REPLY#"~/"} ;; /*) media=$REPLY ;; *) media=$DIR/$REPLY ;; esac
  case "$media" in *\'* | *:* | *'
'*) fail 'В пути к папке не должно быть кавычек и двоеточий.' 'The folder path must not contain quotes or colons.' 'У шляху до теки не має бути лапок і двокрапок.' ;; esac
  [ -d "$media" ] || { mkdir -p "$media" 2> /dev/null || fail "Не получилось создать папку $media" "Could not create $media" "Не вдалося створити теку $media"; chmod 755 "$media"; }
fi

code=$(secret 8)
get docker-compose.yml docker-compose.yml
cat > .env.new << END
# $(pick 'Настройки DalyHub. Все строки, которые можно добавить:' 'DalyHub settings. Every line you can add:' 'Налаштування DalyHub. Усі рядки, які можна додати:')
# https://github.com/$REPO/blob/main/.env.example
DALYHUB_PUBLIC_URL=$url
HTTP_PORT=$listen
COMPOSE_PROFILES=$profiles
DALYHUB_HOST=$host
DALYHUB_TRAEFIK_NETWORK=$network
DALYHUB_CLIENT_IP_HEADER=$header
DALYHUB_DOCKER=$docker
DOCKER_SOCKET=$socket
DOCKER_GID=$gid
DALYHUB_MEDIA_DIR='$media'
DALYHUB_SETUP_CODE=$code

# $(pick 'Не теряйте: этим ключом зашифрованы ключи входа и токены сервисов' 'Keep it safe: this key encrypts the sign-in keys and service tokens' 'Не загубіть: цим ключем зашифровано ключі входу й токени сервісів')
DALYHUB_SECRET_KEY=$(secret 32)
POSTGRES_PASSWORD=$(secret 32)
END
# Имя файл получает последним: прерванная установка начнётся сначала, а не прикинется обновлением
mv .env.new .env

say 'Скачиваю и запускаю, это пара минут…' 'Downloading and starting, this takes a couple of minutes…' 'Завантажую й запускаю, це кілька хвилин…'
dock compose up -d --wait || { dock compose logs --tail 30 app; fail "Не запустилось. Журнал — выше, настройки — в $DIR/.env" "It did not start. See the log above; the settings are in $DIR/.env" "Не запустилося. Журнал — вище, налаштування — у $DIR/.env"; }

say "
Готово. Откройте $url/setup?code=$code — там вы станете администратором.
Обновить потом: та же команда ещё раз. Настройки — в $DIR/.env" "
Done. Open $url/setup?code=$code to become the administrator.
To update later, run the same command again. Settings are in $DIR/.env" "
Готово. Відкрийте $url/setup?code=$code — там ви станете адміністратором.
Оновити потім: та сама команда ще раз. Налаштування — у $DIR/.env"
