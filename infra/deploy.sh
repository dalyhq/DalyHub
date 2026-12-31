#!/bin/sh
# Выкладка своего Хаба на сервер, где 80 и 443 держит общий Traefik:
#   DEPLOY_HOST=user@host [SSH_KEY=~/.ssh/key] infra/deploy.sh
# Отправляется последний коммит, а не рабочая папка. Образ собирается на сервере, прежний остаётся как dalyhub:previous:
#   docker tag dalyhub:previous dalyhub:local && docker compose up -d
# Файл .env живёт только на сервере, скрипт его не создаёт и не трогает: образец — .env.example
set -eu
cd "$(dirname "$0")/.."
HOST="${DEPLOY_HOST:?укажите DEPLOY_HOST=user@host}"
DIR="${DEPLOY_DIR:-dalyhub}"
remote() { ssh -o BatchMode=yes ${SSH_KEY:+-i "$SSH_KEY"} "$HOST" "$@"; }

[ -z "$(git status --porcelain)" ] || { echo 'Есть незакоммиченные правки: они бы не уехали. Сначала коммит.' >&2; exit 1; }
remote "mkdir -p $DIR && test -f $DIR/.env" || { echo "На сервере нет $DIR/.env, образец — .env.example" >&2; exit 1; }
git archive --format=tar HEAD | remote "set -e; rm -rf $DIR/.next; mkdir $DIR/.next; tar -x -C $DIR/.next; cp $DIR/.env $DIR/.next/.env
  cd $DIR/.next; docker build -q -f infra/Dockerfile -t dalyhub:next . > /dev/null
  cd ..; find . -mindepth 1 -maxdepth 1 ! -name .env ! -name .next -exec rm -rf {} +; rm .next/.env; cp -a .next/. .; rm -rf .next
  if docker image inspect dalyhub:local > /dev/null 2>&1; then docker tag dalyhub:local dalyhub:previous; fi
  docker tag dalyhub:next dalyhub:local; docker rmi dalyhub:next > /dev/null
  docker compose up -d --no-build --remove-orphans --wait; docker compose ps"
