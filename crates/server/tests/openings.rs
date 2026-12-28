//! Band opening alerts: off until turned on, then an alert once enough stations in the chosen
//! area are heard near the station, from a stand-in MQTT broker.

use std::time::Duration;

use qrzero_server::{start, Config};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const CTY: &str = "K,United States,291,NA,5,8,37.53,91.67,5.0,K W N;\nJA,Japan,339,AS,25,45,36.40,-138.38,-9.0,JA JH JR;\nVK,Australia,150,OC,30,59,-23.70,-132.33,-10.0,VK;\n";

/// Reads one MQTT packet: its first byte and body.
async fn packet(s: &mut TcpStream) -> (u8, Vec<u8>) {
    let first = s.read_u8().await.unwrap();
    let (mut len, mut mult) = (0usize, 1usize);
    loop {
        let b = s.read_u8().await.unwrap();
        len += usize::from(b & 0x7f) * mult;
        if b & 0x80 == 0 {
            break;
        }
        mult *= 128;
    }
    let mut body = vec![0; len];
    s.read_exact(&mut body).await.unwrap();
    (first, body)
}

fn publish(payload: &str) -> Vec<u8> {
    let topic = "pskr/filter/v2/10m/FT8/JA1AAA/K0AA/PM95/EM29/339/291";
    let mut body = (topic.len() as u16).to_be_bytes().to_vec();
    body.extend_from_slice(topic.as_bytes());
    body.extend_from_slice(payload.as_bytes());
    let mut p = vec![0x30];
    let mut n = body.len();
    loop {
        let mut b = (n % 128) as u8;
        n /= 128;
        if n > 0 {
            b |= 0x80;
        }
        p.push(b);
        if n == 0 {
            break;
        }
    }
    p.extend_from_slice(&body);
    p
}

#[tokio::test]
async fn an_opening_alerts_once() {
    let broker = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = broker.local_addr().unwrap().port();
    let now = chrono::Utc::now().timestamp();
    let (topics_tx, mut topics_rx) = tokio::sync::mpsc::channel::<String>(4);
    tokio::spawn(async move {
        let (mut s, _) = broker.accept().await.unwrap();
        assert_eq!(packet(&mut s).await.0, 0x10);
        s.write_all(&[0x20, 2, 0, 0]).await.unwrap();
        let (first, body) = packet(&mut s).await;
        assert_eq!(first, 0x82);
        topics_tx.send(String::from_utf8_lossy(&body).to_string()).await.unwrap();
        s.write_all(&[0x90, 3, 0, 1, 0]).await.unwrap();
        let heard = [
            // A local Japanese-looking call next door doesn't count, nor do other areas.
            ("JA9ZZZ", "EM28", "K0AA"),
            ("VK2AAA", "QF56", "K0AA"),
            ("JA1AAA", "PM95", "K0AA"),
            ("JA2BBB", "PM85", "K0AA"),
            ("JA3CCC", "PM74", "W0BB"),
            ("JA4DDD", "PM64", "W0BB"),
        ];
        for (sc, sl, rc) in heard {
            let payload = json!({"f": 28_075_100, "md": "FT8", "rp": -10, "t": now - 20, "sc": sc, "sl": sl, "rc": rc, "rl": "EM29", "b": "10m"});
            s.write_all(&publish(&payload.to_string())).await.unwrap();
        }
        let mut buf = [0u8; 64];
        while s.read(&mut buf).await.is_ok_and(|n| n > 0) {}
    });

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("cty.csv"), CTY).unwrap();
    let mut cfg = Config::local(dir.path().to_path_buf());
    cfg.secret_service = format!("QRZero-test-openings-{}", std::process::id());
    cfg.update_cty = false;
    cfg.launch_apps = false;
    let running = start(cfg).await.unwrap();
    let http = reqwest::Client::new();
    let url = format!("http://{}/api/openings", running.addr);
    let get = || {
        let req = http.get(&url).header("x-qrzero-token", &running.token);
        async move { req.send().await.unwrap().json::<Value>().await.unwrap() }
    };

    let first = get().await;
    assert_eq!(first["config"]["enabled"], false, "off by default");
    assert_eq!(first["state"], "off");

    let put = |body: Value| http.put(&url).header("x-qrzero-token", &running.token).json(&body).send();
    let bad = put(json!({"enabled": true, "rules": [{"band": "10m", "continent": "XX"}]})).await.unwrap();
    assert_eq!(bad.status(), 400);

    let config = json!({"enabled": true, "rules": [{"band": "10m", "continent": "AS"}], "grid": "EM29", "stations": 3, "receivers": 2, "host": "127.0.0.1", "port": port});
    assert!(put(config).await.unwrap().status().is_success());
    let topics = tokio::time::timeout(Duration::from_secs(5), topics_rx.recv()).await.unwrap().unwrap();
    assert!(topics.contains("pskr/filter/v2/10m/+/+/+/+/EM29/+/+") && topics.contains("/EN20/") && !topics.contains("/20m/"), "{topics}");

    let mut view = Value::Null;
    for _ in 0..100 {
        view = get().await;
        if view["reports_5min"].as_u64() == Some(6) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(view["connected"], true, "{view}");
    assert_eq!(view["rules"][0], json!({"band": "10m", "area": "Asia", "stations": 4, "receivers": 2, "open": true}), "{view}");
    let recent = view["recent"].as_array().unwrap();
    assert_eq!(recent.len(), 1, "one alert, not one per report: {view}");
    // Raised by the third station, the first time two receivers had heard the area.
    assert_eq!((recent[0]["stations"].as_u64(), recent[0]["receivers"].as_u64()), (Some(3), Some(2)));

    let off = put(json!({"enabled": false, "rules": [{"band": "10m", "continent": "AS"}]})).await.unwrap().json::<Value>().await.unwrap();
    assert_eq!((off["state"].as_str(), off["connected"].as_bool()), (Some("off"), Some(false)));
}
