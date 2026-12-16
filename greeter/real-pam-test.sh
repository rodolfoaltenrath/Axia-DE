#!/usr/bin/env bash
# Destructive-looking mounts are confined to a new mount and PID namespace.
# This intentionally tests disposable accounts and PAM rules, never host logins.
set -euo pipefail

if [[ ${1:-} != --inside ]]; then
    [[ $(id -u) == 0 ]] || { echo 'Run this isolated test as root.' >&2; exit 1; }
    : "${AXIA_TEST_BINARY:?Set AXIA_TEST_BINARY to the greeter unit-test executable}"
    : "${AXIA_TEST_GREETD:?Set AXIA_TEST_GREETD to a greetd executable}"
    [[ -x $AXIA_TEST_BINARY && -x $AXIA_TEST_GREETD ]] || { echo 'Test executables are missing.' >&2; exit 1; }
    exec timeout 90 unshare --mount --pid --fork /bin/bash "$0" --inside
fi

mount --make-rprivate /
mount -t tmpfs -o mode=1777,size=32m tmpfs /tmp
mkdir -p /tmp/axia-pam-test/{pam,greeter-home,user-home}
chmod 1777 /tmp/axia-pam-test
cp "$AXIA_TEST_BINARY" /tmp/axia-pam-test/greeter-tests
chmod 755 /tmp/axia-pam-test/greeter-tests
chown 21001:21001 /tmp/axia-pam-test/greeter-home
chown 21002:21002 /tmp/axia-pam-test/user-home

cat > /tmp/axia-pam-test/passwd <<'EOF'
root:x:0:0:root:/root:/bin/sh
axia-greeter:x:21001:21001:Test greeter:/tmp/axia-pam-test/greeter-home:/bin/sh
axia-test:x:21002:21002:Test user:/tmp/axia-pam-test/user-home:/bin/sh
EOF
cat > /tmp/axia-pam-test/group <<'EOF'
root:x:0:
axia-greeter:x:21001:
axia-test:x:21002:
EOF
# This password is synthetic and exists only in the namespace's temporary RAM.
AXIA_GREETER_TEST_PASSWORD='axia-disposable-test-password'
export AXIA_GREETER_TEST_PASSWORD
python3 - <<'PY' > /tmp/axia-pam-test/shadow
import ctypes
import os
crypt = ctypes.CDLL('libcrypt.so.2').crypt
crypt.argtypes = [ctypes.c_char_p, ctypes.c_char_p]
crypt.restype = ctypes.c_char_p
hashed = crypt(os.environ['AXIA_GREETER_TEST_PASSWORD'].encode(), b'$6$axia-disposable$')
if not hashed or hashed.startswith(b'*'):
    raise SystemExit('Unable to create disposable password hash')
print('root:!:19000:0:99999:7:::')
print('axia-greeter:!:19000:0:99999:7:::')
print('axia-test:' + hashed.decode('ascii') + ':19000:0:99999:7:::')
PY
chmod 600 /tmp/axia-pam-test/shadow
cat > /tmp/axia-pam-test/pam/greetd-greeter <<'EOF'
auth required pam_permit.so
account required pam_permit.so
session required pam_permit.so
EOF
cat > /tmp/axia-pam-test/pam/greetd <<'EOF'
auth required pam_unix.so
account required pam_unix.so
session required pam_permit.so
EOF
mount --bind /tmp/axia-pam-test/passwd /etc/passwd
mount --bind /tmp/axia-pam-test/group /etc/group
mount --bind /tmp/axia-pam-test/shadow /etc/shadow
mount --bind /tmp/axia-pam-test/pam /etc/pam.d

# The fixed session path is a harmless marker script only inside this namespace.
mount -t tmpfs -o mode=755,size=2m tmpfs /usr/libexec
mkdir -p /usr/libexec/axia
cat > /usr/libexec/axia/fedora-session <<'EOF'
#!/bin/sh
id -u > /tmp/axia-pam-test/session-started
EOF
chmod 755 /usr/libexec/axia/fedora-session
cat > /tmp/axia-pam-test/greeter.sh <<'EOF'
#!/bin/sh
if [ -f /tmp/axia-pam-test/session-started ]; then sleep 60; exit; fi
export AXIA_GREETER_ISOLATED_TEST=1 AXIA_GREETER_TEST_USER=axia-test
export AXIA_GREETER_TEST_PASSWORD=axia-disposable-test-password
export XDG_RUNTIME_DIR=/mnt/wslg/runtime-dir WAYLAND_DISPLAY=wayland-0
export GDK_BACKEND=wayland GSK_RENDERER=cairo
exec /tmp/axia-pam-test/greeter-tests --ignored --exact tests::real_greetd_pam_through_ui --nocapture
EOF
chmod 755 /tmp/axia-pam-test/greeter.sh
cat > /tmp/axia-pam-test/config.toml <<'EOF'
[terminal]
vt = "none"
switch = false
[general]
source_profile = false
runfile = "/tmp/axia-pam-test/runfile"
[default_session]
command = "/bin/sh /tmp/axia-pam-test/greeter.sh"
user = "axia-greeter"
EOF

"$AXIA_TEST_GREETD" -c /tmp/axia-pam-test/config.toml -s /tmp/axia-pam-test/greetd.sock &
daemon_pid=$!
for _ in {1..75}; do
    if [[ -f /tmp/axia-pam-test/session-started ]]; then
        [[ $(cat /tmp/axia-pam-test/session-started) == 21002 ]] || { echo 'Unexpected session identity' >&2; exit 1; }
        echo 'SUCCESS: greetd/PAM authenticated and launched the disposable session as uid 21002.'
        kill "$daemon_pid" 2>/dev/null || true
        wait "$daemon_pid" 2>/dev/null || true
        exit 0
    fi
    kill -0 "$daemon_pid" 2>/dev/null || { echo 'greetd stopped unexpectedly' >&2; exit 1; }
    sleep 1
done
echo 'Timed out waiting for the disposable session.' >&2
exit 1
