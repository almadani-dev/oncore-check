//! هل الجهاز مقفول: مربوط بشركة، مشفّر، أو ويندوز مش مفعّل.
use crate::model::Locks;

#[derive(Clone, Debug, PartialEq)]
pub enum Check {
    Company,
    BitLocker,
    Activation,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Finding {
    Domain,
    Entra,
    Mdm,
    Autopilot(String),
    Encrypted,
    /// رقم ما إله معنى موثّق
    EncryptionUnclear(i32),
    NotActivated,
    Unread(Check),
}

/// كل ويندوز عليه تسجيلات داخلية (Deploy/Cloud/Local Authority) مش إدارة شركة
pub fn real_enrollment(provider: &str, upn: &str, state: u32) -> bool {
    let name = provider.trim().replace('_', " ").to_ascii_lowercase();
    !name.is_empty()
        && !["deploy authority", "cloud authority", "local authority"].contains(&name.as_str())
        && (state == 1 || !upn.trim().is_empty())
}

/// قائمة فاضية يعني «ما لقينا قفل»
pub fn verdict(l: &Locks) -> Vec<Finding> {
    use Finding::*;
    let mut out = vec![];
    if l.domain_joined == Some(true) || l.enterprise_joined == Some(true) {
        out.push(Domain);
    }
    if l.azure_ad_joined == Some(true) {
        out.push(Entra);
    }
    if l.mdm_enrolled == Some(true) {
        out.push(Mdm);
    }
    out.extend(l.autopilot_tenant.as_deref().map(str::trim).filter(|t| !t.is_empty()).map(|t| Autopilot(t.into())));
    if l.domain_joined.is_none() || l.azure_ad_joined.is_none() || l.mdm_enrolled.is_none() {
        out.push(Unread(Check::Company));
    }
    out.extend(match l.bitlocker_c {
        Some(1) => Some(Encrypted),
        Some(2) => None,
        Some(n) => Some(EncryptionUnclear(n)),
        None => Some(Unread(Check::BitLocker)),
    });
    out.extend(match l.windows_license_status {
        Some(1) => None,
        Some(_) => Some(NotActivated),
        None => Some(Unread(Check::Activation)),
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean() -> Locks {
        Locks {
            azure_ad_joined: Some(false),
            domain_joined: Some(false),
            enterprise_joined: Some(false),
            mdm_enrolled: Some(false),
            autopilot_tenant: None,
            bitlocker_c: Some(2),
            windows_license_status: Some(1),
            secure_boot: Some(0),
        }
    }

    #[test]
    fn built_in_authorities_are_not_a_company() {
        for p in ["Deploy Authority", "Cloud Authority", "Local Authority", "Local_Authority", ""] {
            assert!(!real_enrollment(p, "", 1), "{p}");
        }
        assert!(real_enrollment("MS DM Server", "user@company.example", 1));
        assert!(real_enrollment("MS DM Server", "", 1), "جهاز مسجّل بدون مستخدم");
        assert!(!real_enrollment("MS DM Server", "", 0), "تسجيل قديم انلغى");
    }

    #[test]
    fn clean_machine_has_no_findings() {
        assert_eq!(verdict(&clean()), []);
    }

    #[test]
    fn every_lock_is_named() {
        let l = Locks {
            azure_ad_joined: Some(true),
            domain_joined: Some(true),
            enterprise_joined: Some(false),
            mdm_enrolled: Some(true),
            autopilot_tenant: Some("contoso.example".into()),
            bitlocker_c: Some(1),
            windows_license_status: Some(0),
            secure_boot: None,
        };
        use Finding::*;
        assert_eq!(verdict(&l), [Domain, Entra, Mdm, Autopilot("contoso.example".into()), Encrypted, NotActivated]);
    }

    #[test]
    fn unknown_is_said_not_hidden() {
        let l = Locks { bitlocker_c: Some(6), autopilot_tenant: Some("  ".into()), ..clean() };
        assert_eq!(verdict(&l), [Finding::EncryptionUnclear(6)]);
        use {Check::*, Finding::Unread};
        assert_eq!(verdict(&Locks::default()), [Unread(Company), Unread(BitLocker), Unread(Activation)]);
    }
}
