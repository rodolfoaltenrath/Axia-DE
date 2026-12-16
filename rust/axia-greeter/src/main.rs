use axia_greeter::Client;
use gtk::{gdk, glib, prelude::*};
use gtk4 as gtk;
use serde_json::{json, Value};
use std::{cell::Cell, env, path::Path, rc::Rc, sync::mpsc, thread, time::Duration};

enum Job {
    Create(String),
    Answer(Option<String>),
    Start,
    Cancel,
}

struct ResultMessage {
    operation: &'static str,
    reply: Result<Value, String>,
}

fn worker(preview: bool, rx: mpsc::Receiver<Job>, tx: mpsc::Sender<ResultMessage>) {
    let mut client: Option<Client> = None;
    for job in rx {
        let operation = match &job {
            Job::Create(_) => "create",
            Job::Answer(_) => "answer",
            Job::Start => "start",
            Job::Cancel => "cancel",
        };
        let reply = if preview {
            match job {
                Job::Create(_) => Ok(
                    json!({"type":"auth_message","auth_message_type":"secret","auth_message":"Senha"}),
                ),
                _ => Ok(json!({"type":"success"})),
            }
        } else {
            (|| -> std::io::Result<Value> {
                match job {
                    Job::Create(username) => {
                        // A previous failed or interrupted attempt must release its session first.
                        if let Some(mut previous) = client.take() {
                            let _ = previous.cancel();
                        }
                        let path = env::var_os("GREETD_SOCK")
                            .ok_or_else(|| std::io::Error::other("missing greetd socket"))?;
                        let mut conn = Client::connect(Path::new(&path))?;
                        let reply = conn.create(&username)?;
                        client = Some(conn);
                        Ok(reply)
                    }
                    Job::Answer(answer) => client
                        .as_mut()
                        .ok_or_else(|| std::io::Error::other("no login session"))?
                        .answer(answer.as_deref()),
                    Job::Start => client
                        .as_mut()
                        .ok_or_else(|| std::io::Error::other("no login session"))?
                        .start(),
                    Job::Cancel => client
                        .as_mut()
                        .ok_or_else(|| std::io::Error::other("no login session"))?
                        .cancel(),
                }
            })()
            .map_err(|_| "Não foi possível conectar ao serviço de login.".to_owned())
        };
        let rejected = reply
            .as_ref()
            .ok()
            .and_then(|v| v.get("type"))
            .and_then(Value::as_str)
            == Some("error");
        if rejected && operation != "cancel" {
            if let Some(conn) = client.as_mut() {
                let _ = conn.cancel();
            }
        }
        if reply.is_err() || operation == "cancel" || rejected {
            client = None;
        }
        if tx.send(ResultMessage { operation, reply }).is_err() {
            break;
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Username,
    Secret,
    Visible,
    Notice,
    Done,
}

struct Ui {
    app: gtk::Application,
    title: gtk::Label,
    hint: gtk::Label,
    status: gtk::Label,
    entry: gtk::Entry,
    secret: gtk::PasswordEntry,
    enter: gtk::Button,
    back: gtk::Button,
    state: Cell<State>,
    pending: Cell<bool>,
    preview: bool,
    sender: mpsc::Sender<Job>,
}

impl Ui {
    fn send(&self, job: Job) {
        if self.pending.replace(true) {
            return;
        }
        self.enter.set_sensitive(false);
        self.back.set_sensitive(false);
        self.entry.set_sensitive(false);
        self.secret.set_sensitive(false);
        if self.sender.send(job).is_err() {
            self.fail("O serviço de login não está disponível.");
        }
    }
    fn submit(&self) {
        if self.pending.get() {
            return;
        }
        match self.state.get() {
            State::Username => {
                let name = self.entry.text().trim().to_string();
                if name.is_empty() {
                    self.status.set_text("Informe seu usuário.");
                    return;
                }
                self.title.set_text(&name);
                self.status.set_text("");
                self.send(Job::Create(name));
            }
            State::Secret => {
                let answer = self.secret.text().to_string();
                self.secret.set_text("");
                self.send(Job::Answer(Some(answer)));
            }
            State::Visible => {
                let answer = self.entry.text().to_string();
                self.entry.set_text("");
                self.send(Job::Answer(Some(answer)));
            }
            State::Notice => self.send(Job::Answer(None)),
            State::Done => (),
        }
    }
    fn reset(&self) {
        self.pending.set(false);
        self.state.set(State::Username);
        self.title.set_text("Bem-vindo ao Axia");
        self.hint.set_text("Informe seu usuário para entrar");
        self.entry.set_text("");
        self.entry.set_visible(true);
        self.entry.set_sensitive(true);
        self.secret.set_text("");
        self.secret.set_visible(false);
        self.secret.set_sensitive(true);
        self.enter.set_label("Continuar");
        self.enter.set_sensitive(true);
        self.back.set_visible(false);
        self.back.set_sensitive(true);
        self.entry.grab_focus();
    }
    fn fail(&self, message: &str) {
        self.reset();
        self.status.set_text(message);
    }
    fn receive(&self, msg: ResultMessage) {
        self.pending.set(false);
        self.enter.set_sensitive(true);
        self.back.set_sensitive(true);
        self.entry.set_sensitive(true);
        self.secret.set_sensitive(true);
        let reply = match msg.reply {
            Ok(reply) => reply,
            Err(error) => {
                self.fail(&error);
                return;
            }
        };
        let kind = reply.get("type").and_then(Value::as_str).unwrap_or("");
        match (msg.operation, kind) {
            ("cancel", "success") => self.reset(),
            (_, "error") => self.fail(
                if reply.get("error_type").and_then(Value::as_str) == Some("auth_error") {
                    "Não foi possível autenticar. Confira seus dados e tente novamente."
                } else {
                    "O serviço de login não conseguiu concluir a operação."
                },
            ),
            ("start", "success") if self.preview => {
                self.state.set(State::Done);
                self.status
                    .set_text("Prévia concluída: nenhuma sessão foi iniciada.");
                self.enter.set_sensitive(false);
            }
            ("start", "success") => self.app.quit(),
            ("create" | "answer", "success") => self.send(Job::Start),
            ("create" | "answer", "auth_message") => {
                let message = reply.get("auth_message").and_then(Value::as_str);
                let kind = reply.get("auth_message_type").and_then(Value::as_str);
                match (kind, message) {
                    (Some("secret" | "visible"), Some(message)) => {
                        let secret = kind == Some("secret");
                        self.state.set(if secret {
                            State::Secret
                        } else {
                            State::Visible
                        });
                        self.hint.set_text(message);
                        self.entry.set_text("");
                        self.secret.set_text("");
                        self.entry.set_visible(!secret);
                        self.secret.set_visible(secret);
                        self.enter.set_label("Entrar");
                        self.back.set_visible(true);
                        if secret {
                            self.secret.grab_focus();
                        } else {
                            self.entry.grab_focus();
                        }
                    }
                    (Some("info" | "error"), Some(message)) => {
                        self.state.set(State::Notice);
                        self.status.set_text(message);
                        self.hint.set_text("Mensagem do serviço de login");
                        self.entry.set_visible(false);
                        self.secret.set_visible(false);
                        self.enter.set_label("Continuar");
                        self.back.set_visible(true);
                        self.enter.grab_focus();
                    }
                    _ => self.fail("O serviço de login enviou uma resposta inválida."),
                }
            }
            _ => self.fail("O serviço de login enviou uma resposta inesperada."),
        }
    }
}

fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class(class);
    label.set_wrap(true);
    label.set_max_width_chars(38);
    label
}

fn build(app: &gtk::Application, preview: bool, background: Option<String>) {
    let provider = gtk::CssProvider::new();
    provider.load_from_data(include_str!("style.css"));
    gtk::style_context_add_provider_for_display(
        &gdk::Display::default().expect("display"),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Axia Greeter")
        .default_width(900)
        .default_height(650)
        .build();
    let overlay = gtk::Overlay::new();
    if let Some(path) = background {
        match wallpaper::Wallpaper::new(&path) {
            Ok(wallpaper) => overlay.set_child(Some(&wallpaper)),
            Err(_) => {
                eprintln!("Não foi possível carregar o papel de parede; usando o fundo padrão.")
            }
        }
    }
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 8);
    outer.set_margin_top(24);
    outer.set_margin_bottom(24);
    outer.append(&label("✦  Axia DE", "brand"));
    let clock = label("", "clock");
    let date = label("", "date");
    outer.append(&clock);
    outer.append(&date);
    let update = move || {
        if let Ok(now) = glib::DateTime::now_local() {
            if let Ok(text) = now.format("%H:%M") {
                clock.set_text(&text);
            }
            if let Ok(text) = now.format("%A, %d de %B de %Y") {
                date.set_text(&text);
            }
        }
        glib::ControlFlow::Continue
    };
    update();
    glib::timeout_add_seconds_local(30, update);
    let center = gtk::Box::new(gtk::Orientation::Vertical, 0);
    center.set_vexpand(true);
    center.set_valign(gtk::Align::Center);
    center.set_halign(gtk::Align::Center);
    let card = gtk::Box::new(gtk::Orientation::Vertical, 14);
    card.add_css_class("card");
    card.set_size_request(360, -1);
    let avatar = label("A", "avatar");
    avatar.set_halign(gtk::Align::Center);
    card.append(&avatar);
    let title = label("Bem-vindo ao Axia", "title");
    card.append(&title);
    let hint = label("Informe seu usuário para entrar", "hint");
    card.append(&hint);
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("Usuário"));
    card.append(&entry);
    let secret = gtk::PasswordEntry::new();
    secret.set_placeholder_text(Some("Senha"));
    secret.set_show_peek_icon(false);
    secret.set_visible(false);
    card.append(&secret);
    let status = label(
        if preview {
            "Prévia: nenhum login será realizado"
        } else {
            ""
        },
        "hint",
    );
    card.append(&status);
    let enter = gtk::Button::with_label("Continuar");
    enter.add_css_class("primary");
    card.append(&enter);
    let back = gtk::Button::with_label("Trocar usuário");
    back.add_css_class("secondary");
    back.set_visible(false);
    card.append(&back);
    center.append(&card);
    outer.append(&center);
    overlay.add_overlay(&outer);
    window.set_child(Some(&overlay));
    let (sender, jobs) = mpsc::channel();
    let (results, receiver) = mpsc::channel();
    thread::spawn(move || worker(preview, jobs, results));
    let ui = Rc::new(Ui {
        app: app.clone(),
        title,
        hint,
        status,
        entry: entry.clone(),
        secret: secret.clone(),
        enter: enter.clone(),
        back: back.clone(),
        state: Cell::new(State::Username),
        pending: Cell::new(false),
        preview,
        sender,
    });
    {
        let ui = ui.clone();
        enter.connect_clicked(move |_| ui.submit());
    }
    {
        let ui = ui.clone();
        entry.connect_activate(move |_| ui.submit());
    }
    {
        let ui = ui.clone();
        secret.connect_activate(move |_| ui.submit());
    }
    {
        let ui = ui.clone();
        back.connect_clicked(move |_| {
            if !ui.pending.get() {
                if ui.state.get() == State::Done {
                    ui.reset();
                } else {
                    ui.send(Job::Cancel);
                }
            }
        });
    }
    glib::timeout_add_local(Duration::from_millis(30), move || {
        while let Ok(message) = receiver.try_recv() {
            ui.receive(message);
        }
        glib::ControlFlow::Continue
    });
    if !preview {
        window.fullscreen();
    }
    window.present();
    entry.grab_focus();
}

