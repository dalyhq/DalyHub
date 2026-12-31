#!/bin/sh
# Снимки всех экранов: design/tools/shots.sh a | b | c | d [размеры]   (сервер на 4300 уже запущен: make design)
# Только часть экранов: ONLY=home,apps design/tools/shots.sh a
# Снимает tools/shot.mjs из DalyWave; полные страницы — «-full», один экран — без суффикса.
set -e
cd "$(dirname "$0")/.."
OUT="$PWD/shots"; TOOL="$PWD/../../../DalyWave"; d=$1; sizes=${2:-phone,desktop}; theme=${3:-dark}
URL="http://localhost:4300/directions/$d/"
# Экраны независимы, поэтому снимаются по шесть сразу
n=0
# На снимке всей страницы нижняя панель телефона встала бы посередине — прячем
FULL="document.head.insertAdjacentHTML('beforeend','<style>[data-bar]{display:none!important}</style>')"
s() { name=$1; route=$2; shift 2; n=$((n + 1)); [ $((n % 6)) -eq 1 ] && wait
  [ -n "$ONLY" ] && case ",$ONLY," in *",$name,"*) ;; *) n=$((n - 1)); return 0;; esac
  (cd "$TOOL" && bun tools/shot.mjs "$URL" --routes "$route" --sizes "$sizes" --dpr 1.5 --out "$OUT/$d" --name "$name" --theme "$theme" "$@") & }
A='DHCore.A'
s login login --wait 900
s login-password login --eval "$A.login('password')"
s tv tv --wait 900
s tv-ok tv --eval "$A.tvfill()" --wait 2000
s tv-error tv --eval "DHCore.S.tv.digits='000000';$A.tvcheck()" --wait 1500
s home home --wait 1500
s home-wave home --eval "$A.focus('wave')" --wait 1500
[ "$d" = c ] && s home-photos home --eval "$A.light('photos')" --wait 1500
[ "$d" = d ] && for o in cinema wave photos; do s home-$o home --full --eval "$A.only('$o')" --wait 1500; done
s home-private private --full --eval "$A.join('jazz');$FULL" --wait 4200
s home-full home --full --eval "$FULL" --wait 1500
s menu home --eval "$A.menu()" --wait 900
s search search --wait 1200
s search-link search --eval "innerWidth<760&&$A.run()" --wait 1200
s apps apps --full --eval "$FULL" --wait 900
s services services --full --eval "$FULL" --wait 700
s services-wave services --full --eval "$A.service('wave');$FULL"
s people people --full --eval "$FULL" --wait 900
s agent agent --full --eval "$FULL"
s storage storage --full --eval "$FULL"
s pair pair
s pair-done pair --eval "$A.answer()" --wait 3400
s pair-docker pair --eval "$A.pairtab('docker')"
s invite invite
wait
