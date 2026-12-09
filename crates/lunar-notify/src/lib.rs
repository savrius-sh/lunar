//! Desktop notifications through the freedesktop D-Bus service
//! (org.freedesktop.Notifications: dunst, mako, swaync, GNOME, KDE...).
//!
//! `Notifier::start` runs one D-Bus connection on its own thread. `show` puts up a
//! notification under a key (TDLib's notification id), `close` takes it down
//! again (read on another device). One chat has one notification: a new message
//! replaces it and lists the latest lines. Clicking one calls `on_click` with its
//! chat and, when the server sends one, an xdg-activation token: Wayland
//! compositors only let a window raise itself with that token. Servers with
//! inline replies (KDE Plasma, swaync) get a reply field; `on_reply` gets the text.

use std::collections::HashMap;

use futures_util::StreamExt;
use tokio::sync::mpsc;
use zbus::Variant;
use zbus::{Connection, MatchRule, MessageStream};

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// Lines of one chat's notification; older ones are counted, not shown.
const LINES: usize = 4;

pub struct Notice {
    /// Our id for it: TDLib's notification id.
    pub key: i32,
    pub chat_id: i64,
    pub title: String,
    pub body: String,
    /// Local picture (the chat's avatar), "" for the app icon.
    pub image: String,
    /// No sound (the chat or the message asks for a silent notification).
    pub silent: bool,
    /// Label of the reply field; "" for none.
    pub reply_label: String,
}

/// A clicked notification: which chat to open, and the activation token.
pub struct Click {
    pub chat_id: i64,
    pub title: String,
    pub token: Option<String>,
}

/// Text typed into a notification's reply field.
pub struct Reply {
    pub chat_id: i64,
    pub text: String,
}

enum Op {
    Show(Notice),
    Close(i32),
}

pub struct Notifier {
    ops: mpsc::UnboundedSender<Op>,
}

impl Notifier {
    pub fn start(on_click: impl Fn(Click) + Send + 'static, on_reply: impl Fn(Reply) + Send + 'static) -> Self {
        let (ops, rx) = mpsc::unbounded_channel();
        std::thread::Builder::new()
            .name("notifications".into())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("notification runtime");
                if let Err(e) = runtime.block_on(run(rx, on_click, on_reply)) {
                    eprintln!("lunar: notifications unavailable: {e}");
                }
            })
            .expect("notification thread");
        Notifier { ops }
    }

    pub fn show(&self, notice: Notice) {
        let _ = self.ops.send(Op::Show(notice));
    }

    pub fn close(&self, key: i32) {
        let _ = self.ops.send(Op::Close(key));
    }
}

/// One chat's notification: its server id and the messages in it.
struct Group {
    id: u32,
    title: String,
    lines: Vec<(i32, String)>,
}

impl Group {
    /// The latest lines, with how many came before them.
    fn body(&self) -> String {
        let skipped = self.lines.len().saturating_sub(LINES);
        let mut body: Vec<&str> = self.lines[skipped..].iter().map(|(_, line)| line.as_str()).collect();
        let more = format!("(+{skipped})");
        if skipped > 0 {
            body.insert(0, &more);
        }
        body.join("\n")
    }

    fn title(&self) -> String {
        if self.lines.len() > 1 { format!("{} ({})", self.title, self.lines.len()) } else { self.title.clone() }
    }
}

