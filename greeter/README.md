# Axia Greeter (experimental)

The Rust greeter uses GTK 4 and the greetd IPC protocol. Authentication and
account policy are handled by greetd and PAM. The optional `axia-de-greeter`
RPM installs the binary without enabling it. It has not yet been validated on
a real seat; do not replace an existing login service with this experiment.

`greetd.example.toml` is a non-installed example of the intended integration
through Cage. Its paths, account, VT and PAM policy need verification on the
target system; it is not a deployment script.

To build and stage the binary and documentation without changing the host:

```sh
bash greeter/stage.sh /absolute/path/to/staging-directory
```

This requires GTK 4 development packages, does not install or enable greetd or
Cage, and does not configure PAM. The staged example must not be activated
until the executable, account, session, VT, and recovery path have been tested
on the target machine.

See `TESTE-NOTEBOOK.md` for the temporary, non-boot test and recovery steps.

## Preview

On Linux with GTK 4 development files installed, run from the repository root:

```sh
cargo run --manifest-path rust/Cargo.toml --locked --offline -p axia-greeter -- --preview
cargo run --manifest-path rust/Cargo.toml --locked --offline -p axia-greeter -- --preview --background "$PWD/assets/wallpapers/horizons/lordos-eternal-dawn.jpg"
```

The preview simulates authentication locally and never connects to greetd or
starts a session. Use an absolute path with `--background` to preview another
image. Without one, the interface uses a gradient.

For a future system greeter, an explicitly chosen background must be readable
by its unprivileged service account and is visible before login. Private images
must not be copied to a shared location without the user's consent; this greeter
does not read user settings or copy any files. The selected wallpaper must
match the desktop's wallpaper for a consistent appearance. Per-user selection,
a safe sharing workflow, installation, and testing on a real graphical seat
remain to be implemented.

The desktop and greeter run in separate graphical sessions. A seamless
blur-to-desktop transition requires compositor/session handoff and is not yet
implemented.

## Tests

```sh
cargo test --manifest-path rust/Cargo.toml --locked --offline -p axia-greeter
```

The regular tests use local fake sockets and the preview worker is simulated.
An additional `#[ignore]` test can be run by `real-pam-test.sh` in a Linux
mount and PID namespace as root, using a real greetd binary and disposable PAM
accounts. It tests a wrong password, cancellation, retry, and execution of a
disposable session as the expected user. The script requires `unshare`, mount
permissions, a running WSLg Wayland display, Python 3 with libcrypt, PAM's Unix
module, and the compiled greeter test executable. It does not activate greetd
or change the host's login configuration:

```sh
cargo test --manifest-path rust/Cargo.toml --locked --offline -p axia-greeter --no-run
# Use the executable reported for src/main.rs by the preceding command.
sudo env AXIA_TEST_BINARY=/absolute/path/to/main-test-executable \
    AXIA_TEST_GREETD=/absolute/path/to/greetd \
    bash greeter/real-pam-test.sh
```

This exercises GTK widgets and real greetd/PAM in an isolated namespace, but
uses a marker program instead of the Axia desktop. It does not replace a full
test with a real VT, graphical seat, desktop session, and actual PAM policy.
