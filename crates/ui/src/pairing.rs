use gpui::{IntoElement, ParentElement, Styled as _, canvas, div, point, px, rgb};
use qrcode::{Color, QrCode};

/// Accepts LAN (`http://192.168.x.x:47823`) or HTTPS relays (`https://<worker>/n/<node>`).
pub fn remote_origin(raw: &str) -> Option<String> {
    orchestrator_runtime::remote_client::normalize_origin(raw)
}

#[allow(dead_code)]
pub fn code_for(origin: &str, otp: &str) -> Result<QrCode, qrcode::types::QrError> {
    code_for_dual(origin, otp, None, None)
}

/// Encodes a unified Cockpit QR carrying primary LAN URL + optional 4G Relay URL + host label
/// so Android saves both endpoints in one scan and auto-switches between Wi-Fi and 4G.
pub fn code_for_dual(
    origin: &str,
    otp: &str,
    relay: Option<&str>,
    host: Option<&str>,
) -> Result<QrCode, qrcode::types::QrError> {
    let mut uri = url::Url::parse("cockpit://pair").expect("static pairing scheme");
    {
        let mut qp = uri.query_pairs_mut();
        qp.append_pair("v", if relay.is_some() { "2" } else { "1" });
        qp.append_pair("url", origin);
        qp.append_pair("otp", otp);
        if let Some(r) = relay.filter(|s| !s.trim().is_empty() && *s != origin) {
            qp.append_pair("relay", r.trim());
        }
        if let Some(h) = host.filter(|s| !s.trim().is_empty()) {
            qp.append_pair("host", h.trim());
        }
    }
    QrCode::new(uri.as_str())
}

pub fn render(code: QrCode) -> impl IntoElement {
    let width = code.width();
    let modules = code.into_colors();
    let cell = (216 / (width + 8)).max(3);
    let edge = px((cell * (width + 8)) as f32);
    div().size(edge).bg(rgb(0xffffff)).child(
        canvas(
            |_, _, _| (),
            move |area, _, window, _| {
                let step = px(cell as f32);
                let mut path = gpui::PathBuilder::fill();
                for (index, module) in modules.iter().enumerate() {
                    if *module != Color::Dark {
                        continue;
                    }
                    let x = area.origin.x + step * (4 + index % width) as f32;
                    let y = area.origin.y + step * (4 + index / width) as f32;
                    path.move_to(point(x, y));
                    path.line_to(point(x + step, y));
                    path.line_to(point(x + step, y + step));
                    path.line_to(point(x, y + step));
                    path.close();
                }
                if let Ok(shape) = path.build() {
                    window.paint_path(shape, rgb(0x000000));
                }
            },
        )
        .size_full(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairing_qr_accepts_lan_and_https_relay_origins() {
        let lan = remote_origin("http://192.168.1.50:47823/").unwrap();
        assert_eq!(lan, "http://192.168.1.50:47823");
        assert!(code_for(&lan, "01234567").unwrap().width() > 21);
        for address in [
            "http://relay.example.dev",
            "https://other@relay.example.dev",
            "https://relay.example.dev/bad/path",
            "https://relay.example.dev#pin",
        ] {
            assert!(remote_origin(address).is_none(), "{address}");
        }
        assert_eq!(
            remote_origin("https://cockpit-relay.example.workers.dev/n/ckpt-1234/").as_deref(),
            Some("https://cockpit-relay.example.workers.dev/n/ckpt-1234")
        );
        assert!(
            code_for_dual(
                "http://192.168.1.50:47823",
                "01234567",
                Some("https://cockpit-relay.example.workers.dev/n/ckpt-1234"),
                Some("PC")
            )
            .unwrap()
            .width()
                > 21
        );
    }
}
