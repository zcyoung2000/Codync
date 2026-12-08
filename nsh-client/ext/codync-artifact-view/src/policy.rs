pub const MAX_HTML: usize = 5 * 1024 * 1024;

const OUTER_POLICY: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; font-src data:; connect-src 'none'; media-src 'none'; object-src 'none'; frame-src about:; child-src about:; worker-src 'none'; base-uri 'none'; form-action 'none'";
const INNER_POLICY: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; font-src data:; connect-src 'none'; media-src 'none'; object-src 'none'; frame-src 'none'; child-src 'none'; worker-src 'none'; base-uri 'none'; form-action 'none'";
const STATIC_OUTER: &str = "default-src 'none'; script-src 'none'; style-src 'unsafe-inline'; img-src 'none'; font-src 'none'; connect-src 'none'; media-src 'none'; object-src 'none'; frame-src about:; child-src about:; worker-src 'none'; base-uri 'none'; form-action 'none'";
const STATIC_INNER: &str = "default-src 'none'; script-src 'none'; style-src 'unsafe-inline'; img-src 'none'; font-src 'none'; connect-src 'none'; media-src 'none'; object-src 'none'; frame-src 'none'; child-src 'none'; worker-src 'none'; base-uri 'none'; form-action 'none'";

fn attribute(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn document(html: &str, interactive: bool, height: u64) -> Result<String, &'static str> {
    if html.len() > MAX_HTML {
        return Err("Artifact HTML exceeds the 5 MiB limit");
    }
    let (outer_policy, inner_policy, sandbox, interaction, frame_height) = if interactive {
        (
            OUTER_POLICY,
            INNER_POLICY,
            "allow-scripts",
            "",
            "100vh".to_string(),
        )
    } else {
        (
            STATIC_OUTER,
            STATIC_INNER,
            "",
            "inert tabindex=\"-1\"",
            format!("{}px", height.clamp(1200, 12000)),
        )
    };
    let pointer = if interactive { "auto" } else { "none" };
    let inner = format!(
        "<meta http-equiv=\"Content-Security-Policy\" content=\"{inner_policy}\"><meta name=\"referrer\" content=\"no-referrer\">{html}"
    );
    Ok(format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"{outer_policy}\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"></head><body style=\"margin:0;background:white;color:#171717\"><iframe title=\"Artifact\" sandbox=\"{sandbox}\" {interaction} allow=\"camera 'none'; microphone 'none'; geolocation 'none'; clipboard-read 'none'; clipboard-write 'none'; display-capture 'none'; fullscreen 'none'; autoplay 'none'; payment 'none'; usb 'none'\" referrerpolicy=\"no-referrer\" srcdoc=\"{}\" style=\"display:block;pointer-events:{pointer};border:0;width:100vw;height:{frame_height}\"></iframe></body></html>",
        attribute(&inner)
    ))
}

pub fn navigation(main: bool, url: &str, initial: bool) -> bool {
    initial && ((main && url == "about:blank") || (!main && url == "about:srcdoc"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_cannot_escape_the_opaque_frame_or_relax_the_first_policy() {
        let attack = "</iframe><script src=\"https://example.invalid\"></script>";
        let wrapped = document(attack, true, 2400).expect("bounded fixture");
        assert!(!wrapped.contains(attack));
        assert_eq!(wrapped.matches("<iframe ").count(), 1);
        assert!(wrapped.contains("sandbox=\"allow-scripts\""));
        assert!(!wrapped.contains("allow-same-origin"));
        assert!(wrapped.contains("frame-src 'none'"));
        assert!(wrapped.contains("connect-src 'none'"));
        assert!(document(&"x".repeat(MAX_HTML + 1), true, 2400).is_err());
    }

    #[test]
    fn static_documents_never_gain_scripts_or_pointer_interaction() {
        let wrapped = document(
            "<h1>Static content</h1><script>window.fixtureRan=true</script>",
            false,
            u64::MAX,
        )
        .expect("bounded static fixture");
        assert!(wrapped.contains("sandbox=\"\" inert tabindex=\"-1\""));
        assert!(wrapped.contains("script-src 'none'"));
        assert!(wrapped.contains("pointer-events:none"));
        assert!(wrapped.contains("height:12000px"));
        assert!(!wrapped.contains("allow-scripts"));
        assert!(!wrapped.contains("unsafe-inline'; style-src"));
    }

    #[test]
    fn only_the_initial_local_documents_can_navigate() {
        assert!(navigation(true, "about:blank", true));
        assert!(navigation(false, "about:srcdoc", true));
        for url in [
            "https://example.invalid",
            "file:///private",
            "data:text/html,x",
            "mailto:a@example.invalid",
            "about:blank#later",
        ] {
            assert!(!navigation(true, url, true));
            assert!(!navigation(false, url, true));
        }
        assert!(!navigation(true, "about:blank", false));
        assert!(!navigation(false, "about:srcdoc", false));
    }
}