mod wallpaper;

fn main() {
    let mut preview = false;
    let mut background = None;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--preview" => preview = true,
            "--background" => {
                background = args.next();
                if background
                    .as_ref()
                    .is_none_or(|path| !Path::new(path).is_absolute())
                {
                    eprintln!("--background exige um caminho absoluto");
                    std::process::exit(2);
                }
            }
            "--help" => {
                println!("Uso: axia-greeter [--preview] [--background CAMINHO_ABSOLUTO]");
                return;
            }
            _ => {
                eprintln!("Argumento desconhecido: {arg}");
                std::process::exit(2);
            }
        }
    }
    let app = gtk::Application::builder()
        .application_id("org.axia.Greeter")
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| build(app, preview, background.clone()));
    app.run_with_args::<&str>(&[]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_authentication_cancels_session_before_retry() {
        use std::io::{Read, Write};
        use std::os::unix::net::{UnixListener, UnixStream};

        fn read(stream: &mut UnixStream) -> Value {
            let mut header = [0; 4];
            stream.read_exact(&mut header).unwrap();
            let mut bytes = vec![0; u32::from_ne_bytes(header) as usize];
            stream.read_exact(&mut bytes).unwrap();
            serde_json::from_slice(&bytes).unwrap()
        }
        fn send(stream: &mut UnixStream, value: Value) {
            let bytes = serde_json::to_vec(&value).unwrap();
            stream
                .write_all(&(bytes.len() as u32).to_ne_bytes())
                .unwrap();
            stream.write_all(&bytes).unwrap();
        }
        let path = env::temp_dir().join(format!("axia-greeter-retry-{}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        let socket_path = path.join("socket");
        let listener = UnixListener::bind(&socket_path).unwrap();
        let server = thread::spawn(move || {
            let (mut first, _) = listener.accept().unwrap();
            assert_eq!(read(&mut first)["type"], "create_session");
            send(
                &mut first,
                json!({"type":"auth_message","auth_message_type":"secret","auth_message":"Password"}),
            );
            assert_eq!(read(&mut first)["type"], "post_auth_message_response");
            send(
                &mut first,
                json!({"type":"error","error_type":"auth_error"}),
            );
            assert_eq!(read(&mut first)["type"], "cancel_session");
            send(&mut first, json!({"type":"success"}));
            let (mut second, _) = listener.accept().unwrap();
            assert_eq!(read(&mut second)["type"], "create_session");
            send(
                &mut second,
                json!({"type":"auth_message","auth_message_type":"secret","auth_message":"Password"}),
            );
        });
        env::set_var("GREETD_SOCK", &socket_path);
        let (jobs, rx) = mpsc::channel();
        let (tx, replies) = mpsc::channel();
        let worker_thread = thread::spawn(move || worker(false, rx, tx));
        jobs.send(Job::Create("alice".into())).unwrap();
        assert_eq!(
            replies
                .recv_timeout(Duration::from_secs(3))
                .unwrap()
                .reply
                .unwrap()["type"],
            "auth_message"
        );
        jobs.send(Job::Answer(Some("incorrect".into()))).unwrap();
        assert_eq!(
            replies
                .recv_timeout(Duration::from_secs(3))
                .unwrap()
                .reply
                .unwrap()["type"],
            "error"
        );
        jobs.send(Job::Create("alice".into())).unwrap();
        assert_eq!(
            replies
                .recv_timeout(Duration::from_secs(3))
                .unwrap()
                .reply
                .unwrap()["type"],
            "auth_message"
        );
        drop(jobs);
        worker_thread.join().unwrap();
        server.join().unwrap();
        env::remove_var("GREETD_SOCK");
        std::fs::remove_file(socket_path).unwrap();
        std::fs::remove_dir(path).unwrap();
    }

    /// Run only inside the isolated greetd/PAM harness; the credentials and
    /// session command there belong exclusively to the disposable test.
    #[test]
    #[ignore = "requires the isolated real-greetd PAM harness"]
    fn real_greetd_pam_through_ui() {
        assert_eq!(env::var("AXIA_GREETER_ISOLATED_TEST").as_deref(), Ok("1"));
        let username = env::var("AXIA_GREETER_TEST_USER").expect("test username");
        let password = env::var("AXIA_GREETER_TEST_PASSWORD").expect("test password");
        gtk::init().expect("graphical display required");
        let (sender, jobs) = mpsc::channel();
        let (replies, receiver) = mpsc::channel();
        let worker_thread = thread::spawn(move || worker(false, jobs, replies));
        let ui = Ui {
            app: gtk::Application::new(None::<&str>, gtk::gio::ApplicationFlags::NON_UNIQUE),
            title: gtk::Label::new(None),
            hint: gtk::Label::new(None),
            status: gtk::Label::new(None),
            entry: gtk::Entry::new(),
            secret: gtk::PasswordEntry::new(),
            enter: gtk::Button::new(),
            back: gtk::Button::new(),
            state: Cell::new(State::Username),
            pending: Cell::new(false),
            preview: false,
            sender,
        };
        let receive = || {
            receiver
                .recv_timeout(Duration::from_secs(15))
                .expect("greetd response")
        };

        // A rejected password must never lead to a start request.
        ui.entry.set_text(&username);
        ui.submit();
        ui.receive(receive());
        assert!(
            ui.state.get() == State::Secret,
            "expected PAM password prompt"
        );
        ui.secret.set_text("wrong-test-password");
        ui.submit();
        let failure = receive();
        assert_eq!(failure.reply.as_ref().unwrap()["error_type"], "auth_error");
        ui.receive(failure);
        assert!(ui.state.get() == State::Username);

        // Cancel an in-progress attempt, then authenticate afresh.
        ui.entry.set_text(&username);
        ui.submit();
        let retry = receive();
        ui.receive(retry);
        assert!(ui.state.get() == State::Secret);
        ui.send(Job::Cancel);
        ui.receive(receive());
        assert!(ui.state.get() == State::Username);
        ui.entry.set_text(&username);
        ui.submit();
        ui.receive(receive());
        assert!(ui.state.get() == State::Secret);
        ui.secret.set_text(&password);
        ui.submit();
        ui.receive(receive());
        let start = receive();
        assert_eq!(start.operation, "start");
        assert_eq!(start.reply.as_ref().unwrap()["type"], "success");
        // greetd starts the test session after this greeter process exits.
        drop(ui);
        worker_thread.join().expect("worker shutdown");
    }

    #[test]
    fn interface_waits_for_notice_and_clears_secret() {
        if gtk::init().is_err() {
            eprintln!("GTK display unavailable; interface test skipped");
            return;
        }
        let (sender, jobs) = mpsc::channel();
        let ui = Ui {
            app: gtk::Application::new(None::<&str>, gtk::gio::ApplicationFlags::NON_UNIQUE),
            title: gtk::Label::new(None),
            hint: gtk::Label::new(None),
            status: gtk::Label::new(None),
            entry: gtk::Entry::new(),
            secret: gtk::PasswordEntry::new(),
            enter: gtk::Button::new(),
            back: gtk::Button::new(),
            state: Cell::new(State::Username),
            pending: Cell::new(false),
            preview: true,
            sender,
        };
        ui.entry.set_text("alice");
        ui.submit();
        assert!(matches!(jobs.try_recv(), Ok(Job::Create(_))));
        ui.receive(ResultMessage { operation: "create", reply: Ok(json!({"type":"auth_message","auth_message_type":"info","auth_message":"Leia esta mensagem"})) });
        assert!(ui.state.get() == State::Notice);
        assert!(jobs.try_recv().is_err());
        ui.submit();
        assert!(matches!(jobs.try_recv(), Ok(Job::Answer(None))));
        ui.receive(ResultMessage {
            operation: "answer",
            reply: Ok(
                json!({"type":"auth_message","auth_message_type":"secret","auth_message":"Senha"}),
            ),
        });
        assert!(ui.state.get() == State::Secret);
        ui.secret.set_text("example");
        ui.submit();
        assert_eq!(ui.secret.text(), "");
        assert!(matches!(jobs.try_recv(), Ok(Job::Answer(Some(_)))));
    }

    #[test]
    fn preview_worker_never_needs_greetd() {
        let (tx, rx) = mpsc::channel();
        let (results, replies) = mpsc::channel();
        let handle = thread::spawn(move || worker(true, rx, results));
        tx.send(Job::Create("alice".to_owned())).unwrap();
        assert_eq!(
            replies
                .recv_timeout(Duration::from_secs(2))
                .unwrap()
                .reply
                .unwrap()["auth_message_type"],
            "secret"
        );
        tx.send(Job::Answer(Some("example".to_owned()))).unwrap();
        assert_eq!(
            replies
                .recv_timeout(Duration::from_secs(2))
                .unwrap()
                .reply
                .unwrap()["type"],
            "success"
        );
        tx.send(Job::Start).unwrap();
        assert_eq!(
            replies
                .recv_timeout(Duration::from_secs(2))
                .unwrap()
                .reply
                .unwrap()["type"],
            "success"
        );
        drop(tx);
        handle.join().unwrap();
    }
}
