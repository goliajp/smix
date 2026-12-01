//! A permission named the same way on every platform.

use smix_simctl::SimctlPermission;

/// Platform-agnostic permission name used in [`DeviceControl::set_permission`](crate::device_control::DeviceControl::set_permission)
/// and the cross-platform yaml `launchApp.permissions:` shape. Avoids
/// leaking iOS-specific `SimctlPermission` into the trait signature.
///
/// Naming follows iOS convention where present; Android-only permissions
/// (Storage, PostNotifications, LocalNetwork) have explicit variants. Cross-platform
/// permissions (Camera/Location/etc.) map both ways via `to_simctl`
/// and `to_android`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Permission {
    Camera,
    Microphone,
    PhotoLibrary,
    Location,
    LocationAlways,
    Notifications,
    Contacts,
    Calendar,
    Reminders,
    Bluetooth,
    Motion,
    Media,
    Health,
    /// iOS-only — FaceID / TouchID biometric prompt.
    FaceId,
    /// iOS-only — HomeKit accessory access.
    HomeKit,
    /// Android-only — storage / files (iOS-side returns `None` from
    /// `to_simctl`).
    Storage,
    /// Android-only POST_NOTIFICATIONS (API 33+). On iOS aliases to
    /// `Notifications` for cross-platform yaml convenience.
    PostNotifications,
    /// Android-only ACCESS_LOCAL_NETWORK (Android 17 / API 37+, in the
    /// nearby devices group). iOS has no such entry in `simctl privacy`:
    /// its local network prompt is not something a simulator records.
    LocalNetwork,
}

impl Permission {
    /// Every permission this enum names.
    ///
    /// The spelling a caller types is derived from this list rather than
    /// kept beside it, so a new variant cannot be reachable in one
    /// surface and unknown in another.
    pub const ALL: &'static [Permission] = &[
        Permission::Camera,
        Permission::Microphone,
        Permission::PhotoLibrary,
        Permission::Location,
        Permission::LocationAlways,
        Permission::Notifications,
        Permission::Contacts,
        Permission::Calendar,
        Permission::Reminders,
        Permission::Bluetooth,
        Permission::Motion,
        Permission::Media,
        Permission::Health,
        Permission::FaceId,
        Permission::HomeKit,
        Permission::Storage,
        Permission::PostNotifications,
        Permission::LocalNetwork,
    ];

    /// The name a caller writes, in yaml or on the command line.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Permission::Camera => "camera",
            Permission::Microphone => "microphone",
            Permission::PhotoLibrary => "photos",
            Permission::Location => "location",
            Permission::LocationAlways => "location-always",
            Permission::Notifications => "notifications",
            Permission::Contacts => "contacts",
            Permission::Calendar => "calendar",
            Permission::Reminders => "reminders",
            Permission::Bluetooth => "bluetooth",
            Permission::Motion => "motion",
            Permission::Media => "media",
            Permission::Health => "health",
            Permission::FaceId => "faceid",
            Permission::HomeKit => "homekit",
            Permission::Storage => "storage",
            Permission::PostNotifications => "post-notifications",
            Permission::LocalNetwork => "local-network",
        }
    }

    /// Every spelling accepted for a permission, `name()` first.
    ///
    /// The aliases are the ones the guides and older flows already use.
    #[must_use]
    fn aliases(self) -> &'static [&'static str] {
        match self {
            Permission::LocationAlways => &["location-always", "locationalways"],
            Permission::Media => &["media", "media-library"],
            _ => &[],
        }
    }

    /// Parse a caller's spelling. Never guesses: an unknown name is an
    /// error listing every name there is, because silently doing nothing
    /// with a misspelled permission is how a flow comes to pass while
    /// granting nothing.
    ///
    /// # Errors
    ///
    /// The name matches no permission.
    pub fn from_name(name: &str) -> Result<Permission, String> {
        let wanted = name.trim().to_ascii_lowercase();
        for permission in Permission::ALL {
            if permission.name() == wanted || permission.aliases().contains(&wanted.as_str()) {
                return Ok(*permission);
            }
        }
        let known: Vec<&str> = Permission::ALL.iter().map(|p| p.name()).collect();
        Err(format!(
            "unknown permission name '{name}' — supported: {}",
            known.join(", ")
        ))
    }

    /// Map to iOS `SimctlPermission`. Returns `None` for Android-only
    /// permissions (`Storage`).
    #[must_use]
    pub fn to_simctl(self) -> Option<SimctlPermission> {
        match self {
            Permission::Camera => Some(SimctlPermission::Camera),
            Permission::Microphone => Some(SimctlPermission::Microphone),
            Permission::PhotoLibrary => Some(SimctlPermission::Photos),
            Permission::Location => Some(SimctlPermission::Location),
            Permission::LocationAlways => Some(SimctlPermission::LocationAlways),
            Permission::Notifications | Permission::PostNotifications => {
                Some(SimctlPermission::Notifications)
            }
            Permission::Contacts => Some(SimctlPermission::Contacts),
            Permission::Calendar => Some(SimctlPermission::Calendar),
            Permission::Reminders => Some(SimctlPermission::Reminders),
            Permission::Bluetooth => Some(SimctlPermission::Bluetooth),
            Permission::Motion => Some(SimctlPermission::Motion),
            Permission::Media => Some(SimctlPermission::Media),
            Permission::Health => Some(SimctlPermission::Health),
            Permission::FaceId => Some(SimctlPermission::Faceid),
            Permission::HomeKit => Some(SimctlPermission::HomeKit),
            Permission::Storage | Permission::LocalNetwork => None,
        }
    }

    /// Map to Android `android.permission.X` string. Returns `None` for
    /// iOS-only permissions (`FaceId`, `HomeKit`). Wired by
    /// `AndroidDeviceControl`; the iOS impl ignores it.
    #[must_use]
    pub fn to_android(self) -> Option<&'static str> {
        match self {
            Permission::Camera => Some("android.permission.CAMERA"),
            Permission::Microphone => Some("android.permission.RECORD_AUDIO"),
            Permission::PhotoLibrary => Some("android.permission.READ_MEDIA_IMAGES"),
            Permission::Location => Some("android.permission.ACCESS_FINE_LOCATION"),
            Permission::LocationAlways => Some("android.permission.ACCESS_BACKGROUND_LOCATION"),
            Permission::Notifications | Permission::PostNotifications => {
                Some("android.permission.POST_NOTIFICATIONS")
            }
            Permission::Contacts => Some("android.permission.READ_CONTACTS"),
            Permission::Calendar => Some("android.permission.READ_CALENDAR"),
            Permission::Bluetooth => Some("android.permission.BLUETOOTH_CONNECT"),
            Permission::Motion => Some("android.permission.ACTIVITY_RECOGNITION"),
            Permission::Media => Some("android.permission.READ_MEDIA_AUDIO"),
            Permission::Storage => Some("android.permission.WRITE_EXTERNAL_STORAGE"),
            Permission::LocalNetwork => Some("android.permission.ACCESS_LOCAL_NETWORK"),
            Permission::Reminders
            | Permission::Health
            | Permission::FaceId
            | Permission::HomeKit => None,
        }
    }
}
