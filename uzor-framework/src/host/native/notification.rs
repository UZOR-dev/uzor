//! An application decides whether and when to submit a system notification.
//! No notification is sent by mounting an icon or changing a tray model.

/// Two text lines for the application's own registered Windows AppUserModelID.
/// The application owns installation and identity registration.
#[derive(Clone, Copy, Debug)]
pub struct SystemNotification<'a> {
    /// Registered identity of the calling desktop application.
    pub app_id: &'a str,
    /// First line.
    pub title: &'a str,
    /// Second line.
    pub body: &'a str,
}

/// The OS accepted the submission call. Delivery and visibility are unobserved.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotificationSubmitted(());

/// Reason a system notification could not be submitted.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NotificationError {
    /// This native adapter has no notification implementation.
    #[error("system notifications are unavailable on this platform")]
    Unsupported,
    /// The caller must supply its own application identity.
    #[error("a valid application ID is required")]
    InvalidAppId,
    /// Empty content or characters that cannot be represented in XML.
    #[error("invalid notification text")]
    InvalidText,
    /// Disabled for the app, user, policy or manifest.
    #[error("notifications disabled by {0}")]
    Disabled(&'static str),
    /// WinRT operation and HRESULT. The message contents are never logged.
    #[error("{operation} failed with HRESULT {code:#010x}")]
    Platform {
        /// Operation that failed.
        operation: &'static str,
        /// Platform result code.
        code: i32,
    },
}

impl SystemNotification<'_> {
    /// Build capability. Permissions, the app ID and OS policy are checked on submission.
    pub const SUPPORTED: bool = cfg!(target_os = "windows");

    fn validate(&self) -> Result<(), NotificationError> {
        if self.app_id.trim().is_empty() || self.app_id.contains('\0') {
            return Err(NotificationError::InvalidAppId);
        }
        let invalid = |c: char| matches!(c, '\u{fffe}' | '\u{ffff}')
            || (c < ' ' && !matches!(c, '\t' | '\n' | '\r'));
        if (self.title.trim().is_empty() && self.body.trim().is_empty())
            || self.title.chars().chain(self.body.chars()).any(invalid)
        {
            return Err(NotificationError::InvalidText);
        }
        Ok(())
    }

    /// Submit once, on explicit request. Success is an acknowledgement from
    /// the API only. Focus rules and OS notification settings can suppress display.
    pub fn submit(&self) -> Result<NotificationSubmitted, NotificationError> {
        self.validate()?;
        #[cfg(target_os = "windows")]
        { win::submit(self) }
        #[cfg(not(target_os = "windows"))]
        { Err(NotificationError::Unsupported) }
    }
}

#[cfg(target_os = "windows")]
mod win {
    use super::*;
    use windows::core::HSTRING;
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::UI::Notifications::{
        NotificationSetting, ToastNotification, ToastNotificationManager, ToastTemplateType,
    };
    use windows::Win32::System::WinRT::{
        RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED, RO_INIT_SINGLETHREADED,
    };

    fn os<T>(operation: &'static str, result: windows::core::Result<T>) -> Result<T, NotificationError> {
        result.map_err(|e| NotificationError::Platform { operation, code: e.code().0 })
    }

    fn with_runtime<T>(f: impl FnOnce() -> Result<T, NotificationError>) -> Result<T, NotificationError> {
        struct Apartment;
        impl Drop for Apartment {
            fn drop(&mut self) {
                // SAFETY: balances exactly one successful initialization on this thread.
                unsafe { RoUninitialize() };
            }
        }
        // SAFETY: keep the calling thread's apartment model if COM already chose one.
        let init = unsafe {
            match RoInitialize(RO_INIT_SINGLETHREADED) {
                Err(e) if e.code() == windows::Win32::Foundation::RPC_E_CHANGED_MODE => {
                    RoInitialize(RO_INIT_MULTITHREADED)
                }
                result => result,
            }
        };
        os("RoInitialize", init)?;
        let _apartment = Apartment;
        f()
    }

