use crate::error::{AppError, AppResult};
use tauri::{
    webview::NewWindowResponse, AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder,
};

const LABEL: &str = "decoration-checkout";

// Only the transaction id travels to the hosted checkout. Neither the session
// bearer nor the account email belongs in a browser URL.
fn payment_url(transaction: &str) -> AppResult<Url> {
    let valid = transaction.strip_prefix("txn_").is_some_and(|id| {
        id.len() == 26
            && id
                .bytes()
                .all(|c| b"0123456789abcdefghjkmnpqrstvwxyz".contains(&c))
    });
    if !valid {
        return Err(AppError::invalid("invalid checkout transaction"));
    }
    Url::parse(&format!("{}/pay?_ptxn={transaction}", super::spectra::SITE))
        .map_err(|e| AppError::invalid(e.to_string()))
}

fn checkout_navigation(url: &Url) -> bool {
    // WebKit can also ask about the embedded checkout frame.
    url.as_str() == "about:blank"
        || (url.scheme() == "https"
            && url.port().is_none()
            && (url.origin().ascii_serialization() == super::spectra::SITE
                || matches!(
                    url.host_str(),
                    Some("buy.paddle.com" | "sandbox-buy.paddle.com")
                )))
}

#[tauri::command]
pub async fn close_cosmetic_checkout(app: AppHandle) -> AppResult<()> {
    if let Some(window) = app.get_webview_window(LABEL) {
        window.destroy().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// This external window deliberately has no launcher capabilities. A browser
/// fallback uses the same transaction, including any promotion already claimed.
#[tauri::command]
pub async fn open_cosmetic_checkout(
    app: AppHandle,
    transaction_id: String,
    browser: bool,
) -> AppResult<()> {
    let url = payment_url(&transaction_id)?;
    if browser {
        super::instances::open_external(url.to_string()).await?;
        return close_cosmetic_checkout(app).await;
    }
    if let Some(window) = app.get_webview_window(LABEL) {
        if window.url().is_ok_and(|current| current == url) {
            let _ = window.unminimize();
            return window.set_focus().map_err(|e| e.to_string().into());
        }
        return Err(AppError::busy("another checkout is open"));
    }

    WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::External(url))
        .title("Spectra · Paddle")
        .inner_size(900.0, 780.0)
        .min_inner_size(420.0, 500.0)
        .prevent_overflow()
        .center()
        .incognito(true)
        .devtools(false)
        .on_navigation(checkout_navigation)
        .on_new_window(|url, _| {
            if url.scheme() == "https" {
                NewWindowResponse::Allow
            } else {
                NewWindowResponse::Deny
            }
        })
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkout_is_bound_to_spectra_and_one_transaction() {
        let id = "txn_01h2b0qpjc0xt8k5aw6nsdec4p";
        let url = payment_url(id).unwrap();
        assert_eq!(
            url.as_str(),
            format!("https://usespectra.app/pay?_ptxn={id}")
        );
        assert!(checkout_navigation(&url));
        for invalid in [
            "",
            "txn_short",
            "txn_01h2b0qpjc0xt8k5aw6nsdec4&",
            "https://example.org",
        ] {
            assert!(payment_url(invalid).is_err());
        }
    }

    #[test]
    fn checkout_cannot_navigate_to_the_launcher_or_unrelated_hosts() {
        assert!(checkout_navigation(
            &Url::parse("https://buy.paddle.com/checkout").unwrap()
        ));
        for url in [
            "http://usespectra.app/pay",
            "https://usespectra.app.example.org/",
            "https://buy.paddle.com:1234/",
            "https://usespectra.app@example.org/",
            "tauri://localhost/",
            "https://tauri.localhost/",
            "file:///test",
        ] {
            assert!(!checkout_navigation(&Url::parse(url).unwrap()));
        }
    }
}
