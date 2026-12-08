use std::cell::{Cell, RefCell};
use std::rc::Rc;

use block2::Block;
use nsh_core::JsonValue;
use nsh_platform_macos::{
    ComponentContext, Components, NativeComponent,
    objc2::{
        DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
        rc::{Allocated, Retained},
        runtime::{AnyClass, AnyObject},
    },
    objc2_app_kit::NSView,
    objc2_foundation::{NSArray, NSObject, NSObjectProtocol, NSRect, NSString, NSURL},
};
use serde_json::json;

use crate::policy;

#[link(name = "WebKit", kind = "framework")]
unsafe extern "C" {}

struct State {
    context: ComponentContext,
    initial_main: Cell<bool>,
    initial_frame: Cell<bool>,
    frame: RefCell<Option<Retained<AnyObject>>>,
    blocked_frames: Cell<u32>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = State]
    #[name = "CodyncIsolatedArtifactDelegate"]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    impl Delegate {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide(&self, _web: &AnyObject, action: &AnyObject, decide: &Block<dyn Fn(isize)>) {
            let (frame, main, url) = unsafe {
                let frame: Option<Retained<AnyObject>> = msg_send![action, targetFrame];
                let main: bool = frame.as_ref().is_none_or(|value| msg_send![value, isMainFrame]);
                let request: Retained<AnyObject> = msg_send![action, request];
                let url: Option<Retained<NSURL>> = msg_send![&request, URL];
                let address = url.and_then(|value| value.absoluteString()).map(|value| value.to_string()).unwrap_or_default();
                (frame, main, address)
            };
            let initial = if main { self.ivars().initial_main.get() } else { self.ivars().initial_frame.get() };
            let allowed = frame.is_some() && policy::navigation(main, &url, initial);
            if allowed {
                if main { self.ivars().initial_main.set(false); }
                else {
                    self.ivars().initial_frame.set(false);
                    *self.ivars().frame.borrow_mut() = frame;
                }
            } else if !main {
                self.ivars().blocked_frames.set(self.ivars().blocked_frames.get().saturating_add(1));
            }
            decide.call((isize::from(allowed),));
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn finished(&self, _web: &AnyObject, _navigation: Option<&AnyObject>) {
            self.ivars().context.emit("loaded", json!({}));
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn failed(&self, _web: &AnyObject, _navigation: Option<&AnyObject>, _error: &AnyObject) {
            self.ivars().context.emit("failed", json!({"message":"Artifact document could not load"}));
        }

        #[unsafe(method(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn popup(&self, _web: &AnyObject, _configuration: &AnyObject, _action: &AnyObject, _features: &AnyObject) -> *mut AnyObject {
            std::ptr::null_mut()
        }

        #[unsafe(method(webView:runOpenPanelWithParameters:initiatedByFrame:completionHandler:))]
        fn files(&self, _web: &AnyObject, _parameters: &AnyObject, _frame: &AnyObject, complete: &Block<dyn Fn(*mut NSArray<NSURL>)>) {
            complete.call((std::ptr::null_mut(),));
        }

        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        fn media(&self, _web: &AnyObject, _origin: &AnyObject, _frame: &AnyObject, _kind: isize, decide: &Block<dyn Fn(isize)>) {
            decide.call((2,));
        }
    }
);

struct ArtifactView {
    view: Retained<NSView>,
    delegate: Retained<Delegate>,
}

