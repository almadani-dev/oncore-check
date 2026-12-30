//! هارد NVMe جوّا علبة USB: كل شركة بتعمل شريحة العلبة إلها أمرها الخاص لسجل الصحة.
//! ولا أمر هون بيكتب على الهارد: كلهم Get Log Page، صفحة 02h.
use crate::health::{from_nvme, DiskHealth};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bridge {
    Realtek,
    JMicron,
    Asmedia,
}

/// أمر SCSI واحد، ومعه 512 بايت
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub cdb: Vec<u8>,
    /// شو بينبعت للعلبة نفسها. فاضي: بنقرأ منها
    pub send: Option<[u8; 512]>,
}

/// أرقام USB لعلب وهاردات جاهزة معروف شو شريحتها. المصدر: قائمة أجهزة smartmontools.
/// shortcut: شريحة مش هون بتضل «ما بيعطي صحته»، وإضافتها سطر واحد
const KNOWN: [(&str, &str, Bridge); 19] = [
    ("0BDA", "9210", Bridge::Realtek),
    ("0BDA", "9211", Bridge::Realtek),
    ("0BDA", "9220", Bridge::Realtek),
    ("2EB9", "9211", Bridge::Realtek), // Sabrent
    ("1DE1", "E101", Bridge::Realtek), // Actions AM8180
    ("152D", "0583", Bridge::JMicron),
    ("152D", "A583", Bridge::JMicron),
    ("152D", "B581", Bridge::JMicron),
    ("30DE", "1000", Bridge::JMicron), // Kioxia Exceria Plus
    ("174C", "2362", Bridge::Asmedia),
    ("174C", "2364", Bridge::Asmedia),
    ("04E8", "4001", Bridge::Asmedia), // Samsung T7
    ("04E8", "61FB", Bridge::Asmedia), // Samsung T7 Shield
    ("04E8", "61FD", Bridge::Asmedia), // Samsung T9
    ("0781", "55AE", Bridge::Asmedia), // SanDisk Extreme
    ("0B05", "1932", Bridge::Asmedia), // Asus ROG Strix Arion
    ("0BC2", "AA1A", Bridge::Asmedia), // Seagate FireCuda Gaming
    ("1058", "266E", Bridge::Asmedia), // WD Elements SE
    ("0411", "039D", Bridge::Asmedia), // Buffalo SSD-PSTA
];

/// ‏NVMe: ‏Get Log Page، صفحة الصحة، ‏512 بايت (عدد الكلمات ناقص واحد)
const GET_LOG: u8 = 2;
const PAGE: u8 = 2;
const WORDS: u8 = 127;
const SIGNATURE: &[u8; 4] = b"NVME";

impl Bridge {
    /// `parent`: اسم القطعة اللي الهارد مشبوك فيها عند ويندوز: ‏"USB\VID_0BDA&PID_9210\..."
    pub fn of(parent: &str) -> Option<Self> {
        let parent = parent.to_ascii_uppercase();
        let (vendor, rest) = parent.strip_prefix(r"USB\VID_")?.split_once("&PID_")?;
        let product = rest.split(['\\', '&']).next()?;
        KNOWN.iter().find(|k| (k.0, k.1) == (vendor, product)).map(|k| k.2)
    }

    /// بالترتيب. إذا وحدة انرفضت ما بنكمّل
    pub fn steps(self) -> Vec<Step> {
        let read = |cdb: &[u8]| Step { cdb: cdb.to_vec(), send: None };
        // ‏JMicron: الطول 512 بالبايتات 3 لـ 5
        let jmicron = |kind| [0xA1, kind, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0];
        match self {
            Bridge::Realtek => vec![read(&[0xE4, 0, 2, GET_LOG, PAGE, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])],
            Bridge::Asmedia => vec![read(&[0xE6, GET_LOG, 0, PAGE, 0, 0, 0, WORDS, 0, 0, 0, 0, 0, 0, 0, 0])],
            Bridge::JMicron => {
                let mut question = [0u8; 512];
                question[..4].copy_from_slice(SIGNATURE);
                question[8] = GET_LOG;
                // الهارد كله، مش قسم منه
                question[12..16].fill(0xFF);
                (question[48], question[50]) = (PAGE, WORDS);
                vec![Step { cdb: jmicron(0x80).to_vec(), send: Some(question) }, read(&jmicron(0x82)), read(&jmicron(0x8F))]
            }
        }
    }

