<div dir="rtl">

<p align="center"><img src="docs/banner.png" alt="فاحص OnCore Check: افحص اللابتوب والشاشة قطعة قطعة، وخذ علامة من 100 لكل وحدة" width="100%"></p>

<p align="center">
<b>برنامج ويندوز مجاني بيفحص اللابتوب والشاشة، وبيحكيلك شو حالة كل قطعة.</b><br>
ملف واحد، بدون تثبيت، وبدون إنترنت.
</p>

<p align="center"><a href="#english">English</a></p>

> **قيد التطوير.** لسا ما في نسخة للتنزيل. لما تجهز أول نسخة بتلاقيها بصفحة [Releases](https://github.com/almadani-dev/oncore-check/releases).

## لمين؟

- **بتشتري أو بتبيع لابتوب مستعمل:** اعرف العيوب قبل ما تدفع.
- **بتصلّح أجهزة:** حدّد القطعة التعبانة، وقارن قبل التصليح وبعده.
- **بتستلم أجهزة لمؤسسة:** سجّل مواصفات وحالة كل جهاز.

## شو رح يعمل

| | |
|---|---|
| **كل التفاصيل من أول ما يفتح** | المعالج، الرام، الهارد، البطارية، كروت الشاشة، الشبكة، وويندوز |
| **مراقبة لايف** | رسم حي لكل قطعة، وقت الفحص ووقت الاستخدام العادي، ومعه سحب الكهربا بالواط |
| **فحص كامل أو قطعة وحدة** | 5 أو 10 أو 20 دقيقة، أو زر لكل قطعة لحالها |
| **علامة من 100 لكل قطعة** | للحالة، وجنبها تصنيف للقوة، ومعدل للجهاز كله |
| **فحص الشاشات** | شاشة اللابتوب، أو شاشة خارجية لحالها: بكسل ميت، تسريب إضاءة، ألوان، وحركة |
| **فحص بإيدك** | الكيبورد، التاتش، السماعات، المايك، الكاميرا، والمنافذ |
| **هل الجهاز مقفول؟** | مربوط بشركة، مشفّر بـ BitLocker، أو ويندوز مش مفعّل |
| **تقرير** | PDF للزبون، وجدول إكسل لكل الأجهزة اللي فحصتها |

## خصوصيتك وأمان الجهاز

- ما بيبعت شي لأي مكان، وما بدّه حساب.
- الهارد قراءة بس: ما بيكتب عليه وما بيفتح ملفاتك.
- ما بيركّب تعريفات ولا برامج على الجهاز.
- الكود مفتوح، وبتقدر تقرأه كله.

## المتطلبات

ويندوز 10 أو 11 (64-bit). ما بدّه أي برنامج زيادة على ويندوز 11. على ويندوز 10 نضيف بدون تحديثات ممكن ينقص [WebView2](https://go.microsoft.com/fwlink/p/?LinkId=2124703) من مايكروسوفت، والبرنامج بينبّهك إذا ناقص.

## للمطوّرين

مكتوب بـ **Rust**: المحرّك، والواجهة ([Leptos](https://leptos.dev) على [Tauri](https://tauri.app))، وأدوات البناء. ما بدّك Node ولا Python.

</div>

```powershell
rustup target add wasm32-unknown-unknown
cargo xtask build      # target\release\oncore-check.exe
cargo test --release --workspace --exclude oncore-ui
```

<div dir="rtl">

| المجلد | شو فيه |
|---|---|
| `app/` | البرنامج والنافذة |
| `ui/` | الواجهة. كل النصوص بـ `ui/src/text.rs` |
| `crates/kamwatt-core/` | قراءة المعالج والبطارية والشاحن وكرت الشاشة |
| `xtask/` | أدوات البناء والتصوير |
| `fixtures/` | قراءات من جهاز حقيقي بدون أرقام تسلسلية، للتطوير والاختبار |

لقيت مشكلة؟ [افتح Issue](https://github.com/almadani-dev/oncore-check/issues).

## شكر ورخصة

رخصة [MIT](LICENSE). محرّك القياس فيه معادلات من [PowerMeter](https://github.com/designibraheem-bot/PowerMeter) (MIT). الرخص الباقية بـ [THIRD-PARTY.txt](THIRD-PARTY.txt).

</div>

---

<a id="english"></a>

## English

**OnCore Check (فاحص)** is a free Windows app that inspects laptops and monitors and tells you the condition of every part. One file, no install, works offline.

> **In development.** There is no download yet. The first version will appear under [Releases](https://github.com/almadani-dev/oncore-check/releases).

**Planned features**

- Full specs the moment it opens, with live graphs for every part and power draw in watts
- A full test (5, 10 or 20 minutes) or a single part on its own
- A condition score out of 100 per part, a separate performance class, and an overall average
- Screen tests for the laptop panel or an external monitor: dead pixels, backlight bleed, colours, motion
- Guided keyboard, touchpad, speaker, microphone, camera and port tests
- Lock checks: company management, BitLocker, Windows activation
- A PDF report and an Excel log

**Safe by design:** nothing leaves the computer, disks are read-only, and no drivers or software are installed.

**Requirements:** Windows 10 or 11, 64-bit. A clean, never-updated Windows 10 may lack Microsoft's [WebView2](https://go.microsoft.com/fwlink/p/?LinkId=2124703); the app tells you if it does.

**Build:** Rust only, no Node or Python. See the commands above. The interface is in Arabic for now.

MIT licensed. Made by OnCore Plus.
