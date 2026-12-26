//! تصوير الواجهة عن طريق منفذ التصحيح تبع WebView2: ‏9333، أو `SHOT_PORT`.
//! البرنامج لازم يكون شغال ومعه: WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333
use crate::Res;
use base64::{prelude::BASE64_STANDARD, Engine};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::{fs, path::Path, thread::sleep, time::Duration};
use tungstenite::{Message, WebSocket};

fn addr() -> String {
    format!("127.0.0.1:{}", std::env::var("SHOT_PORT").as_deref().unwrap_or("9333"))
}

struct Page {
    ws: WebSocket<TcpStream>,
    id: u64,
    errors: Vec<String>,
}

impl Page {
    fn send(&mut self, method: &str, params: Value) -> Res<Value> {
        self.id += 1;
        self.ws.send(Message::text(
            json!({"id": self.id, "method": method, "params": params}).to_string(),
        ))?;
        loop {
            let Message::Text(t) = self.ws.read()? else {
                continue;
            };
            let m: Value = serde_json::from_str(&t)?;
            if m["id"] == self.id {
                return Ok(m["result"].clone());
            }
            let p = &m["params"];
            match m["method"].as_str() {
                Some("Runtime.exceptionThrown") => {
                    self.errors.push(p["exceptionDetails"].to_string())
                }
                // خطوط الهوية ممكن تكون ناقصة عمداً، وهاد مش خطأ
                Some("Log.entryAdded")
                    if p["entry"]["level"] == "error" && !p.to_string().contains("thmanyah") =>
                {
                    self.errors.push(p["entry"]["text"].to_string())
                }
                _ => {}
            }
        }
    }

    fn eval(&mut self, js: &str) -> Res<Value> {
        let r = self.send(
            "Runtime.evaluate",
            json!({"expression": js, "returnByValue": true}),
        )?;
        Ok(r["result"]["value"].clone())
    }
}

fn page_url() -> Res<String> {
    let addr = addr();
    let mut s = TcpStream::connect(&addr)?;
    s.set_read_timeout(Some(Duration::from_secs(3)))?;
    write!(
        s,
        "GET /json HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
    )?;
    let mut body = vec![];
    let _ = s.read_to_end(&mut body);
    let body = String::from_utf8_lossy(&body);
    let list: Value = serde_json::from_str(
        body.get(body.find('[').ok_or("json")?..=body.rfind(']').ok_or("json")?)
            .ok_or("json")?,
    )?;
    let page =
        list.as_array().ok_or("list")?.iter().find(|p| {
            p["type"] == "page" && p["url"].as_str().is_some_and(|u| u.contains("tauri"))
        });
    Ok(page
        .and_then(|p| p["webSocketDebuggerUrl"].as_str())
        .ok_or("page")?
        .into())
}

fn wait_for<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> Res<T> {
    for _ in 0..60 {
        if let Some(v) = f() {
            return Ok(v);
        }
        sleep(Duration::from_millis(500));
    }
    Err(format!("{what}: ما صار خلال 30 ثانية").into())
}

pub fn run(dir: &Path) -> Res {
    let url = wait_for("فتح الواجهة", || page_url().ok())?;
    let stream = TcpStream::connect(addr())?;
    stream.set_read_timeout(Some(Duration::from_secs(20)))?;
    let mut p = Page {
        ws: tungstenite::client(url, stream)?.0,
        id: 0,
        errors: vec![],
    };
    p.send("Runtime.enable", json!({}))?;
    p.send("Log.enable", json!({}))?;
    wait_for("أول قراءة", || {
        p.eval("document.body.dataset.ready === '1'")
            .ok()
            .filter(|v| v == true)
    })?;
    // عشان يبيّن رسم آخر دقيقة
    sleep(Duration::from_secs(10));
    fs::create_dir_all(dir)?;
    let demo = p.eval("!!document.querySelector('.demo')")? == true;
    let mut count = 0;
    // على بيانات تجريبية كل الصور. وعلى الجهاز نفسه وحدة، للتأكد إن القراءة الحقيقية شغالة
    let pages: &[&str] = if demo { &["home", "running", "done", "cpu"] } else { &["real"] };
    for page in pages {
        // الفحص التمثيلي بياخد ربع دقيقة: بيكفي لصوره وهو شغال
        let (click, shown) = match *page {
            "running" => ("exam-all", ".exam.running"),
            "done" => ("", ".avg"),
            "cpu" => ("card-Cpu", ".mark"),
            _ => ("", "main"),
        };
        p.eval(&format!("document.getElementById('{click}')?.click()"))?;
        wait_for(page, || p.eval(&format!("!!document.querySelector('{shown}')")).ok().filter(|v| v == true))?;
        for theme in if demo { &["dark", "light"][..] } else { &["dark"] } {
            p.send(
                "Emulation.setEmulatedMedia",
                json!({"features": [{"name": "prefers-color-scheme", "value": theme}]}),
            )?;
            for w in if demo { &[1165, 440][..] } else { &[1165] } {
                let size = |p: &mut Page, h: i64| {
                    let metrics = json!({"width": w, "height": h, "deviceScaleFactor": 1, "mobile": false});
                    p.send("Emulation.setDeviceMetricsOverride", metrics)?;
                    sleep(Duration::from_millis(700));
                    Res::Ok(())
                };
                size(&mut p, 860)?;
                if p.eval("document.documentElement.scrollWidth > document.documentElement.clientWidth")? == true {
                    p.errors.push(format!("{page} {theme} {w}: في سحب بالعرض"));
                }
                // الصفحة كلها بصورة وحدة
                let full = p.eval("document.documentElement.scrollHeight")?.as_i64().unwrap_or(860);
                size(&mut p, full.clamp(860, 4000))?;
                let png = p.send("Page.captureScreenshot", json!({"format": "png"}))?;
                fs::write(
                    dir.join(format!("{page}-{theme}-{w}.png")),
                    BASE64_STANDARD.decode(png["data"].as_str().ok_or("png")?)?,
                )?;
                count += 1;
            }
        }
    }
    if !p.errors.is_empty() {
        return Err(p.errors.join("\n").into());
    }
    println!("OK: {count} صور بـ {}، بدون أخطاء", dir.display());
    Ok(())
}
