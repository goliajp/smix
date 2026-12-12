use crate::Role;

impl Role {
    /// The roles of the fields text is typed into. A view the tree reports
    /// as `textView` has no role yet, so it is not among them.
    pub const TEXT_INPUTS: [Role; 3] = [Role::TextField, Role::SecureTextField, Role::SearchField];
}
