use criterion::Criterion;
use smix_screen::{ElementSummary, Rect, Role};
use smix_selector_resolver::failure::build_suggestions;
use std::hint::black_box;

fn mk_summary(name: &str, role: Option<Role>) -> ElementSummary {
    ElementSummary {
        role,
        name: Some(name.to_string()),
        id: None,
        text: None,
        bounds: Rect {
            x: 50.0,
            y: 100.0,
            w: 200.0,
            h: 40.0,
        },
        enabled: true,
    }
}

fn ten_summaries() -> Vec<ElementSummary> {
    vec![
        mk_summary("Login", Some(Role::Button)),
        mk_summary("Logout", Some(Role::Button)),
        mk_summary("Settings", Some(Role::Button)),
        mk_summary("Profile", Some(Role::Button)),
        mk_summary("Username", Some(Role::TextField)),
        mk_summary("Password", Some(Role::SecureTextField)),
        mk_summary("Search", Some(Role::SearchField)),
        mk_summary("Cancel", Some(Role::Button)),
        mk_summary("Submit", Some(Role::Button)),
        mk_summary("Help", Some(Role::Link)),
    ]
}

pub fn suggestions(c: &mut Criterion) {
    let visible = ten_summaries();
    c.bench_function("build_suggestions 10-element list", |b| {
        b.iter(|| build_suggestions(Some(black_box("Logn")), black_box(&visible)))
    });
}
