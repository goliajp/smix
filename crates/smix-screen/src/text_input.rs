use crate::Role;

impl Role {
    /// Every role, in declaration order. `ALL[i]` is the role whose
    /// discriminant is `i`, which a compile-time check below holds to.
    pub const ALL: [Role; 28] = [
        Role::Button,
        Role::Link,
        Role::TextField,
        Role::SecureTextField,
        Role::SearchField,
        Role::Switch,
        Role::Toggle,
        Role::CheckBox,
        Role::Radio,
        Role::Image,
        Role::StaticText,
        Role::Tab,
        Role::TabBar,
        Role::NavigationBar,
        Role::Cell,
        Role::Alert,
        Role::Dialog,
        Role::Slider,
        Role::ProgressBar,
        Role::Picker,
        Role::Menu,
        Role::MenuItem,
        Role::ScrollView,
        Role::SegmentedControl,
        Role::Table,
        Role::CollectionView,
        Role::WebView,
        Role::Keyboard,
    ];

    /// Whether the role is a field text is typed into. Every role is named,
    /// so a role added to `Role` does not compile here until it is put on a
    /// side. A view the tree reports as `textView` (an iOS multi-line
    /// field) comes in as `TextField` through `role_from_raw_type`.
    #[must_use]
    pub const fn takes_text(self) -> bool {
        match self {
            Role::TextField | Role::SecureTextField | Role::SearchField => true,
            Role::Button
            | Role::Link
            | Role::Switch
            | Role::Toggle
            | Role::CheckBox
            | Role::Radio
            | Role::Image
            | Role::StaticText
            | Role::Tab
            | Role::TabBar
            | Role::NavigationBar
            | Role::Cell
            | Role::Alert
            | Role::Dialog
            | Role::Slider
            | Role::ProgressBar
            | Role::Picker
            | Role::Menu
            | Role::MenuItem
            | Role::ScrollView
            | Role::SegmentedControl
            | Role::Table
            | Role::CollectionView
            | Role::WebView
            | Role::Keyboard => false,
        }
    }

    /// The roles that take text, in declaration order.
    pub fn text_inputs() -> impl Iterator<Item = Role> {
        Role::ALL.into_iter().filter(|role| role.takes_text())
    }

    /// The last role declared. Every role is named, so a role added after
    /// it does not compile here until this says which is last, and the
    /// check below then asks for it in `ALL`.
    const fn is_last(self) -> bool {
        match self {
            Role::Keyboard => true,
            Role::Button
            | Role::Link
            | Role::TextField
            | Role::SecureTextField
            | Role::SearchField
            | Role::Switch
            | Role::Toggle
            | Role::CheckBox
            | Role::Radio
            | Role::Image
            | Role::StaticText
            | Role::Tab
            | Role::TabBar
            | Role::NavigationBar
            | Role::Cell
            | Role::Alert
            | Role::Dialog
            | Role::Slider
            | Role::ProgressBar
            | Role::Picker
            | Role::Menu
            | Role::MenuItem
            | Role::ScrollView
            | Role::SegmentedControl
            | Role::Table
            | Role::CollectionView
            | Role::WebView => false,
        }
    }
}

// `ALL` holds each discriminant once, from zero to the last role's
const _: () = {
    let mut i = 0;
    while i < Role::ALL.len() {
        assert!(Role::ALL[i] as usize == i);
        assert!(Role::ALL[i].is_last() == (i + 1 == Role::ALL.len()));
        i += 1;
    }
};

#[cfg(test)]
mod tests {
    use super::Role;

    #[test]
    fn the_roles_that_take_text_are_the_three_fields() {
        let taking: Vec<Role> = Role::text_inputs().collect();
        assert_eq!(
            taking,
            [Role::TextField, Role::SecureTextField, Role::SearchField]
        );
    }
}
