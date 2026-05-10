// macOS context menu integration via objc2 crate.
// Handles: Services Menu, Finder "Open With".

use std::sync::Mutex;

use tauri::{AppHandle, Emitter, RunEvent};

/// Pending items queued by the service handler or Open With handler.
#[derive(Debug, Clone)]
pub enum PendingItem {
    File(String),
    Text(String),
}

static PENDING: std::sync::LazyLock<Mutex<Vec<PendingItem>>> =
    std::sync::LazyLock::new(|| Mutex::new(Vec::new()));

/// Push a file path (called from any thread).
pub fn push_file(path: String) {
    if let Ok(mut q) = PENDING.lock() {
        q.push(PendingItem::File(path));
    }
}

/// Push text (called from any thread).
pub fn push_text(text: String) {
    if let Ok(mut q) = PENDING.lock() {
        q.push(PendingItem::Text(text));
    }
}

/// Drain all pending items and emit Tauri events.
pub fn drain_pending(handle: &AppHandle) {
    let items: Vec<PendingItem> = {
        let mut q = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *q)
    };

    if items.is_empty() {
        return;
    }

    let (paths, texts): (Vec<_>, Vec<_>) = items
        .into_iter()
        .partition(|item| matches!(item, PendingItem::File(_)));

    let paths: Vec<String> = paths
        .into_iter()
        .filter_map(|item| match item {
            PendingItem::File(p) => Some(p),
            _ => None,
        })
        .collect();

    let texts: Vec<String> = texts
        .into_iter()
        .filter_map(|item| match item {
            PendingItem::Text(t) => Some(t),
            _ => None,
        })
        .collect();

    if !paths.is_empty() {
        let _ = handle.emit("pending-files", serde_json::json!({ "paths": paths }));
    }
    if !texts.is_empty() {
        let _ = handle.emit("pending-strings", serde_json::json!({ "texts": texts }));
    }
}

/// Pop all pending items without emitting events.
pub fn pop_pending_items() -> (Vec<String>, Vec<String>) {
    let items: Vec<PendingItem> = {
        let mut q = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *q)
    };

    if items.is_empty() {
        return (Vec::new(), Vec::new());
    }

    let mut paths = Vec::new();
    let mut texts = Vec::new();

    for item in items {
        match item {
            PendingItem::File(p) => paths.push(p),
            PendingItem::Text(t) => texts.push(t),
        }
    }

    (paths, texts)
}

