//! Notifications of the desktop: an agent asks something, or it is done. A click brings its session to the front.

use crate::host::Send;

pub struct Notice {
    pub id: String,
    pub title: String,
    pub text: String,
    /// What the button says, on desktops that show one.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub open: &'static str,
}

/// Shows it. A click comes back as a message.
pub fn show(n: Notice, send: Send) {
    std::thread::spawn(move || sys::show(n, send));
}

/// Whoever looks at the window needs none of them any more.
pub fn clear() {
    sys::clear();
}

/// Straight to the notification service: with notify-send, Ubuntu lets nobody hear of a click.
#[cfg(target_os = "linux")]
mod sys {
    use super::Notice;
    use crate::host::{Msg, Send};
    use rustbus::connection::{ll_conn::DuplexConn, ll_conn::SendConn, Timeout};
    use rustbus::message_builder::{MarshalledMessage, MessageBuilder, MessageType};
    use std::collections::HashMap;
    use std::os::fd::AsRawFd;
    use std::sync::Mutex;

    const NAME: &str = "org.freedesktop.Notifications";

    #[derive(rustbus::Marshal, rustbus::Signature)]
    enum Hint<'a> {
        Text(&'a str),
    }

    /// One that is on the screen.
    struct Shown {
        /// The number of our call, until the answer brings the number of the notification.
        call: u32,
        n: u32,
        id: String,
        token: String,
    }
    static BUS: Mutex<Option<SendConn>> = Mutex::new(None);
    static SHOWN: Mutex<Vec<Shown>> = Mutex::new(vec![]);

    fn call(name: &str) -> MarshalledMessage {
        MessageBuilder::new().call(name).with_interface(NAME).on("/org/freedesktop/Notifications").at(NAME).build()
    }

    pub fn show(n: Notice, send: Send) {
        let _ = try_show(n, send);
    }
    fn try_show(n: Notice, send: Send) -> Option<()> {
        let mut bus = BUS.lock().unwrap();
        if bus.is_none() {
            *bus = Some(connect(send)?);
        }
        let c = bus.as_mut()?;
        // A session has only one, so the new one takes the place of the old.
        let mut shown = SHOWN.lock().unwrap();
        let old = shown.iter().position(|s| s.id == n.id).map_or(0, |i| shown.remove(i).n);
        // The text may hold what looks like markup.
        let text = n.text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let hints = HashMap::from([("desktop-entry", Hint::Text("synagy-code")), ("category", Hint::Text("im.received"))]);
        let mut m = call("Notify");
        m.body.push_param5("Synagy Code", old, "synagy-code", n.title.as_str(), text.as_str()).ok()?;
        m.body.push_param3(["default", n.open].as_slice(), hints, -1i32).ok()?;
        let call = c.send_message_write_all(&m).ok()?;
        shown.push(Shown { call, n: 0, id: n.id, token: String::new() });
        Some(())
    }

    /// Opens the way to the service, and listens for clicks from then on.
    fn connect(send: Send) -> Option<SendConn> {
        let mut c = DuplexConn::connect_to_bus(rustbus::get_session_bus_path().ok()?, false).ok()?;
        // Not for the programs that are started from here.
        unsafe { libc::fcntl(c.recv.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) };
        c.send_hello(Timeout::Duration(std::time::Duration::from_secs(2))).ok()?;
        c.send.send_message_write_all(&rustbus::standard_messages::add_match(&format!("type='signal',interface='{NAME}'"))).ok()?;
        let DuplexConn { send: out, recv: mut heard } = c;
        std::thread::spawn(move || {
            while let Ok(m) = heard.get_next_message(Timeout::Infinite) {
                if let Some(o) = hear(&m) {
                    send(o);
                }
            }
            // The service of the desktop is gone. The next notification tries it again.
            SHOWN.lock().unwrap().clear();
            *BUS.lock().unwrap() = None;
        });
        Some(out)
    }
    fn hear(m: &MarshalledMessage) -> Option<Msg> {
        let mut shown = SHOWN.lock().unwrap();
        let mut body = m.body.parser();
        if matches!(m.typ, MessageType::Reply | MessageType::Error) {
            let i = shown.iter().position(|s| s.n == 0 && Some(s.call) == m.dynheader.response_serial)?;
            match body.get::<u32>() {
                Ok(n) if m.typ == MessageType::Reply => shown[i].n = n,
                _ => drop(shown.remove(i)),
            }
            return None;
        }
        let n = body.get::<u32>().ok().filter(|n| *n > 0 && m.dynheader.interface.as_deref() == Some(NAME))?;
        let i = shown.iter().position(|s| s.n == n)?;
        match m.dynheader.member.as_deref()? {
            // What lets the window come to the front. It is sent before the click itself.
            "ActivationToken" => shown[i].token = body.get().ok()?,
            "ActionInvoked" => {
                let s = shown.remove(i);
                return Some(Msg::Open(s.id, s.token));
            }
            "NotificationClosed" => drop(shown.remove(i)),
            _ => {}
        }
        None
    }

    pub fn clear() {
        let mut bus = BUS.lock().unwrap();
        let Some(c) = bus.as_mut() else { return };
        for s in SHOWN.lock().unwrap().drain(..).filter(|s| s.n > 0) {
            let mut m = call("CloseNotification");
            if m.body.push_param(s.n).is_ok() {
                let _ = c.send_message_write_all(&m);
            }
        }
    }
}

