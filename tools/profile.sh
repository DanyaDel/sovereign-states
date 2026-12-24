#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../minecraft-mod"
../devpack/prepare.sh
./gradlew build
profile=$(mktemp -d "$PWD/build/profile-XXXXXXXX")
mkdir "$profile/mods"
touch "$profile/.isolated-probe"
if [[ ${1:-normal} != --load-base ]]; then cp run/mods/*.jar "$profile/mods/"; fi
if [[ ${1:-normal} == --load-* ]]; then touch "$profile/.npc-load"; fi
if [[ ${1:-normal} == --baseline || ${1:-normal} == --load-base || ${1:-normal} == --load-pack ]]; then
    touch "$profile/.baseline"
else
    cp build/libs/sovereign-states-0.3.0.jar "$profile/mods/"
fi
if [[ ${1:-normal} == --pause ]]; then touch "$profile/.pause-test"; fi
if [[ ${1:-normal} == --map* ]]; then touch "$profile/.map-test"; fi
if [[ ${1:-normal} == --terrain ]]; then touch "$profile/.terrain"; fi
if [[ ${1:-normal} == --factory ]]; then touch "$profile/.terrain" "$profile/.factory"; fi
if [[ ${1:-normal} == --society ]]; then touch "$profile/.society"; fi
if [[ ${1:-normal} == --map-ru || ${SOVEREIGN_TEST_RU:-} == 1 ]]; then printf "version:3955\nlang:ru_ru\n" >"$profile/options.txt"; fi
if [[ ${1:-normal} == --factory && -n ${SOVEREIGN_TEST_HALT_SALE:-} ]]; then
    echo "$SOVEREIGN_TEST_HALT_SALE" >"$profile/.halt-sale"
fi
echo "$profile"
timeout 200 ./gradlew -PprofileDir="$profile" runClient 2>&1 | tee "$profile/client.log" | python3 ../tools/profile_check.py "$profile" "${1:-normal}"