// ── macOS-specific: objc2 service handler + event dispatch ──

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::CStr;

    use objc2::msg_send;
    use objc2::sel;
    use objc2::runtime::AnyObject;
    
    
    use objc2::define_class;
    use objc2::AnyThread;
    use objc2::MainThreadMarker;
    use objc2::rc::Retained;
    use objc2_foundation::NSObject;
    use objc2_foundation::NSObjectProtocol;
    use objc2_app_kit::NSApplication;

    use super::{drain_pending, push_file, push_text};
    use tauri::{AppHandle, RunEvent};

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "TransferServiceHandler"]
        struct TransferServiceHandler;

        impl TransferServiceHandler {
            /// macOS calls this when the user selects text and chooses Services → "传输到文件传输"
            #[unsafe(method(handleSendText:userData:error:))]
            unsafe fn handle_send_text(
                &self,
                pboard: *mut AnyObject,
                _user_data: *mut AnyObject,
                _error: *mut *mut AnyObject,
            ) {
                tracing::info!("Service handler: handleSendText called");
                // Read the plain-text string from the service pasteboard
                let s: *mut AnyObject = msg_send![pboard, stringForType: objc2_app_kit::NSPasteboardTypeString];
                if !s.is_null() {
                    let utf8: *const std::ffi::c_char = msg_send![s, UTF8String];
                    if !utf8.is_null() {
                        let text = CStr::from_ptr(utf8).to_string_lossy().into_owned();
                        tracing::info!("Service handler: received text ({} bytes)", text.len());
                        if !text.is_empty() {
                            push_text(text);
                        }
                    }
                }
            }

            /// macOS calls this when the user selects files and chooses Services → "传输到文件传输"
            #[unsafe(method(handleSendFiles:userData:error:))]
            unsafe fn handle_send_files(
                &self,
                pboard: *mut AnyObject,
                _user_data: *mut AnyObject,
                _error: *mut *mut AnyObject,
            ) {
                tracing::info!("Service handler: handleSendFiles called");
                let items: *mut AnyObject = msg_send![pboard, pasteboardItems];
                if items.is_null() {
                    return;
                }
                let count: usize = msg_send![items, count];
                for i in 0..count {
                    let item: *mut AnyObject = msg_send![items, objectAtIndex: i];
                    let url_str: *mut AnyObject = msg_send![item, stringForType: objc2_app_kit::NSPasteboardTypeFileURL];
                    if url_str.is_null() {
                        continue;
                    }
                    let utf8: *const std::ffi::c_char = msg_send![url_str, UTF8String];
                    if utf8.is_null() {
                        continue;
                    }
                    let s = CStr::from_ptr(utf8).to_string_lossy();
                    // Convert file:// URL → filesystem path
                    if let Some(path) = s.strip_prefix("file://") {
                        let decoded =
                            percent_encoding::percent_decode_str(path).decode_utf8_lossy();
                        push_file(decoded.to_string());
                    }
                }
            }
        }

        unsafe impl NSObjectProtocol for TransferServiceHandler {}
    );

    impl TransferServiceHandler {
        fn new() -> Retained<Self> {
            let this = Self::alloc().set_ivars(());
            unsafe { msg_send![super(this), init] }
        }
    }

    /// Set the service provider on NSApplication.shared.
    fn register_services() {
        let mtm = MainThreadMarker::new().expect("must be called from main thread");
        let handler = TransferServiceHandler::new();
        let app = NSApplication::sharedApplication(mtm);
        unsafe {
            app.setServicesProvider(Some(&handler));
        }

        // Self-check: verify the handler responds to service selectors
        let text_sel = sel!(handleSendText:userData:error:);
        let files_sel = sel!(handleSendFiles:userData:error:);
        unsafe {
            let responds_text: bool = msg_send![&*handler as &AnyObject, respondsToSelector: text_sel];
            let responds_files: bool = msg_send![&*handler as &AnyObject, respondsToSelector: files_sel];
            tracing::info!(
                "Service handler selectors — text: {}, files: {}",
                responds_text, responds_files
            );
        }

        tracing::info!("macOS Services provider registered (TransferServiceHandler)");
        // Keep handler alive for the lifetime of the process
        std::mem::forget(handler);
    }

    /// Called from the Tauri event loop on every tick.
    pub fn handle_event(app_handle: &AppHandle, event: &RunEvent) {
        match event {
            // Finder "Open With" → application:openURLs: → Tao → Tauri
            RunEvent::Opened { urls } => {
                for url in urls {
                    if let Some(path) = url
                        .to_file_path()
                        .ok()
                        .and_then(|p| p.to_str().map(String::from))
                    {
                        push_file(path);
                    }
                }
                drain_pending(app_handle);
            }
            // Services handler runs on main thread; drain here
            RunEvent::MainEventsCleared => {
                drain_pending(app_handle);
            }
            _ => {}
        }
    }

    /// One-time initialisation called from Tauri's setup hook.
    pub fn init(_handle: &AppHandle) {
        register_services();
    }
}

// ── Non-macOS stub ──

#[cfg(not(target_os = "macos"))]
mod imp {
    use tauri::{AppHandle, RunEvent};

    pub fn handle_event(_app_handle: &AppHandle, _event: &RunEvent) {}
    pub fn init(_handle: &AppHandle) {}
}

pub fn handle_run_event(app_handle: &AppHandle, event: &RunEvent) {
    imp::handle_event(app_handle, event);
}

pub fn init(handle: &AppHandle) {
    imp::init(handle);
}