/// The notification centre knows a program only by its bundle, so without one there are none.
#[cfg(target_os = "macos")]
mod sys {
    use super::Notice;
    use crate::host::{Msg, Send};
    use block2::{DynBlock, RcBlock};
    use objc2::rc::Retained;
    use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{define_class, msg_send, AnyThread};
    use objc2_foundation::{NSArray, NSBundle, NSError, NSString};
    use objc2_user_notifications::{UNAuthorizationOptions, UNMutableNotificationContent, UNNotificationRequest, UNNotificationResponse, UNUserNotificationCenter, UNUserNotificationCenterDelegate};
    use std::sync::{Mutex, OnceLock};

    static SEND: Mutex<Option<Send>> = Mutex::new(None);

    define_class!(
        // It has no state, so it may be used from anywhere.
        #[unsafe(super(NSObject))]
        #[name = "SynagyCodeNotices"]
        struct Clicks;

        unsafe impl NSObjectProtocol for Clicks {}
        unsafe impl UNUserNotificationCenterDelegate for Clicks {
            #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
            fn clicked(&self, _: &UNUserNotificationCenter, r: &UNNotificationResponse, done: &DynBlock<dyn Fn()>) {
                // Each one goes by the name of its session.
                let id = r.notification().request().identifier().to_string();
                if let Some(s) = SEND.lock().unwrap().clone() {
                    s(Msg::Open(id, String::new()));
                }
                done.call(());
            }
        }
    );

    fn centre() -> Option<Retained<UNUserNotificationCenter>> {
        NSBundle::mainBundle().bundleIdentifier()?;
        static CLICKS: OnceLock<usize> = OnceLock::new();
        let c = UNUserNotificationCenter::currentNotificationCenter();
        CLICKS.get_or_init(|| {
            let d: Retained<Clicks> = unsafe { msg_send![Clicks::alloc(), init] };
            c.setDelegate(Some(ProtocolObject::from_ref(&*d)));
            // The centre does not keep it, so it stays for as long as this program runs.
            Retained::into_raw(d) as usize
        });
        Some(c)
    }

    pub fn show(n: Notice, send: Send) {
        let Some(c) = centre() else { return };
        *SEND.lock().unwrap() = Some(send);
        // Asks the user the first time, and calls back at once after that.
        let then = RcBlock::new(move |yes: Bool, _: *mut NSError| {
            if !yes.as_bool() {
                return;
            }
            let what = UNMutableNotificationContent::new();
            what.setTitle(&NSString::from_str(&n.title));
            what.setBody(&NSString::from_str(&n.text));
            let r = UNNotificationRequest::requestWithIdentifier_content_trigger(&NSString::from_str(&n.id), &what, None);
            UNUserNotificationCenter::currentNotificationCenter().addNotificationRequest_withCompletionHandler(&r, None);
        });
        c.requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert, &then);
    }

    pub fn clear() {
        if SEND.lock().unwrap().is_none() {
            return;
        }
        if let Some(c) = centre() {
            c.removeAllDeliveredNotifications();
            c.removePendingNotificationRequestsWithIdentifiers(&NSArray::new());
        }
    }
}

#[cfg(windows)]
mod sys {
    use super::Notice;
    use crate::host::{Msg, Send};
    use crate::os;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::channel;
    use std::time::Duration;
    use tauri_winrt_notification::Toast;
    use windows::UI::Notifications::ToastNotificationManager;

    /// Windows shows the name of a program only if it knows it.
    const ME: &str = "SynagyCode.App";

    /// Whether there may be one in the list of Windows.
    static SHOWN: AtomicBool = AtomicBool::new(false);

    /// Takes them out of the list of Windows too.
    pub fn clear() {
        if SHOWN.swap(false, Ordering::Relaxed) {
            let _ = ToastNotificationManager::History().and_then(|h| h.ClearWithId(&ME.into()));
        }
    }

    pub fn show(n: Notice, send: Send) {
        let key = format!(r"HKCU\Software\Classes\AppUserModelId\{ME}");
        let icon = crate::config::cache().join("icon.png");
        if !icon.is_file() {
            let _ = std::fs::create_dir_all(crate::config::cache());
            let _ = std::fs::write(&icon, os::ICON);
        }
        for (name, value) in [("DisplayName", "Synagy Code".to_string()), ("IconUri", icon.display().to_string())] {
            let _ = os::command("reg").args(["add", &key, "/v", name, "/d", &value, "/f"]).output();
        }
        let (tx, rx) = channel();
        let gone = tx.clone();
        let t = Toast::new(ME).title(&n.title).text1(&n.text).sound(None);
        let t = t.on_activated(move |_| {
            let _ = tx.send(true);
            Ok(())
        });
        let t = t.on_dismissed(move |_| {
            let _ = gone.send(false);
            Ok(())
        });
        SHOWN.store(true, Ordering::Relaxed);
        // One that went into the list of notifications can still be clicked later.
        if t.show().is_ok() && rx.recv_timeout(Duration::from_secs(1800)) == Ok(true) {
            send(Msg::Open(n.id, String::new()));
        }
    }
}
