#!/bin/sh
set -eu
dbus-run-session -- sh -eu -c '
    "$1" &
    service=$!
    trap "kill $service 2>/dev/null || :" EXIT
    gdbus wait --session --timeout 10 org.freedesktop.FileManager1
    gdbus call --session --dest org.freedesktop.FileManager1 --object-path /org/freedesktop/FileManager1 \
        --method org.freedesktop.FileManager1.ShowItems "[\"file:///tmp/report%20name.pdf\"]" "" >/dev/null
    gdbus call --session --dest org.freedesktop.FileManager1 --object-path /org/freedesktop/FileManager1 \
        --method org.freedesktop.FileManager1.ShowFolders "[\"file:///tmp/example\"]" "" >/dev/null
    wait "$service"
    trap - EXIT
' sh "$1"