async fn run(
    mut ops: mpsc::UnboundedReceiver<Op>,
    on_click: impl Fn(Click),
    on_reply: impl Fn(Reply),
) -> zbus::Result<()> {
    let connection = Connection::session().await?;
    let rule = MatchRule::try_from("type='signal',interface='org.freedesktop.Notifications'")?;
    let mut signals = MessageStream::for_match_rule(rule, &connection, None).await?;
    let can_reply = capabilities(&connection).await.iter().any(|c| c == "inline-reply");

    let mut groups: HashMap<i64, Group> = HashMap::new();
    // Sent just before ActionInvoked for the same notification.
    let mut tokens: HashMap<u32, String> = HashMap::new();
    let chat_of = |groups: &HashMap<i64, Group>, id: u32| groups.iter().find(|(_, g)| g.id == id).map(|(chat, _)| *chat);

    loop {
        tokio::select! {
            op = ops.recv() => match op {
                None => return Ok(()),
                Some(Op::Show(notice)) => {
                    let group = groups.entry(notice.chat_id).or_insert_with(|| Group { id: 0, title: String::new(), lines: Vec::new() });
                    group.title = notice.title.clone();
                    group.lines.push((notice.key, notice.body.clone()));
                    let reply = if can_reply { notice.reply_label.as_str() } else { "" };
                    match notify(&connection, group, &notice, reply).await {
                        Ok(id) => group.id = id,
                        Err(e) => eprintln!("lunar: notification failed: {e}"),
                    }
                }
                Some(Op::Close(key)) => {
                    let Some(chat) = groups.iter().find(|(_, g)| g.lines.iter().any(|(k, _)| *k == key)).map(|(c, _)| *c) else { continue };
                    let group = groups.get_mut(&chat).unwrap();
                    group.lines.retain(|(k, _)| *k != key);
                    // Read elsewhere: the notification goes once nothing in it is new.
                    if group.lines.is_empty() {
                        let id = group.id;
                        groups.remove(&chat);
                        close(&connection, id).await;
                    }
                }
            },
            Some(Ok(message)) = signals.next() => {
                let header = message.header();
                let Some(member) = header.member() else { continue };
                match member.as_str() {
                    "ActivationToken" => {
                        if let Ok((id, token)) = message.body().deserialize::<(u32, String)>() {
                            tokens.insert(id, token);
                        }
                    }
                    "ActionInvoked" => {
                        let Ok((id, action)) = message.body().deserialize::<(u32, String)>() else { continue };
                        // "inline-reply" itself only opens the field.
                        if action != "default" {
                            continue;
                        }
                        if let Some(chat) = chat_of(&groups, id) {
                            let group = groups.remove(&chat).unwrap();
                            on_click(Click { chat_id: chat, title: group.title, token: tokens.remove(&id) });
                            close(&connection, id).await;
                        }
                    }
                    "NotificationReplied" => {
                        let Ok((id, text)) = message.body().deserialize::<(u32, String)>() else { continue };
                        if let Some(chat) = chat_of(&groups, id) {
                            groups.remove(&chat);
                            if !text.trim().is_empty() {
                                on_reply(Reply { chat_id: chat, text });
                            }
                            close(&connection, id).await;
                        }
                    }
                    "NotificationClosed" => {
                        if let Ok((id, _reason)) = message.body().deserialize::<(u32, u32)>() {
                            if let Some(chat) = chat_of(&groups, id) {
                                groups.remove(&chat);
                            }
                            tokens.remove(&id);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

async fn capabilities(connection: &Connection) -> Vec<String> {
    match connection.call_method(Some(SERVICE), PATH, Some(SERVICE), "GetCapabilities", &()).await {
        Ok(reply) => reply.body().deserialize::<Vec<String>>().unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

async fn close(connection: &Connection, id: u32) {
    let _ = connection.call_method(Some(SERVICE), PATH, Some(SERVICE), "CloseNotification", &(id,)).await;
}

/// Shows the group's notification, replacing the one already up.
async fn notify(connection: &Connection, group: &Group, notice: &Notice, reply_label: &str) -> zbus::Result<u32> {
    let mut hints: HashMap<&str, Variant> = HashMap::new();
    hints.insert("desktop-entry", Variant::from("lunar"));
    hints.insert("category", Variant::from("im.received"));
    if !notice.image.is_empty() {
        hints.insert("image-path", Variant::from(notice.image.as_str()));
    }
    if notice.silent {
        hints.insert("suppress-sound", Variant::from(true));
    }
    // "default" is the click on the notification itself.
    let mut actions = vec!["default", "Open"];
    if !reply_label.is_empty() {
        actions.extend(["inline-reply", reply_label]);
    }
    let title = group.title();
    let body = group.body();
    let reply = connection
        .call_method(
            Some(SERVICE),
            PATH,
            Some(SERVICE),
            "Notify",
            &("Lunar", group.id, "", title.as_str(), body.as_str(), actions, hints, -1i32),
        )
        .await?;
    reply.body().deserialize::<u32>()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Puts up a real notification for 3 seconds, then closes it:
    /// `cargo test notify -- --ignored`.
    #[test]
    #[ignore]
    fn shows_and_closes() {
        let notifier = Notifier::start(
            |click| println!("clicked chat {}", click.chat_id),
            |reply| println!("reply to {}: {}", reply.chat_id, reply.text),
        );
        notifier.show(Notice {
            key: 1,
            chat_id: 42,
            title: "Lunar".into(),
            body: "Test notification".into(),
            image: String::new(),
            silent: true,
            reply_label: "Reply".into(),
        });
        std::thread::sleep(std::time::Duration::from_secs(3));
        notifier.close(1);
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}

#[cfg(test)]
mod group_tests {
    use super::*;

    #[test]
    fn body_keeps_the_latest_lines() {
        let mut group = Group { id: 1, title: "Chat".into(), lines: Vec::new() };
        group.lines.push((1, "a".into()));
        assert_eq!(group.title(), "Chat");
        assert_eq!(group.body(), "a");
        for (key, line) in [(2, "b"), (3, "c"), (4, "d"), (5, "e"), (6, "f")] {
            group.lines.push((key, line.into()));
        }
        assert_eq!(group.title(), "Chat (6)");
        assert_eq!(group.body(), "(+2)\nc\nd\ne\nf");
    }
}