    fn allowed(setting: NotificationSetting) -> Result<(), NotificationError> {
        let reason = match setting {
            NotificationSetting::Enabled => return Ok(()),
            NotificationSetting::DisabledForApplication => "application settings",
            NotificationSetting::DisabledForUser => "user settings",
            NotificationSetting::DisabledByGroupPolicy => "group policy",
            NotificationSetting::DisabledByManifest => "manifest",
            _ => "unknown OS policy",
        };
        Err(NotificationError::Disabled(reason))
    }

    fn content(note: &SystemNotification<'_>) -> Result<XmlDocument, NotificationError> {
        let doc = os("GetTemplateContent", ToastNotificationManager::GetTemplateContent(
            ToastTemplateType::ToastText02,
        ))?;
        let nodes = os("GetElementsByTagName", doc.GetElementsByTagName(&HSTRING::from("text")))?;
        for (index, line) in [note.title, note.body].into_iter().enumerate() {
            let node = os("Item", nodes.Item(index as u32))?;
            let text = os("CreateTextNode", doc.CreateTextNode(&HSTRING::from(line)))?;
            os("AppendChild", node.AppendChild(&text))?;
        }
        Ok(doc)
    }

    pub(super) fn submit(note: &SystemNotification<'_>) -> Result<NotificationSubmitted, NotificationError> {
        with_runtime(|| {
            let notifier = os("CreateToastNotifierWithId",
                ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(note.app_id)))?;
            allowed(os("Setting", notifier.Setting())?)?;
            let toast = os("CreateToastNotification",
                ToastNotification::CreateToastNotification(&content(note)?))?;
            os("Show", notifier.Show(&toast))?;
            Ok(NotificationSubmitted(()))
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn system_policy_refusals_and_hresult_are_explicit() {
            assert_eq!(allowed(NotificationSetting::Enabled), Ok(()));
            for setting in [
                NotificationSetting::DisabledForApplication,
                NotificationSetting::DisabledForUser,
                NotificationSetting::DisabledByGroupPolicy,
                NotificationSetting::DisabledByManifest,
                NotificationSetting(99),
            ] {
                assert!(matches!(allowed(setting), Err(NotificationError::Disabled(_))));
            }
            let denied = windows::Win32::Foundation::E_ACCESSDENIED;
            let failure = os::<()>("Setting", Err(windows::core::Error::from_hresult(denied)));
            assert_eq!(failure, Err(NotificationError::Platform { operation: "Setting", code: denied.0 }));
        }

        #[test]
        fn real_winrt_text_template_roundtrips_without_creating_a_notifier() {
            with_runtime(|| {
                let note = SystemNotification { app_id: "Example.UI", title: "Test <&>", body: "A & B 🧩" };
                let doc = content(&note)?;
                let nodes = doc.GetElementsByTagName(&HSTRING::from("text")).unwrap();
                assert_eq!(nodes.Length().unwrap(), 2);
                for (i, expected) in [note.title, note.body].into_iter().enumerate() {
                    let actual = nodes.Item(i as u32).unwrap().InnerText().unwrap();
                    assert_eq!(actual.to_string_lossy(), expected);
                }
                Ok(())
            }).unwrap();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_payloads_before_any_os_call() {
        let note = SystemNotification { app_id: "Example.UI", title: "Title", body: "Body" };
        assert_eq!(note.validate(), Ok(()));
        for app_id in ["", " ", "app\0other"] {
            assert_eq!(SystemNotification { app_id, ..note }.submit(), Err(NotificationError::InvalidAppId));
        }
        for body in ["\0", "bad\u{1}text"] {
            assert_eq!(SystemNotification { body, ..note }.submit(), Err(NotificationError::InvalidText));
        }
        #[cfg(not(target_os = "windows"))]
        assert_eq!(note.submit(), Err(NotificationError::Unsupported));
    }
}
