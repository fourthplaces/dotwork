//! Files the system hands the app: a project double-clicked in Finder, dropped on the Dock icon
//! or sent with `open -a`.
//!
//! AppKit delivers them outside GPUI, sometimes before there's a window and sometimes with the
//! project window closed. So they wait in an inbox, and a task on GPUI's own executor takes
//! them from there once it's safe to open a window and load them.

use std::cell::RefCell;
use std::future::poll_fn;
use std::path::PathBuf;
use std::task::{Poll, Waker};

use gpui::App;

const FILE_SCHEME: &str = "file://";

#[derive(Default)]
struct Inbox {
    paths: Vec<PathBuf>,
    /// The waiting task, to wake when a file arrives.
    waker: Option<Waker>,
}

thread_local! {
    static INBOX: RefCell<Inbox> = RefCell::new(Inbox::default());
}

/// Take in the URLs AppKit sent. Anything that isn't a file is ignored.
pub fn receive(urls: &[String]) {
    let waker = INBOX.with_borrow_mut(|inbox| {
        inbox.paths.extend(urls.iter().filter_map(|u| file_path(u)));
        inbox.waker.take()
    });
    if let Some(waker) = waker {
        waker.wake();
    }
}

/// The files that have arrived, once there are some.
async fn arrivals() -> Vec<PathBuf> {
    poll_fn(|task| {
        INBOX.with_borrow_mut(|inbox| {
            if inbox.paths.is_empty() {
                inbox.waker = Some(task.waker().clone());
                Poll::Pending
            } else {
                Poll::Ready(std::mem::take(&mut inbox.paths))
            }
        })
    })
    .await
}

/// From now on, hand every file that arrives to `open`.
pub fn watch(cx: &mut App, open: impl Fn(&mut App, Vec<PathBuf>) + 'static) {
    cx.spawn(async move |cx| {
        loop {
            let paths = arrivals().await;
            cx.update(|cx| open(cx, paths));
        }
    })
    .detach();
}

/// A `file://` URL as a path, with its percent escapes undone.
pub fn file_path(url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix(FILE_SCHEME)?;
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?, 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    Some(PathBuf::from(String::from_utf8(out).ok()?))
}

#[cfg(test)]
mod tests {
    use super::file_path;
    use std::path::PathBuf;

    #[test]
    fn file_urls_become_paths() {
        assert_eq!(file_path("file:///tmp/a.json"), Some(PathBuf::from("/tmp/a.json")));
        assert_eq!(file_path("file:///tmp/my%20look.json"), Some(PathBuf::from("/tmp/my look.json")));
        // Multibyte characters arrive as several escapes.
        assert_eq!(file_path("file:///tmp/caf%C3%A9.json"), Some(PathBuf::from("/tmp/café.json")));
        // A stray percent sign is kept as written.
        assert_eq!(file_path("file:///tmp/100%.json"), Some(PathBuf::from("/tmp/100%.json")));
        assert_eq!(file_path("file:///tmp/end%2"), Some(PathBuf::from("/tmp/end%2")));
        assert_eq!(file_path("https://example.com/a.json"), None);
    }
}