    /// `answers`: جواب لكل خطوة
    pub fn health(self, answers: &[Vec<u8>]) -> Option<DiskHealth> {
        let log = match (self, answers) {
            (Bridge::JMicron, [_, log, reply]) if accepted(reply) => log,
            (Bridge::Realtek | Bridge::Asmedia, [log]) => log,
            _ => return None,
        };
        from_nvme(log).filter(|_| believable(log))
    }
}

/// رد JMicron: توقيعه، وبعده رقم الخطأ. صفر: تمام
fn accepted(reply: &[u8]) -> bool {
    reply.starts_with(SIGNATURE) && reply.get(20..24).is_some_and(|b| u32::from_le_bytes(b.try_into().unwrap()) >> 17 == 0)
}

/// العلبة ممكن ترجّع بيانات قديمة أو إشي ثاني، ونسبة غلط أسوأ من «ما انقرأت»
fn believable(log: &[u8]) -> bool {
    let kelvin = u16::from_le_bytes([log[1], log[2]]);
    // بتّين التحذير الأخيرين مش مستعملين بالمعيار
    log[0] >> 6 == 0
        && log[3] <= 100
        && log[4] <= 100
        // من ‎-40 لـ 150 درجة
        && (233..=423).contains(&kelvin)
        // العدادات العشرة 128 بت، ونصهم الفوقاني دايماً صفر بهارد حقيقي
        && log[32..192].chunks(16).all(|n| n[8..].iter().all(|b| *b == 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use Bridge::*;

    /// 1% مستهلك، و87% من الخلايا الاحتياطية باقية، و51 درجة
    fn log() -> Vec<u8> {
        let mut b = vec![0u8; 512];
        b[1..3].copy_from_slice(&324u16.to_le_bytes());
        (b[3], b[4], b[5]) = (87, 32, 1);
        b[32..40].copy_from_slice(&40_000_000u64.to_le_bytes());
        b[48..56].copy_from_slice(&30_000_000u64.to_le_bytes());
        b[112..120].copy_from_slice(&900u64.to_le_bytes());
        b[128..136].copy_from_slice(&7_000u64.to_le_bytes());
        b
    }

    fn reply(signature: &[u8; 4], status: u32) -> Vec<u8> {
        let mut b = vec![0u8; 512];
        b[..4].copy_from_slice(signature);
        b[20..24].copy_from_slice(&(status << 17).to_le_bytes());
        b
    }

    #[test]
    fn the_chip_is_known_by_its_usb_number() {
        for (parent, want) in [
            (r"USB\VID_0BDA&PID_9210\0123456789", Some(Realtek)),
            (r"usb\vid_0bda&pid_9210\0123456789", Some(Realtek)),
            (r"USB\VID_0BDA&PID_9220\1", Some(Realtek)),
            (r"USB\VID_152D&PID_0583\1", Some(JMicron)),
            (r"USB\VID_152D&PID_B581&MI_00\7&1", Some(JMicron)),
            (r"USB\VID_174C&PID_2362\1", Some(Asmedia)),
            (r"USB\VID_04E8&PID_61FB\1", Some(Asmedia)),
        ] {
            assert_eq!(Bridge::of(parent), want, "{parent}");
        }
    }

    /// أمر خاص لشريحة ما بنعرفها ممكن يعلّقها أو يعيد تشغيل الهارد
    #[test]
    fn an_unknown_chip_gets_no_special_command() {
        for parent in [
            "",
            "USB",
            r"USB\VID_0BDA",
            r"USB\VID_0BDA&PID_92100\1",
            r"USB\VID_9210&PID_0BDA\1",
            r"USB\VID_090C&PID_2000\1",
            // ‏JMicron كمان، بس معروفة إنها لهاردات SATA
            r"USB\VID_152D&PID_A580\1",
            r"USB\VID_174C&PID_55AA\1",
            r"PCI\VEN_2646&DEV_5025\VID_0BDA&PID_9210",
        ] {
            assert_eq!(Bridge::of(parent), None, "{parent}");
        }
    }

    #[test]
    fn realtek_and_asmedia_ask_once() {
        let one = |cdb: [u8; 16]| vec![Step { cdb: cdb.to_vec(), send: None }];
        assert_eq!(Realtek.steps(), one([0xE4, 0, 2, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert_eq!(Asmedia.steps(), one([0xE6, 2, 0, 2, 0, 0, 0, 0x7F, 0, 0, 0, 0, 0, 0, 0, 0]));
    }

    #[test]
    fn jmicron_sends_the_question_then_reads_twice() {
        let steps = JMicron.steps();
        let cdbs: Vec<_> = steps.iter().map(|s| s.cdb.clone()).collect();
        assert_eq!(cdbs, [0x80, 0x82, 0x8F].map(|kind| vec![0xA1, kind, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0]));
        assert_eq!((steps[1].send, steps[2].send), (None, None));
        let question = steps[0].send.unwrap();
        let mut want = [0u8; 512];
        want[..4].copy_from_slice(b"NVME");
        want[8] = 2; // ‏Get Log Page
        want[12..16].copy_from_slice(&[0xFF; 4]);
        want[48..52].copy_from_slice(&[2, 0, 0x7F, 0]);
        assert_eq!(question, want);
    }

    #[test]
    fn a_drive_in_a_box_tells_its_health() {
        for (bridge, answers) in [
            (Realtek, vec![log()]),
            (Asmedia, vec![log()]),
            (JMicron, vec![vec![0; 512], log(), reply(b"NVME", 0)]),
        ] {
            let h = bridge.health(&answers).unwrap();
            assert_eq!((h.percent(), h.temp_c, h.power_on_hours), (Some(87), Some(51), Some(7_000)), "{bridge:?}");
        }
    }

    #[test]
    fn jmicron_without_a_good_reply_is_refused() {
        for last in [reply(b"\0\0\0\0", 0), reply(b"NVME", 1), vec![]] {
            assert_eq!(JMicron.health(&[vec![0; 512], log(), last]), None);
        }
        assert_eq!(JMicron.health(&[vec![0; 512], log()]), None);
        assert_eq!(Realtek.health(&[]), None);
    }

    /// العلبة ممكن ترجّع بيانات قديمة أو إشي ثاني. نسبة غلط أسوأ من «ما انقرأت»
    #[test]
    fn an_answer_that_is_not_a_health_log_is_refused() {
        let broken = |change: fn(&mut Vec<u8>)| {
            let mut b = log();
            change(&mut b);
            b
        };
        for (name, answer) in [
            ("فاضي", vec![0; 512]),
            ("كله FF", vec![0xFF; 512]),
            ("ناقص", log()[..100].to_vec()),
            ("كلام", b"ADATA SX6000LNP ".repeat(32)),
            ("بت تحذير مش موجود", broken(|b| b[0] = 0x80)),
            ("احتياطي فوق 100", broken(|b| b[3] = 101)),
            ("حد الاحتياطي فوق 100", broken(|b| b[4] = 101)),
            ("بدون حرارة", broken(|b| (b[1], b[2]) = (0, 0))),
            ("حرارة 300 درجة", broken(|b| b[1..3].copy_from_slice(&573u16.to_le_bytes()))),
            ("عدّاد مستحيل", broken(|b| b[140] = 1)),
        ] {
            assert_eq!(Realtek.health(&[answer]), None, "{name}");
        }
    }

    #[test]
    fn a_tired_drive_is_still_believed() {
        let mut b = log();
        // تحذيرين، وعمره المتوقع خلص، والخلايا الاحتياطية خلصت
        (b[0], b[3], b[5]) = (0b101, 0, 255);
        let h = Realtek.health(&[b]).unwrap();
        assert_eq!((h.life_left_pct, h.warnings.len(), h.percent()), (Some(0), 2, Some(0)));
    }
}
