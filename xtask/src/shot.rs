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
    fn open(which: fn(&str) -> bool) -> Res<Self> {
        let url = wait_for("فتح الواجهة", || page_url(which).ok())?;
        let stream = TcpStream::connect(addr())?;
        stream.set_read_timeout(Some(Duration::from_secs(20)))?;
        let mut p = Page { ws: tungstenite::client(url, stream)?.0, id: 0, errors: vec![] };
        p.send("Runtime.enable", json!({}))?;
        p.send("Log.enable", json!({}))?;
        Ok(p)
    }

    fn click(&mut self, id: &str) -> Res<Value> {
        self.eval(&format!("document.getElementById('{id}')?.click()"))
    }

    fn wait(&mut self, what: &str, js: &str) -> Res {
        wait_for(what, || self.eval(js).ok().filter(|v| v == true)).map(|_| ())
    }

    fn save(&mut self, file: &Path) -> Res {
        let png = self.send("Page.captureScreenshot", json!({"format": "png"}))?;
        Ok(fs::write(file, BASE64_STANDARD.decode(png["data"].as_str().ok_or("png")?)?)?)
    }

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

/// نافذة فحص الشاشة عنوانها فيه `screen=`
fn is_test(url: &str) -> bool {
    url.contains("screen=")
}

fn page_url(which: fn(&str) -> bool) -> Res<String> {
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
            p["type"] == "page" && p["url"].as_str().is_some_and(|u| u.contains("tauri") && which(u))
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

const LEAVE: &str = "document.querySelector('.guide .acts .ghost, #back')?.click()";

/// بيكبس زر بيطلّع ملف، وبيستنّى لحد ما يقول وين انحفظ
fn file(p: &mut Page, button: &str) -> Res {
    p.wait(button, &format!("document.getElementById('{button}')?.disabled === false"))?;
    p.click(button)?;
    p.wait(button, "!!document.querySelector('.said .note')")?;
    if p.eval("!!document.querySelector('.said .bad')")? == true {
        let said = p.eval("document.querySelector('.said').innerText")?;
        p.errors.push(format!("{button}: {said}"));
    }
    Ok(())
}

/// باقة 200 جيجا: بتنحفظ وبتبيّن
fn package(p: &mut Page) -> Res {
    p.click("package")?;
    p.wait("خانة الباقة", "!!document.getElementById('package-gb')")?;
    p.eval("(i => { i.value = '٢٠٠'; i.dispatchEvent(new Event('input', { bubbles: true })) })(document.getElementById('package-gb'))")?;
    p.click("package-save")?;
    p.wait("الباقة", "!!document.querySelector('.net .facts')")
}

fn is_float(url: &str) -> bool {
    url.contains("?float")
}

/// النافذة العايمة: بتفتح، بتقرأ، وبتتسكّر من زرها. والزر بالتبويب بيعرف
fn floating(p: &mut Page, dir: &Path) -> Res {
    p.click("tab-net")?;
    p.wait("تبويب النت", "!!document.getElementById('float')")?;
    p.click("float")?;
    let mut f = Page::open(is_float)?;
    f.wait("السرعة", "document.querySelector('.float')?.innerText.includes('/s')")?;
    p.wait("الزر عارف", "document.getElementById('float').getAttribute('aria-pressed') === 'true'")?;
    f.save(&dir.join("float.png"))?;
    p.errors.append(&mut f.errors);
    // ما في جواب: النافذة بتتسكّر
    let _ = f.eval("document.querySelector('.float button').click()");
    wait_for("تسكير العايمة", || page_url(is_float).is_err().then_some(()))?;
    p.wait("الزر رجع", "document.getElementById('float').getAttribute('aria-pressed') === 'false'")
}

/// نافذة فحص الشاشة: بتفتح لحالها، بتغطّي الشاشة كلها، وبتتسكّر بـ Esc
fn screen_test(p: &mut Page, dir: &Path) -> Res {
    p.click("tab-check")?;
    p.eval(LEAVE)?;
    p.wait("الرجوع", "!!document.getElementById('hand-Panel')")?;
    p.click("hand-Panel")?;
    p.wait("صفحة الشاشة", "!!document.getElementById('open-screen')")?;
    p.click("open-screen")?;
    let mut t = Page::open(is_test)?;
    t.wait("فحص الشاشة", "!!document.querySelector('.stage')")?;
    sleep(Duration::from_secs(1));
    if t.eval("innerWidth < screen.width || innerHeight < screen.height")? == true {
        let size = t.eval("`${innerWidth}x${innerHeight} من ${screen.width}x${screen.height}`")?;
        p.errors.push(format!("فحص الشاشة مش مغطّيها: {size}"));
    }
    // الأشكال المرسومة بكسل بكسل، والقائمة
    for (i, shape) in [(0, "master"), (11, "gamma"), (12, "lines"), (8, "dark")] {
        t.click("shapes")?;
        t.wait("قائمة الأشكال", "!!document.querySelector('.shapes')")?;
        if i == 0 {
            t.save(&dir.join("screen-shapes.png"))?;
        }
        t.eval(&format!("document.querySelectorAll('.shapes .hand-card')[{i}].click()"))?;
        t.wait(shape, &format!("!!document.querySelector('.stage.{shape} canvas')"))?;
        sleep(Duration::from_millis(500));
        t.save(&dir.join(format!("screen-{shape}.png")))?;
        let exact = "(c => c.width === Math.round(innerWidth * devicePixelRatio) && c.height === Math.round(innerHeight * devicePixelRatio))(document.querySelector('canvas'))";
        if t.eval(exact)? != true {
            p.errors.push(format!("{shape}: بكسل الرسمة مش بكسل الشاشة"));
        }
    }
    p.errors.append(&mut t.errors);
    let esc = |kind| json!({"type": kind, "key": "Escape", "code": "Escape", "windowsVirtualKeyCode": 27});
    // ما في جواب: النافذة بتتسكّر أول ما ينكبس
    let _ = t.send("Input.dispatchKeyEvent", esc("keyDown"));
    wait_for("تسكير فحص الشاشة", || page_url(is_test).is_err().then_some(()))?;
    p.wait("الزر بعد التسكير", "document.getElementById('open-screen')?.disabled === false")
}

pub fn run(dir: &Path, only: &[&str]) -> Res {
    let mut p = Page::open(|u| !is_test(u) && !is_float(u))?;
    p.wait("أول قراءة", "document.body.dataset.ready === '1'")?;
    // عشان يبيّن رسم آخر دقيقة
    sleep(Duration::from_secs(10));
    fs::create_dir_all(dir)?;
    let demo = p.eval("!!document.querySelector('.demo')")? == true;
    let mut count = 0;
    // على بيانات تجريبية كل الصور. وعلى الجهاز نفسه وحدة، للتأكد إن القراءة الحقيقية شغالة
    let pages: &[&str] = if !demo && !only.is_empty() { only } else if demo { &["home", "running", "done", "results", "keyboard", "speakers", "ports", "cpu", "disk", "surface", "drive", "bench", "speed", "watt", "net"] } else { &["real"] };
    let wanted = |page: &str| only.is_empty() || only.contains(&page);
    for page in pages.iter().filter(|p| wanted(p)) {
        // الفحص التمثيلي بياخد ربع دقيقة: بيكفي لصوره وهو شغال
        let (click, shown) = match *page {
            "running" => ("exam-all", ".exam.running"),
            "done" => ("", ".avg"),
            "results" => {
                file(&mut p, "save-pdf")?;
                ("results", ".saved li")
            }
            "keyboard" => ("hand-Keyboard", ".board"),
            "speakers" => ("hand-Speakers", ".guide .card"),
            "ports" => ("hand-Ports", ".stepper"),
            "cpu" => ("card-Cpu", ".mark"),
            "disk" => ("card-Disk-0-", ".scan-card"),
            "surface" => ("card-Disk-0-", ".scan-card"),
            "net" => ("tab-net", ".net .day-bars"),
            "watt" => ("tab-watt", ".hero .dot"),
            "bench" | "speed" => ("card-Disk-0-", ".scan-card"),
            "drive" => ("card-Disk-1-", ".log"),
            _ => ("", "main"),
        };
        p.click("tab-check")?;
        p.eval(LEAVE)?;
        p.click(click)?;
        p.wait(page, &format!("!!document.querySelector('{shown}')"))?;
        if *page == "drive" {
            // تقرير لهارد لحاله
            file(&mut p, "save-pdf")?;
        }
        if *page == "net" {
            if demo {
                package(&mut p)?;
            }
            p.wait("البرامج", "document.querySelectorAll('.usage li').length > 3")?;
        }
        if *page == "watt" {
            p.wait("أول قياس", "document.querySelector('.hero strong').innerText !== '–'")?;
        }
        if *page == "bench" {
            p.click("bench")?;
            p.wait("سؤال الكتابة", "!!document.querySelector('dialog[open] #bench-yes')")?;
        }
        if *page == "speed" {
            p.click("bench-yes")?;
            p.wait("نتيجة السرعة", "document.querySelector('.bench')?.innerText.includes('…') === false")?;
        }
        if *page == "surface" {
            p.click("surface")?;
            p.wait("نص السطح", "document.querySelectorAll('.scan-card>.surface .u').length < 330")?;
        }
        if *page == "results" {
            file(&mut p, "excel")?;
        }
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
                p.save(&dir.join(format!("{page}-{theme}-{w}.png")))?;
                count += 1;
            }
        }
    }
    if demo && wanted("float") {
        floating(&mut p, dir)?;
        count += 1;
    }
    if demo && !wanted("screen") {
    } else if demo {
        screen_test(&mut p, dir)?;
        count += 1;
    } else if only.is_empty() {
        file(&mut p, "save-pdf")?;
    }
    if !p.errors.is_empty() {
        return Err(p.errors.join("\n").into());
    }
    println!("OK: {count} صور بـ {}، بدون أخطاء", dir.display());
    Ok(())
}
