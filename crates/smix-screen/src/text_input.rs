use crate::{A11yNode, Role};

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

/// The class of an Android text field.
pub(super) const EDIT_TEXT: &str = "android.widget.EditText";

/// What a text field holds. `None` for any other node: its `value` is not
/// typed text (on Android it is the node's state description).
#[must_use]
pub fn field_value(node: &A11yNode) -> Option<&str> {
    is_text_field(node)
        .then_some(node.value.as_deref())
        .flatten()
}

/// Whether `node` is a text field, by its role or by its Android class: a
/// Compose drop-down with a field has the role of a picker, and an
/// `AutoCompleteTextView` that of static text. One that only opens a list is
/// a field here too.
#[must_use]
pub fn is_text_field(node: &A11yNode) -> bool {
    node.role.is_some_and(Role::takes_text)
        || ["EditText", "AutoCompleteTextView", "SearchAutoComplete"]
            .iter()
            .any(|class| node.raw_type.ends_with(class))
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
    use super::{A11yNode, Role, field_value};

    #[test]
    fn a_value_is_typed_text_on_the_roles_that_take_text_and_on_no_other() {
        let mut node: A11yNode = serde_json::from_str(
            r#"{"rawType":"Other","value":"On","enabled":true,"selected":false,
                "hasFocus":false,"visible":true,"bounds":{"x":0,"y":0,"w":1,"h":1}}"#,
        )
        .unwrap();
        assert_eq!(field_value(&node), None);
        let mut fields = 0;
        for role in Role::ALL {
            node.role = Some(role);
            let said = role.takes_text().then_some("On");
            assert_eq!(field_value(&node), said, "{role:?}");
            fields += usize::from(said.is_some());
        }
        assert_eq!(fields, 3);
        for (role, class) in [
            (Role::Picker, "android.widget.EditText"),
            (Role::StaticText, "android.widget.AutoCompleteTextView"),
            (
                Role::StaticText,
                "androidx.appcompat.widget.SearchView$SearchAutoComplete",
            ),
        ] {
            node.role = Some(role);
            node.raw_type = class.into();
            assert_eq!(field_value(&node), Some("On"), "{class}");
        }
    }

    #[test]
    fn the_roles_that_take_text_are_the_three_fields() {
        let taking: Vec<Role> = Role::text_inputs().collect();
        assert_eq!(
            taking,
            [Role::TextField, Role::SecureTextField, Role::SearchField]
        );
    }
}
