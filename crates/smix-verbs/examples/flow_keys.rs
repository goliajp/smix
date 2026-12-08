//! Prints every key a flow file takes, for the scan that compares the
//! reference page with these tables.

fn main() {
    for line in smix_verbs::describe_keys() {
        println!("{line}");
    }
}