fn class(name: &'static std::ffi::CStr) -> &'static AnyClass {
    AnyClass::get(name).expect("public WebKit class must be available")
}

impl ArtifactView {
    fn new(context: ComponentContext) -> Self {
        let mtm = MainThreadMarker::new().expect("native components are made on the main thread");
        let delegate = mtm.alloc::<Delegate>().set_ivars(State {
            context,
            initial_main: Cell::new(false),
            initial_frame: Cell::new(false),
            frame: RefCell::new(None),
            blocked_frames: Cell::new(0),
        });
        let delegate: Retained<Delegate> = unsafe { msg_send![super(delegate), init] };
        let view = unsafe {
            let config: Retained<AnyObject> = msg_send![class(c"WKWebViewConfiguration"), new];
            let controller: Retained<AnyObject> = msg_send![class(c"WKUserContentController"), new];
            let _: () = msg_send![&config, setUserContentController: &*controller];
            let data: Retained<AnyObject> =
                msg_send![class(c"WKWebsiteDataStore"), nonPersistentDataStore];
            let _: () = msg_send![&config, setWebsiteDataStore: &*data];
            let preferences: Retained<AnyObject> = msg_send![&config, preferences];
            let _: () = msg_send![&preferences, setJavaScriptCanOpenWindowsAutomatically: false];
            let _: () = msg_send![&config, setMediaTypesRequiringUserActionForPlayback: usize::MAX];
            let allocated: Allocated<NSView> = msg_send![class(c"WKWebView"), alloc];
            let view: Retained<NSView> =
                msg_send![allocated, initWithFrame: NSRect::ZERO, configuration: &*config];
            let _: () = msg_send![&view, setNavigationDelegate: &*delegate];
            let _: () = msg_send![&view, setUIDelegate: &*delegate];
            let _: () = msg_send![&view, setAllowsBackForwardNavigationGestures: false];
            let _: () = msg_send![&view, setAllowsMagnification: true];
            view
        };
        Self { view, delegate }
    }
}

impl NativeComponent for ArtifactView {
    fn view(&self) -> Retained<NSView> {
        self.view.clone()
    }

    fn set_prop(&mut self, name: &str, value: Option<&JsonValue>) {
        if name != "document" {
            return;
        }
        let html = value
            .and_then(|document| document.get("html"))
            .and_then(JsonValue::as_str)
            .unwrap_or("");
        let interactive = value
            .and_then(|document| document.get("interactive"))
            .and_then(JsonValue::as_bool)
            .unwrap_or(false);
        let height = value
            .and_then(|document| document.get("height"))
            .and_then(JsonValue::as_u64)
            .unwrap_or(2400);
        match policy::document(html, interactive, height) {
            Ok(document) => {
                self.delegate.ivars().initial_main.set(true);
                self.delegate.ivars().initial_frame.set(true);
                self.delegate.ivars().frame.borrow_mut().take();
                self.delegate.ivars().blocked_frames.set(0);
                unsafe {
                    let _: Option<Retained<AnyObject>> = msg_send![&self.view, loadHTMLString: &*NSString::from_str(&document), baseURL: std::ptr::null::<NSURL>()];
                }
            }
            Err(message) => self
                .delegate
                .ivars()
                .context
                .emit("failed", json!({"message":message})),
        }
    }

    #[cfg(feature = "test-hooks")]
    fn command(&mut self, name: &str, _args: &JsonValue) {
        let script = match name {
            "fixtureInspect" => "JSON.stringify(window.fixtureReport ?? null)",
            "fixtureStaticInspect" => {
                "JSON.stringify({text:document.getElementById('static-status')?.textContent,scriptRan:window.fixtureRan===true,nativeAbsent:typeof window.nsh==='undefined'&&typeof window.webkit?.messageHandlers?.nsh==='undefined'})"
            }
            "fixtureIncrement" => {
                "document.getElementById('artifact-increment')?.click(); JSON.stringify(window.fixtureReport ?? null)"
            }
            _ => return,
        };
        let frame = self.delegate.ivars().frame.borrow().clone();
        let Some(frame) = frame else {
            return;
        };
        let context = self.delegate.ivars().context.clone();
        let blocked_frames = self.delegate.ivars().blocked_frames.get();
        let completion =
            block2::RcBlock::new(move |value: *mut AnyObject, error: *mut AnyObject| {
                let payload = unsafe {
                    if !error.is_null() || value.is_null() {
                        json!({"error":"Fixture evaluation failed"})
                    } else {
                        let text: Retained<NSString> = msg_send![&*value, description];
                        let text = text.to_string();
                        if text.len() > 16 * 1024 {
                            json!({"error":"Fixture report exceeds its budget"})
                        } else {
                            serde_json::from_str::<JsonValue>(&text).unwrap_or(JsonValue::Null)
                        }
                    }
                };
                let mut payload = payload;
                if let Some(report) = payload.as_object_mut() {
                    report.insert("nativeBlockedFrames".into(), json!(blocked_frames));
                }
                context.emit("probe", payload);
            });
        unsafe {
            let world: Retained<AnyObject> = msg_send![class(c"WKContentWorld"), pageWorld];
            let _: () = msg_send![&self.view, evaluateJavaScript: &*NSString::from_str(script), inFrame: &*frame, inContentWorld: &*world, completionHandler: &*completion];
        }
    }
}

impl Drop for ArtifactView {
    fn drop(&mut self) {
        unsafe {
            let _: () = msg_send![&self.view, stopLoading];
            let _: () = msg_send![&self.view, setNavigationDelegate: std::ptr::null::<AnyObject>()];
            let _: () = msg_send![&self.view, setUIDelegate: std::ptr::null::<AnyObject>()];
        }
    }
}

pub(crate) fn register(components: &Components) {
    components.register(
        "codync.artifact",
        Rc::new(|context| Box::new(ArtifactView::new(context))),
    );
}
